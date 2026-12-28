// Sección de ETFs por gestora: los ETFs de iShares, Vanguard, SPDR (State Street), Invesco y Schwab, sin bonos, preferentes ni divisas, con su calidad (costos y liquidez).
//
// Reutiliza el score de momentum de `etf` (plazos, referencia libre de riesgo y volatilidad mínima de `[etfq]`). Todo sale de Yahoo
// Finance: la lista de cada gestora, el TER y el AUM vienen del screener (filtrado por fundFamily) y la categoría de Info.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

mod assemble;
mod quality;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::Result;
use chrono::{Duration, Local, NaiveDate};
use rohoo::screener::{and, eq};
use rohoo::{as_f64, as_string, parallel_map, Client, InfoOptions, ScreenParams, ScreenQuote, SCREEN_MAX_SIZE};
use rusqlite::Connection;

pub use assemble::*;

use crate::config::{Config, Family};
use crate::market::Downloader;
use crate::model::{PriceRow, Prices};
use crate::pricecache::Cache;
use crate::{dateutil, db, errs, etf, logx, repo};

pub const NO_CATEGORY: &str = "Sin categoría";
/// Parte de los fondos sin categoría consultable a partir de la cual no se publica: es preferible conservar el sitio anterior.
const MAX_UNKNOWN_SHARE: f64 = 0.05;

/// Categorías de Yahoo que no se siguen: renta fija, preferentes y divisas. «Target Maturity» son los bonos con vencimiento
/// (iBonds, BulletShares), no los fondos «Target-Date»; «Trading--Miscellaneous» son los del índice del dólar. La igualdad exacta
/// deja dentro las acciones con cobertura de moneda.
pub fn categoria_excluida(categoria: &str) -> bool {
    ["Bond", "Government", "Muni"].iter().any(|p| categoria.contains(p)) || matches!(categoria, "Bank Loan" | "Target Maturity" | "Preferred Stock" | "Single Currency" | "Trading--Miscellaneous")
}

/// Quita de `funds` y de los conteos por gestora los ETF de categorías excluidas y los de categoría desconocida (podrían ser de
/// bonos); devuelve sus tickers.
fn drop_excluded(funds: &mut Vec<Fund>, listed: &mut HashMap<String, usize>, categories: &HashMap<String, String>, unknown: &HashSet<String>) -> HashSet<String> {
    let mut omitted = HashSet::new();
    funds.retain(|f| {
        let out = unknown.contains(&f.ticker) || categories.get(&f.ticker).is_some_and(|c| categoria_excluida(c));
        if out {
            if let Some(n) = listed.get_mut(&f.issuer) {
                *n -= 1;
            }
            omitted.insert(f.ticker.clone());
        }
        !out
    });
    omitted
}

/// Puntúa y, si `hide_risk_free`, saca la referencia del resultado: se resta al retorno de los demás pero no compite con ellos.
fn score_funds(prices: &Prices, horizons: &[i64], trading_days_per_month: i64, risk_free: &str, min_vol: f64, hide_risk_free: bool) -> (etf::Scores, HashMap<String, String>) {
    let (mut scores, mut excluded) = etf::score_etfs(prices, horizons, trading_days_per_month, risk_free, min_vol);
    if hide_risk_free {
        excluded.remove(risk_free);
        scores.cash_like.retain(|t| t != risk_free);
        scores.rows.retain(|r| r.ticker != risk_free);
        for (i, r) in scores.rows.iter_mut().enumerate() {
            r.rank = i + 1;
        }
    }
    (scores, excluded)
}

#[derive(Debug, Clone)]
pub struct Fund {
    pub ticker: String,
    pub name: String,
    pub issuer: String,
    pub ter: Option<f64>,
    pub aum: Option<f64>,
}

fn label_of(f: &Family) -> &str {
    if f.label.is_empty() {
        &f.name
    } else {
        &f.label
    }
}

