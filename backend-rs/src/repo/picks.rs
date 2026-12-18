// Selecciones del Top actual: guardado, selección previa, fecha ancla y suplentes.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use anyhow::Result;
use rusqlite::{params, Connection};

use crate::db;

const PICK_KEY: &str = "months = ? AND COALESCE(min_cap_billions, 0) = ?";
const PICK_COLUMNS: &str = "run_at, as_of, months, min_cap_billions, rank, ticker, return_lookback, price, market_cap";

#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub rank: i64,
    pub ticker: String,
    pub return_lookback: f64,
    pub price: f64,
    pub market_cap: Option<f64>,
}

pub fn replace_picks(
    d: &mut Connection,
    run_at: &str,
    as_of: &str,
    months: i64,
    min_cap_b: f64,
    picks: &[Pick],
    alternates: &[Pick],
) -> Result<()> {
    let cap_col = (min_cap_b != 0.0).then_some(min_cap_b);
    db::tx(d, |tx| {
        for (table, rows) in [("actual_picks", picks), ("actual_alternates", alternates)] {
            tx.execute(&format!("DELETE FROM {table} WHERE as_of = ? AND {PICK_KEY}"), params![as_of, months, min_cap_b])?;
            let mut st = tx.prepare(&format!("INSERT INTO {table} ({PICK_COLUMNS}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)"))?;
            for p in rows {
                st.execute(params![run_at, as_of, months, cap_col, p.rank, p.ticker, p.return_lookback, p.price, p.market_cap])?;
            }
        }
        Ok(())
    })
}

/// Fecha y tickers (por rank) de la selección anterior a `as_of` con el mismo plazo y universo.
pub fn previous_picks(d: &Connection, as_of: &str, months: i64, min_cap_b: f64) -> Result<(String, Vec<String>)> {
    let prev: Option<String> = d.query_row(
        &format!("SELECT MAX(as_of) FROM actual_picks WHERE as_of < ? AND {PICK_KEY}"),
        params![as_of, months, min_cap_b],
        |r| r.get(0),
    )?;
    let Some(prev) = prev else { return Ok((String::new(), vec![])) };
    let mut st = d.prepare(&format!("SELECT ticker FROM actual_picks WHERE as_of = ? AND {PICK_KEY} ORDER BY rank"))?;
    let rows = st.query_map(params![prev, months, min_cap_b], |r| r.get(0))?;
    Ok((prev, rows.collect::<Result<_, _>>()?))
}

/// Primera fecha guardada del plazo y universo: ancla de la grilla de rebalanceo.
pub fn anchor_date(d: &Connection, months: i64, min_cap_b: f64) -> Result<String> {
    let v: Option<String> = d.query_row(
        &format!("SELECT MIN(as_of) FROM actual_picks WHERE {PICK_KEY}"),
        params![months, min_cap_b],
        |r| r.get(0),
    )?;
    Ok(v.unwrap_or_default())
}

pub fn latest_pick_run_at(d: &Connection) -> Result<String> {
    let v: Option<String> = d.query_row("SELECT MAX(run_at) FROM actual_picks", [], |r| r.get(0))?;
    Ok(v.unwrap_or_default())
}

#[derive(Debug, Clone, PartialEq)]
pub struct PickRow {
    pub run_at: String,
    pub as_of: String,
    pub months: i64,
    pub cap: f64,
    pub pick: Pick,
}

fn pick_from(r: &rusqlite::Row, o: usize) -> rusqlite::Result<Pick> {
    Ok(Pick { rank: r.get(o)?, ticker: r.get(o + 1)?, return_lookback: r.get(o + 2)?, price: r.get(o + 3)?, market_cap: r.get(o + 4)? })
}

