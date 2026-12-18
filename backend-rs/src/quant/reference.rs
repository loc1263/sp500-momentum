// Pruebas contra valores de referencia calculados con pandas y scikit-learn (testdata/reference.json): EWM, momentum, indicadores
// técnicos, salud financiera, insumos de Markowitz y frontera eficiente.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashMap;

use serde_json::Value;

use super::series::{ema_span, wilder, NAN};
use super::*;
use crate::dateutil;

const REFERENCE: &str = include_str!("../../testdata/reference.json");

fn reference() -> Value {
    serde_json::from_str(REFERENCE).expect("reference.json")
}

fn f(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => NAN,
        Value::String(s) if s == "Inf" => f64::INFINITY,
        Value::String(s) if s == "-Inf" => f64::NEG_INFINITY,
        Value::Null => NAN,
        v => v.as_f64().expect("número"),
    }
}

fn floats(v: &Value) -> Vec<f64> {
    v.as_array().expect("lista").iter().map(f).collect()
}

fn matrix(v: &Value) -> Vec<Vec<f64>> {
    v.as_array().expect("matriz").iter().map(floats).collect()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().expect("lista").iter().map(|s| s.as_str().expect("texto").to_string()).collect()
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    if a.is_nan() || b.is_nan() {
        a.is_nan() && b.is_nan()
    } else if a.is_infinite() || b.is_infinite() {
        a == b
    } else {
        (a - b).abs() <= tol * (1.0 + b.abs())
    }
}

fn prices(r: &Value, key: &str) -> Prices {
    let dates = strings(&r["dates"]).iter().map(|d| dateutil::must_parse(d)).collect();
    let tickers = strings(&r["tickers"]);
    let m = matrix(&r[key]);
    let mut p = Prices::new(dates, tickers);
    for (i, row) in m.iter().enumerate() {
        for (j, v) in row.iter().enumerate() {
            p.set(i, j, *v);
        }
    }
    p
}

fn col(m: &[Vec<f64>], j: usize) -> Vec<f64> {
    m.iter().map(|r| r[j]).collect()
}

fn index_of(cols: &[String], name: &str) -> usize {
    cols.iter().position(|c| c == name).unwrap_or_else(|| panic!("columna {name}"))
}

#[test]
fn ewm_matches_reference_including_nan_gaps() {
    let r = reference();
    let input = floats(&r["ewm_input"]);
    for (name, got, want) in [("span 12", ema_span(&input, 12), floats(&r["ewm_span12"])), ("wilder 14", wilder(&input, 14), floats(&r["ewm_wilder14"]))] {
        for (i, w) in want.iter().enumerate() {
            assert!(near(got[i], *w, 1e-12), "{name} posición {i}: {} esperado {w}", got[i]);
        }
    }
}

#[test]
fn momentum_matches_reference() {
    let r = reference();
    let p = prices(&r, "prices");
    let (m12, m6) = momentum_returns(&p);
    let score = momentum_score(&m12, &m6);
    let (w12, w6, ws) = (floats(&r["mom_12_1"]), floats(&r["mom_6_1"]), floats(&r["momentum"]));
    for j in 0..p.cols() {
        assert!(near(m12[j], w12[j], 1e-12) && near(m6[j], w6[j], 1e-12), "{}: {} {}", p.tickers[j], m12[j], m6[j]);
        assert!(near(score[j], ws[j], 1e-12), "{}: score {} esperado {}", p.tickers[j], score[j], ws[j]);
    }
}

fn ind_of(cols: &[String], row: &[f64]) -> TechInd {
    let g = |n: &str| row[index_of(cols, n)];
    TechInd {
        close: g("close"),
        ema20: g("ema20"),
        ema50: g("ema50"),
        ema200: g("ema200"),
        macd: g("macd"),
        macd_signal: g("macd_signal"),
        macd_hist: g("macd_hist"),
        macd_hist_3d: g("macd_hist_3d"),
        rsi: g("rsi"),
        stoch: g("stoch"),
        pct_b: g("pct_b"),
        adx: g("adx"),
        plus_di: g("plus_di"),
        minus_di: g("minus_di"),
        obv: g("obv"),
        obv_ema: g("obv_ema"),
        obv_20d: g("obv_20d"),
        mfi: g("mfi"),
        high52: g("high52"),
        low52: g("low52"),
    }
}

