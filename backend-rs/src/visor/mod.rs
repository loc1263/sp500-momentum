// Visor: tabla de rendimientos, riesgo y comparación contra SPY de las acciones grandes (mega y super large cap) y de los ETFs de mayor
// AUM de EE. UU.: rendimientos de 1 a 12 meses y de 1 a 5 años, Sharpe, beta, drawdown, distancia al máximo de 52 semanas, precio
// contra la media de 200 ruedas y dividend yield.
//
// Es una sección aparte: arma su propio universo con el screener de Yahoo y escribe su propio JSON para el sitio. No usa los scores ni
// las tablas de los otros modelos.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

mod metrics;
mod table;
mod universe;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

use anyhow::Result;
use chrono::{Datelike, Duration, Local};
use rohoo::{as_string, parallel_map, Client, InfoOptions};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use metrics::*;
pub use table::*;
pub use universe::*;

use crate::config::Config;
use crate::pricecache::Cache;
use crate::{company, dateutil, db, errs, jsonio, repo};

pub const REF_TICKER: &str = "SPY";
const HISTORY_YEARS: i64 = 6;
pub const NO_CATEGORY: &str = "Sin categoría";

#[derive(Debug, Serialize, Deserialize)]
pub struct Payload {
    pub generated_at: String,
    pub date: String,
    #[serde(rename = "ref")]
    pub reference: String,
    pub ref_ytd: f64,
    pub rf: f64,
    pub sections: Vec<Section>,
}

#[derive(Clone)]
struct Fetched {
    series: Series,
    divs: BTreeMap<String, f64>,
    sector: String,
    category: String,
}

#[derive(Default)]
struct Stocks {
    loaded: bool,
    cap_min: f64,
    statics: HashMap<String, Static>,
    order: Vec<String>,
}

/// Reparte entre las secciones del Visor lo que ya se bajó de Yahoo en la corrida: el screener de acciones, el Info de cada empresa y
/// el historial de cada instrumento. Las acciones grandes están en «Acciones» y en «Más de 50 años»: se piden una vez.
struct Session<'a> {
    y: &'a Client,
    cfg: &'a Config,
    pc: Cache,
    infos: Mutex<HashMap<String, Map<String, Value>>>,
    charts: Mutex<HashMap<String, Fetched>>,
    /// Categorías de ETFs que etfq ya guardó en SQLite (vigentes según su TTL): no hace falta pedir su Info.
    cats: HashMap<String, String>,
    /// Sectores que ya están en el caché de datos de empresas: evitan pedir el Info de cada acción.
    sectors: HashMap<String, String>,
    stocks: tokio::sync::Mutex<Stocks>,
}

impl<'a> Session<'a> {
    fn new(cfg: &'a Config, y: &'a Client) -> Self {
        let mut s = Session {
            y,
            cfg,
            pc: Cache::new(cfg, y.clone()),
            infos: Mutex::default(),
            charts: Mutex::default(),
            cats: HashMap::new(),
            sectors: HashMap::new(),
            stocks: tokio::sync::Mutex::default(),
        };
        s.load_caches();
        s
    }

    /// Lee de SQLite lo que otros comandos ya bajaron y sigue vigente: las categorías de ETFs de etfq y los sectores de las empresas del
    /// S&P 500 (quant y evaluador). Sin base o sin tablas quedan vacíos y el Visor pide el Info a Yahoo.
    fn load_caches(&mut self) {
        let d = match db::open(Path::new(&self.cfg.data.db_path)) {
            Ok(d) => d,
            Err(e) => {
                log::debug!("Visor: sin cachés de SQLite: {e}");
                return;
            }
        };
        self.sectors = company::sectors(&d, self.cfg.quant.fundamentals_ttl_days);
        match repo::etfq_categories(&d) {
            Err(e) => log::debug!("Visor: sin caché de categorías de etfq: {e}"),
            Ok(saved) => {
                let oldest = dateutil::today() - Duration::days(self.cfg.etfq.category_ttl_days);
                self.cats = saved.into_iter().filter(|(_, (_, f))| dateutil::parse(f).is_some_and(|d| d >= oldest)).map(|(t, (c, _))| (t, c)).collect();
            }
        }
    }

    /// Deja en SQLite las categorías que el Visor bajó, para que etfq no las pida de nuevo.
    fn save_categories(&self, cats: &HashMap<String, String>) {
        if cats.is_empty() {
            return;
        }
        let res = db::open(Path::new(&self.cfg.data.db_path)).and_then(|mut d| repo::save_etfq_categories(&mut d, cats));
        if let Err(e) = res {
            log::debug!("Visor: no se pudieron guardar las categorías: {e}");
        }
    }