pub async fn fetch_family(y: &Client, family: &Family) -> rohoo::Result<Vec<Fund>> {
    let label = label_of(family);
    let mut out = Vec::new();
    let mut offset = 0;
    loop {
        let res = y
            .screen(&ScreenParams {
                query: and([eq("fundfamilyname", family.name.as_str()), eq("region", "us")]),
                quote_type: "ETF".into(),
                offset,
                size: SCREEN_MAX_SIZE,
                sort_field: "fundnetassets".into(),
                sort_asc: false,
            })
            .await?;
        out.extend(res.quotes.iter().filter_map(|q| fund_of(q, label)));
        offset += res.quotes.len();
        if res.quotes.is_empty() || offset >= res.total {
            return Ok(out);
        }
    }
}

fn fund_of(q: &ScreenQuote, issuer: &str) -> Option<Fund> {
    let ticker = q.symbol.trim().to_uppercase();
    if ticker.is_empty() {
        return None;
    }
    let name = if q.long_name.is_empty() { &q.short_name } else { &q.long_name };
    let num = |k: &str, ok: fn(f64) -> bool| q.raw.get(k).and_then(as_f64).filter(|v| v.is_finite() && ok(*v));
    Some(Fund { ticker, name: name.clone(), issuer: issuer.to_string(), ter: num("netExpenseRatio", |v| v >= 0.0), aum: num("netAssets", |v| v > 0.0) })
}

pub async fn load_funds(y: &Client, families: &[Family]) -> (Vec<Fund>, HashMap<String, usize>) {
    let (mut funds, mut seen, mut listed) = (Vec::new(), HashSet::new(), HashMap::new());
    for fam in families {
        let label = label_of(fam).to_string();
        let list = match fetch_family(y, fam).await {
            Ok(l) if !l.is_empty() => l,
            other => {
                let why = other.err().map_or("Yahoo no devolvió ETFs".to_string(), |e| e.to_string());
                log::warn!("{}", errs::GES_NO_FAMILY.msg(format!("{label} ({:?}): {why}", fam.name)));
                continue;
            }
        };
        for f in list {
            if seen.insert(f.ticker.clone()) {
                *listed.entry(label.clone()).or_default() += 1;
                funds.push(f);
            }
        }
        log::info!("ETFs por gestora: {label}: {} ETFs", listed.get(&label).copied().unwrap_or(0));
    }
    (funds, listed)
}

/// Categoría de cada ticker, en el mismo orden: vacía si Yahoo contesta que no la tiene y `None` si la consulta falló.
pub async fn fetch_categories(y: &Client, tickers: &[String], workers: usize) -> Vec<Option<String>> {
    let res = parallel_map(tickers.to_vec(), workers, |t| async move {
        let info = y.info(&t, &InfoOptions::default()).await?;
        Ok::<_, rohoo::Error>(info.get("category").map(as_string).unwrap_or_default().trim().to_string())
    })
    .await;
    res.into_iter().map(|r| r.map_or_else(|e| e.is_not_found().then(String::new), Some)).collect()
}

#[derive(Debug, Default)]
pub struct Options {
    pub top_n: usize,
}

