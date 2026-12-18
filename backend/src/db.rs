// SQLite (un único archivo): migraciones y metadatos de caché.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension};

use crate::{dateutil, errs};

pub struct Migration {
    pub version: i64,
    pub script: &'static str,
}

pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        script: "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT);
CREATE TABLE IF NOT EXISTS constituents_history (date TEXT PRIMARY KEY, tickers TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS constituents_current (ticker TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS index_changes (
    date TEXT NOT NULL, added TEXT, removed TEXT, reason TEXT
);
CREATE TABLE IF NOT EXISTS prices (
    ticker TEXT NOT NULL, date TEXT NOT NULL, close REAL NOT NULL,
    PRIMARY KEY (ticker, date)
);
CREATE TABLE IF NOT EXISTS shares (ticker TEXT PRIMARY KEY, shares REAL, fetched TEXT);
CREATE TABLE IF NOT EXISTS no_data_tickers (ticker TEXT PRIMARY KEY, checked TEXT);
CREATE TABLE IF NOT EXISTS runs (
    id INTEGER PRIMARY KEY AUTOINCREMENT, run_at TEXT, params TEXT,
    start_date TEXT, end_date TEXT,
    final_capital REAL, total_return REAL, cagr REAL
);
CREATE TABLE IF NOT EXISTS selections (
    run_id INTEGER, rebalance_date TEXT, rank INTEGER, ticker TEXT, return_lookback REAL
);
CREATE TABLE IF NOT EXISTS equity (run_id INTEGER, date TEXT, capital REAL);
CREATE TABLE IF NOT EXISTS actual_picks (
    run_at TEXT, as_of TEXT, months INTEGER, min_cap_billions REAL,
    rank INTEGER, ticker TEXT, return_lookback REAL, price REAL, market_cap REAL
);
CREATE TABLE IF NOT EXISTS actual_alternates (
    run_at TEXT, as_of TEXT, months INTEGER, min_cap_billions REAL,
    rank INTEGER, ticker TEXT, return_lookback REAL, price REAL, market_cap REAL
);
CREATE TABLE IF NOT EXISTS etf_scores (
    run_at TEXT, as_of TEXT, rank INTEGER, ticker TEXT, score REAL, vol REAL, max_dd REAL, sma_dist REAL,
    returns TEXT
);
CREATE TABLE IF NOT EXISTS fundamentals (ticker TEXT PRIMARY KEY, fetched TEXT, data TEXT);
CREATE TABLE IF NOT EXISTS ohlcv (
    ticker TEXT NOT NULL, date TEXT NOT NULL, open REAL, high REAL, low REAL, close REAL NOT NULL, volume REAL,
    PRIMARY KEY (ticker, date)
);
CREATE TABLE IF NOT EXISTS quant_runs (run_at TEXT PRIMARY KEY, as_of TEXT, payload TEXT);
CREATE INDEX IF NOT EXISTS idx_selections_run ON selections (run_id);
CREATE INDEX IF NOT EXISTS idx_equity_run ON equity (run_id);
CREATE INDEX IF NOT EXISTS idx_runs_run_at ON runs (run_at);
",
    },
    Migration {
        version: 2,
        script: "
CREATE INDEX IF NOT EXISTS idx_actual_picks_key ON actual_picks (months, min_cap_billions, as_of);
CREATE INDEX IF NOT EXISTS idx_actual_alternates_run ON actual_alternates (run_at);
CREATE INDEX IF NOT EXISTS idx_etf_scores_as_of ON etf_scores (as_of);
CREATE INDEX IF NOT EXISTS idx_prices_date ON prices (date);
",
    },
    Migration {
        version: 3,
        script: "
CREATE TABLE IF NOT EXISTS etfq_category (ticker TEXT PRIMARY KEY, category TEXT NOT NULL, fetched TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS etfq_runs (run_at TEXT PRIMARY KEY, as_of TEXT, payload TEXT);
",
    },
    Migration { version: 4, script: "CREATE TABLE IF NOT EXISTS ipsa_runs (run_at TEXT PRIMARY KEY, as_of TEXT, payload TEXT);" },
    Migration { version: 5, script: "DROP TABLE IF EXISTS ipsa_runs;" },
    Migration {
        version: 6,
        script: "
DROP TABLE IF EXISTS selections;
DROP TABLE IF EXISTS equity;
DROP TABLE IF EXISTS runs;
",
    },
    Migration {
        version: 7,
        script: "
CREATE TABLE IF NOT EXISTS momentum_picks (
    run_at TEXT, as_of TEXT, rank INTEGER, ticker TEXT, sector TEXT, signal REAL, weight REAL, price REAL
);
CREATE INDEX IF NOT EXISTS idx_momentum_picks_as_of ON momentum_picks (as_of);
DROP TABLE IF EXISTS actual_picks;
DROP TABLE IF EXISTS actual_alternates;
",
    },
    Migration {
        version: 8,
        script: "
DROP TABLE IF EXISTS momentum_picks;
CREATE TABLE momentum_picks (
    run_at TEXT, as_of TEXT, portfolio INTEGER, rank INTEGER, ticker TEXT, sector TEXT, signal REAL, weight REAL, price REAL
);
CREATE INDEX idx_momentum_picks_as_of ON momentum_picks (portfolio, as_of);
",
    },
];

pub fn latest_version() -> i64 {
    MIGRATIONS.last().map_or(0, |m| m.version)
}

pub fn schema_version(db: &Connection) -> Result<i64> {
    Ok(db.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

pub fn migrate(db: &Connection) -> Result<()> {
    let current = schema_version(db)?;
    if current > latest_version() {
        return Err(errs::DAT_DB_NEWER.error(format!(
            "La base tiene el esquema v{current} y este código llega a v{}.",
            latest_version()
        )));
    }
    for m in MIGRATIONS.iter().filter(|m| m.version > current) {
        db.execute_batch(m.script).with_context(|| format!("migración v{}", m.version))?;
        db.execute_batch(&format!("PRAGMA user_version = {}", m.version))?;
        log::debug!("Esquema SQLite migrado a v{}", m.version);
    }
    Ok(())
}

pub fn open(path: &Path) -> Result<Connection> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let db = Connection::open(path)?;
    db.busy_timeout(std::time::Duration::from_secs(120))?;
    db.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA temp_store=MEMORY; PRAGMA cache_size=-65536; \
         PRAGMA mmap_size=1073741824; PRAGMA wal_autocheckpoint=20000;",
    )?;
    migrate(&db)?;
    log::debug!("SQLite abierta: {}", path.display());
    Ok(db)
}

/// Ejecuta `f` dentro de una transacción: confirma si devuelve Ok y revierte si no.
pub fn tx<T>(db: &mut Connection, f: impl FnOnce(&rusqlite::Transaction) -> Result<T>) -> Result<T> {
    let t = db.transaction()?;
    let out = f(&t)?;
    t.commit()?;
    Ok(out)
}

pub fn get_meta(db: &Connection, key: &str) -> Option<String> {
    db.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get::<_, Option<String>>(0)).optional().ok().flatten().flatten()
}

