// Último resultado de ETFs por gestora y del modelo por score (JSON), y las categorías de los ETFs.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashMap;

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

use crate::{dateutil, db};

fn save_latest(d: &mut Connection, table: &str, run_at: &str, as_of: &str, payload: &str) -> Result<()> {
    db::tx(d, |tx| {
        tx.execute(&format!("DELETE FROM {table}"), [])?;
        tx.execute(&format!("INSERT INTO {table} (run_at, as_of, payload) VALUES (?1, ?2, ?3)"), params![run_at, as_of, payload])?;
        Ok(())
    })
}

fn latest(d: &Connection, table: &str) -> Result<Option<String>> {
    Ok(d.query_row(&format!("SELECT payload FROM {table} ORDER BY run_at DESC LIMIT 1"), [], |r| r.get(0)).optional()?)
}

pub fn save_latest_etfq(d: &mut Connection, run_at: &str, as_of: &str, payload: &str) -> Result<()> {
    save_latest(d, "etfq_runs", run_at, as_of, payload)
}

pub fn latest_etfq(d: &Connection) -> Result<Option<String>> {
    latest(d, "etfq_runs")
}

pub fn save_latest_quant(d: &mut Connection, run_at: &str, as_of: &str, payload: &str) -> Result<()> {
    save_latest(d, "quant_runs", run_at, as_of, payload)
}

pub fn latest_quant(d: &Connection) -> Result<Option<String>> {
    latest(d, "quant_runs")
}

/// Categoría y fecha de descarga de cada ETF.
pub fn etfq_categories(d: &Connection) -> Result<HashMap<String, (String, String)>> {
    let mut st = d.prepare("SELECT ticker, category, fetched FROM etfq_category")?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, String>(1)?, r.get::<_, String>(2)?))))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn save_etfq_categories(d: &mut Connection, categories: &HashMap<String, String>) -> Result<()> {
    let today = dateutil::day(dateutil::today());
    db::tx(d, |tx| {
        for (ticker, category) in categories {
            tx.execute(
                "INSERT INTO etfq_category (ticker, category, fetched) VALUES (?1, ?2, ?3) \
                 ON CONFLICT(ticker) DO UPDATE SET category = excluded.category, fetched = excluded.fetched",
                params![ticker, category, today],
            )?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::testdb::mem;

    #[test]
    fn latest_payload_keeps_only_one() {
        let mut d = mem();
        assert!(latest_quant(&d).unwrap().is_none());
        save_latest_quant(&mut d, "2024-01-01 10:00:00", "2024-01-01", "{\"a\":1}").unwrap();
        save_latest_quant(&mut d, "2024-01-02 10:00:00", "2024-01-02", "{\"a\":2}").unwrap();
        assert_eq!(latest_quant(&d).unwrap().unwrap(), "{\"a\":2}");
        save_latest_etfq(&mut d, "x", "y", "[]").unwrap();
        assert_eq!(latest_etfq(&d).unwrap().unwrap(), "[]");
    }

    #[test]
    fn categories_upsert() {
        let mut d = mem();
        save_etfq_categories(&mut d, &HashMap::from([("SPY".to_string(), "Large Blend".to_string())])).unwrap();
        save_etfq_categories(&mut d, &HashMap::from([("SPY".to_string(), "Large Growth".to_string())])).unwrap();
        assert_eq!(etfq_categories(&d).unwrap()["SPY"].0, "Large Growth");
    }
}
