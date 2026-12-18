// Score de momentum ajustado por riesgo de un ETF (lo usa «ETFs por gestora»).
//
// Para cada ETF y cada plazo se calcula el retorno del plazo dividido por la volatilidad del plazo (anualizada y llevada a la escala
// del plazo): cuánto subió por cada unidad de riesgo que corrió. El score es el promedio de esos cocientes.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, HashMap};

use crate::model::Prices;
use crate::stats;

pub const TRADING_DAYS_YEAR: f64 = 252.0;
pub const SMA_DAYS: usize = 200;

#[derive(Debug, Clone)]
pub struct Score {
    pub ticker: String,
    pub rank: usize,
    pub score: f64,
    pub returns: BTreeMap<i64, f64>,
    pub vol: f64,
    pub max_dd: f64,
    pub sma_dist: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Scores {
    pub rows: Vec<Score>,
    pub risk_free: String,
    pub cash_like: Vec<String>,
}

struct Row {
    ticker: String,
    rets: BTreeMap<i64, f64>,
    ratios: Vec<f64>,
    vol: f64,
    max_dd: f64,
    sma_d: f64,
}

/// Score de cada ETF con historia completa; devuelve también el motivo de exclusión de los que no entran.
pub fn score_etfs(prices: &Prices, horizons: &[i64], trading_days_per_month: i64, risk_free: &str, min_vol: f64) -> (Scores, HashMap<String, String>) {
    let mut hs = horizons.to_vec();
    hs.sort();
    let longest = (hs[hs.len() - 1] * trading_days_per_month) as usize;
    let window = prices.tail(longest + 1);
    let mut excluded = HashMap::new();
    if window.rows() < longest + 1 {
        for t in &prices.tickers {
            excluded.insert(t.clone(), format!("solo hay {} ruedas, se necesitan {}", window.rows(), longest + 1));
        }
        return (Scores::default(), excluded);
    }
    let mut keep = Vec::new();
    for (j, t) in window.tickers.iter().enumerate() {
        if (0..window.rows()).any(|i| window.at(i, j).is_nan()) {
            excluded.insert(t.clone(), "huecos o historia menor al plazo más largo".to_string());
        } else {
            keep.push(t.clone());
        }
    }
    let window = window.select(&keep);
    let risk_free = if window.has(risk_free) { risk_free } else { "" };

    let n = window.rows();
    let mut rows: Vec<Row> = window
        .tickers
        .iter()
        .map(|t| {
            let series = window.series(t).expect("columna");
            let vol = stats::std(&stats::pct_change(&series)) * TRADING_DAYS_YEAR.sqrt();
            let (mut peak, mut dd) = (series[0], 0.0f64);
            for p in &series {
                peak = peak.max(*p);
                dd = dd.min(p / peak - 1.0);
            }
            let sma_d = series[n - 1] / stats::mean(&series[n.saturating_sub(SMA_DAYS)..]) - 1.0;
            Row { ticker: t.clone(), rets: BTreeMap::new(), ratios: vec![], vol, max_dd: dd, sma_d }
        })
        .collect();
    for h in &hs {
        let w = window.tail((*h * trading_days_per_month) as usize + 1);
        let rets: Vec<f64> = window
            .tickers
            .iter()
            .map(|t| {
                let s = w.series(t).expect("columna");
                s[s.len() - 1] / s[0] - 1.0
            })
            .collect();
        for (j, r) in rows.iter_mut().enumerate() {
            r.rets.insert(*h, rets[j]);
        }
        let rf = if risk_free.is_empty() { 0.0 } else { rets[window.col(risk_free).expect("columna")] };
        for (j, t) in window.tickers.iter().enumerate() {
            let vol = stats::std(&stats::pct_change(&w.series(t).expect("columna"))) * TRADING_DAYS_YEAR.sqrt();
            let scaled = vol * (*h as f64 / 12.0).sqrt();
            rows[j].ratios.push(if scaled > 0.0 { (rets[j] - rf) / scaled } else { f64::NAN });
        }
    }

    let (mut ranked, mut cash_like) = (Vec::new(), Vec::new());
    for r in rows {
        let score = stats::mean(&r.ratios);
        if score.is_nan() {
            excluded.insert(r.ticker, "volatilidad nula".to_string());
        } else if r.vol < min_vol {
            cash_like.push(r.ticker);
        } else {
            ranked.push(Score { ticker: r.ticker, rank: 0, score, returns: r.rets, vol: r.vol, max_dd: r.max_dd, sma_dist: r.sma_d });
        }
    }
    ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
    for (i, r) in ranked.iter_mut().enumerate() {
        r.rank = i + 1;
    }
    cash_like.sort();
    (Scores { rows: ranked, risk_free: risk_free.to_string(), cash_like }, excluded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testutil::bdays_n;

    fn prices(series: &[(&str, Vec<f64>)]) -> Prices {
        let n = series[0].1.len();
        let mut p = Prices::new(bdays_n(crate::dateutil::must_parse("2024-01-02"), n), series.iter().map(|(t, _)| t.to_string()).collect());
        for (j, (_, s)) in series.iter().enumerate() {
            for (i, v) in s.iter().enumerate() {
                p.set(i, j, *v);
            }
        }
        p
    }

    fn wiggle(base: f64, drift: f64, n: usize, amp: f64) -> Vec<f64> {
        (0..n).map(|i| base * (1.0 + drift).powi(i as i32) * (1.0 + amp * if i % 2 == 0 { 1.0 } else { -1.0 })).collect()
    }

    #[test]
    fn ranks_by_return_per_unit_of_risk_and_skips_cash_like() {
        let n = 80;
        let p = prices(&[
            ("UP", wiggle(100.0, 0.002, n, 0.004)),
            ("MID", wiggle(100.0, 0.001, n, 0.004)),
            ("CASH", (0..n).map(|i| 100.0 * 1.00001f64.powi(i as i32)).collect()),
            ("GAP", { let mut v = wiggle(100.0, 0.001, n, 0.004); v[n - 5] = f64::NAN; v }),
        ]);
        let (s, ex) = score_etfs(&p, &[1, 3], 21, "NOPE", 0.01);
        assert_eq!(s.rows.iter().map(|r| r.ticker.as_str()).collect::<Vec<_>>(), ["UP", "MID"]);
        assert_eq!(s.cash_like, ["CASH"]);
        assert_eq!(s.risk_free, "");
        assert!(ex["GAP"].contains("huecos"));
        assert_eq!(s.rows[0].rank, 1);
        assert!(s.rows[0].returns[&3] > s.rows[1].returns[&3]);
        assert!(s.rows[0].max_dd <= 0.0);
    }

    #[test]
    fn short_history_excludes_everything_and_risk_free_is_subtracted() {
        let short = prices(&[("A", wiggle(100.0, 0.001, 30, 0.004))]);
        let (s, ex) = score_etfs(&short, &[3], 21, "", 0.01);
        assert!(s.rows.is_empty() && ex["A"].starts_with("solo hay 30 ruedas"));
        let n = 80;
        let p = prices(&[("UP", wiggle(100.0, 0.002, n, 0.004)), ("RF", wiggle(100.0, 0.0005, n, 0.004))]);
        let with = score_etfs(&p, &[3], 21, "RF", 0.01).0;
        let without = score_etfs(&p, &[3], 21, "", 0.01).0;
        assert_eq!(with.risk_free, "RF");
        assert!(with.rows.iter().find(|r| r.ticker == "UP").unwrap().score < without.rows.iter().find(|r| r.ticker == "UP").unwrap().score);
    }
}
