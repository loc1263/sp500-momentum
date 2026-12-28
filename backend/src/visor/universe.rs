// Universos del Visor: acciones y ETFs, datos estáticos de cotización y detección de ETFs apalancados.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::path::Path;
use std::sync::OnceLock;

use anyhow::Result;
use chrono::{Datelike, NaiveDate};
use regex::Regex;
use rohoo::screener::{and, eq, gt};
use rohoo::{as_f64, parallel_map, Client, Query, ScreenParams, SCREEN_MAX_SIZE};
use serde_json::{Map, Value};

use crate::errs;

const US_EXCHANGES: [&str; 7] = ["NMS", "NGM", "NCM", "NYQ", "ASE", "PCX", "BTS"];

#[derive(Debug, Clone, Default)]
pub struct Static {
    pub name: String,
    pub market_cap: Option<f64>,
    pub aum: Option<f64>,
    pub expense_ratio: Option<f64>,
    /// Año de fundación de la empresa (0 si no se pudo leer).
    pub founded: i64,
}

fn ptr(v: f64) -> Option<f64> {
    v.is_finite().then_some(v)
}

pub fn static_of(symbol: &str, long_name: &str, short_name: &str, market_cap: f64, raw: &Map<String, Value>) -> Static {
    let name = [long_name, short_name, symbol].into_iter().find(|n| !n.is_empty()).unwrap_or_default().to_string();
    Static {
        name,
        market_cap: (market_cap > 0.0).then(|| market_cap).and_then(ptr),
        aum: raw.get("netAssets").and_then(as_f64).filter(|v| *v > 0.0).and_then(ptr),
        expense_ratio: raw.get("netExpenseRatio").and_then(as_f64).filter(|v| *v >= 0.0).and_then(ptr),
        founded: 0,
    }
}

/// Instrumentos del screener (solo bolsas de EE. UU., sin repetidos) y su orden; con `limit` > 0 se queda con los primeros.
async fn screen(y: &Client, q: Query, quote_type: &str, sort_field: &str, limit: usize) -> rohoo::Result<(HashMap<String, Static>, Vec<String>)> {
    let (mut statics, mut order) = (HashMap::new(), Vec::new());
    let mut offset = 0;
    while limit == 0 || order.len() < limit {
        let res = y
            .screen(&ScreenParams { query: q.clone(), quote_type: quote_type.into(), offset, size: SCREEN_MAX_SIZE, sort_field: sort_field.into(), sort_asc: false })
            .await?;
        for r in &res.quotes {
            if !US_EXCHANGES.contains(&r.exchange.as_str()) || r.symbol.is_empty() || statics.contains_key(&r.symbol) {
                continue;
            }
            statics.insert(r.symbol.clone(), static_of(&r.symbol, &r.long_name, &r.short_name, r.market_cap, &r.raw));
            order.push(r.symbol.clone());
        }
        offset += res.quotes.len();
        if res.quotes.is_empty() || offset >= res.total {
            break;
        }
    }
    if limit > 0 {
        order.truncate(limit);
    }
    Ok((statics, order))
}

pub async fn stock_universe(y: &Client, cap_min: f64) -> rohoo::Result<(HashMap<String, Static>, Vec<String>)> {
    let (statics, mut order) = screen(y, and([eq("region", "us"), gt("intradaymarketcap", cap_min)]), "EQUITY", "intradaymarketcap", 0).await?;
    order.retain(|t| !is_preferred(t));
    Ok((statics, order))
}

/// Tickers de acciones preferentes (WFC-PC, PCG-PI): no son la empresa común y repiten su historia. BRK-B o BF-B son comunes.
fn is_preferred(ticker: &str) -> bool {
    static PREFERRED: OnceLock<Regex> = OnceLock::new();
    PREFERRED.get_or_init(|| Regex::new(r"-P[A-Z]?$").expect("regex")).is_match(ticker)
}

pub async fn etf_universe(y: &Client, top: usize, aum_min: f64) -> rohoo::Result<(HashMap<String, Static>, Vec<String>)> {
    screen(y, and([eq("region", "us"), gt("fundnetassets", aum_min)]), "ETF", "fundnetassets", top).await
}

pub async fn quote_statics(y: &Client, symbols: &[String]) -> (HashMap<String, Static>, Option<rohoo::Error>) {
    let (qs, err) = y.quotes_partial(symbols).await;
    (qs.iter().map(|q| (q.symbol.clone(), static_of(&q.symbol, &q.long_name, &q.short_name, q.market_cap, &q.raw))).collect(), err)
}