pub fn set_meta(db: &Connection, key: &str, value: &str) -> Result<()> {
    db.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", [key, value])?;
    Ok(())
}

pub fn fetched_today(db: &Connection, key: &str) -> bool {
    get_meta(db, key).is_some_and(|v| v == today())
}

pub fn today() -> String {
    dateutil::day(dateutil::today())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_migrates_and_meta_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let db = open(&dir.path().join("sub/t.db")).unwrap();
        assert_eq!(schema_version(&db).unwrap(), latest_version());
        assert!(get_meta(&db, "k").is_none());
        set_meta(&db, "k", "v").unwrap();
        assert_eq!(get_meta(&db, "k").as_deref(), Some("v"));
        set_meta(&db, "d", &today()).unwrap();
        assert!(fetched_today(&db, "d"));
        assert!(!fetched_today(&db, "k"));
        let n: i64 = db.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'selections'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn newer_schema_is_refused() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA user_version = 99").unwrap();
        let e = migrate(&db).unwrap_err().to_string();
        assert!(e.contains("TOP-DAT-007"), "{e}");
    }

    #[test]
    fn tx_rolls_back_on_error() {
        let mut db = Connection::open_in_memory().unwrap();
        migrate(&db).unwrap();
        let r: Result<()> = tx(&mut db, |t| {
            t.execute("INSERT INTO meta VALUES ('a','b')", [])?;
            anyhow::bail!("falla")
        });
        assert!(r.is_err());
        assert!(get_meta(&db, "a").is_none());
    }
}