#[test]
fn technical_indicators_and_score_match_reference() {
    let r = reference();
    let (high, low, close, volume) = (matrix(&r["high"]), matrix(&r["low"]), matrix(&r["close"]), matrix(&r["volume"]));
    let (ind_cols, ind) = (strings(&r["ind_columns"]), matrix(&r["ind"]));
    let tickers = strings(&r["tickers"]);
    let mut scores = Vec::new();
    for (j, tk) in tickers.iter().enumerate() {
        let got = compute_indicators(&Bars { high: col(&high, j), low: col(&low, j), close: col(&close, j), volume: col(&volume, j) });
        let want = ind_of(&ind_cols, &ind[j]);
        let pairs = [
            ("close", got.close, want.close),
            ("ema20", got.ema20, want.ema20),
            ("ema50", got.ema50, want.ema50),
            ("ema200", got.ema200, want.ema200),
            ("macd", got.macd, want.macd),
            ("macd_signal", got.macd_signal, want.macd_signal),
            ("macd_hist", got.macd_hist, want.macd_hist),
            ("macd_hist_3d", got.macd_hist_3d, want.macd_hist_3d),
            ("rsi", got.rsi, want.rsi),
            ("stoch", got.stoch, want.stoch),
            ("pct_b", got.pct_b, want.pct_b),
            ("adx", got.adx, want.adx),
            ("plus_di", got.plus_di, want.plus_di),
            ("minus_di", got.minus_di, want.minus_di),
            ("obv", got.obv, want.obv),
            ("obv_ema", got.obv_ema, want.obv_ema),
            ("obv_20d", got.obv_20d, want.obv_20d),
            ("mfi", got.mfi, want.mfi),
            ("high52", got.high52, want.high52),
            ("low52", got.low52, want.low52),
        ];
        for (name, g, w) in pairs {
            assert!(near(g, w, 1e-9), "{tk} {name}: {g} esperado {w}");
        }
        scores.push(score_one(&got));
    }
    technical_rank(&mut scores);
    let (tech_cols, tech) = (strings(&r["tech_columns"]), matrix(&r["tech"]));
    for (j, tk) in tickers.iter().enumerate() {
        for (g, name) in TECHNICAL_GROUPS.iter().enumerate() {
            let w = tech[j][index_of(&tech_cols, name)];
            assert!(near(scores[j].groups[g], w, 1e-9), "{tk} grupo {name}: {} esperado {w}", scores[j].groups[g]);
        }
        let named = [("technical", scores[j].technical), ("rsi", scores[j].rsi), ("macd_hist", scores[j].macd_hist), ("vs_ema50", scores[j].vs_ema50), ("vs_ema200", scores[j].vs_ema200)];
        for (name, got) in named {
            let w = tech[j][index_of(&tech_cols, name)];
            assert!(near(got, w, 1e-9), "{tk} {name}: {got} esperado {w}");
        }
    }
}

fn fixture_data(raw: &Value) -> Data {
    let mut d = Data { short_name: raw["shortName"].as_str().unwrap_or("").into(), sector: raw["sector"].as_str().unwrap_or("").into(), ..Default::default() };
    for k in &FIELDS[2..] {
        if let Some(v) = raw.get(*k).and_then(Value::as_f64).filter(|v| !v.is_infinite()) {
            d.num.insert((*k).to_string(), v);
        }
    }
    if let Some(h) = raw.get("fcf_history").and_then(Value::as_array) {
        d.fcf_history = h.iter().map(Value::as_f64).collect();
    }
    d
}

