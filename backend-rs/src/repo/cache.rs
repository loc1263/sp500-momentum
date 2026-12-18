// Caché en SQLite: acciones en circulación y fundamentales, con su frescura y borrado por vencimiento.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashMap;

use anyhow::Result;
use rusqlite::{params, Connection};

use crate::db;

pub fn fresh_shares(d: &Connection, cutoff: &str) -> Result<HashMap<String, f64>> {
    let mut st = d.prepare("SELECT ticker, shares FROM shares WHERE fetched >= ?1")?;
    let rows = st.query_map([cutoff], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<f64>>(1)?)))?;
    let mut out = HashMap::new();
    for r in rows {
        if let (t, Some(s)) = r? {
            out.insert(t, s);
        }
    }
    Ok(out)
}

pub fn save_shares(d: &mut Connection, shares: &HashMap<String, f64>, fetched: &str) -> Result<()> {
    db::tx(d, |tx| {
        for (t, s) in shares {
            tx.execute("INSERT OR REPLACE INTO shares (ticker, shares, fetched) VALUES (?1, ?2, ?3)", params![t, s, fetched])?;
        }
        Ok(())
    })
}

pub fn delete_shares_before(d: &Connection, day: &str) -> Result<usize> {
    Ok(d.execute("DELETE FROM shares WHERE fetched < ?1", [day])?)
}

pub fn delete_fundamentals_before(d: &Connection, day: &str) -> Result<usize> {
    Ok(d.execute("DELETE FROM fundamentals WHERE fetched < ?1", [day])?)
}

pub fn fresh_fundamentals(d: &Connection, cutoff: &str) -> Result<HashMap<String, String>> {
    let mut st = d.prepare("SELECT ticker, data FROM fundamentals WHERE fetched >= ?1")?;
    let rows = st.query_map([cutoff], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn save_fundamentals(d: &mut Connection, data: &HashMap<String, String>, fetched: &str) -> Result<()> {
    db::tx(d, |tx| {
        for (t, js) in data {
            tx.execute("INSERT OR REPLACE INTO fundamentals (ticker, fetched, data) VALUES (?1, ?2, ?3)", params![t, fetched, js])?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::testdb::mem;

    #[test]
    fn shares_and_fundamentals_respect_cutoff() {
        let mut d = mem();
        save_shares(&mut d, &HashMap::from([("A".to_string(), 5.0)]), "2024-01-01").unwrap();
        save_shares(&mut d, &HashMap::from([("B".to_string(), 7.0)]), "2024-03-01").unwrap();
        assert_eq!(fresh_shares(&d, "2024-02-01").unwrap().len(), 1);
        assert_eq!(delete_shares_before(&d, "2024-02-01").unwrap(), 1);
        save_fundamentals(&mut d, &HashMap::from([("A".to_string(), "{}".to_string())]), "2024-01-01").unwrap();
        assert_eq!(fresh_fundamentals(&d, "2024-01-01").unwrap()["A"], "{}");
        assert_eq!(delete_fundamentals_before(&d, "2024-02-01").unwrap(), 1);
    }
}