    async fn info(&self, ticker: &str) -> rohoo::Result<Map<String, Value>> {
        if let Some(i) = self.infos.lock().expect("infos").get(ticker) {
            return Ok(i.clone());
        }
        let i = self.y.info(ticker, &InfoOptions::default()).await?;
        self.infos.lock().expect("infos").insert(ticker.to_string(), i.clone());
        Ok(i)
    }

    async fn fetch(&self, ticker: &str) -> Result<Fetched, String> {
        if let Some(f) = self.charts.lock().expect("charts").get(ticker) {
            return Ok(f.clone());
        }
        let ch = self.pc.get(ticker, HISTORY_YEARS).await.map_err(|e| e.to_string())?;
        if ch.adj.len() < 2 {
            return Err("sin historial".into());
        }
        let mut f = Fetched { series: Series { dates: ch.dates, close: ch.adj }, divs: ch.divs, sector: String::new(), category: String::new() };
        if let Some(c) = self.cats.get(ticker) {
            f.category = c.clone();
        } else if let Some(s) = self.sectors.get(ticker) {
            f.sector = s.clone();
        } else {
            match self.info(ticker).await {
                Ok(info) => {
                    f.sector = info.get("sector").map(as_string).unwrap_or_default().trim().to_string();
                    f.category = info.get("category").map(as_string).unwrap_or_default().trim().to_string();
                }
                Err(e) => log::debug!("Visor: sin sector ni categoría para {ticker}: {e}"),
            }
        }
        self.charts.lock().expect("charts").insert(ticker.to_string(), f.clone());
        Ok(f)
    }

    /// Tickers cuyo historial todavía no se bajó en esta corrida.
    fn pending(&self, tickers: &[String]) -> usize {
        let c = self.charts.lock().expect("charts");
        tickers.iter().filter(|t| !c.contains_key(*t)).count()
    }

    /// Acciones con capitalización mayor a `cap_min`. El screener se consulta una sola vez, con la menor capitalización que piden las
    /// secciones, y de ahí se filtra para cada una.
    async fn stock_universe(&self, cap_min: f64) -> Result<(HashMap<String, Static>, Vec<String>)> {
        let mut st = self.stocks.lock().await;
        if !st.loaded {
            let v = &self.cfg.visor;
            st.cap_min = v.cap_min_billions.min(v.veteran_cap_min_billions) * 1e9;
            let (statics, order) = universe::stock_universe(self.y, st.cap_min).await?;
            (st.statics, st.order, st.loaded) = (statics, order, true);
        }
        if cap_min <= st.cap_min {
            return Ok((st.statics.clone(), st.order.clone()));
        }
        let order: Vec<String> = st.order.iter().filter(|t| st.statics[*t].market_cap.is_some_and(|c| c > cap_min)).cloned().collect();
        Ok((order.iter().map(|t| (t.clone(), st.statics[t].clone())).collect(), order))
    }

    async fn universe(&self, p: &Profile) -> Result<(HashMap<String, Static>, Vec<String>)> {
        let v = &self.cfg.visor;
        if p.is_veteran() {
            let (statics, order) = self.stock_universe(v.veteran_cap_min_billions * 1e9).await?;
            return Ok(veteran_universe(
                statics,
                order,
                |t| async move { self.info(&t).await },
                v.veteran_years as i32,
                self.cfg.data.shares_workers as usize,
                &v.veteran_cache,
                dateutil::today(),
            )
            .await);
        }
        if !p.is_etf() {
            return self.stock_universe(v.cap_min_billions * 1e9).await;
        }
        let (mut statics, order) = if v.etf_top > 0 { etf_universe(self.y, v.etf_top as usize, v.etf_aum_min_millions * 1e6).await? } else { (HashMap::new(), vec![]) };
        let explicit = explicit_tickers(&v.tickers);
        let missing: Vec<String> = explicit.iter().filter(|t| !statics.contains_key(*t)).cloned().collect();
        if !missing.is_empty() {
            let (extra, err) = quote_statics(self.y, &missing).await;
            if let Some(e) = err {
                log::warn!("{}", errs::VIS_NO_DATA.msg(format!("No se pudieron cotizar los ETFs pedidos {missing:?}: {e}")));
            }
            statics.extend(extra);
        }
        let mut seen = HashSet::new();
        let out: Vec<String> = explicit.into_iter().chain(order).filter(|t| statics.contains_key(t) && seen.insert(t.clone())).collect();
        Ok((statics, out))
    }

