// Precios: cierres ajustados, OHLCV y tickers sin datos.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Result;
use rusqlite::{params, Connection};

use super::nullable;
use crate::model::{PriceRow, Prices};
use crate::{dateutil, db};

pub fn save_prices(d: &mut Connection, rows: &[PriceRow]) -> Result<()> {
    db::tx(d, |tx| {
        let mut st = tx.prepare("INSERT OR REPLACE INTO prices (ticker, date, close) VALUES (?1, ?2, ?3)")?;
        for r in rows {
            st.execute(params![r.ticker, r.date, r.close])?;
        }
        Ok(())
    })
}

/// Deja en la tabla solo `rows` y los precios ya guardados de los tickers de `keep`, todo en una transacción.
pub fn replace_prices(d: &mut Connection, rows: &[PriceRow], keep: &[String]) -> Result<()> {
    db::tx(d, |tx| {
        let kept: HashSet<&str> = keep.iter().map(String::as_str).collect();
        let stored: Vec<String> = tx
            .prepare("SELECT DISTINCT ticker FROM prices")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for t in stored.iter().filter(|t| !kept.contains(t.as_str())) {
            tx.execute("DELETE FROM prices WHERE ticker = ?1", [t])?;
        }
        let mut st = tx.prepare("INSERT OR REPLACE INTO prices (ticker, date, close) VALUES (?1, ?2, ?3)")?;
        for r in rows {
            st.execute(params![r.ticker, r.date, r.close])?;
        }
        Ok(())
    })
}

pub fn delete_prices_before(d: &Connection, day: &str) -> Result<usize> {
    Ok(d.execute("DELETE FROM prices WHERE date < ?1", [day])?)
}

pub fn forget_no_data_before(d: &Connection, day: &str) -> Result<usize> {
    Ok(d.execute("DELETE FROM no_data_tickers WHERE checked <= ?1", [day])?)
}

pub fn delete_price_tickers(d: &mut Connection, tickers: &[String]) -> Result<()> {
    db::tx(d, |tx| {
        for t in tickers {
            tx.execute("DELETE FROM prices WHERE ticker = ?1", [t])?;
        }
        Ok(())
    })
}

pub fn has_prices(d: &Connection) -> bool {
    d.query_row("SELECT 1 FROM prices LIMIT 1", [], |_| Ok(())).is_ok()
}

