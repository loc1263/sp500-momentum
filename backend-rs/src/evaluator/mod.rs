// Evaluador de empresas: un análisis fundamental (rentabilidad, crecimiento, caja, deuda, valoración, tendencia y comparación con
// competidores) de cada acción del S&P 500, con un veredicto por categoría.
//
// Es una sección aparte: no usa los scores, el ranking ni las tablas de los otros modelos. De ellos toma solo las listas de tickers;
// los datos vienen de Yahoo Finance y el resultado es un JSON propio para el sitio.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

mod analyze;
mod catalog;
mod momentum;
mod raw;
mod screen;
mod statements;

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use chrono::Local;
use rohoo::{parallel_map, Client};
use serde::Serialize;

pub use analyze::*;
pub use catalog::*;
pub use momentum::*;
pub use raw::*;
pub use screen::screen;
pub use statements::*;

use crate::config::Config;
use crate::market::Constituents;
use crate::{company, db, errs, jsonio};

pub const NAN: f64 = f64::NAN;
pub const SP500: &str = "sp500";

/// Un NaN o un infinito cuentan como «sin dato».
pub fn isnan(v: f64) -> bool {
    !v.is_finite()
}

/// Valor redondeado a 6 decimales; `None` si no es un dato.
pub fn ptr(v: f64) -> Option<f64> {
    (!isnan(v)).then(|| (v * 1e6).round() / 1e6)
}

#[derive(Debug, Serialize)]
pub struct UniverseInfo {
    pub id: String,
    pub label: String,
    pub currency: String,
    pub count: usize,
}

#[derive(Debug, Serialize)]
pub struct SectionInfo {
    pub id: &'static str,
    #[serde(flatten)]
    pub def: SectionDef,
}

#[derive(Debug, Serialize)]
pub struct Payload {
    pub generated_at: String,
    pub universes: Vec<UniverseInfo>,
    pub sections: Vec<SectionInfo>,
    pub metrics: BTreeMap<&'static str, MetricDef>,
    pub glossary: BTreeMap<&'static str, &'static str>,
    pub companies: Vec<Company>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub missing: BTreeMap<String, Vec<String>>,
}

struct Target {
    ticker: String,
    universe: &'static str,
}

fn targets(d: &rusqlite::Connection, cfg: &Config) -> Result<Vec<Target>> {
    let mut out = Vec::new();
    if cfg.evaluator.sp500 {
        let c = Constituents::new(d, &cfg.tickers.aliases)?;
        out.extend(c.current.iter().map(|t| Target { ticker: t.clone(), universe: SP500 }));
    }
    Ok(out)
}

fn empty_universes(ts: &[Target], cfg: &Config) -> Vec<&'static str> {
    let mut out = vec![];
    if cfg.evaluator.sp500 && !ts.iter().any(|t| t.universe == SP500) {
        out.push("S&P 500");
    }
    out
}

pub async fn run(cfg: &Config, y: Client) -> Result<Payload> {
    let mut d = db::open(Path::new(&cfg.data.db_path))?;
    let ts = targets(&d, cfg)?;
    for u in empty_universes(&ts, cfg) {
        log::warn!("{}", errs::EVA_NO_LIST.msg(format!("No hay empresas de {u} en la lista; se evalúan solo las demás")));
    }
    if ts.is_empty() {
        return Err(errs::EVA_TOO_FEW.error("no hay empresas que evaluar (revisa [evaluator] sp500)"));
    }
    let tickers: Vec<String> = ts.iter().map(|t| t.ticker.clone()).collect();
    log::info!("Evaluador: datos fundamentales de {} empresas...", ts.len());
    let snaps = company::ensure(&mut d, &y, &tickers, true, cfg.quant.fundamentals_ttl_days, cfg.data.shares_workers as usize).await?;
    let bench = fetch_benchmark(&y).await;
    if bench.ret3m.is_nan() || bench.ret6m.is_nan() {
        log::debug!("Sin historial del S&P 500: los rendimientos se miden solo contra cero");
    }
    let stored = stored_bars(&d);
    let res = parallel_map(tickers.clone(), cfg.data.shares_workers as usize, |t| {
        let (snaps, stored, y) = (&snaps, &stored, &y);
        async move {
            let snap = snaps.get(&t).ok_or_else(|| "sin datos fundamentales: no encontrado".to_string())?;
            let bars = match stored.get(&t) {
                Some(b) => b.clone(),
                None => fetch_bars(y, &t).await,
            };
            from_snapshot(&t, snap, &bars, &bench)
        }
    })
    .await;
    let mut cs = Vec::new();
    let mut missing: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (t, r) in ts.iter().zip(res) {
        match r {
            Err(e) => {
                log::debug!("Sin datos fundamentales para {}: {e}", t.ticker);
                missing.entry(t.universe.into()).or_default().push(t.ticker.clone());
            }
            Ok(raw) => cs.push(analyze(&raw, t.universe)),
        }
    }
    let n: usize = missing.values().map(Vec::len).sum();
    for m in missing.values_mut() {
        m.sort();
    }
    if n > 0 {
        log::warn!("{}", errs::EVA_NO_DATA.msg(format!("Sin datos fundamentales para {n} de {} empresas: {missing:?}", ts.len())));
    }
    if (cs.len() as f64) < cfg.evaluator.min_coverage * ts.len() as f64 {
        return Err(errs::EVA_TOO_FEW.error(format!("solo {} de {} empresas tienen datos (mínimo {:.0}%)", cs.len(), ts.len(), cfg.evaluator.min_coverage * 100.0)));
    }
    let mut p = build(cs, cfg.evaluator.peers as usize);
    p.missing = missing;
    write(&cfg.evaluator.output, &p)?;
    log::info!("Evaluador: {} empresas guardadas en {}", p.companies.len(), cfg.evaluator.output);
    Ok(p)
}

