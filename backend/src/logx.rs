// Log del programa: consola (INFO o más) más un archivo de depuración (todo) y uno con el espejo de la consola; tablas y recuadros de texto.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::fs::{File, OpenOptions};
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use chrono::Local;
use log::{Level, LevelFilter, Log, Metadata, Record};
use owo_colors::{OwoColorize, Style};

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub dir: String,
    pub debug_file: String,
    pub console_file: String,
    pub keep_days: i64,
    pub max_mb: i64,
}

struct Logger {
    debug: Mutex<Option<File>>,
    console: Mutex<Option<File>>,
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

/// Los pasos en paralelo no escriben el espejo de la consola: lo escribe el pipeline, paso por paso y sin mezclar líneas.
pub const NO_MIRROR_ENV: &str = "TOPWX_SIN_ESPEJO";

/// El pipeline lo pone en los pasos que captura para que también pinten sus líneas (su salida no es una terminal).
pub const FORCE_COLOR_ENV: &str = "TOPWX_COLOR";

pub const DIM: Style = Style::new().dimmed();
pub const TITLE: Style = Style::new().bold().cyan();
pub const SECTION: Style = Style::new().bold().blue();
pub const HEADER: Style = Style::new().bold();
pub const OK: Style = Style::new().green();
pub const WARN: Style = Style::new().bold().yellow();
pub const ERROR: Style = Style::new().bold().red();

/// Hay color si el proceso lo fuerza (paso capturado), o si la salida es una terminal y no está NO_COLOR.
pub fn color_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        if std::env::var_os("NO_COLOR").is_some() {
            return false;
        }
        std::env::var_os(FORCE_COLOR_ENV).is_some() || (std::io::stdout().is_terminal() && std::io::stderr().is_terminal())
    })
}

/// Aplica el estilo solo cuando hay color.
pub fn paint(text: &str, style: Style) -> String {
    if color_enabled() {
        text.style(style).to_string()
    } else {
        text.to_string()
    }
}

