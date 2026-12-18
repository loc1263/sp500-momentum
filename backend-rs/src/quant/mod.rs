// Modelo por score: score de momentum, de salud financiera y técnico de las acciones del S&P 500, su promedio como score final y
// Markowitz sobre las mejores. No hay backtest: es una foto de hoy.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

mod fundamentals;
mod markowitz;
mod momentum;
mod ohlcv;
mod qp;
mod series;
mod technical;

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use anyhow::Result;
use chrono::Local;
use rohoo::Client;
use serde::Serialize;

pub use fundamentals::*;
pub use markowitz::*;
pub use momentum::*;
pub use ohlcv::*;
pub use technical::*;

use crate::config::Config;
use crate::market::Downloader;
use crate::model::Prices;
use crate::repo::{self, OhlcvFrames};
use crate::{dateutil, db, errs, stats};

#[derive(Debug, Serialize)]
pub struct RankRow {
    pub rank: usize,
    pub ticker: String,
    pub name: String,
    pub sector: String,
    pub market_cap: f64,
    pub score: f64,
    pub momentum: f64,
    pub health: f64,
    pub technical: f64,
    pub groups: usize,
    pub health_groups: BTreeMap<String, f64>,
    pub technical_groups: BTreeMap<String, f64>,
    pub rsi: f64,
    pub macd_hist: f64,
    pub vs_ema50: f64,
    pub vs_ema200: f64,
    #[serde(rename = "mom_12_1")]
    pub mom_12_1: f64,
    #[serde(rename = "mom_6_1")]
    pub mom_6_1: f64,
    pub roe: f64,
    pub operating_margin: f64,
    pub debt_to_equity: f64,
    pub net_debt_ebitda: f64,
    pub current_ratio: f64,
    pub fcf_margin: f64,
    pub fcf_yield: f64,
    pub cash_conversion: f64,
    pub ocf_to_debt: f64,
    #[serde(rename = "fcf_positive_years")]
    pub fcf_positive: f64,
    pub weight: f64,
}

#[derive(Debug, Serialize)]
pub struct Settings {
    pub top_n: usize,
    pub vol_target: f64,
    pub w_max: f64,
    pub w_min: f64,
    pub w_step: f64,
    pub sector_max: f64,
    pub mu_shrink: f64,
    pub risk_free: f64,
    pub prior: f64,
    pub weights: Vec<f64>,
    pub health_weights: BTreeMap<String, f64>,
}