#[test]
fn health_matches_reference() {
    let r = reference();
    let data: HashMap<String, Data> = r["fund_data"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), fixture_data(v))).collect();
    let tickers = strings(&r["fund_tickers"]);
    let rows = health_indicators(&tickers, &data);
    assert_eq!(rows.len(), tickers.len());
    let (cols, metrics) = (strings(&r["fund_metric_columns"]), matrix(&r["fund_metrics"]));
    for (i, tk) in tickers.iter().enumerate() {
        for (k, name) in cols.iter().enumerate() {
            let got = if name == "market_cap" { rows[i].market_cap } else { rows[i].get(name) };
            assert!(near(got, metrics[i][k], 1e-12), "{tk} {name}: {got} esperado {}", metrics[i][k]);
        }
    }
    let weights = HashMap::from([("rentabilidad".to_string(), 1.0), ("solvencia".to_string(), 1.0), ("liquidez".to_string(), 1.0), ("caja".to_string(), 2.0)]);
    let health = health_score(&rows, &weights);
    let (hcols, hm) = (strings(&r["health_columns"]), matrix(&r["health"]));
    for (i, tk) in tickers.iter().enumerate() {
        for (g, name) in HEALTH_GROUPS.iter().enumerate() {
            let w = hm[i][index_of(&hcols, name)];
            assert!(near(health[i].groups[g], w, 1e-9), "{tk} grupo {name}: {} esperado {w}", health[i].groups[g]);
        }
        assert_eq!(health[i].measure as f64, hm[i][index_of(&hcols, "groups")], "{tk}");
        assert!(near(health[i].health, hm[i][index_of(&hcols, "health")], 1e-9), "{tk}: {}", health[i].health);
    }
}

#[test]
fn markowitz_inputs_match_reference() {
    let r = reference();
    let p = prices(&r, "prices").select(&strings(&r["mk_tickers"])).tail(260);
    let (mu, sigma) = inputs(&p, 0.25, 0.09);
    let (wmu, wsigma) = (floats(&r["mk_mu"]), matrix(&r["mk_sigma"]));
    for i in 0..mu.len() {
        assert!(near(mu[i], wmu[i], 1e-10), "mu[{i}] = {} esperado {}", mu[i], wmu[i]);
        for j in 0..sigma[i].len() {
            assert!(near(sigma[i][j], wsigma[i][j], 1e-9), "sigma[{i}][{j}] = {} esperado {}", sigma[i][j], wsigma[i][j]);
        }
    }
}

#[test]
fn markowitz_matches_reference_frontier() {
    let r = reference();
    let tickers = strings(&r["mk_tickers"]);
    let sigma = matrix(&r["mk_sigma"]);
    for (name, c) in r["mk_cases"].as_object().unwrap() {
        let args = &c["args"];
        let sectors: Option<Vec<String>> = args["sectors"].as_array().map(|_| strings(&args["sectors"]));
        let sector_max = args["sector_max"].as_f64().filter(|v| *v != 0.0).unwrap_or(1.0);
        let got = optimize_min(
            &tickers,
            &floats(&c["mu"]),
            &sigma,
            args["vol_target"].as_f64().unwrap(),
            args["w_max"].as_f64().unwrap(),
            args["risk_free"].as_f64().unwrap(),
            sectors.as_deref(),
            sector_max,
            0.0,
            0.0,
        )
        .unwrap();
        let want = &c["result"];
        let wps = want["portfolios"].as_array().unwrap();
        assert_eq!(got.portfolios.len(), wps.len(), "{name}: carteras");
        assert!(near(got.min_vol, f(&want["min_vol"]), 1e-5), "{name}: min_vol {} esperado {}", got.min_vol, f(&want["min_vol"]));
        assert!(near(got.sector_max, f(&want["sector_max"]), 1e-9), "{name}: sector_max");
        assert_eq!(got.sector_relaxed, want["sector_relaxed"].as_bool().unwrap(), "{name}: relaxed");
        for (gp, wp) in got.portfolios.iter().zip(wps) {
            assert_eq!(gp.key, wp["key"].as_str().unwrap(), "{name}");
            assert!(near(gp.exp_return, f(&wp["exp_return"]), 2e-4), "{name} {}: retorno {} esperado {}", gp.key, gp.exp_return, f(&wp["exp_return"]));
            assert!(near(gp.vol, f(&wp["vol"]), 2e-4), "{name} {}: vol {} esperado {}", gp.key, gp.vol, f(&wp["vol"]));
            assert!(near(gp.sharpe, f(&wp["sharpe"]), 5e-4), "{name} {}: sharpe {} esperado {}", gp.key, gp.sharpe, f(&wp["sharpe"]));
            let by: HashMap<&str, f64> = gp.weights.iter().map(|w| (w.ticker.as_str(), w.weight)).collect();
            for w in wp["weights"].as_array().unwrap() {
                let t = w["ticker"].as_str().unwrap();
                let got_w = by.get(t).copied().unwrap_or(0.0);
                assert!((got_w - f(&w["weight"])).abs() <= 5e-3, "{name} {} peso de {t}: {got_w} esperado {}", gp.key, f(&w["weight"]));
            }
        }
    }
}
