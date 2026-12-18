// Selección actual de acciones por momentum con los precios más recientes: se calcula, se guarda y se presenta por consola.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

mod rotation;

use std::collections::HashSet;

use anyhow::Result;
use chrono::{Duration, Local, NaiveDate};
use rusqlite::Connection;

pub use rotation::*;

use crate::config::{Config, Data};
use crate::engine::{self, Matrix, Ranked};
use crate::market::{self, Downloader, Universe};
use crate::model::{merge_columns, Prices};
use crate::repo::{self, Pick};
use crate::{console, dateutil, db, errs, numfmt};

/// Tickers del S&P 500 actual (con los alias aplicados): baja la lista de Wikipedia si no es de hoy y, si falla, usa la guardada.
pub async fn current_tickers(d: &mut Connection, aliases: &std::collections::BTreeMap<String, String>, use_cache: bool, s: &Data) -> Result<Vec<String>> {
    if !(use_cache && db::fetched_today(d, "constituents_current_fetched")) {
        if let Err(e) = market::download_current(d, s).await {
            log::error!("{}", errs::NET_CURRENT_LIST.msg(format!("No se pudo descargar la lista actual; se usa la guardada en SQLite ({e})")));
        }
    } else {
        log::info!("Lista actual del S&P 500: usando caché SQLite (descargada hoy)");
    }
    let current = repo::current(d)?;
    if current.is_empty() {
        return Err(errs::DAT_NO_CURRENT.error("No hay lista actual del S&P 500 (ni descargada ni en SQLite)."));
    }
    let mut seen = HashSet::new();
    let tickers: Vec<String> = current
        .into_iter()
        .map(|t| aliases.get(&t).cloned().unwrap_or(t))
        .filter(|t| seen.insert(t.clone()))
        .collect();
    log::info!("Tickers del S&P 500 actual: {}", tickers.len());
    Ok(tickers)
}

/// Precios de la ventana: lo de hoy desde SQLite si está al día y el resto desde Yahoo.
pub async fn get_prices(dl: &Downloader, d: &Connection, tickers: &[String], start: &str, end: &str, use_cache: bool, s: &Data) -> Result<Prices> {
    let mut parts: Vec<Prices> = Vec::new();
    let mut missing: Vec<String> = tickers.to_vec();
    let cached_start = db::get_meta(d, "prices_start").unwrap_or_default();
    if use_cache && db::fetched_today(d, "prices_fetched") && !cached_start.is_empty() && cached_start.as_str() <= start {
        let stored = repo::price_matrix_since(d, start)?.select(tickers);
        let last = stored.dates.last().map_or("None".to_string(), |d| dateutil::day(*d));
        log::info!("Precios: {} tickers desde la caché SQLite (hasta {last})", stored.cols());
        missing = tickers.iter().filter(|t| !stored.has(t)).cloned().collect();
        parts.push(stored);
    }
    if !missing.is_empty() {
        log::info!("Descargando precios de {} tickers ({start} a {end})...", missing.len());
        parts.push(dl.download_recent(&missing, start, end, s.batch_size as usize).await?);
    }
    let refs: Vec<Option<&Prices>> = parts.iter().map(Some).collect();
    Ok(merge_columns(&refs))
}

/// Las `top_n + extra` acciones con más retorno en la ventana, y la ventana de los tickers completos.
pub fn compute_top(
    prices: Prices,
    months: i64,
    top_n: usize,
    trading_days_per_month: i64,
    universe: Option<&Universe>,
    extra: usize,
) -> Result<(Vec<Ranked>, Prices)> {
    let lookback = (months * trading_days_per_month) as usize;
    let mut prices = prices.drop_all_nan();
    if prices.rows() == 0 {
        return Err(errs::ACT_SHORT_WINDOW.error(format!("Solo hay 0 ruedas de precios; se necesitan {}.", lookback + 1)));
    }
    if let Some(u) = universe {
        let all = prices.tickers.clone();
        let last = Matrix::new(prices.clone()).last_prices(&all, prices.dates[prices.rows() - 1]);
        let big = u.select(&all, &last);
        log::info!("Filtro de capitalización (>= US$ {:.0} B): {} -> {} tickers", u.min_cap_usd() / 1e9, all.len(), big.len());
        prices = prices.select(&big);
    }
    let window = prices.tail(lookback + 1);
    if window.rows() < lookback + 1 {
        return Err(errs::ACT_SHORT_WINDOW.error(format!("Solo hay {} ruedas de precios; se necesitan {}.", window.rows(), lookback + 1)));
    }
    let complete = window.complete_cols();
    let n = window.cols() - complete.len();
    if n > 0 {
        let inside: HashSet<&String> = complete.iter().collect();
        let mut incomplete: Vec<&String> = window.tickers.iter().filter(|t| !inside.contains(t)).collect();
        let more = if incomplete.len() > 15 {
            incomplete.truncate(15);
            " ..."
        } else {
            ""
        };
        let list: Vec<&str> = incomplete.iter().map(|s| s.as_str()).collect();
        log::warn!("{}", errs::ACT_GAPS.msg(format!("{n} tickers con huecos en la ventana quedan fuera del ranking: {}{more}", list.join(", "))));
    }
    let last_date = prices.dates[prices.rows() - 1];
    let tickers = prices.tickers.clone();
    let rows = prices.rows();
    let m = Matrix::new(prices);
    let mut ranked = engine::rank_returns(&m, &tickers, last_date, lookback)
        .ok_or_else(|| errs::ACT_SHORT_WINDOW.error(format!("Solo hay {rows} ruedas de precios; se necesitan {}.", lookback + 1)))?;
    let window = window.select(&complete);
    log::debug!(
        "Ventana: {} a {}, {} ruedas, {} tickers completos",
        dateutil::day(window.dates[0]),
        dateutil::day(window.dates[window.rows() - 1]),
        window.rows(),
        window.cols()
    );
    ranked.truncate(top_n + extra);
    Ok((ranked, window))
}

