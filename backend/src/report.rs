// JSON que lee el sitio (topwx site): Top actual + ETFs + modelo por score, con los últimos resultados guardados en SQLite.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use chrono::{Datelike, Local, NaiveDate};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::actual::{self, Changes};
use crate::config::Config;
use crate::repo::{self, PickRow};
use crate::{dateutil, db, history, market};

#[derive(Debug, Serialize, Deserialize)]
pub struct TrackPick {
    pub ticker: String,
    pub price: f64,
    pub now: f64,
    #[serde(rename = "return")]
    pub ret: f64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Tracking {
    pub as_of: String,
    pub until: String,
    pub days: i64,
    pub closed: bool,
    pub picks: Vec<TrackPick>,
    #[serde(rename = "return")]
    pub ret: f64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ActualPick {
    pub rank: i64,
    pub ticker: String,
    #[serde(rename = "return")]
    pub ret: f64,
    pub price: f64,
    pub market_cap: Option<f64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Actual {
    pub min_cap_billions: Option<f64>,
    pub label: String,
    pub months: i64,
    pub as_of: String,
    #[serde(default)]
    pub run_at: String,
    pub previous_as_of: Option<String>,
    pub changes: Option<Changes>,
    pub anchor: Option<String>,
    #[serde(default)]
    pub next_rebalance: String,
    pub picks: Vec<ActualPick>,
    pub alternates: Vec<ActualPick>,
    pub tracking: Vec<Tracking>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Settings {
    pub top_n: i64,
    pub months: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    pub generated_at: String,
    pub run_date: Option<String>,
    pub settings: Settings,
    pub actual: Vec<Actual>,
    #[serde(default)]
    pub quant: Value,
    #[serde(default)]
    pub etfq: Value,
}

fn some(s: String) -> Option<String> {
    (!s.is_empty()).then_some(s)
}

/// Fin de la tenencia: `months` meses después de la compra; si el día no existe en ese mes, el 28.
fn term_end(bought: NaiveDate, months: i64) -> NaiveDate {
    let total = bought.year() as i64 * 12 + bought.month0() as i64 + months;
    let (y, m) = ((total / 12) as i32, (total % 12) as u32 + 1);
    let last = dateutil::add_months(NaiveDate::from_ymd_opt(y, m, 1).expect("mes"), 1) - chrono::Duration::days(1);
    let day = if bought.day() > last.day() { 28 } else { bought.day() };
    NaiveDate::from_ymd_opt(y, m, day).expect("día")
}

/// Seguimiento de cada selección guardada: retorno de ponderación igual entre el precio de la compra y el último disponible,
/// sin pasar de los `months` que dura la tenencia.
fn tracking(d: &Connection, cap: f64, months: i64) -> Result<Vec<Tracking>> {
    let last_str = repo::latest_price_date(d)?;
    if last_str.is_empty() {
        return Ok(vec![]);
    }
    let last_day = dateutil::parse(&last_str).ok_or_else(|| anyhow::anyhow!("fecha inválida: {last_str}"))?;
    let by_date = repo::latest_picks_by_date(d, cap, months)?;
    let mut out = Vec::new();
    for entry in by_date.iter().rev() {
        let bought = dateutil::parse(&entry.as_of).ok_or_else(|| anyhow::anyhow!("fecha inválida: {}", entry.as_of))?;
        let mut end = term_end(bought, months);
        let closed = end <= last_day;
        if end > last_day {
            end = last_day;
        }
        if end <= bought {
            continue;
        }
        let tickers: Vec<String> = entry.picks.iter().map(|p| p.ticker.clone()).collect();
        let closes = repo::closes_on_or_before(d, &tickers, &dateutil::day(end))?;
        let mut picks = Vec::new();
        let mut sum = 0.0;
        for p in &entry.picks {
            let Some(now) = closes.get(&p.ticker) else { continue };
            if p.price == 0.0 {
                continue;
            }
            let r = now / p.price - 1.0;
            picks.push(TrackPick { ticker: p.ticker.clone(), price: p.price, now: *now, ret: r });
            sum += r;
        }
        if !picks.is_empty() {
            let n = picks.len() as f64;
            out.push(Tracking { as_of: entry.as_of.clone(), until: dateutil::day(end), days: dateutil::days_between(bought, end), closed, picks, ret: sum / n });
        }
    }
    Ok(out)
}

fn build_actual(d: &Connection, today: NaiveDate) -> Result<Vec<Actual>> {
    let last_run_at = repo::latest_pick_run_at(d)?;
    if last_run_at.is_empty() {
        return Ok(vec![]);
    }
    let rows = repo::picks_of_day(d, &last_run_at[..10])?;
    // Por universo se muestra solo la corrida más reciente: si el plazo cambió el mismo día, la anterior no debe seguir apareciendo.
    let key = |c: f64| c.to_bits();
    let mut newest: BTreeMap<u64, &str> = BTreeMap::new();
    for r in &rows {
        let e = newest.entry(key(r.cap)).or_insert("");
        if r.run_at.as_str() > *e {
            *e = &r.run_at;
        }
    }
    let mut keys: Vec<(f64, i64, &str)> = Vec::new();
    for r in &rows {
        if r.run_at == newest[&key(r.cap)] && !keys.iter().any(|k| k.0 == r.cap && k.1 == r.months) {
            keys.push((r.cap, r.months, &r.run_at));
        }
    }
    keys.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut out = Vec::new();
    for (cap, months, run_at) in keys {
        let mine: Vec<&PickRow> = rows.iter().filter(|r| r.run_at == run_at && r.cap == cap && r.months == months).collect();
        let (prev_as_of, prev) = repo::previous_picks(d, &mine[0].as_of, months, cap)?;
        let anchor = repo::anchor_date(d, months, cap)?;
        let alts = repo::alternates(d, run_at, months, cap)?;
        let track = tracking(d, cap, months)?;
        let to_pick = |p: &repo::Pick| ActualPick { rank: p.rank, ticker: p.ticker.clone(), ret: p.return_lookback, price: p.price, market_cap: p.market_cap };
        let tickers: Vec<String> = mine.iter().map(|r| r.pick.ticker.clone()).collect();
        let changes = (!prev_as_of.is_empty()).then(|| actual::diff_picks(&prev, &tickers));
        let next_rebalance = if anchor.is_empty() {
            String::new()
        } else {
            dateutil::day(actual::next_rebalance(&anchor, months, today).ok_or_else(|| anyhow::anyhow!("ancla inválida: {anchor}"))?)
        };
        out.push(Actual {
            min_cap_billions: (cap != 0.0).then_some(cap),
            label: market::label(cap),
            months,
            as_of: mine[0].as_of.clone(),
            run_at: run_at.to_string(),
            previous_as_of: some(prev_as_of),
            changes,
            anchor: some(anchor),
            next_rebalance,
            picks: mine.iter().map(|r| to_pick(&r.pick)).collect(),
            alternates: alts.iter().map(to_pick).collect(),
            tracking: track,
        });
    }
    Ok(out)
}

fn raw_or_null(s: Option<String>) -> Value {
    s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)
}

pub fn build(d: &Connection, cfg: &Config, today: NaiveDate) -> Result<Report> {
    let last_run_at = repo::latest_pick_run_at(d)?;
    let run_day = (last_run_at.len() >= 10).then(|| last_run_at[..10].to_string());
    Ok(Report {
        generated_at: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        run_date: run_day,
        settings: Settings { top_n: cfg.actual.top_n, months: cfg.actual.months },
        actual: build_actual(d, today)?,
        quant: raw_or_null(repo::latest_quant(d)?),
        etfq: raw_or_null(repo::latest_etfq(d)?),
    })
}

/// Guarda el historial y escribe el JSON del sitio en `[output] report_json`; devuelve su ruta.
pub fn export(cfg: &Config) -> Result<String> {
    let d = db::open(Path::new(&cfg.data.db_path))?;
    history::save(cfg, &d)?;
    let rep = build(&d, cfg, dateutil::today())?;
    let path = Path::new(&cfg.output.report_json);
    if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_string(&rep)?)?;
    log::info!("JSON para el sitio guardado: {} ({} Top actual)", std::path::absolute(path).unwrap_or(path.to_path_buf()).display(), rep.actual.len());
    Ok(cfg.output.report_json.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PriceRow;
    use crate::repo::{replace_picks, save_prices, testdb::mem, Pick};

    fn pick(rank: i64, t: &str, price: f64) -> Pick {
        Pick { rank, ticker: t.into(), return_lookback: 0.2, price, market_cap: None }
    }

    fn px(t: &str, d: &str, c: f64) -> PriceRow {
        PriceRow { ticker: t.into(), date: d.into(), close: c }
    }

    #[test]
    fn term_end_clamps_missing_days_to_28() {
        assert_eq!(dateutil::day(term_end(dateutil::must_parse("2026-01-31"), 1)), "2026-02-28");
        assert_eq!(dateutil::day(term_end(dateutil::must_parse("2026-10-15"), 3)), "2027-01-15");
        assert_eq!(dateutil::day(term_end(dateutil::must_parse("2026-11-30"), 3)), "2027-02-28");
    }

    #[test]
    fn report_has_picks_changes_and_tracking() {
        let mut d = mem();
        replace_picks(&mut d, "2026-10-01T10:00:00", "2026-10-01", 3, 0.0, &[pick(1, "A", 100.0), pick(2, "B", 50.0)], &[]).unwrap();
        replace_picks(&mut d, "2026-12-17T10:00:00", "2026-12-17", 3, 0.0, &[pick(1, "A", 110.0), pick(2, "C", 20.0)], &[pick(3, "D", 5.0)]).unwrap();
        save_prices(&mut d, &[px("A", "2026-12-17", 120.0), px("B", "2026-12-17", 40.0), px("C", "2026-12-17", 22.0)]).unwrap();
        repo::save_latest_quant(&mut d, "r", "a", "{\"k\":1}").unwrap();
        let rep = build(&d, &Config::default(), dateutil::must_parse("2026-12-18")).unwrap();
        assert_eq!(rep.run_date.as_deref(), Some("2026-12-17"));
        let a = &rep.actual[0];
        assert_eq!(a.as_of, "2026-12-17");
        assert_eq!(a.previous_as_of.as_deref(), Some("2026-10-01"));
        let ch = a.changes.as_ref().unwrap();
        assert_eq!((ch.entered.as_slice(), ch.exited.as_slice()), (&["C".to_string()][..], &["B".to_string()][..]));
        assert_eq!(a.alternates.len(), 1);
        assert_eq!(a.next_rebalance, "2027-01-01");
        // La selección del 1/10 sigue vigente: A subió 20 % y B bajó 20 %.
        let t = a.tracking.iter().find(|t| t.as_of == "2026-10-01").unwrap();
        assert!(!t.closed);
        assert!(t.ret.abs() < 1e-12);
        assert_eq!(rep.quant["k"], 1);
        assert!(rep.etfq.is_null());
        let json = serde_json::to_value(&rep).unwrap();
        assert!(json["actual"][0]["min_cap_billions"].is_null());
        assert_eq!(json["actual"][0]["picks"][0]["return"], 0.2);
    }

    #[test]
    fn empty_database_gives_empty_report() {
        let d = mem();
        let rep = build(&d, &Config::default(), dateutil::must_parse("2026-12-18")).unwrap();
        assert!(rep.actual.is_empty() && rep.run_date.is_none());
    }
}