pub fn picks_of_day(d: &Connection, day: &str) -> Result<Vec<PickRow>> {
    let mut st = d.prepare(
        "SELECT run_at, as_of, months, COALESCE(min_cap_billions, 0), rank, ticker, return_lookback, price, market_cap \
         FROM actual_picks WHERE substr(run_at, 1, 10) = ?1 ORDER BY run_at, rank",
    )?;
    let rows = st.query_map([day], |r| {
        Ok(PickRow { run_at: r.get(0)?, as_of: r.get(1)?, months: r.get(2)?, cap: r.get(3)?, pick: pick_from(r, 4)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn alternates(d: &Connection, run_at: &str, months: i64, min_cap_b: f64) -> Result<Vec<Pick>> {
    let mut st = d.prepare(
        "SELECT rank, ticker, return_lookback, price, market_cap FROM actual_alternates WHERE run_at = ?1 \
         AND COALESCE(min_cap_billions, 0) = ?2 AND months = ?3 ORDER BY rank",
    )?;
    let rows = st.query_map(params![run_at, min_cap_b, months], |r| pick_from(r, 0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[derive(Debug, Clone, PartialEq)]
pub struct TickerPrice {
    pub ticker: String,
    pub price: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PicksOfDate {
    pub as_of: String,
    pub picks: Vec<TickerPrice>,
}

/// La última selección guardada de cada fecha, en orden de fecha.
pub fn latest_picks_by_date(d: &Connection, min_cap_b: f64, months: i64) -> Result<Vec<PicksOfDate>> {
    let mut st = d.prepare(&format!(
        "SELECT as_of, ticker, price FROM actual_picks WHERE {PICK_KEY} \
         AND run_at = (SELECT MAX(run_at) FROM actual_picks p WHERE p.as_of = actual_picks.as_of \
         AND COALESCE(p.min_cap_billions, 0) = ? AND p.months = ?) ORDER BY as_of, rank"
    ))?;
    let rows = st.query_map(params![months, min_cap_b, min_cap_b, months], |r| {
        Ok((r.get::<_, String>(0)?, TickerPrice { ticker: r.get(1)?, price: r.get(2)? }))
    })?;
    let mut out: Vec<PicksOfDate> = Vec::new();
    for r in rows {
        let (as_of, tp) = r?;
        match out.last_mut() {
            Some(last) if last.as_of == as_of => last.picks.push(tp),
            _ => out.push(PicksOfDate { as_of, picks: vec![tp] }),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::testdb::mem;

    fn p(rank: i64, t: &str, ret: f64) -> Pick {
        Pick { rank, ticker: t.into(), return_lookback: ret, price: 10.0, market_cap: if rank == 1 { Some(1e11) } else { None } }
    }

    #[test]
    fn replace_is_idempotent_per_day_and_universe() {
        let mut d = mem();
        replace_picks(&mut d, "2024-01-02 10:00:00", "2024-01-02", 3, 0.0, &[p(1, "A", 0.2), p(2, "B", 0.1)], &[p(3, "C", 0.05)]).unwrap();
        replace_picks(&mut d, "2024-01-02 11:00:00", "2024-01-02", 3, 0.0, &[p(1, "A", 0.2)], &[]).unwrap();
        replace_picks(&mut d, "2024-01-02 11:00:00", "2024-01-02", 3, 10.0, &[p(1, "Z", 0.3)], &[]).unwrap();
        assert_eq!(picks_of_day(&d, "2024-01-02").unwrap().len(), 2);
        assert_eq!(latest_pick_run_at(&d).unwrap(), "2024-01-02 11:00:00");
        assert_eq!(anchor_date(&d, 3, 0.0).unwrap(), "2024-01-02");
        assert_eq!(anchor_date(&d, 6, 0.0).unwrap(), "");
        assert!(alternates(&d, "2024-01-02 10:00:00", 3, 0.0).unwrap().is_empty());
    }

    #[test]
    fn previous_and_by_date() {
        let mut d = mem();
        replace_picks(&mut d, "2024-01-02 10:00:00", "2024-01-02", 3, 0.0, &[p(1, "A", 0.2), p(2, "B", 0.1)], &[]).unwrap();
        replace_picks(&mut d, "2024-02-01 10:00:00", "2024-02-01", 3, 0.0, &[p(1, "C", 0.2)], &[]).unwrap();
        let (day, t) = previous_picks(&d, "2024-02-01", 3, 0.0).unwrap();
        assert_eq!((day.as_str(), t), ("2024-01-02", vec!["A".to_string(), "B".to_string()]));
        assert_eq!(previous_picks(&d, "2024-01-02", 3, 0.0).unwrap().0, "");
        let by = latest_picks_by_date(&d, 0.0, 3).unwrap();
        assert_eq!(by.len(), 2);
        assert_eq!(by[0].picks.len(), 2);
    }
}
