// Fundamentales de las empresas agrupados en métricas de salud financiera.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeSet, HashMap};

use anyhow::Result;
use rohoo::{as_f64, as_string, latest_point, timeseries_points, Client};
use rusqlite::Connection;
use serde_json::{Map, Value};

use super::series::NAN;
use crate::company::{self, Snapshot};
use crate::{errs, stats};

pub const FIELDS: &[&str] = &[
    "shortName", "sector", "marketCap", "returnOnEquity", "returnOnAssets", "profitMargins", "operatingMargins", "debtToEquity", "currentRatio",
    "quickRatio", "freeCashflow", "operatingCashflow", "totalRevenue", "totalDebt", "totalCash", "ebitda", "netIncomeToCommon",
];

pub const FCF_YEARS: usize = 4;
pub const FINANCIAL_SECTOR: &str = "Financial Services";

pub const HEALTH_GROUPS: [&str; 4] = ["rentabilidad", "solvencia", "liquidez", "caja"];

/// Métricas de cada grupo y si un valor más alto es mejor.
fn group_metrics(group: &str) -> &'static [(&'static str, bool)] {
    match group {
        "rentabilidad" => &[("roe", true), ("roa", true), ("operating_margin", true), ("profit_margin", true)],
        "solvencia" => &[("debt_to_equity", false), ("net_debt_ebitda", false), ("cash_to_debt", true)],
        "liquidez" => &[("current_ratio", true), ("quick_ratio", true)],
        _ => &[("fcf_margin", true), ("ocf_margin", true), ("fcf_yield", true), ("cash_conversion", true), ("ocf_to_debt", true), ("fcf_positive_years", true)],
    }
}

const NOT_FOR_FINANCIALS: &[&str] = &[
    "debt_to_equity", "net_debt_ebitda", "cash_to_debt", "current_ratio", "quick_ratio", "fcf_margin", "ocf_margin", "fcf_yield", "cash_conversion",
    "ocf_to_debt", "fcf_positive_years",
];

#[derive(Debug, Clone, Default)]
pub struct Data {
    pub short_name: String,
    pub sector: String,
    pub num: HashMap<String, f64>,
    pub fcf_history: Vec<Option<f64>>,
}

fn finite(v: f64) -> Option<f64> {
    v.is_finite().then_some(v)
}

fn str_of(info: &Map<String, Value>, k: &str) -> String {
    info.get(k).map(as_string).unwrap_or_default()
}

/// Saca de los datos crudos de una empresa los campos que usa el score de salud. Falla si Yahoo no trae ningún dato.
pub fn data_from(s: &Snapshot) -> Result<Data, String> {
    let mut d = Data { short_name: str_of(&s.info, "shortName"), sector: str_of(&s.info, "sector"), ..Default::default() };
    let mut has_data = false;
    for k in &FIELDS[2..] {
        if let Some(v) = s.info.get(*k).and_then(as_f64).and_then(finite) {
            d.num.insert((*k).to_string(), v);
            if *k != "marketCap" {
                has_data = true;
            }
        }
    }
    if !has_data {
        has_data = fill_from_timeseries(&mut d, &s.ts);
    }
    if !has_data {
        return Err("sin datos financieros: no encontrado".into());
    }
    for p in timeseries_points(&s.ts, "annualFreeCashFlow") {
        if d.fcf_history.len() == FCF_YEARS {
            break;
        }
        d.fcf_history.push(finite(p.value));
    }
    Ok(d)
}