    async fn section(&self, p: &Profile, r: &Ref, spy: &Returns) -> Result<Section> {
        let cfg = self.cfg;
        let (statics, tickers) = self.universe(p).await?;
        if tickers.is_empty() {
            return Err(errs::VIS_NO_UNIVERSE.error(format!("{}: el screener no devolvió instrumentos", p.label)));
        }
        log::info!("Visor: {}: {} instrumentos ({} por consultar a Yahoo; el resto ya se bajó en otra sección de esta ejecución)...", p.label, tickers.len(), self.pending(&tickers));
        let res = parallel_map(tickers.clone(), cfg.data.shares_workers as usize, |t| async move { self.fetch(&t).await }).await;
        self.pc.log_summary(&format!("Visor: {}", p.label));
        let explicit: HashSet<String> = if p.is_etf() { explicit_tickers(&cfg.visor.tickers).into_iter().collect() } else { HashSet::new() };
        let (mut ins, mut missing, mut new_cats) = (Vec::new(), BTreeSet::new(), HashMap::new());
        for (t, r) in tickers.iter().zip(res) {
            let f = match r {
                Ok(f) => f,
                Err(e) => {
                    log::debug!("Visor: sin historial para {t}: {e}");
                    missing.insert(t.clone());
                    continue;
                }
            };
            let Some(m) = compute(&f.series, &f.divs, spy) else {
                missing.insert(t.clone());
                continue;
            };
            if p.is_etf() && !self.cats.contains_key(t) && !f.category.is_empty() {
                new_cats.insert(t.clone(), f.category.clone());
            }
            let stat = statics.get(t).cloned().unwrap_or_default();
            let mut inst = Instrument { ticker: t.clone(), stat, m, sector: f.sector, category: f.category, leveraged: false };
            if p.is_etf() {
                if inst.category.is_empty() {
                    inst.category = NO_CATEGORY.into();
                }
                inst.leveraged = is_leveraged(&inst.stat.name, &inst.category);
            }
            ins.push(inst);
        }
        self.save_categories(&new_cats);
        if !missing.is_empty() {
            log::warn!("{}", errs::VIS_NO_DATA.msg(format!("{}: sin historial para {} de {} instrumentos: {missing:?}", p.label, missing.len(), tickers.len())));
        }
        if (ins.len() as f64) < cfg.visor.min_coverage * tickers.len() as f64 {
            return Err(errs::VIS_TOO_FEW.error(format!("{}: solo {} de {} instrumentos tienen datos (mínimo {:.0}%)", p.label, ins.len(), tickers.len(), cfg.visor.min_coverage * 100.0)));
        }
        Ok(build(p, &ins, r, &cfg.visor, &explicit))
    }
}

pub async fn run(cfg: &Config, y: Client) -> Result<Payload> {
    let sess = Session::new(cfg, &y);
    let spy_chart = sess.pc.get(REF_TICKER, HISTORY_YEARS).await.map_err(|e| errs::VIS_NO_REF.error(e.to_string()))?;
    let spy = Series { dates: spy_chart.dates, close: spy_chart.adj };
    let spy_ytd = ytd(&spy).ok_or_else(|| errs::VIS_NO_REF.error(format!("el historial de {REF_TICKER} no llega al año anterior")))?;
    let now = Local::now();
    let mut reference = Ref { last_year: now.year() - 1, ytd: spy_ytd, rets: BTreeMap::new() };
    for yr in REL_YEARS {
        reference.rets.insert(yr, period_return(&spy.close, TRADING_DAYS * yr));
    }
    let spy_ret = returns_of(&spy, TRADING_DAYS * 3);
    let mut p = Payload {
        generated_at: now.format("%Y-%m-%dT%H:%M:%S").to_string(),
        date: now.format("%Y-%m-%d").to_string(),
        reference: REF_TICKER.into(),
        ref_ytd: reference.ytd,
        rf: cfg.visor.rf,
        sections: vec![],
    };
    for prof in &PROFILES {
        p.sections.push(sess.section(prof, &reference, &spy_ret).await?);
    }
    jsonio::write_atomic(Path::new(&cfg.visor.output), &serde_json::to_string(&p)?)?;
    log::info!("Visor: {} guardado en {}", p.summary(), cfg.visor.output);
    Ok(p)
}

impl Payload {
    pub fn summary(&self) -> String {
        self.sections.iter().map(|s| format!("{}: {}", s.label, s.rows.len())).collect::<Vec<_>>().join(", ")
    }

    /// Encabezados y filas con la cantidad de filas de cada sección.
    pub fn table(&self) -> (Vec<String>, Vec<Vec<String>>) {
        (vec!["Sección".into(), "Filas".into()], self.sections.iter().map(|s| vec![s.label.clone(), s.rows.len().to_string()]).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_json_names_the_reference_ticker_as_ref() {
        let p = Payload { generated_at: "t".into(), date: "d".into(), reference: "SPY".into(), ref_ytd: 5.0, rf: 3.0, sections: vec![] };
        let v: Value = serde_json::to_value(&p).unwrap();
        assert_eq!(v["ref"], "SPY");
        assert!(v.get("reference").is_none());
        assert_eq!(p.summary(), "");
        assert_eq!(p.table().0, ["Sección", "Filas"]);
    }
}