pub fn last_dates(d: &Connection) -> Result<HashMap<String, String>> {
    let mut st = d.prepare("SELECT ticker, MAX(date) FROM prices GROUP BY ticker")?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn latest_price_date(d: &Connection) -> Result<String> {
    let v: Option<String> = d.query_row("SELECT MAX(date) FROM prices", [], |r| r.get(0))?;
    Ok(v.unwrap_or_default())
}

/// Último cierre de cada ticker hasta `day` inclusive.
pub fn closes_on_or_before(d: &Connection, tickers: &[String], day: &str) -> Result<HashMap<String, f64>> {
    if tickers.is_empty() {
        return Ok(HashMap::new());
    }
    let marks = vec!["?"; tickers.len()].join(", ");
    let sql = format!(
        "SELECT p.ticker, p.close FROM prices p WHERE p.ticker IN ({marks}) AND p.date = \
         (SELECT MAX(date) FROM prices WHERE ticker = p.ticker AND date <= ?)"
    );
    let mut args: Vec<&str> = tickers.iter().map(String::as_str).collect();
    args.push(day);
    let mut st = d.prepare(&sql)?;
    let rows = st.query_map(rusqlite::params_from_iter(args), |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn stored_since(d: &Connection, since: &str) -> Result<HashMap<(String, String), f64>> {
    let mut st = d.prepare("SELECT ticker, date, close FROM prices WHERE date >= ?1")?;
    let rows = st.query_map([since], |r| Ok(((r.get::<_, String>(0)?, r.get::<_, String>(1)?), r.get::<_, f64>(2)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn read_matrix(d: &Connection, sql: &str, args: &[&str]) -> Result<Prices> {
    let mut st = d.prepare(sql)?;
    let rows = st.query_map(rusqlite::params_from_iter(args), |r| {
        Ok(PriceRow { date: r.get(0)?, ticker: r.get(1)?, close: r.get(2)? })
    })?;
    let long: Vec<PriceRow> = rows.collect::<Result<_, _>>()?;
    Ok(Prices::from_rows(&long))
}

pub fn price_matrix_since(d: &Connection, start: &str) -> Result<Prices> {
    read_matrix(d, "SELECT date, ticker, close FROM prices WHERE date >= ?1", &[start])
}

pub fn price_matrix(d: &Connection) -> Result<Prices> {
    read_matrix(d, "SELECT date, ticker, close FROM prices", &[])
}

pub fn known_no_data(d: &Connection, ttl_days: i64) -> Result<HashSet<String>> {
    if ttl_days <= 0 {
        return Ok(HashSet::new());
    }
    let cutoff = dateutil::day(dateutil::today() - chrono::Duration::days(ttl_days));
    let mut st = d.prepare("SELECT ticker FROM no_data_tickers WHERE checked > ?1")?;
    let rows = st.query_map([cutoff], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn remember_no_data(d: &mut Connection, gone: &[String], with_data: &[String]) -> Result<()> {
    let today = db::today();
    db::tx(d, |tx| {
        for t in gone {
            tx.execute("INSERT OR REPLACE INTO no_data_tickers (ticker, checked) VALUES (?1, ?2)", [t, &today])?;
        }
        for t in with_data {
            tx.execute("DELETE FROM no_data_tickers WHERE ticker = ?1", [t])?;
        }
        Ok(())
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct OhlcvRow {
    pub ticker: String,
    pub date: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

fn insert_ohlcv(st: &mut rusqlite::Statement, r: &OhlcvRow) -> rusqlite::Result<usize> {
    st.execute(params![r.ticker, r.date, nullable(r.open), nullable(r.high), nullable(r.low), r.close, nullable(r.volume)])
}

pub fn replace_ohlcv(d: &mut Connection, rows: &[OhlcvRow]) -> Result<()> {
    db::tx(d, |tx| {
        tx.execute("DELETE FROM ohlcv", [])?;
        let mut st = tx.prepare("INSERT OR REPLACE INTO ohlcv VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?;
        for r in rows {
            insert_ohlcv(&mut st, r)?;
        }
        Ok(())
    })
}

/// Reemplaza el OHLCV de los tickers que vienen en `rows` (los demás quedan como estaban) y borra lo anterior a `oldest`.
pub fn save_ohlcv(d: &mut Connection, rows: &[OhlcvRow], oldest: &str) -> Result<()> {
    db::tx(d, |tx| {
        let mut cleared = HashSet::new();
        {
            let mut del = tx.prepare("DELETE FROM ohlcv WHERE ticker = ?1")?;
            let mut ins = tx.prepare("INSERT OR REPLACE INTO ohlcv VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?;
            for r in rows {
                if cleared.insert(r.ticker.as_str()) {
                    del.execute([&r.ticker])?;
                }
                insert_ohlcv(&mut ins, r)?;
            }
        }
        tx.execute("DELETE FROM ohlcv WHERE date < ?1", [oldest])?;
        Ok(())
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct DayClose {
    pub date: String,
    pub close: f64,
}

/// Cierres guardados por ticker desde `since` (inclusive), en orden de fecha.
pub fn ohlcv_closes(d: &Connection, since: &str) -> Result<BTreeMap<String, Vec<DayClose>>> {
    let mut st = d.prepare("SELECT ticker, date, close FROM ohlcv WHERE date >= ?1 ORDER BY ticker, date")?;
    let mut out: BTreeMap<String, Vec<DayClose>> = BTreeMap::new();
    let rows = st.query_map([since], |r| Ok((r.get::<_, String>(0)?, DayClose { date: r.get(1)?, close: r.get(2)? })))?;
    for r in rows {
        let (t, c) = r?;
        out.entry(t).or_default().push(c);
    }
    Ok(out)
}

pub struct OhlcvFrames {
    pub open: Prices,
    pub high: Prices,
    pub low: Prices,
    pub close: Prices,
    pub volume: Prices,
}

pub fn load_ohlcv(d: &Connection) -> Result<OhlcvFrames> {
    let mut st = d.prepare("SELECT ticker, date, open, high, low, close, volume FROM ohlcv")?;
    let mut cols: [Vec<PriceRow>; 5] = Default::default();
    let rows = st.query_map([], |r| {
        let t: String = r.get(0)?;
        let day: String = r.get(1)?;
        let vals: [Option<f64>; 5] = [r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?];
        Ok((t, day, vals))
    })?;
    for r in rows {
        let (t, day, vals) = r?;
        for (k, v) in vals.iter().enumerate() {
            if let Some(v) = v {
                cols[k].push(PriceRow { ticker: t.clone(), date: day.clone(), close: *v });
            }
        }
    }
    // Una fecha reciente con barras de unos pocos tickers deja NaN en todos los demás: se recorta esa cola.
    let close = Prices::from_rows(&cols[3]).trim_empty_tail();
    let align = |r: &[PriceRow]| align_to(&Prices::from_rows(r), &close);
    Ok(OhlcvFrames { open: align(&cols[0]), high: align(&cols[1]), low: align(&cols[2]), volume: align(&cols[4]), close: close.clone() })
}

fn align_to(p: &Prices, reference: &Prices) -> Prices {
    let mut out = Prices::new(reference.dates.clone(), reference.tickers.clone());
    let row_of: HashMap<_, _> = p.dates.iter().enumerate().map(|(i, d)| (*d, i)).collect();
    for (j, t) in reference.tickers.iter().enumerate() {
        let Some(pj) = p.col(t) else { continue };
        for (i, d) in reference.dates.iter().enumerate() {
            if let Some(&pi) = row_of.get(d) {
                out.set(i, j, p.at(pi, pj));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::testdb::mem;

    fn pr(t: &str, d: &str, c: f64) -> PriceRow {
        PriceRow { ticker: t.into(), date: d.into(), close: c }
    }

    #[test]
    fn prices_replace_keeps_listed_tickers() {
        let mut d = mem();
        save_prices(&mut d, &[pr("A", "2024-01-02", 1.0), pr("B", "2024-01-02", 2.0)]).unwrap();
        replace_prices(&mut d, &[pr("C", "2024-01-03", 3.0)], &["A".into()]).unwrap();
        let m = price_matrix(&d).unwrap();
        assert_eq!(m.tickers, ["A", "C"]);
        assert!(has_prices(&d));
        assert_eq!(last_dates(&d).unwrap()["C"], "2024-01-03");
        assert_eq!(latest_price_date(&d).unwrap(), "2024-01-03");
        assert_eq!(price_matrix_since(&d, "2024-01-03").unwrap().rows(), 1);
        let c = closes_on_or_before(&d, &["A".into(), "C".into()], "2024-01-02").unwrap();
        assert_eq!(c["A"], 1.0);
        assert!(!c.contains_key("C"));
        delete_price_tickers(&mut d, &["A".into()]).unwrap();
        assert_eq!(delete_prices_before(&d, "2024-02-01").unwrap(), 1);
    }

    #[test]
    fn no_data_memory_expires_and_clears() {
        let mut d = mem();
        remember_no_data(&mut d, &["X".into()], &[]).unwrap();
        assert!(known_no_data(&d, 30).unwrap().contains("X"));
        assert!(known_no_data(&d, 0).unwrap().is_empty());
        remember_no_data(&mut d, &[], &["X".into()]).unwrap();
        assert!(known_no_data(&d, 30).unwrap().is_empty());
    }

    #[test]
    fn ohlcv_save_load_and_trim() {
        let mut d = mem();
        let row = |t: &str, day: &str, c: f64| OhlcvRow { ticker: t.into(), date: day.into(), open: c, high: c, low: c, close: c, volume: f64::NAN };
        save_ohlcv(&mut d, &[row("A", "2024-01-02", 1.0), row("B", "2024-01-02", 2.0), row("A", "2024-01-03", 1.5)], "2024-01-01").unwrap();
        save_ohlcv(&mut d, &[row("A", "2024-01-02", 9.0)], "2024-01-01").unwrap();
        let f = load_ohlcv(&d).unwrap();
        assert_eq!(f.close.tickers, ["A", "B"]);
        // La fecha del 03 solo la tiene A (la mitad): se conserva; con A reemplazado queda solo el día 02.
        assert_eq!(f.close.rows(), 1);
        assert_eq!(f.close.at(0, 0), 9.0);
        assert!(f.volume.at(0, 0).is_nan());
        assert_eq!(ohlcv_closes(&d, "2024-01-01").unwrap()["A"].len(), 1);
        replace_ohlcv(&mut d, &[]).unwrap();
        assert!(ohlcv_closes(&d, "2000-01-01").unwrap().is_empty());
    }
}