/// Completa los campos que se pueden derivar de los estados financieros cuando Yahoo no trae el resumen (financialData) de una
/// empresa, algo frecuente tras un cambio de símbolo. Quedan sin dato la caja, ROA y los ratios de liquidez.
fn fill_from_timeseries(d: &mut Data, ts: &Value) -> bool {
    let mut set = |k: &str, v: f64| -> bool {
        match finite(v) {
            Some(v) => {
                d.num.insert(k.to_string(), v);
                true
            }
            None => false,
        }
    };
    let latest = |typ: &str| latest_point(&timeseries_points(ts, typ)).map_or(NAN, |p| p.value);
    let ttm = |typ: &str| {
        let pts = timeseries_points(ts, typ);
        if pts.len() < 4 {
            NAN
        } else {
            pts[..4].iter().map(|p| p.value).sum()
        }
    };
    let mut filled = false;
    for (k, typ) in [
        ("ebitda", "trailingEBITDA"),
        ("operatingCashflow", "trailingOperatingCashFlow"),
        ("freeCashflow", "trailingFreeCashFlow"),
        ("totalDebt", "annualTotalDebt"),
        ("netIncomeToCommon", "annualNetIncome"),
    ] {
        filled = set(k, latest(typ)) || filled;
    }
    let revenue = ttm("quarterlyTotalRevenue");
    if revenue > 0.0 {
        filled = set("totalRevenue", revenue) || filled;
        filled = set("operatingMargins", ttm("quarterlyOperatingIncome") / revenue) || filled;
    }
    let annual = latest("annualTotalRevenue");
    if annual > 0.0 {
        filled = set("profitMargins", latest("annualNetIncome") / annual) || filled;
    }
    let equity = latest("quarterlyStockholdersEquity");
    if equity > 0.0 {
        filled = set("debtToEquity", latest("annualTotalDebt") / equity * 100.0) || filled;
    }
    filled
}

/// Datos de salud de cada ticker a partir del caché compartido de datos crudos (`company`).
pub async fn ensure_fundamentals(d: &mut Connection, y: &Client, tickers: &[String], use_cache: bool, ttl_days: i64, workers: usize) -> Result<HashMap<String, Data>> {
    let snaps = company::ensure(d, y, tickers, use_cache, ttl_days, workers).await?;
    let mut data = HashMap::new();
    let mut missing = BTreeSet::new();
    for t in tickers {
        let Some(s) = snaps.get(t) else { continue };
        match data_from(s) {
            Ok(v) => {
                data.insert(t.clone(), v);
            }
            Err(e) => {
                log::debug!("Sin datos financieros para {t}: {e}");
                missing.insert(t.clone());
            }
        }
    }
    let n = tickers.len() - data.len();
    if n > 0 {
        let list: Vec<&str> = missing.iter().map(String::as_str).collect();
        log::warn!("{}", errs::DAT_NO_FUNDAMENTALS.msg(format!("Sin datos financieros para {n} tickers (quedan fuera del score final): {}", list.join(", "))));
        log::debug!("Sin datos financieros útiles: {missing:?}");
    }
    Ok(data)
}

#[derive(Debug, Clone)]
pub struct Row {
    pub name: String,
    pub sector: String,
    pub market_cap: f64,
    pub v: HashMap<&'static str, f64>,
}

impl Row {
    pub fn get(&self, k: &str) -> f64 {
        self.v.get(k).copied().unwrap_or(NAN)
    }
}

fn num(d: &Data, k: &str) -> f64 {
    d.num.get(k).copied().unwrap_or(NAN)
}

