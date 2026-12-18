// Constituyentes del índice: historial, lista actual y cambios.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use anyhow::Result;
use rusqlite::Connection;

use crate::db;

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryRow {
    pub date: String,
    pub tickers: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IndexChange {
    pub date: String,
    pub added: Option<String>,
    pub removed: Option<String>,
    pub reason: Option<String>,
}

pub fn replace_history(d: &mut Connection, rows: &[HistoryRow]) -> Result<()> {
    db::tx(d, |tx| {
        tx.execute("DELETE FROM constituents_history", [])?;
        let mut st = tx.prepare("INSERT OR REPLACE INTO constituents_history (date, tickers) VALUES (?1, ?2)")?;
        for r in rows {
            st.execute([&r.date, &r.tickers])?;
        }
        Ok(())
    })
}

pub fn replace_current(d: &mut Connection, tickers: &[String]) -> Result<()> {
    db::tx(d, |tx| {
        tx.execute("DELETE FROM constituents_current", [])?;
        let mut st = tx.prepare("INSERT OR IGNORE INTO constituents_current (ticker) VALUES (?1)")?;
        for t in tickers {
            st.execute([t])?;
        }
        Ok(())
    })
}

pub fn replace_changes(d: &mut Connection, rows: &[IndexChange]) -> Result<()> {
    db::tx(d, |tx| {
        tx.execute("DELETE FROM index_changes", [])?;
        let mut st = tx.prepare("INSERT INTO index_changes (date, added, removed, reason) VALUES (?1, ?2, ?3, ?4)")?;
        for r in rows {
            st.execute(rusqlite::params![r.date, r.added, r.removed, r.reason])?;
        }
        Ok(())
    })
}

pub fn history(d: &Connection) -> Result<Vec<HistoryRow>> {
    let mut st = d.prepare("SELECT date, tickers FROM constituents_history ORDER BY date")?;
    let rows = st.query_map([], |r| Ok(HistoryRow { date: r.get(0)?, tickers: r.get(1)? }))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn current(d: &Connection) -> Result<Vec<String>> {
    let mut st = d.prepare("SELECT ticker FROM constituents_current")?;
    let rows = st.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChangeAfter {
    pub date: String,
    pub added: String,
    pub removed: String,
}

pub fn changes_after(d: &Connection, day: &str) -> Result<Vec<ChangeAfter>> {
    let mut st = d.prepare("SELECT date, added, removed FROM index_changes WHERE date > ?1 ORDER BY date")?;
    let rows = st.query_map([day], |r| {
        Ok(ChangeAfter {
            date: r.get(0)?,
            added: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            removed: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::testdb::mem;

    #[test]
    fn roundtrip() {
        let mut d = mem();
        replace_history(&mut d, &[HistoryRow { date: "2024-01-02".into(), tickers: "A,B".into() }]).unwrap();
        assert_eq!(history(&d).unwrap()[0].tickers, "A,B");
        replace_current(&mut d, &["A".into(), "A".into(), "B".into()]).unwrap();
        assert_eq!(current(&d).unwrap().len(), 2);
        let ch = IndexChange { date: "2024-02-01".into(), added: Some("C".into()), removed: None, reason: None };
        replace_changes(&mut d, &[ch]).unwrap();
        assert_eq!(changes_after(&d, "2024-01-31").unwrap()[0].added, "C");
        assert!(changes_after(&d, "2024-02-01").unwrap().is_empty());
    }
}