pub struct ActualResult {
    pub months: i64,
    pub top_n: usize,
    pub min_cap_b: f64,
    pub as_of: NaiveDate,
    pub window: Prices,
    pub picks: Vec<Pick>,
    pub alternates: Vec<Pick>,
}

pub async fn compute(dl: &Downloader, d: &mut Connection, cfg: &Config, months: i64, top_n: usize, min_cap_b: f64, use_cache: bool) -> Result<ActualResult> {
    let s = &cfg.data;
    let today = dateutil::today();
    let start = dateutil::day(today - Duration::days(months * 31 + 45));
    let end = dateutil::day(today + Duration::days(1));
    let tickers = current_tickers(d, &cfg.tickers.aliases, use_cache, s).await?;
    let prices = get_prices(dl, d, &tickers, &start, &end, use_cache, s).await?;
    compute_on(dl, d, cfg, prices, months, top_n, min_cap_b, use_cache).await
}

/// Top de un universo sobre precios ya descargados.
#[allow(clippy::too_many_arguments)]
async fn compute_on(dl: &Downloader, d: &mut Connection, cfg: &Config, prices: Prices, months: i64, top_n: usize, min_cap_b: f64, use_cache: bool) -> Result<ActualResult> {
    let s = &cfg.data;
    let mut known = std::collections::HashMap::new();
    let mut universe = None;
    if min_cap_b != 0.0 {
        known = dl.ensure_shares(d, &prices.tickers, use_cache, s, &known).await?;
        universe = Some(Universe { shares: known.clone(), min_cap_billions: min_cap_b });
    }
    let (ranked, window) = compute_top(prices, months, top_n, cfg.actual.trading_days_per_month, universe.as_ref(), cfg.actual.alternates as usize)?;
    let names: Vec<String> = ranked.iter().map(|r| r.ticker.clone()).collect();
    let shares = dl.ensure_shares(d, &names, use_cache, s, &known).await?;
    let mut picks: Vec<Pick> = ranked
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let j = window.col(&r.ticker).expect("ticker de la ventana");
            let price = window.at(window.rows() - 1, j);
            Pick { rank: i as i64 + 1, ticker: r.ticker.clone(), return_lookback: r.ret, price, market_cap: shares.get(&r.ticker).map(|sh| price * sh) }
        })
        .collect();
    let alternates = picks.split_off(top_n.min(picks.len()));
    let as_of = window.dates[window.rows() - 1];
    Ok(ActualResult { months, top_n, min_cap_b, as_of, window, picks, alternates })
}

/// Guarda la selección y devuelve las notas (cambios contra la anterior y próximo rebalanceo).
pub fn save(d: &mut Connection, r: &ActualResult, today: NaiveDate) -> Result<Vec<String>> {
    let as_of = dateutil::day(r.as_of);
    let (prev_as_of, prev) = repo::previous_picks(d, &as_of, r.months, r.min_cap_b)?;
    let run_at = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    repo::replace_picks(d, &run_at, &as_of, r.months, r.min_cap_b, &r.picks, &r.alternates)?;
    log::info!("Resultado guardado en SQLite (tabla actual_picks)");
    let tickers: Vec<String> = r.picks.iter().map(|p| p.ticker.clone()).collect();
    let anchor = repo::anchor_date(d, r.months, r.min_cap_b)?;
    Ok(describe(&prev_as_of, &diff_picks(&prev, &tickers), &anchor, r.months, today))
}