/// Quita las secuencias de color (`ESC [ ... m`), para medir anchos y para el espejo de la consola.
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '' {
            for n in it.by_ref() {
                if n.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn stamp() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

impl Log for Logger {
    fn enabled(&self, m: &Metadata) -> bool {
        // El DEBUG de las dependencias (html5ever, sobre todo) no se guarda: llenaba cientos de MB.
        m.level() <= Level::Info || m.target().starts_with(env!("CARGO_CRATE_NAME"))
    }

    fn log(&self, r: &Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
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
            let clock = Local::now().format("%H:%M:%S");
            let (prefix, shown) = match r.level() {
                Level::Info => (format!("{clock} "), paint(&format!("{clock} "), DIM)),
                l => {
                    let style = if l == Level::Error { ERROR } else { WARN };
                    (format!("{clock} [{tag}] "), format!("{}{}", paint(&format!("{clock} "), DIM), paint(&format!("[{tag}] "), style)))
                }
            };
            // Las líneas siguientes de un mismo registro (tablas de detalle) se alinean bajo el texto, sin repetir hora ni etiqueta.
            let pad = " ".repeat(prefix.chars().count());
            let lines: Vec<String> = text.lines().flat_map(|l| wrap(l, CONSOLE_WIDTH.saturating_sub(pad.len()).max(20))).collect();
            let join = |first: &str| lines.iter().enumerate().map(|(i, l)| if i == 0 { format!("{first}{l}") } else { format!("{pad}{l}") }).collect::<Vec<_>>().join("
");
            eprintln!("{}", join(&shown));
            if let Some(f) = self.console.lock().expect("log").as_mut() {
                let _ = writeln!(f, "{}", join(&prefix));
            }
        }
    }

    fn flush(&self) {}
}

fn open_append(dir: &Path, name: &str, keep_days: i64, max_mb: i64) -> Option<File> {
    if name.is_empty() {
        return None;
    }
    std::fs::create_dir_all(dir).ok()?;
    let path: PathBuf = dir.join(name);
    prune(&path, keep_days);
    cap(&path, max_mb.max(0) as u64 * 1024 * 1024);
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

/// Si el archivo pasa de `max_bytes`, deja solo el final, desde una línea completa.
fn cap(path: &Path, max_bytes: u64) {
    if max_bytes == 0 || std::fs::metadata(path).map_or(true, |m| m.len() <= max_bytes) {
        return;
    }
    let Ok(data) = std::fs::read(path) else { return };
    let tail = &data[data.len().saturating_sub(max_bytes as usize)..];
    let start = tail.iter().position(|b| *b == b'\n').map_or(0, |i| i + 1);
    let _ = std::fs::write(path, &tail[start..]);
}

/// Instala el logger global. Se puede llamar una sola vez; las siguientes se ignoran.
pub fn init(o: &Options) {
    let dir = Path::new(&o.dir);
    let logger = Logger {
        debug: Mutex::new(open_append(dir, &o.debug_file, o.keep_days, o.max_mb)),
        console: Mutex::new(if std::env::var_os(NO_MIRROR_ENV).is_some() { None } else { open_append(dir, &o.console_file, o.keep_days, o.max_mb) }),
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
            let _ = writeln!(f, "{}", strip_ansi(text));
        }
    }
}

/// Ancho máximo de una línea de log en la consola; lo que pasa se parte en la línea siguiente, alineado bajo el texto.
const CONSOLE_WIDTH: usize = 80;

/// Parte `line` en trozos de a lo sumo `width` caracteres, en los espacios; una palabra más larga se corta a la fuerza.
fn wrap(line: &str, width: usize) -> Vec<String> {
    let (mut out, mut cur) = (Vec::new(), String::new());
    for word in line.split(' ') {
        let mut word = word;
        while word.chars().count() > width {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            let cut = word.char_indices().nth(width).map_or(word.len(), |(i, _)| i);
            out.push(word[..cut].to_string());
            word = &word[cut..];
        }
        let extra = usize::from(!cur.is_empty());
        if cur.chars().count() + extra + word.chars().count() > width {
            out.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
    }
    out.push(cur);
    out
}

/// Ancho de las líneas de sección.
const SECTION_WIDTH: usize = 78;

/// Título de un bloque de resultados: línea en blanco, el texto y un subrayado de su largo.
pub fn title(text: &str) {
    out("");
    out(&paint(text, TITLE));
    out(&paint(&"─".repeat(visible_len(text)), DIM));
}

/// Encabezado de una sección grande (paso del pipeline, resumen): una sola línea de ancho fijo.
pub fn section(text: &str) {
    out("");
    let head = format!("━━ {text} ");
    let fill = SECTION_WIDTH.saturating_sub(visible_len(&head));
    out(&paint(&format!("{head}{}", "━".repeat(fill.max(2))), SECTION));
}

fn visible_len(s: &str) -> usize {
    strip_ansi(s).chars().count()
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
    for (i, l) in table_lines(headers, rows, right_from).into_iter().enumerate() {
        match i {
            0 => out(&paint(&l, HEADER)),
            1 => out(&paint(&l, DIM)),
            _ => out(&l),
        }
    }
}

/// Aviso con una tabla de detalle: sin filas no escribe nada.
pub fn warn_table(headers: &[&str], rows: &[Vec<String>], title: &str) {
    if rows.is_empty() {
        return;
    }
    let h: Vec<String> = headers.iter().map(|s| s.to_string()).collect();
    let detail: Vec<String> = table_lines(&h, rows, headers.len()).iter().map(|l| format!("  {l}")).collect();
    log::warn!("{title}
{}", detail.join("
"));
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
    fn wrap_breaks_at_spaces_cuts_long_words_and_keeps_short_lines() {
        assert_eq!(wrap("uno dos tres", 12), vec!["uno dos tres"]);
        assert_eq!(wrap("uno dos tres", 7), vec!["uno dos", "tres"]);
        assert_eq!(wrap("abcdefghij kl", 4), vec!["abcd", "efgh", "ij", "kl"]);
        assert_eq!(wrap("", 5), vec![""]);
    }

    #[test]
    fn strip_ansi_removes_color_codes_and_widths_ignore_them() {
        let c = "[32mOK[0m";
        assert_eq!(strip_ansi(c), "OK");
        assert_eq!(visible_len(c), 2);
    }

    #[test]
    fn cap_keeps_the_last_whole_lines() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.log");
        std::fs::write(&p, "uno\ndos\ntres\n").unwrap();
        cap(&p, 7);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tres\n");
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