/// Acciones de EE. UU. con capitalización mayor a la mínima y fundadas hace al menos `years` años (al año de `now`). Yahoo no tiene un
/// campo de fundación: el año sale del resumen del negocio. Como pedir el Info de miles de acciones topa con el límite de Yahoo y el
/// año no cambia, se guarda en `cache_path` y cada corrida solo consulta las acciones que faltan; las que Yahoo no contesta quedan
/// fuera hoy y se reintentan en la próxima corrida. Las cuyo resumen no dice el año también quedan fuera.
///
/// `statics` y `order` son las acciones ya filtradas por capitalización y `info` baja o recuerda el Info de una acción.
pub async fn veteran_universe<F, Fut>(
    mut statics: HashMap<String, Static>,
    order: Vec<String>,
    info: F,
    years: i32,
    workers: usize,
    cache_path: &str,
    now: NaiveDate,
) -> (HashMap<String, Static>, Vec<String>)
where
    F: Fn(String) -> Fut,
    Fut: Future<Output = rohoo::Result<Map<String, Value>>>,
{
    let mut cache = load_founded_cache(cache_path);
    let todo: Vec<String> = order.iter().filter(|t| !cache.contains_key(*t)).cloned().collect();
    if !todo.is_empty() {
        log::info!("Visor: leyendo el año de fundación de {} acciones ({} ya estaban en el caché)...", todo.len(), order.len() - todo.len());
        let res = parallel_map(todo.clone(), workers, |t| {
            let f = info(t);
            async move {
                let i = f.await?;
                Ok::<i64, rohoo::Error>(founded_year(i.get("longBusinessSummary").map(rohoo::as_string).unwrap_or_default().as_str()))
            }
        })
        .await;
        let mut failed = 0;
        for (t, r) in todo.iter().zip(res) {
            match r {
                Ok(y) => {
                    cache.insert(t.clone(), y);
                }
                Err(_) => failed += 1,
            }
        }
        if failed > 0 {
            log::warn!("{}", errs::VIS_NO_DATA.msg(format!("Más de 50 años: Yahoo no contestó el año de fundación de {failed} de {} acciones; se reintenta en la próxima corrida", todo.len())));
        }
        if let Err(e) = save_founded_cache(cache_path, &cache) {
            log::warn!("Visor: no se pudo guardar el caché de años de fundación en {cache_path}: {e}");
        }
    }
    for t in &order {
        if let Some(s) = statics.get_mut(t) {
            s.founded = cache.get(t).copied().unwrap_or(0);
        }
    }
    filter_veterans(statics, order, years, now)
}

fn load_founded_cache(path: &str) -> BTreeMap<String, i64> {
    let Ok(raw) = std::fs::read_to_string(path) else { return BTreeMap::new() };
    serde_json::from_str(&raw).unwrap_or_else(|e| {
        log::warn!("Visor: el caché de años de fundación {path} no se pudo leer ({e}); se rehace");
        BTreeMap::new()
    })
}

fn save_founded_cache(path: &str, cache: &BTreeMap<String, i64>) -> Result<()> {
    crate::jsonio::write_atomic(Path::new(path), &serde_json::to_string(cache)?)
}

fn filter_veterans(statics: HashMap<String, Static>, order: Vec<String>, years: i32, now: NaiveDate) -> (HashMap<String, Static>, Vec<String>) {
    let limit = now.year() as i64 - years as i64;
    let out: Vec<String> = order.into_iter().filter(|t| !is_preferred(t) && statics.get(t).is_some_and(|s| s.founded > 0 && s.founded <= limit)).collect();
    let kept: HashMap<String, Static> = out.iter().map(|t| (t.clone(), statics[t].clone())).collect();
    (kept, out)
}

/// Año de fundación según el resumen del negocio de Yahoo («founded in 1886», «incorporated in 1911»...). Prefiere «founded» y
/// «established» sobre «incorporated», y devuelve 0 si no encuentra ninguno. Los verbos se buscan en minúscula para no confundirlos con
/// «Incorporated» del nombre de la empresa.
pub fn founded_year(summary: &str) -> i64 {
    static RES: OnceLock<[Regex; 2]> = OnceLock::new();
    let res = RES.get_or_init(|| {
        [
            Regex::new(r"\b(founded|established)\b[^.]{0,40}?\b(1[6-9]\d\d|20\d\d)\b").expect("regex"),
            Regex::new(r"\b(incorporated|organized|formed)\b[^.]{0,40}?\b(1[6-9]\d\d|20\d\d)\b").expect("regex"),
        ]
    });
    res.iter().find_map(|re| re.captures(summary).and_then(|m| m[2].parse().ok())).unwrap_or(0)
}

/// ETF apalancado o inverso por su nombre y categoría.
pub fn is_leveraged(name: &str, category: &str) -> bool {
    static RES: OnceLock<[Regex; 3]> = OnceLock::new();
    let [plain, ultra, short] = RES.get_or_init(|| {
        [
            Regex::new(r"\b[1-9](\.\d+)?x\b|leveraged|inverse|\bbear\b|\bdaily (2|3)x\b").expect("regex"),
            Regex::new(r"\bultra(pro|short)?\b").expect("regex"),
            Regex::new(r"\bshort\b").expect("regex"),
        ]
    });
    const SHORT_SAFE: [&str; 7] = ["term", "duration", "maturity", "bond", "income", "treasury", "govern"];
    let text = format!("{name} {category}").to_lowercase();
    if plain.is_match(&text) {
        return true;
    }
    if ultra.find_iter(&text).any(|m| {
        let rest = &text[m.end()..];
        !followed_by(rest, &["short"]) && !rest.starts_with(" bond")
    }) {
        return true;
    }
    short.find_iter(&text).any(|m| !followed_by(&text[m.end()..], &SHORT_SAFE))
}