pub fn present(r: &ActualResult, notes: &[String]) {
    let weight = 100.0 / r.picks.len() as f64;
    let headers: Vec<String> = ["#", "Ticker", &format!("Retorno {} meses", r.months), "Cap. aprox. (US$ B)", "Precio (US$)", "Peso"].iter().map(|s| s.to_string()).collect();
    let row = |p: &Pick, w: String| -> Vec<String> {
        let cap = match p.market_cap {
            Some(c) if c != 0.0 => numfmt::comma(c / 1e9, 0),
            _ => "n/d".into(),
        };
        vec![p.rank.to_string(), p.ticker.clone(), format!("{}%", numfmt::signed(p.return_lookback * 100.0, 1)), cap, numfmt::comma(p.price, 2), w]
    };
    let table: Vec<Vec<String>> = r.picks.iter().map(|p| row(p, format!("{weight:.1}%"))).collect();
    let alts: Vec<Vec<String>> = r.alternates.iter().map(|p| row(p, "-".into())).collect();
    console::actual(r.top_n, r.months, r.min_cap_b, &dateutil::day(r.as_of), &dateutil::day(r.window.dates[0]), r.window.rows(), &headers, &table, weight, notes, &alts);
}

pub async fn run(cfg: &Config, y: rohoo::Client, months: i64, top_n: usize, min_cap_b: f64, use_cache: bool) -> Result<()> {
    log::info!("Plazo: {months} meses | Top {top_n} | Universo: {}", market::label(min_cap_b));
    let mut d = db::open(std::path::Path::new(&cfg.data.db_path))?;
    let dl = Downloader { y, workers: cfg.data.shares_workers as usize };
    let r = compute(&dl, &mut d, cfg, months, top_n, min_cap_b, use_cache).await?;
    let notes = save(&mut d, &r, dateutil::today())?;
    present(&r, &notes);
    Ok(())
}

/// Un Top por cada umbral de capitalización con una sola descarga de precios (los universos comparten la ventana).
pub async fn run_sweep(cfg: &Config, y: rohoo::Client, months: i64, top_n: usize, levels: &[f64], use_cache: bool) -> Result<()> {
    let mut d = db::open(std::path::Path::new(&cfg.data.db_path))?;
    let dl = Downloader { y, workers: cfg.data.shares_workers as usize };
    let s = &cfg.data;
    let today = dateutil::today();
    let start = dateutil::day(today - Duration::days(months * 31 + 45));
    let end = dateutil::day(today + Duration::days(1));
    let tickers = current_tickers(&mut d, &cfg.tickers.aliases, use_cache, s).await?;
    let prices = get_prices(&dl, &d, &tickers, &start, &end, use_cache, s).await?;
    for (i, level) in levels.iter().enumerate() {
        log::info!("Plazo: {months} meses | Top {top_n} | Universo: {}", market::label(*level));
        let r = compute_on(&dl, &mut d, cfg, prices.clone(), months, top_n, *level, use_cache || i > 0).await?;
        let notes = save(&mut d, &r, dateutil::today())?;
        present(&r, &notes);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testutil::make_prices;
    use std::collections::HashMap;

    fn names(r: &[Ranked]) -> String {
        r.iter().map(|x| x.ticker.as_str()).collect::<Vec<_>>().join(",")
    }

    #[test]
    fn top_orders_by_return_with_a_window_of_lookback_plus_one() {
        let (top, window) = compute_top(make_prices("2024-01-02", 140, 12), 4, 3, 21, None, 0).unwrap();
        assert_eq!(names(&top), "T11,T10,T09");
        assert_eq!(window.rows(), 4 * 21 + 1);
    }

    #[test]
    fn incomplete_tickers_are_dropped() {
        let mut p = make_prices("2024-01-02", 140, 12);
        for i in p.rows() - 50..p.rows() {
            p.set(i, 11, f64::NAN);
        }
        let (top, window) = compute_top(p, 4, 2, 21, None, 0).unwrap();
        assert_eq!(names(&top), "T10,T09");
        assert!(!window.has("T11"));
    }

    #[test]
    fn alternates_follow_the_top_and_short_history_fails() {
        let (top, _) = compute_top(make_prices("2024-01-02", 140, 12), 4, 3, 21, None, 4).unwrap();
        assert_eq!(top.len(), 7);
        let e = compute_top(make_prices("2024-01-02", 30, 4), 4, 3, 21, None, 0).unwrap_err().to_string();
        assert!(e.contains("TOP-ACT-001"), "{e}");
    }

    #[test]
    fn cap_filter_keeps_big_companies() {
        let p = make_prices("2024-01-02", 140, 4);
        let shares: HashMap<String, f64> = [("T00", 1e9), ("T01", 1e9), ("T02", 1e3), ("T03", 1e9)].iter().map(|(t, s)| (t.to_string(), *s)).collect();
        let u = Universe { shares, min_cap_billions: 10.0 };
        let (top, window) = compute_top(p, 4, 4, 21, Some(&u), 0).unwrap();
        assert_eq!(names(&top), "T03,T01,T00");
        assert_eq!(window.cols(), 3);
    }
}
