// JSON que lee el sitio (topwx site): ETFs y modelo por score, con los últimos resultados guardados en SQLite.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::path::Path;

use anyhow::Result;
use chrono::{Local, NaiveDate};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::Config;
use crate::{dateutil, db, history, repo};

#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    pub generated_at: String,
    pub run_date: Option<String>,
    #[serde(default)]
    pub quant: Value,
    #[serde(default)]
    pub etfq: Value,
}

fn raw_or_null(s: Option<String>) -> Value {
    s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)
}

pub fn build(d: &Connection, today: NaiveDate) -> Result<Report> {
    Ok(Report {
        generated_at: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        run_date: Some(dateutil::day(today)),
        quant: raw_or_null(repo::latest_quant(d)?),
        etfq: raw_or_null(repo::latest_etfq(d)?),
    })
}

/// Guarda el historial y escribe el JSON del sitio en `[output] report_json`; devuelve su ruta.
pub fn export(cfg: &Config) -> Result<String> {
    let d = db::open(Path::new(&cfg.data.db_path))?;
    history::save(cfg, &d)?;
    let rep = build(&d, dateutil::today())?;
    let path = Path::new(&cfg.output.report_json);
    crate::jsonio::write_atomic(path, &serde_json::to_string(&rep)?)?;
    log::info!("JSON para el sitio guardado: {}", std::path::absolute(path).unwrap_or(path.to_path_buf()).display());
    Ok(cfg.output.report_json.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::testdb::mem;

    #[test]
    fn report_carries_the_latest_quant_and_etfq() {
        let mut d = mem();
        repo::save_latest_quant(&mut d, "r", "a", "{\"k\":1}").unwrap();
        let rep = build(&d, dateutil::must_parse("2026-12-18")).unwrap();
        assert_eq!(rep.run_date.as_deref(), Some("2026-12-18"));
        assert_eq!(rep.quant["k"], 1);
        assert!(rep.etfq.is_null());
    }

    #[test]
    fn empty_database_gives_empty_blocks() {
        let rep = build(&mem(), dateutil::must_parse("2026-12-18")).unwrap();
        assert!(rep.quant.is_null() && rep.etfq.is_null());
    }
}