pub fn health_indicators(tickers: &[String], data: &HashMap<String, Data>) -> Vec<Row> {
    let mut rows = Vec::with_capacity(tickers.len());
    for t in tickers {
        let Some(d) = data.get(t) else { continue };
        let revenue = {
            let r = num(d, "totalRevenue");
            if r > 0.0 {
                r
            } else {
                NAN
            }
        };
        let (debt, cash, ebitda) = (num(d, "totalDebt"), num(d, "totalCash"), num(d, "ebitda"));
        let (market_cap, income, ocf, fcf) = (num(d, "marketCap"), num(d, "netIncomeToCommon"), num(d, "operatingCashflow"), num(d, "freeCashflow"));
        let history: Vec<f64> = d.fcf_history.iter().flatten().copied().collect();
        let net_debt = if !debt.is_nan() && !cash.is_nan() { debt - cash } else { NAN };
        let net_debt_ebitda = if net_debt.is_nan() || ebitda.is_nan() {
            NAN
        } else if net_debt <= 0.0 {
            0.0
        } else if ebitda > 0.0 {
            net_debt / ebitda
        } else {
            f64::INFINITY
        };
        let mut d2e = num(d, "debtToEquity");
        if !d2e.is_nan() && !(d2e >= 0.0) {
            d2e = f64::INFINITY;
        }
        let cash_to_debt = if debt > 0.0 && !cash.is_nan() {
            cash / debt
        } else if debt == 0.0 {
            f64::INFINITY
        } else {
            NAN
        };
        let fcf_yield = if market_cap > 0.0 { fcf / market_cap } else { NAN };
        let mut cash_conversion = NAN;
        if income > 0.0 {
            cash_conversion = fcf / income;
            if !cash_conversion.is_nan() {
                cash_conversion = cash_conversion.max(-1.0).min(2.0);
            }
        }
        let ocf_to_debt = if debt > 0.0 {
            ocf / debt
        } else if debt == 0.0 && !ocf.is_nan() {
            f64::INFINITY
        } else {
            NAN
        };
        let positive = if history.len() >= 3 { history.iter().filter(|v| **v > 0.0).count() as f64 / history.len() as f64 } else { NAN };
        let name = if d.short_name.is_empty() { t.clone() } else { d.short_name.clone() };
        let sector = if d.sector.is_empty() { "n/d".to_string() } else { d.sector.clone() };
        let mut v: HashMap<&'static str, f64> = HashMap::from([
            ("roe", num(d, "returnOnEquity")),
            ("roa", num(d, "returnOnAssets")),
            ("operating_margin", num(d, "operatingMargins")),
            ("profit_margin", num(d, "profitMargins")),
            ("debt_to_equity", d2e),
            ("net_debt_ebitda", net_debt_ebitda),
            ("cash_to_debt", cash_to_debt),
            ("current_ratio", num(d, "currentRatio")),
            ("quick_ratio", num(d, "quickRatio")),
            ("fcf_margin", fcf / revenue),
            ("ocf_margin", ocf / revenue),
            ("fcf_yield", fcf_yield),
            ("cash_conversion", cash_conversion),
            ("ocf_to_debt", ocf_to_debt),
            ("fcf_positive_years", positive),
        ]);
        if d.sector == FINANCIAL_SECTOR && v["current_ratio"].is_nan() {
            for k in NOT_FOR_FINANCIALS {
                v.insert(k, NAN);
            }
        }
        rows.push(Row { name, sector, market_cap, v });
    }
    rows
}

#[derive(Debug, Clone, Copy)]
pub struct Health {
    pub groups: [f64; 4],
    pub measure: usize,
    pub health: f64,
}

