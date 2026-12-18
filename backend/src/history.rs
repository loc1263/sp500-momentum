// Historial que no se puede regenerar (carteras de momentum y ranking de ETFs) en un JSON versionado, para que sobreviva aunque se
// pierda la base SQLite, que es solo caché (p. ej. en GitHub Actions).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::path::Path;

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};
use serde::Deserialize;

use crate::config::Config;
use crate::gojson::{num, string};
use crate::db;

const VERSION: i64 = 2;

struct PickRow {
    run_at: String,
    as_of: String,
    portfolio: i64,
    rank: i64,
    ticker: String,
    sector: String,
    signal: f64,
    weight: f64,
    price: f64,
}

struct EtfRow {
    run_at: String,
    as_of: String,
    rank: i64,
    ticker: String,
    score: f64,
    vol: f64,
    max_dd: f64,
    sma_dist: f64,
    returns: String,
}

#[derive(Deserialize)]
struct PickIn {
    run_at: String,
    as_of: String,
    #[serde(default)]
    portfolio: i64,
    rank: i64,
    ticker: String,
    sector: String,
    signal: f64,
    weight: f64,
    price: f64,
}

#[derive(Deserialize)]
struct EtfIn {
    run_at: String,
    as_of: String,
    rank: i64,
    ticker: String,
    score: f64,
    vol: f64,
    max_dd: f64,
    sma_dist: f64,
    returns: Box<serde_json::value::RawValue>,
}

#[derive(Deserialize)]
struct FileIn {
    version: i64,
    #[serde(default)]
    momentum_picks: Vec<PickIn>,
    #[serde(default)]
    etf_scores: Vec<EtfIn>,
}

