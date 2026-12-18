// Log del programa: consola (INFO o más) más un archivo de depuración (todo) y uno con el espejo de la consola; tablas y recuadros de texto.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use chrono::Local;
use log::{Level, LevelFilter, Log, Metadata, Record};

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub dir: String,
    pub debug_file: String,
    pub console_file: String,
    pub keep_days: i64,
}

struct Logger {
    debug: Mutex<Option<File>>,
    console: Mutex<Option<File>>,
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

/// Los pasos en paralelo no escriben el espejo de la consola: lo escribe el pipeline, paso por paso y sin mezclar líneas.
pub const NO_MIRROR_ENV: &str = "TOPWX_SIN_ESPEJO";

fn stamp() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

impl Log for Logger {
    fn enabled(&self, m: &Metadata) -> bool {
        m.level() <= Level::Debug
    }

    fn log(&self, r: &Record) {
        let text = r.args().to_string();
        let tag = match r.level() {
            Level::Error => "ERROR",
            Level::Warn => "WARN",
            Level::Info => "INFO",
            _ => "DEBUG",
        };
        if let Some(f) = self.debug.lock().expect("log").as_mut() {
            let _ = writeln!(f, "{} [{tag}] {text}", stamp());
        }
        if r.level() <= Level::Info {
            let line = match r.level() {
                Level::Info => format!("{} {text}", Local::now().format("%H:%M:%S")),
                _ => format!("{} [{tag}] {text}", Local::now().format("%H:%M:%S")),
            };
            eprintln!("{line}");
            if let Some(f) = self.console.lock().expect("log").as_mut() {
                let _ = writeln!(f, "{line}");
            }
        }
    }

    fn flush(&self) {}
}

fn open_append(dir: &Path, name: &str, keep_days: i64) -> Option<File> {
    if name.is_empty() {
        return None;
    }
    std::fs::create_dir_all(dir).ok()?;
    let path: PathBuf = dir.join(name);
    prune(&path, keep_days);
    OpenOptions::new().create(true).append(true).open(path).ok()
}

/// Conserva solo las líneas de los últimos `keep_days` días (cada línea empieza con la fecha).
fn prune(path: &Path, keep_days: i64) {
    if keep_days <= 0 {
        return;
    }
    let Ok(text) = std::fs::read_to_string(path) else { return };
    let cutoff = (Local::now() - chrono::Duration::days(keep_days)).format("%Y-%m-%d").to_string();
    let kept: String = text
        .lines()
        .skip_while(|l| l.len() >= 10 && l.as_bytes()[4] == b'-' && &l[..10] < cutoff.as_str())
        .map(|l| format!("{l}\n"))
        .collect();
    let _ = std::fs::write(path, kept);
}

/// Instala el logger global. Se puede llamar una sola vez; las siguientes se ignoran.
pub fn init(o: &Options) {
    let dir = Path::new(&o.dir);
    let logger = Logger {
        debug: Mutex::new(open_append(dir, &o.debug_file, o.keep_days)),
        console: Mutex::new(if std::env::var_os(NO_MIRROR_ENV).is_some() { None } else { open_append(dir, &o.console_file, o.keep_days) }),
    };
    if LOGGER.set(logger).is_ok() {
        let _ = log::set_logger(LOGGER.get().expect("logger")).map(|()| log::set_max_level(LevelFilter::Debug));
    }
}

/// Escribe una línea en la salida estándar y en el espejo de la consola.
pub fn out(text: &str) {
    println!("{text}");
    if let Some(l) = LOGGER.get() {
        if let Some(f) = l.console.lock().expect("log").as_mut() {
            let _ = writeln!(f, "{text}");
        }
    }
}

pub fn banner(text: &str, width: usize) {
    let rule = "=".repeat(width);
    out(&rule);
    out(text);
    out(&rule);
}

fn visible_len(s: &str) -> usize {
    s.chars().count()
}

/// Tabla de texto: las columnas desde `right_from` se alinean a la derecha.
pub fn table_lines(headers: &[String], rows: &[Vec<String>], right_from: usize) -> Vec<String> {
    let n = headers.len();
    let mut w: Vec<usize> = headers.iter().map(|h| visible_len(h)).collect();
    for r in rows {
        for (j, c) in r.iter().enumerate().take(n) {
            w[j] = w[j].max(visible_len(c));
        }
    }
    let fmt = |cells: &[String]| {
        let parts: Vec<String> = (0..n)
            .map(|j| {
                let c = cells.get(j).map(String::as_str).unwrap_or("");
                let pad = " ".repeat(w[j].saturating_sub(visible_len(c)));
                if j >= right_from {
                    format!("{pad}{c}")
                } else {
                    format!("{c}{pad}")
                }
            })
            .collect();
        parts.join("  ").trim_end().to_string()
    };
    let mut out = vec![fmt(headers)];
    out.push(w.iter().map(|x| "-".repeat(*x)).collect::<Vec<_>>().join("  "));
    out.extend(rows.iter().map(|r| fmt(r)));
    out
}

pub fn table(headers: &[String], rows: &[Vec<String>], right_from: usize) {
    for l in table_lines(headers, rows, right_from) {
        out(&l);
    }
}

/// Aviso con una tabla de detalle: sin filas no escribe nada.
pub fn warn_table(headers: &[&str], rows: &[Vec<String>], title: &str) {
    if rows.is_empty() {
        return;
    }
    log::warn!("{title}");
    let h: Vec<String> = headers.iter().map(|s| s.to_string()).collect();
    for l in table_lines(&h, rows, headers.len()) {
        log::warn!("  {l}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_aligns_columns() {
        let h = vec!["Ticker".to_string(), "Ret".to_string()];
        let rows = vec![vec!["AAPL".to_string(), "12.5".to_string()], vec!["MSFT".to_string(), "3.0".to_string()]];
        let l = table_lines(&h, &rows, 1);
        assert_eq!(l[0], "Ticker   Ret");
        assert_eq!(l[2], "AAPL    12.5");
        assert_eq!(l[3], "MSFT     3.0");
    }

    #[test]
    fn prune_drops_old_lines() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.log");
        std::fs::write(&p, "2000-01-01 00:00:00 viejo\n2999-01-01 00:00:00 nuevo\n").unwrap();
        prune(&p, 7);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "2999-01-01 00:00:00 nuevo\n");
    }
}