fn followed_by(rest: &str, words: &[&str]) -> bool {
    if rest.len() < 2 || !(rest.starts_with('-') || rest.starts_with(' ')) {
        return false;
    }
    words.iter().any(|w| rest[1..].starts_with(w))
}

/// Tickers pedidos explícitamente en `[visor] tickers` (en mayúscula, sin repetidos).
pub fn explicit_tickers(tickers: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    tickers.iter().map(|t| t.trim().to_uppercase()).filter(|t| !t.is_empty() && seen.insert(t.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn static_prefers_long_name_and_validates_numbers() {
        let raw = json!({"netAssets": 5e9, "netExpenseRatio": 0.03}).as_object().unwrap().clone();
        let s = static_of("SPY", "", "SPDR", 0.0, &raw);
        assert_eq!((s.name.as_str(), s.market_cap, s.aum, s.expense_ratio), ("SPDR", None, Some(5e9), Some(0.03)));
        assert_eq!(static_of("X", "", "", 1e9, &Map::new()).name, "X");
        let bad = json!({"netAssets": 0, "netExpenseRatio": -1}).as_object().unwrap().clone();
        let s = static_of("Y", "Why", "", 2e9, &bad);
        assert_eq!((s.aum, s.expense_ratio, s.market_cap), (None, None, Some(2e9)));
    }

    #[test]
    fn founded_year_reads_the_business_summary() {
        assert_eq!(founded_year("The company was founded in 1886 and is based in Atlanta."), 1886);
        assert_eq!(founded_year("It was incorporated in 1911 and makes computers. It was founded in 1999 as a startup."), 1999);
        assert_eq!(founded_year("The firm was incorporated in 1911."), 1911);
        assert_eq!(founded_year("Acme Incorporated sells widgets."), 0);
        assert_eq!(founded_year("Founded in 1500s"), 0);
    }

    #[test]
    fn leveraged_detection_skips_short_term_bond_funds() {
        for (n, c) in [("ProShares UltraPro QQQ", "Trading--Leveraged Equity"), ("Direxion Daily S&P 500 Bear 3X Shares", "Trading--Inverse Equity"), ("ProShares Short S&P500", "Trading--Inverse Equity")] {
            assert!(is_leveraged(n, c), "{n}");
        }
        for (n, c) in [("SPDR S&P 500 ETF Trust", "Large Blend"), ("Vanguard Short-Term Bond ETF", "Short-Term Bond"), ("PIMCO Ultra-Short Income ETF", "Ultrashort Bond")] {
            assert!(!is_leveraged(n, c), "{n}");
        }
    }

    #[test]
    fn preferred_classes_are_told_apart_from_common_ones() {
        assert!(["WFC-PC", "PCG-PI", "ABC-P"].iter().all(|t| is_preferred(t)));
        assert!(!["WFC", "BRK-B", "BF-B", "HEI-A", "PG", "SPG"].iter().any(|t| is_preferred(t)));
    }

    #[test]
    fn veterans_exclude_preferred_unknown_and_young_companies() {
        let st = |f| Static { founded: f, ..Default::default() };
        let statics: HashMap<String, Static> = [("OLD", 1900), ("NEW", 2010), ("UNK", 0), ("WFC-PC", 1850)].into_iter().map(|(t, f)| (t.to_string(), st(f))).collect();
        let order = ["OLD", "NEW", "UNK", "WFC-PC"].map(String::from).to_vec();
        let (kept, out) = filter_veterans(statics, order, 50, NaiveDate::from_ymd_opt(2026, 12, 18).unwrap());
        assert_eq!(out, ["OLD"]);
        assert_eq!(kept.len(), 1);
    }

    #[test]
    fn explicit_tickers_are_trimmed_uppercased_and_unique() {
        assert_eq!(explicit_tickers(&[" spy".into(), "QQQ".into(), "SPY".into(), "".into()]), ["SPY", "QQQ"]);
    }

    #[tokio::test]
    async fn founded_cache_is_reused_and_only_missing_tickers_are_asked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("founded.json").to_string_lossy().into_owned();
        std::fs::write(&path, r#"{"OLD": 1900}"#).unwrap();
        let statics: HashMap<String, Static> = ["OLD", "FRESH"].iter().map(|t| (t.to_string(), Static::default())).collect();
        let asked = std::sync::Mutex::new(Vec::new());
        let (kept, out) = veteran_universe(
            statics,
            vec!["OLD".into(), "FRESH".into()],
            |t| {
                asked.lock().unwrap().push(t.clone());
                async move { Ok(json!({"longBusinessSummary": "It was founded in 1850."}).as_object().unwrap().clone()) }
            },
            50,
            2,
            &path,
            NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
        )
        .await;
        assert_eq!(*asked.lock().unwrap(), ["FRESH"]);
        assert_eq!(out, ["OLD", "FRESH"]);
        assert_eq!(kept["FRESH"].founded, 1850);
        let saved: BTreeMap<String, i64> = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["FRESH"], 1850);
    }
}