fn read_picks(d: &Connection) -> Result<Vec<PickRow>> {
    let mut st = d.prepare("SELECT run_at, as_of, portfolio, rank, ticker, sector, signal, weight, price FROM momentum_picks ORDER BY as_of, portfolio, run_at, rank")?;
    let rows = st.query_map([], |r| {
        Ok(PickRow { run_at: r.get(0)?, as_of: r.get(1)?, portfolio: r.get(2)?, rank: r.get(3)?, ticker: r.get(4)?, sector: r.get(5)?, signal: r.get(6)?, weight: r.get(7)?, price: r.get(8)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn read_etf(d: &Connection) -> Result<Vec<EtfRow>> {
    let mut st = d.prepare("SELECT run_at, as_of, rank, ticker, score, vol, max_dd, sma_dist, returns FROM etf_scores ORDER BY as_of, run_at, rank")?;
    let rows = st.query_map([], |r| {
        Ok(EtfRow {
            run_at: r.get(0)?,
            as_of: r.get(1)?,
            rank: r.get(2)?,
            ticker: r.get(3)?,
            score: r.get(4)?,
            vol: r.get(5)?,
            max_dd: r.get(6)?,
            sma_dist: r.get(7)?,
            returns: r.get(8)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn pick_json(r: &PickRow) -> String {
    format!(
        "{{\"run_at\":{},\"as_of\":{},\"portfolio\":{},\"rank\":{},\"ticker\":{},\"sector\":{},\"signal\":{},\"weight\":{},\"price\":{}}}",
        string(&r.run_at),
        string(&r.as_of),
        r.portfolio,
        r.rank,
        string(&r.ticker),
        string(&r.sector),
        num(r.signal),
        num(r.weight),
        num(r.price)
    )
}

fn etf_json(r: &EtfRow) -> String {
    format!(
        "{{\"run_at\":{},\"as_of\":{},\"rank\":{},\"ticker\":{},\"score\":{},\"vol\":{},\"max_dd\":{},\"sma_dist\":{},\"returns\":{}}}",
        string(&r.run_at),
        string(&r.as_of),
        r.rank,
        string(&r.ticker),
        num(r.score),
        num(r.vol),
        num(r.max_dd),
        num(r.sma_dist),
        r.returns.trim()
    )
}

fn section(out: &mut String, name: &str, items: Vec<String>) {
    out.push_str(&format!(",\n\"{name}\": ["));
    for (i, it) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('\n');
        out.push_str(it);
    }
    if !items.is_empty() {
        out.push('\n');
    }
    out.push(']');
}

fn encode(picks: &[PickRow], etf: &[EtfRow]) -> String {
    let mut out = format!("{{\n\"version\": {VERSION}");
    section(&mut out, "momentum_picks", picks.iter().map(pick_json).collect());
    section(&mut out, "etf_scores", etf.iter().map(etf_json).collect());
    out.push_str("\n}\n");
    out
}

/// Escribe el historial en `[output] history_file`; si el texto no cambió, no toca el archivo.
pub fn save(cfg: &Config, d: &Connection) -> Result<()> {
    let path = Path::new(&cfg.output.history_file);
    if cfg.output.history_file.is_empty() {
        return Ok(());
    }
    let (picks, etf) = (read_picks(d)?, read_etf(d)?);
    let out = encode(&picks, &etf);
    if std::fs::read_to_string(path).is_ok_and(|old| old == out) {
        return Ok(());
    }
    if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    crate::jsonio::write_atomic(path, &out)?;
    log::info!("Historial guardado: {} ({} posiciones de momentum, {} filas de ETFs)", path.display(), picks.len(), etf.len());
    Ok(())
}

fn is_empty(d: &Connection) -> Result<bool> {
    let n: i64 = d.query_row(
        "SELECT (SELECT COUNT(*) FROM momentum_picks) + (SELECT COUNT(*) FROM etf_scores)",
        [],
        |r| r.get(0),
    )?;
    Ok(n == 0)
}

/// Restaura el historial en una base vacía; si ya tiene datos, no hace nada.
pub fn restore(cfg: &Config) -> Result<()> {
    let path = Path::new(&cfg.output.history_file);
    if cfg.output.history_file.is_empty() {
        return Ok(());
    }
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    let f: FileIn = serde_json::from_str(&raw).with_context(|| format!("historial {}", path.display()))?;
    if !(1..=VERSION).contains(&f.version) {
        bail!("historial {}: versión {} no soportada", path.display(), f.version);
    }
    let mut d = db::open(Path::new(&cfg.data.db_path))?;
    if !is_empty(&d)? {
        return Ok(());
    }
    db::tx(&mut d, |tx| {
        let mut st = tx.prepare("INSERT INTO momentum_picks (run_at, as_of, portfolio, rank, ticker, sector, signal, weight, price) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")?;
        for r in &f.momentum_picks {
            st.execute(params![r.run_at, r.as_of, r.portfolio, r.rank, r.ticker, r.sector, r.signal, r.weight, r.price])?;
        }
        let mut st = tx.prepare("INSERT INTO etf_scores (run_at, as_of, rank, ticker, score, vol, max_dd, sma_dist, returns) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")?;
        for r in &f.etf_scores {
            st.execute(params![r.run_at, r.as_of, r.rank, r.ticker, r.score, r.vol, r.max_dd, r.sma_dist, r.returns.get()])?;
        }
        Ok(())
    })?;
    log::info!(
        "Historial restaurado desde {} ({} posiciones de momentum, {} filas de ETFs)",
        path.display(),
        f.momentum_picks.len(),
        f.etf_scores.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::testdb::mem;

    fn cfg_in(dir: &Path) -> Config {
        let mut c = Config::default();
        c.output.history_file = dir.join("history/history.json").to_string_lossy().into_owned();
        c.data.db_path = dir.join("restored.db").to_string_lossy().into_owned();
        c
    }

    #[test]
    fn save_then_restore_roundtrip_is_stable() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_in(dir.path());
        let d = mem();
        d.execute("INSERT INTO momentum_picks VALUES ('2026-12-18T10:00:00','2026-11-30',20,1,'AAPL','Information Technology',0.25,0.05,100)", []).unwrap();
        d.execute("INSERT INTO etf_scores VALUES ('r','2026-12-17',1,'SPY',0.5,0.2,-0.1,0.03,'{\"3\":0.1}')", []).unwrap();
        save(&cfg, &d).unwrap();
        let text = std::fs::read_to_string(&cfg.output.history_file).unwrap();
        assert!(text.contains("\"price\":100}"), "{text}");
        assert!(text.contains("\"weight\":0.05,"));
        assert!(text.contains("\"returns\":{\"3\":0.1}"));
        serde_json::from_str::<serde_json::Value>(&text).unwrap();
        restore(&cfg).unwrap();
        let d2 = db::open(Path::new(&cfg.data.db_path)).unwrap();
        assert_eq!(read_picks(&d2).unwrap().len(), 1);
        restore(&cfg).unwrap();
        save(&cfg, &d2).unwrap();
        assert_eq!(std::fs::read_to_string(&cfg.output.history_file).unwrap(), text);
    }

    #[test]
    fn missing_file_and_bad_version() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_in(dir.path());
        restore(&cfg).unwrap();
        std::fs::create_dir_all(dir.path().join("history")).unwrap();
        std::fs::write(&cfg.output.history_file, "{\"version\": 9}").unwrap();
        assert!(restore(&cfg).unwrap_err().to_string().contains("versión 9"));
    }
}