/// Ordena las empresas (universo y capitalización), les agrega los competidores y arma el JSON.
pub fn build(mut cs: Vec<Company>, peers: usize) -> Payload {
    cs.sort_by(|a, b| a.universe.cmp(&b.universe).then(b.market_cap.unwrap_or(0.0).total_cmp(&a.market_cap.unwrap_or(0.0))));
    attach_peers(&mut cs, peers);
    let count = cs.iter().filter(|c| c.universe == SP500).count();
    let universes = if count > 0 { vec![UniverseInfo { id: SP500.into(), label: "S&P 500".into(), currency: "USD".into(), count }] } else { vec![] };
    Payload {
        generated_at: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        universes,
        sections: SECTIONS.iter().map(|(id, def)| SectionInfo { id, def: def.clone() }).collect(),
        metrics: metrics(),
        glossary: glossary(),
        companies: cs,
        missing: BTreeMap::new(),
    }
}

pub fn write(path: &str, p: &Payload) -> Result<()> {
    jsonio::write_atomic(Path::new(path), &serde_json::to_string(p)?)
}

impl Payload {
    /// Tabla con el veredicto de las empresas de cada universo.
    pub fn summary(&self) -> (Vec<String>, Vec<Vec<String>>) {
        let headers = ["Universo", "Empresas", "Bien", "Atención", "Alerta", "Sin datos"].map(String::from).to_vec();
        let rows = self
            .universes
            .iter()
            .map(|u| {
                let mine = self.companies.iter().filter(|c| c.universe == u.id);
                let count = |f: fn(Level) -> bool| mine.clone().filter(|c| f(c.verdict)).count().to_string();
                vec![u.label.clone(), u.count.to_string(), count(|l| l == Level::Good), count(|l| l == Level::Warn), count(|l| l == Level::Bad), count(|l| !matches!(l, Level::Good | Level::Warn | Level::Bad))]
            })
            .collect();
        (headers, rows)
    }
}

#[cfg(test)]
mod tests {
    use super::analyze::tests::healthy;
    use super::*;

    fn companies() -> Vec<Company> {
        let mk = |t: &str, cap: f64| {
            let mut r = healthy();
            (r.ticker, r.market_cap) = (t.into(), cap);
            analyze(&r, SP500)
        };
        vec![mk("SMALL", 10e9), mk("BIG", 300e9), mk("MID", 50e9)]
    }

    #[test]
    fn build_orders_by_cap_attaches_peers_and_describes_the_catalog() {
        let p = build(companies(), 2);
        assert_eq!(p.companies.iter().map(|c| c.ticker.as_str()).collect::<Vec<_>>(), ["BIG", "MID", "SMALL"]);
        assert!(p.companies.iter().all(|c| c.categories.last().unwrap().id == "peers"));
        assert_eq!((p.universes[0].count, p.sections.len(), p.sections[6].id), (3, 7, "peers"));
        assert!(!p.metrics.is_empty() && !p.glossary.is_empty());
        let (h, rows) = p.summary();
        assert_eq!(h[0], "Universo");
        assert_eq!(rows[0][..2], ["S&P 500".to_string(), "3".to_string()]);
        let counted: usize = rows[0][2..].iter().map(|n| n.parse::<usize>().unwrap()).sum();
        assert_eq!(counted, 3);
        assert!(build(vec![], 3).universes.is_empty());
    }

    #[test]
    fn json_flattens_sections_and_omits_empty_fields() {
        let mut p = build(companies(), 1);
        let v = serde_json::to_value(&p).unwrap();
        assert!(v.get("missing").is_none());
        assert_eq!(v["sections"][0]["id"], "prof");
        assert_eq!(v["sections"][0]["labels"][2], "Alerta");
        assert!(v["sections"][0].get("intro").is_none() && v["sections"][6].get("intro").is_some());
        let c = &v["companies"][0];
        assert!(c.get("bank").is_none() && c["price"].is_number() && c.get("peer_vals").is_none());
        let m = &c["categories"][0]["metrics"][0];
        assert_eq!((m["id"].as_str(), m["l"].as_str()), (Some("net_margin"), Some("good")));
        assert!(m.get("lb").is_none() && m.get("s").is_none());
        p.missing.insert("sp500".into(), vec!["X".into()]);
        assert_eq!(serde_json::to_value(&p).unwrap()["missing"]["sp500"][0], "X");
    }

    #[test]
    fn ptr_rounds_to_six_decimals_and_drops_non_finite() {
        assert_eq!(ptr(1.23456789), Some(1.234568));
        assert_eq!((ptr(NAN), ptr(f64::INFINITY)), (None, None));
        assert!(isnan(f64::NEG_INFINITY) && !isnan(0.0));
    }

    #[test]
    fn write_replaces_the_file_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/evaluator.json");
        let p = build(companies(), 1);
        write(path.to_str().unwrap(), &p).unwrap();
        write(path.to_str().unwrap(), &p).unwrap();
        let back: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(back["companies"].as_array().unwrap().len(), 3);
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }
}