pub async fn run(cfg: &Config, y: Client, opt: Options) -> Result<()> {
    let q = &cfg.etfq;
    let top_n = if opt.top_n == 0 { q.top_n as usize } else { opt.top_n };
    let mut horizons = q.horizons_months.clone();
    horizons.sort();

    let (mut funds, mut listed) = load_funds(&y, &q.families).await;
    if funds.is_empty() {
        return Err(errs::GES_EMPTY.error("Ninguna gestora devolvió ETFs."));
    }
    log::info!("ETFs por gestora: {} ETFs | plazos {horizons:?} meses", funds.len());

    let mut d = db::open(Path::new(&cfg.data.db_path))?;
    let all: Vec<String> = funds.iter().map(|f| f.ticker.clone()).collect();
    let (categories, unknown) = resolve_categories(&mut d, &y, &all, q.category_ttl_days, cfg.data.shares_workers as usize).await?;
    check_unknown(unknown.len(), all.len())?;
    let omitted = drop_excluded(&mut funds, &mut listed, &categories, &unknown);
    log::info!("ETFs por gestora: {} ETFs de bonos, preferentes o divisas omitidos, quedan {}", omitted.len() - unknown.len(), funds.len());

    let risk_free = q.risk_free_ticker.to_uppercase();
    let hidden_risk_free = omitted.contains(&risk_free);
    let end_day = dateutil::today();
    let mut tickers: Vec<String> = funds.iter().map(|f| f.ticker.clone()).collect();
    if hidden_risk_free {
        tickers.push(risk_free.clone());
    }
    let days = horizons[horizons.len() - 1] * 31 + 60;
    let dl = Downloader { y: y.clone(), workers: cfg.data.shares_workers as usize };
    let prices = recent_prices(cfg, &y, &dl, &tickers, end_day, days).await?;
    let keep = prices.dates.partition_point(|d| *d <= end_day);
    let prices = prices.slice(0, keep).trim_empty_tail().drop_all_nan();
    if prices.rows() == 0 {
        return Err(errs::GES_EMPTY.error("Yahoo no devolvió precios."));
    }

    let (scores, excluded) = score_funds(&prices, &horizons, q.trading_days_per_month, &risk_free, q.min_vol, hidden_risk_free);
    if scores.rows.is_empty() {
        return Err(errs::GES_EMPTY.error("Ningún ETF tiene historia suficiente para el plazo más largo."));
    }
    if !risk_free.is_empty() && scores.risk_free.is_empty() {
        log::warn!("{}", errs::ETF_NO_RISK_FREE.msg(format!("La referencia libre de riesgo {risk_free} no está disponible: el score se calcula sin restarla")));
    }
    log::info!(
        "ETFs por gestora: {} rankeados, {} sin historia suficiente o con huecos, {} de tipo efectivo",
        scores.rows.len(),
        excluded.len(),
        scores.cash_like.len()
    );

    let payload = assemble(
        &funds,
        &scores,
        &categories,
        &listed,
        &Params { config: q, horizons: horizons.clone(), not_ranked: excluded.len() + scores.cash_like.len() },
        &dateutil::day(prices.dates[prices.rows() - 1]),
        &Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
    );
    repo::save_latest_etfq(&mut d, &payload.generated_at, &payload.as_of, &payload.json()?)?;
    present(&payload, top_n);
    Ok(())
}

/// Matriz de cierres ajustados de los últimos `days` días desde la caché de precios compartida. Los huecos del chart diario de Yahoo
/// (el último cierre en null) se completan con barras horarias, como en la descarga directa.
async fn recent_prices(cfg: &Config, y: &Client, dl: &Downloader, tickers: &[String], end_day: NaiveDate, days: i64) -> Result<Prices> {
    let pc = Cache::new(cfg, y.clone());
    let years = (days + 364) / 365;
    let res = parallel_map(tickers.to_vec(), cfg.data.shares_workers as usize, |t| {
        let pc = &pc;
        async move { pc.get(&t, years).await }
    })
    .await;
    pc.log_summary("ETFs por gestora");
    let from = dateutil::day(end_day - Duration::days(days));
    let to = dateutil::day(end_day + Duration::days(1));
    let (mut rows, mut failed) = (Vec::new(), 0);
    for (t, r) in tickers.iter().zip(res) {
        match r {
            Err(e) => {
                log::debug!("{t}: sin datos de precios ({e})");
                failed += 1;
            }
            Ok(ch) => {
                for (k, d) in ch.dates.iter().enumerate() {
                    if d.as_str() >= from.as_str() && d.as_str() < to.as_str() {
                        rows.push(PriceRow { ticker: t.clone(), date: d.clone(), close: ch.adj[k] });
                    }
                }
            }
        }
    }
    if failed > 0 {
        log::info!("ETFs por gestora: {failed} ETFs sin precios en Yahoo");
    }
    let rows = dl.fill_gaps(rows, end_day + Duration::days(1)).await;
    Ok(Prices::from_rows(&rows))
}