/// Score de salud: percentil de cada métrica, promedio por grupo, promedio ponderado de los grupos y percentil final (0 a 100).
pub fn health_score(rows: &[Row], weights: &HashMap<String, f64>) -> Vec<Health> {
    let n = rows.len();
    let groups: Vec<Vec<f64>> = HEALTH_GROUPS
        .iter()
        .map(|name| {
            let ranks: Vec<Vec<f64>> = group_metrics(name)
                .iter()
                .map(|(m, higher)| stats::rank_pct(&rows.iter().map(|r| r.get(m)).collect::<Vec<_>>(), *higher))
                .collect();
            (0..n).map(|i| stats::mean_skip_nan(&ranks.iter().map(|r| r[i]).collect::<Vec<_>>())).collect()
        })
        .collect();
    let w: Vec<f64> = HEALTH_GROUPS.iter().map(|g| weights.get(*g).copied().unwrap_or(1.0)).collect();
    let mut out = vec![Health { groups: [NAN; 4], measure: 0, health: NAN }; n];
    let mut average = vec![NAN; n];
    for i in 0..n {
        let (mut num, mut den, mut count) = (0.0, 0.0, 0);
        for g in 0..4 {
            let v = groups[g][i];
            out[i].groups[g] = v * 100.0;
            if !v.is_nan() {
                num += v * w[g];
                den += w[g];
                count += 1;
            }
        }
        out[i].measure = count;
        if den != 0.0 {
            average[i] = num / den;
        }
    }
    for (i, r) in stats::rank_pct(&average, true).into_iter().enumerate() {
        out[i].health = r * 100.0;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn snap(info: Value, ts: Value) -> Snapshot {
        Snapshot { info: info.as_object().unwrap().clone(), ts }
    }

    fn ts_points(typ: &str, vals: &[(&str, f64)]) -> Value {
        let pts: Vec<Value> = vals.iter().map(|(d, v)| json!({"asOfDate": d, "periodType": "12M", "currencyCode": "USD", "reportedValue": {"raw": v}})).collect();
        json!({"timeseries": {"result": [{"meta": {"type": [typ]}, typ: pts}]}})
    }

    #[test]
    fn data_comes_from_info_and_fails_without_any_financials() {
        let s = snap(json!({"shortName": "Acme", "sector": "Technology", "marketCap": 1e9, "returnOnEquity": 0.2, "totalRevenue": "5e8"}), Value::Null);
        let d = data_from(&s).unwrap();
        assert_eq!((d.short_name.as_str(), d.num["returnOnEquity"], d.num["totalRevenue"]), ("Acme", 0.2, 5e8));
        assert!(data_from(&snap(json!({"marketCap": 1e9}), Value::Null)).is_err());
    }

    #[test]
    fn missing_summary_is_rebuilt_from_the_statements() {
        let mut ts = ts_points("annualFreeCashFlow", &[("2024-12-31", 10.0), ("2023-12-31", -5.0)]);
        let extra = ts_points("trailingEBITDA", &[("2024-12-31", 50.0)]);
        ts["timeseries"]["result"].as_array_mut().unwrap().extend(extra["timeseries"]["result"].as_array().unwrap().clone());
        let d = data_from(&snap(json!({"marketCap": 1e9}), ts)).unwrap();
        assert_eq!(d.num["ebitda"], 50.0);
        assert_eq!(d.fcf_history, vec![Some(10.0), Some(-5.0)]);
    }

    fn data(entries: &[(&str, f64)], sector: &str, fcf: &[f64]) -> Data {
        Data {
            short_name: String::new(),
            sector: sector.into(),
            num: entries.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
            fcf_history: fcf.iter().map(|v| Some(*v)).collect(),
        }
    }

    #[test]
    fn indicators_handle_net_cash_and_zero_debt() {
        let all = HashMap::from([
            ("A".to_string(), data(&[("totalDebt", 0.0), ("totalCash", 10.0), ("ebitda", 5.0), ("totalRevenue", 100.0), ("freeCashflow", 20.0), ("operatingCashflow", 30.0), ("netIncomeToCommon", 10.0), ("marketCap", 200.0)], "Technology", &[1.0, 2.0, -1.0])),
            ("B".to_string(), data(&[("totalDebt", 50.0), ("totalCash", 10.0), ("ebitda", -1.0), ("debtToEquity", -5.0)], "Technology", &[])),
        ]);
        let rows = health_indicators(&["A".into(), "B".into(), "Z".into()], &all);
        assert_eq!(rows.len(), 2);
        let (a, b) = (&rows[0], &rows[1]);
        assert_eq!((a.get("net_debt_ebitda"), a.get("cash_to_debt")), (0.0, f64::INFINITY));
        assert_eq!(a.get("cash_conversion"), 2.0);
        assert!((a.get("fcf_positive_years") - 2.0 / 3.0).abs() < 1e-12);
        assert_eq!((a.get("fcf_yield"), a.get("fcf_margin")), (0.1, 0.2));
        assert_eq!((b.get("net_debt_ebitda"), b.get("debt_to_equity")), (f64::INFINITY, f64::INFINITY));
        assert!(b.get("fcf_positive_years").is_nan());
        assert_eq!(b.name, "B");
        assert_eq!(b.sector, "Technology");
    }

    #[test]
    fn financials_without_current_ratio_skip_liquidity_and_cash_metrics() {
        let all = HashMap::from([("F".to_string(), data(&[("totalDebt", 5.0), ("totalCash", 1.0), ("ebitda", 1.0), ("returnOnEquity", 0.1)], FINANCIAL_SECTOR, &[]))]);
        let r = &health_indicators(&["F".into()], &all)[0];
        assert!(r.get("net_debt_ebitda").is_nan() && r.get("cash_to_debt").is_nan());
        assert_eq!(r.get("roe"), 0.1);
    }

    #[test]
    fn health_ranks_the_healthier_company_higher() {
        let mk = |roe: f64, fcf_margin: f64| Row {
            name: String::new(),
            sector: String::new(),
            market_cap: 0.0,
            v: HashMap::from([("roe", roe), ("fcf_margin", fcf_margin)]),
        };
        let rows = [mk(0.30, 0.2), mk(0.10, 0.05), mk(f64::NAN, f64::NAN)];
        let h = health_score(&rows, &HashMap::from([("caja".to_string(), 2.0)]));
        assert!(h[0].health > h[1].health);
        assert_eq!(h[0].measure, 2);
        assert_eq!(h[2].measure, 0);
        assert!(h[2].health.is_nan() && h[2].groups[0].is_nan());
    }
}