#[derive(Debug, Serialize)]
pub struct Excluded {
    #[serde(rename = "sin_momentum")]
    pub no_momentum: Vec<String>,
    #[serde(rename = "sin_datos_financieros")]
    pub no_fundamentals: Vec<String>,
    #[serde(rename = "sin_datos_tecnicos")]
    pub no_technical: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Coverage {
    pub universe: usize,
    pub momentum: usize,
    pub health: usize,
    pub technical: usize,
    pub ranked: usize,
    pub excluded: Excluded,
}

#[derive(Debug, Serialize)]
pub struct MarkowitzTicker {
    pub ticker: String,
    pub exp_return: f64,
    pub vol: f64,
}

#[derive(Debug, Serialize)]
pub struct MarkowitzOut {
    pub tickers: Vec<MarkowitzTicker>,
    #[serde(flatten)]
    pub frontier: Frontier,
    pub main: String,
}

#[derive(Debug, Serialize)]
pub struct Payload {
    pub as_of: String,
    pub generated_at: String,
    pub settings: Settings,
    pub coverage: Coverage,
    pub ranking: Vec<RankRow>,
    pub markowitz: MarkowitzOut,
}

pub struct ComputeInput {
    pub prices: Prices,
    pub tickers: Vec<String>,
    pub data: HashMap<String, Data>,
    pub ohlcv: OhlcvFrames,
}

struct Scored {
    ticker: String,
    row: Row,
    mom12: f64,
    mom6: f64,
    momentum: f64,
    health: Health,
    tech: TechnicalScore,
    score: f64,
}

fn column(m: &Prices, ticker: &str) -> Vec<f64> {
    m.series(ticker).unwrap_or_default()
}

pub fn compute(input: ComputeInput, cfg: &Config) -> Result<Payload> {
    let q = &cfg.quant;
    let prices = input.prices.reindex(&input.tickers).trim_empty_tail();
    let tickers = &input.tickers;
    let n = tickers.len();

    let (mom12, mom6) = momentum_returns(&prices);
    let momentum = momentum_score(&mom12, &mom6);
    let idx: HashMap<&str, usize> = tickers.iter().enumerate().map(|(i, t)| (t.as_str(), i)).collect();

    let with_data: Vec<String> = tickers.iter().filter(|t| input.data.contains_key(*t)).cloned().collect();
    let rows = health_indicators(&with_data, &input.data);
    let hw: BTreeMap<String, f64> = HEALTH_GROUPS.iter().enumerate().filter(|(i, _)| *i < q.health_weights.len()).map(|(i, g)| (g.to_string(), q.health_weights[i])).collect();
    let health = health_score(&rows, &hw.iter().map(|(k, v)| (k.clone(), *v)).collect());

    let o = &input.ohlcv;
    let mut techs: Vec<TechnicalScore> = tickers
        .iter()
        .map(|t| {
            let bars = Bars { high: column(&o.high, t), low: column(&o.low, t), close: column(&o.close, t), volume: column(&o.volume, t) };
            score_one(&compute_indicators(&bars))
        })
        .collect();
    technical_rank(&mut techs);

    let mut ranked: Vec<Scored> = Vec::new();
    for (k, r) in rows.into_iter().enumerate() {
        let i = idx[with_data[k].as_str()];
        let s = Scored { ticker: with_data[k].clone(), row: r, mom12: mom12[i], mom6: mom6[i], momentum: momentum[i], health: health[k], tech: techs[i], score: 0.0 };
        if s.momentum.is_nan() || s.health.health.is_nan() || s.tech.technical.is_nan() {
            continue;
        }
        ranked.push(s);
    }
    if ranked.len() < q.top_n as usize {
        return Err(errs::QNT_NO_SIGNAL.error(format!("Solo {} acciones tienen los tres scores.", ranked.len())));
    }
    let weights = &q.weights;
    let wsum = stats::sum(weights);
    for s in &mut ranked {
        s.score = (s.momentum * weights[0] + s.health.health * weights[1] + s.tech.technical * weights[2]) / wsum;
    }
    ranked.sort_by(|a, b| if a.score != b.score { b.score.total_cmp(&a.score) } else { b.momentum.total_cmp(&a.momentum) });
    let n_mom = momentum.iter().filter(|v| !v.is_nan()).count();
    let n_health = health.iter().filter(|h| !h.health.is_nan()).count();
    let n_tech = techs.iter().filter(|t| !t.technical.is_nan()).count();
    log::info!(
        "Acciones: {n} en el índice, {n_mom} con momentum, {n_health} con datos financieros, {n_tech} con datos técnicos, {} en el ranking final",
        ranked.len()
    );

    let top_n = q.top_n as usize;
    let top: Vec<String> = ranked[..top_n].iter().map(|s| s.ticker.clone()).collect();
    let sectors: Vec<String> = ranked[..top_n].iter().map(|s| s.row.sector.clone()).collect();
    let prior = q.risk_free + q.equity_premium;
    let (mu, sigma) = inputs(&prices.select(&top), q.mu_shrink, prior);
    let frontier = optimize_min(&top, &mu, &sigma, q.vol_target, q.w_max, q.risk_free, Some(&sectors), q.sector_max, q.w_min, q.w_step).map_err(anyhow::Error::msg)?;
    let weight: HashMap<&str, f64> = frontier.portfolios[0].weights.iter().map(|w| (w.ticker.as_str(), w.weight)).collect();
    let main = frontier.portfolios[0].key.clone();

    let coverage = coverage(tickers, &momentum, &health, &with_data, &techs, ranked.len());
    let mut ranking = Vec::with_capacity(ranked.len());
    for (rank, s) in ranked.iter().enumerate() {
        let v = |k: &str| s.row.get(k);
        ranking.push(RankRow {
            rank: rank + 1,
            ticker: s.ticker.clone(),
            name: s.row.name.clone(),
            sector: s.row.sector.clone(),
            market_cap: s.row.market_cap,
            score: s.score,
            momentum: s.momentum,
            health: s.health.health,
            technical: s.tech.technical,
            groups: s.health.measure,
            health_groups: HEALTH_GROUPS.iter().enumerate().map(|(g, name)| (name.to_string(), s.health.groups[g])).collect(),
            technical_groups: TECHNICAL_GROUPS.iter().enumerate().map(|(g, name)| (name.to_string(), s.tech.groups[g])).collect(),
            rsi: s.tech.rsi,
            macd_hist: s.tech.macd_hist,
            vs_ema50: s.tech.vs_ema50,
            vs_ema200: s.tech.vs_ema200,
            mom_12_1: s.mom12,
            mom_6_1: s.mom6,
            roe: v("roe"),
            operating_margin: v("operating_margin"),
            debt_to_equity: v("debt_to_equity"),
            net_debt_ebitda: v("net_debt_ebitda"),
            current_ratio: v("current_ratio"),
            fcf_margin: v("fcf_margin"),
            fcf_yield: v("fcf_yield"),
            cash_conversion: v("cash_conversion"),
            ocf_to_debt: v("ocf_to_debt"),
            fcf_positive: v("fcf_positive_years"),
            weight: if rank < top_n { weight.get(s.ticker.as_str()).copied().unwrap_or(0.0) } else { 0.0 },
        });
    }
    let mk_tickers = top.iter().enumerate().map(|(i, t)| MarkowitzTicker { ticker: t.clone(), exp_return: mu[i], vol: sigma[i][i].sqrt() }).collect();
    Ok(Payload {
        as_of: dateutil::day(prices.dates[prices.rows() - 1]),
        generated_at: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        settings: Settings {
            top_n,
            vol_target: q.vol_target,
            w_max: q.w_max,
            w_min: q.w_min,
            w_step: q.w_step,
            sector_max: q.sector_max,
            mu_shrink: q.mu_shrink,
            risk_free: q.risk_free,
            prior,
            weights: weights.clone(),
            health_weights: hw,
        },
        coverage,
        ranking,
        markowitz: MarkowitzOut { tickers: mk_tickers, frontier, main },
    })
}

fn coverage(tickers: &[String], momentum: &[f64], health: &[Health], with_data: &[String], techs: &[TechnicalScore], ranked: usize) -> Coverage {
    let has_health: std::collections::HashSet<&str> = health.iter().zip(with_data).filter(|(h, _)| !h.health.is_nan()).map(|(_, t)| t.as_str()).collect();
    let mut c = Coverage {
        universe: tickers.len(),
        momentum: 0,
        health: has_health.len(),
        technical: 0,
        ranked,
        excluded: Excluded { no_momentum: vec![], no_fundamentals: vec![], no_technical: vec![] },
    };
    for (i, t) in tickers.iter().enumerate() {
        if momentum[i].is_nan() {
            c.excluded.no_momentum.push(t.clone());
        } else {
            c.momentum += 1;
        }
        if !has_health.contains(t.as_str()) {
            c.excluded.no_fundamentals.push(t.clone());
        }
        if techs[i].technical.is_nan() {
            c.excluded.no_technical.push(t.clone());
        } else {
            c.technical += 1;
        }
    }
    for l in [&mut c.excluded.no_momentum, &mut c.excluded.no_fundamentals, &mut c.excluded.no_technical] {
        l.sort();
    }
    c
}

pub async fn run(cfg: &Config, y: Client, use_cache: bool) -> Result<Payload> {
    let mut d = db::open(Path::new(&cfg.data.db_path))?;
    let dl = Downloader { y: y.clone(), workers: cfg.data.shares_workers as usize };
    let md = dl.refresh_recent(&mut d, cfg, use_cache, dateutil::today(), 450, DAY_YEAR + 1).await?;
    let mut tickers = md.constituents.current.clone();
    tickers.sort();
    let data = ensure_fundamentals(&mut d, &y, &tickers, use_cache, cfg.quant.fundamentals_ttl_days, cfg.data.shares_workers as usize).await?;
    ensure_ohlcv(&dl, &mut d, &tickers, cfg.data.batch_size as usize).await?;
    let ohlcv = repo::load_ohlcv(&d)?;
    let payload = compute(ComputeInput { prices: md.prices, tickers, data, ohlcv }, cfg)?;
    repo::save_latest_quant(&mut d, &payload.generated_at, &payload.as_of, &serde_json::to_string(&payload)?)?;
    log::info!("Modelo por score guardado en SQLite (tabla quant_runs)");
    Ok(payload)
}

impl Payload {
    /// Título y tabla con las mejores acciones del ranking.
    pub fn summary(&self) -> (String, Vec<String>, Vec<Vec<String>>) {
        let title = format!("Ranking al {} ({} acciones). Las mejores:", self.as_of, self.coverage.ranked);
        let headers = ["#", "Ticker", "Score", "Momentum", "Salud", "Técnico"].iter().map(|s| s.to_string()).collect();
        let rows = self.ranking.iter().take(self.settings.top_n).map(|r| vec![r.rank.to_string(), r.ticker.clone(), format!("{:.1}", r.score), format!("{:.1}", r.momentum), format!("{:.1}", r.health), format!("{:.1}", r.technical)]).collect();
        (title, headers, rows)
    }
}

#[cfg(test)]
mod reference;