/// Une las respuestas de Yahoo para `todo` con lo guardado y devuelve qué guardar y qué tickers quedan sin categoría conocida.
/// Una consulta fallida no se guarda. Sin respuesta útil vale la categoría vencida; una vacía vencida no, porque pudo ser un fallo.
fn merge_categories(todo: &[String], answers: Vec<Option<String>>, saved: &HashMap<String, (String, String)>, out: &mut HashMap<String, String>) -> (HashMap<String, String>, HashSet<String>) {
    let (mut to_save, mut unknown) = (HashMap::new(), HashSet::new());
    for (t, answer) in todo.iter().zip(answers) {
        let previous = saved.get(t).map(|(c, _)| c).filter(|c| !c.is_empty());
        match (answer, previous) {
            (Some(c), _) if !c.is_empty() => {
                out.insert(t.clone(), c.clone());
                to_save.insert(t.clone(), c);
            }
            (_, Some(c)) => {
                out.insert(t.clone(), c.clone());
            }
            (Some(empty), None) => {
                to_save.insert(t.clone(), empty);
            }
            (None, None) => {
                unknown.insert(t.clone());
            }
        }
    }
    (to_save, unknown)
}

fn check_unknown(unknown: usize, total: usize) -> Result<()> {
    if unknown as f64 > MAX_UNKNOWN_SHARE * total as f64 {
        return Err(errs::GES_EMPTY.error(format!(
            "Yahoo no contestó la categoría de {unknown} de {total} ETFs (máximo {:.0}%): no se publica para no mezclar bonos; vuelve a correr más tarde.",
            MAX_UNKNOWN_SHARE * 100.0
        )));
    }
    Ok(())
}

/// Categorías conocidas de `tickers` y los que quedan sin conocer porque Yahoo no contestó.
async fn resolve_categories(d: &mut Connection, y: &Client, tickers: &[String], ttl_days: i64, workers: usize) -> Result<(HashMap<String, String>, HashSet<String>)> {
    let saved = repo::etfq_categories(d)?;
    let oldest = dateutil::today() - Duration::days(ttl_days);
    let (mut out, mut todo, mut no_category) = (HashMap::new(), Vec::new(), 0);
    for t in tickers {
        if let Some((cat, fetched)) = saved.get(t) {
            if dateutil::parse(fetched).is_some_and(|day| day >= oldest) {
                // Una categoría vacía guardada es «Yahoo no la tiene»: no se vuelve a pedir hasta que venza el TTL.
                if cat.is_empty() {
                    no_category += 1;
                } else {
                    out.insert(t.clone(), cat.clone());
                }
                continue;
            }
        }
        todo.push(t.clone());
    }
    if no_category > 0 {
        log::debug!("ETFs por gestora: {no_category} ETFs sin categoría en Yahoo (consultados hace menos de {ttl_days} días)");
    }
    let mut unknown = HashSet::new();
    if !todo.is_empty() {
        let answers = fetch_categories(y, &todo, workers).await;
        let (to_save, failed) = merge_categories(&todo, answers, &saved, &mut out);
        repo::save_etfq_categories(d, &to_save)?;
        log::info!("ETFs por gestora: categoría de {} ETFs consultada ({} ya estaban guardadas)", todo.len(), tickers.len() - todo.len());
        if !failed.is_empty() {
            let mut first: Vec<&str> = failed.iter().map(String::as_str).collect();
            first.sort_unstable();
            first.truncate(15);
            log::warn!("{}", errs::GES_NO_CATEGORY.msg(format!("{} ETFs quedan fuera de esta corrida porque Yahoo no contestó su categoría: {}", failed.len(), first.join(", "))));
        }
        unknown = failed;
    }
    Ok((out, unknown))
}

fn trim(v: f64) -> String {
    crate::numfmt::g(v)
}

fn optional(v: Option<f64>, scale: f64, decimals: usize, suffix: &str) -> String {
    v.map_or("n/d".into(), |v| format!("{:.decimals$}{suffix}", v * scale))
}

fn present(p: &Payload, top_n: usize) {
    logx::title(&format!("ETFs por gestora · momentum y calidad ({} rankeados)", p.rows.len()));
    logx::out(&format!("Datos al cierre del {}", p.as_of));
    let parts: Vec<String> = p.issuers.iter().map(|i| format!("{} {}", i.name, i.funds)).collect();
    logx::out(&format!("ETFs listados: {}", parts.join(" | ")));
    let s = &p.settings;
    logx::out(&format!(
        "Score final = {}% momentum + {}% calidad (TER y AUM dentro de su categoría). Elegibles: TER <= {}% y AUM >= US$ {} M. Top {top_n}:\n",
        trim((1.0 - s.quality_weight) * 100.0),
        trim(s.quality_weight * 100.0),
        trim(s.max_ter),
        trim(s.min_aum_millions)
    ));
    let rows: Vec<Vec<String>> = p
        .rows
        .iter()
        .filter(|r| r.rank.is_some_and(|k| k <= top_n))
        .map(|r| {
            vec![
                r.rank.expect("rank").to_string(),
                r.ticker.clone(),
                r.issuer.clone(),
                r.category.clone(),
                format!("{:.1}", r.fin.unwrap_or(f64::NAN)),
                format!("{:.1}", r.momentum.unwrap_or(f64::NAN)),
                format!("{:.1}", r.quality.unwrap_or(f64::NAN)),
                optional(r.ter, 1.0, 2, "%"),
                optional(r.aum, 1e-9, 1, " B"),
            ]
        })
        .collect();
    let headers: Vec<String> = ["#", "Ticker", "Gestora", "Categoría", "Final", "Momentum", "Calidad", "TER", "AUM"].iter().map(|s| s.to_string()).collect();
    logx::table(&headers, &rows, 4);
    let excluded = p.rows.iter().filter(|r| !r.excluded.is_empty()).count();
    logx::out(&format!("Fuera del ranking final por el filtro de TER o AUM: {excluded}. Sin historia suficiente, con huecos o de tipo efectivo: {}.", p.not_ranked));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quote(sym: &str, raw: serde_json::Value) -> ScreenQuote {
        ScreenQuote { symbol: sym.into(), short_name: "short".into(), raw: raw.as_object().unwrap().clone(), ..Default::default() }
    }

    #[test]
    fn fund_reads_ter_and_aum_only_when_valid() {
        let f = fund_of(&quote(" spy ", serde_json::json!({"netExpenseRatio": 0.09, "netAssets": 5e11})), "SPDR").unwrap();
        assert_eq!((f.ticker.as_str(), f.name.as_str(), f.ter, f.aum), ("SPY", "short", Some(0.09), Some(5e11)));
        let g = fund_of(&quote("X", serde_json::json!({"netExpenseRatio": -1, "netAssets": 0})), "SPDR").unwrap();
        assert_eq!((g.ter, g.aum), (None, None));
        assert!(fund_of(&quote("  ", serde_json::json!({})), "SPDR").is_none());
    }

    #[test]
    fn bonds_preferred_and_currencies_are_told_apart_by_category() {
        let fuera = ["Corporate Bond", "Securitized Bond - Focused", "Long Government", "Muni National Long", "High Yield Muni", "Muni Target Maturity", "Target Maturity", "Bank Loan", "Preferred Stock", "Single Currency", "Trading--Miscellaneous"];
        let dentro = ["Large Blend", "Communications", "Target-Date 2030", "Japan Stock", "Commodities Focused", "Convertibles", "Global Moderate Allocation", NO_CATEGORY, ""];
        assert!(fuera.iter().all(|c| categoria_excluida(c)));
        assert!(!dentro.iter().any(|c| categoria_excluida(c)));
    }

    #[test]
    fn excluded_categories_leave_the_list_and_the_issuer_counts() {
        let fund = |t: &str, issuer: &str| Fund { ticker: t.into(), name: t.into(), issuer: issuer.into(), ter: None, aum: None };
        let mut funds = vec![fund("SPY", "SPDR"), fund("BND", "Vanguard"), fund("NEW", "Vanguard")];
        let mut listed = HashMap::from([("SPDR".to_string(), 1), ("Vanguard".to_string(), 2)]);
        let categories = HashMap::from([("SPY".to_string(), "Large Blend".to_string()), ("BND".to_string(), "Intermediate Core Bond".to_string())]);
        let omitted = drop_excluded(&mut funds, &mut listed, &categories, &HashSet::new());
        assert_eq!(omitted, HashSet::from(["BND".to_string()]));
        assert_eq!(funds.iter().map(|f| f.ticker.as_str()).collect::<Vec<_>>(), ["SPY", "NEW"]);
        assert_eq!((listed["SPDR"], listed["Vanguard"]), (1, 1));
    }

    #[test]
    fn a_failed_query_is_not_stored_as_an_empty_category() {
        let todo: Vec<String> = ["NEW", "EMPTY", "FAIL", "STALE", "STALE_EMPTY", "OLD_EMPTY"].map(String::from).to_vec();
        let old = |c: &str| (c.to_string(), "2020-01-01".to_string());
        let saved = HashMap::from([("STALE".to_string(), old("Corporate Bond")), ("STALE_EMPTY".to_string(), old("Large Blend")), ("OLD_EMPTY".to_string(), old(""))]);
        let answers = vec![Some("Large Blend".into()), Some(String::new()), None, None, Some(String::new()), None];
        let mut out = HashMap::new();
        let (to_save, unknown) = merge_categories(&todo, answers, &saved, &mut out);
        assert_eq!(to_save, HashMap::from([("NEW".to_string(), "Large Blend".to_string()), ("EMPTY".to_string(), String::new())]));
        assert_eq!(unknown, HashSet::from(["FAIL".to_string(), "OLD_EMPTY".to_string()]));
        assert_eq!((out["NEW"].as_str(), out["STALE"].as_str(), out["STALE_EMPTY"].as_str(), out.len()), ("Large Blend", "Corporate Bond", "Large Blend", 3));
    }

    #[test]
    fn too_many_unknown_categories_stop_the_run() {
        assert!(check_unknown(0, 0).is_ok());
        assert!(check_unknown(5, 100).is_ok());
        assert!(check_unknown(6, 100).unwrap_err().to_string().starts_with("TOP-GES-003"));
    }

    #[test]
    fn unknown_funds_are_left_out_including_the_risk_free() {
        let fund = |t: &str| Fund { ticker: t.into(), name: t.into(), issuer: "Vanguard".into(), ter: None, aum: None };
        let mut funds = vec![fund("SPY"), fund("VUSB"), fund("FAIL")];
        let mut listed = HashMap::from([("Vanguard".to_string(), 3)]);
        let omitted = drop_excluded(&mut funds, &mut listed, &HashMap::new(), &HashSet::from(["VUSB".to_string(), "FAIL".to_string()]));
        // Estar en `omitted` es lo que hace que `run` la siga pidiendo como referencia y la oculte.
        assert!(omitted.contains("VUSB"));
        assert_eq!((funds.len(), listed["Vanguard"]), (1, 1));
    }

    #[test]
    fn hidden_risk_free_is_still_subtracted() {
        let n = 80;
        let mut p = Prices::new(crate::testutil::bdays_n(dateutil::must_parse("2024-01-02"), n), vec!["UP".into(), "RF".into(), "DOWN".into()]);
        for i in 0..n {
            let wiggle = if i % 2 == 0 { 1.004 } else { 0.996 };
            for (j, drift) in [1.002f64, 1.0005, 0.999].iter().enumerate() {
                p.set(i, j, 100.0 * drift.powi(i as i32) * wiggle);
            }
        }
        let (all, _) = etf::score_etfs(&p, &[3], 21, "RF", 0.01);
        let (hidden, _) = score_funds(&p, &[3], 21, "RF", 0.01, true);
        assert_eq!(hidden.risk_free, "RF");
        assert_eq!(hidden.rows.iter().map(|r| (r.ticker.as_str(), r.rank)).collect::<Vec<_>>(), [("UP", 1), ("DOWN", 2)]);
        assert!(hidden.rows.iter().all(|h| all.rows.iter().any(|a| a.ticker == h.ticker && a.score == h.score)));
        // Con volatilidad bajo el mínimo tampoco se cuenta entre los de tipo efectivo.
        assert!(score_funds(&p, &[3], 21, "RF", 10.0, true).0.cash_like.iter().all(|t| t != "RF"));
    }

    #[test]
    fn optional_formats_missing_values() {
        assert_eq!(optional(None, 1.0, 2, "%"), "n/d");
        assert_eq!(optional(Some(0.0945), 1.0, 2, "%"), "0.09%");
        assert_eq!(optional(Some(5e9), 1e-9, 1, " B"), "5.0 B");
        assert_eq!(label_of(&Family { name: "n".into(), label: String::new() }), "n");
    }
}
