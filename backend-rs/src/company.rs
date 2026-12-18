// Datos fundamentales crudos de cada empresa (Info y series de tiempo de los estados financieros): se bajan una sola vez de Yahoo y se
// guardan en SQLite. El modelo por score y el evaluador leen del mismo caché en lugar de pedir cada uno lo suyo.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeSet, HashMap};

use anyhow::Result;
use rohoo::{as_f64, parallel_map, Client, InfoOptions};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{dateutil, db, errs, repo};

/// Datos crudos de una empresa: `info` (con dividendYield en %) y la respuesta de las series de tiempo (`Null` si no vino).
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub info: Map<String, Value>,
    pub ts: Value,
}

/// Series de tiempo que se piden: la unión de lo que necesitan el modelo por score y el evaluador.
pub const TYPES: &[&str] = &[
    "annualTotalRevenue", "annualNetIncome", "annualFreeCashFlow", "annualOperatingIncome", "annualTotalDebt",
    "quarterlyTotalRevenue", "quarterlyOperatingIncome", "quarterlyInterestExpense", "quarterlyStockholdersEquity",
    "trailingOperatingCashFlow", "trailingFreeCashFlow", "trailingCapitalExpenditure", "trailingEBITDA", "trailingEBIT",
    "quarterlyInvestedCapital", "quarterlyTaxRateForCalcs", "annualDilutedEPS", "annualGrossProfit",
    // Estado de resultados y flujo de caja anuales (gráficos de flujos de la ficha de empresa)
    "annualCostOfRevenue", "annualResearchAndDevelopment", "annualSellingGeneralAndAdministration", "annualPretaxIncome",
    "annualTaxProvision", "annualTotalOperatingIncomeAsReported", "annualStockBasedCompensation", "annualDepreciationAndAmortization",
    "annualOperatingCashFlow", "annualCapitalExpenditure", "annualRepurchaseOfCapitalStock", "annualCashDividendsPaid",
    "annualNetIssuancePaymentsOfDebt",
];

/// Distingue este formato del caché de la tabla `fundamentals` (que antes guardaba solo los campos del modelo por score).
const VERSION: i64 = 4;

#[derive(Serialize, Deserialize)]
struct Stored {
    v: i64,
    info: Option<Map<String, Value>>,
    #[serde(default)]
    ts: Value,
}

fn parse(js: &str) -> Option<Snapshot> {
    let s: Stored = serde_json::from_str(js).ok()?;
    (s.v == VERSION).then_some(())?;
    Some(Snapshot { info: s.info?, ts: s.ts })
}

/// Yahoo a veces omite el resumen financiero de Info (p. ej. tras un cambio de símbolo); ese resultado no se guarda.
fn has_financials(info: &Map<String, Value>) -> bool {
    ["totalRevenue", "operatingCashflow", "ebitda", "profitMargins", "totalDebt"].iter().any(|k| info.get(*k).and_then(as_f64).is_some())
}

/// Baja una empresa. Sin Info no hay snapshot; las series de tiempo son opcionales. El booleano indica si el resultado está completo
/// y conviene guardarlo.
async fn fetch(y: &Client, ticker: &str) -> rohoo::Result<(Snapshot, bool)> {
    let info = y.info(ticker, &InfoOptions::default().percent_yield()).await?;
    let ts = y.fundamentals_timeseries(ticker, TYPES).await;
    let ok = ts.is_ok() && has_financials(&info);
    Ok((Snapshot { info, ts: ts.unwrap_or(Value::Null) }, ok))
}

/// Snapshot de cada ticker: del caché si tiene menos de `ttl_days` y `use_cache`, y si no lo baja y lo guarda. Los que Yahoo no
/// contesta quedan fuera del mapa.
pub async fn ensure(d: &mut Connection, y: &Client, tickers: &[String], use_cache: bool, ttl_days: i64, workers: usize) -> Result<HashMap<String, Snapshot>> {
    let cutoff = dateutil::day(dateutil::today() - chrono::Duration::days(ttl_days));
    let cached = repo::fresh_fundamentals(d, &cutoff)?;
    let mut out = HashMap::new();
    let mut todo = Vec::new();
    for t in tickers {
        if let (true, Some(s)) = (use_cache, cached.get(t).and_then(|js| parse(js))) {
            out.insert(t.clone(), s);
        } else {
            todo.push(t.clone());
        }
    }
    log::info!("Datos financieros: {} ya disponibles, {} a descargar", out.len(), todo.len());
    let res = parallel_map(todo.clone(), workers, |t| async move { fetch(y, &t).await }).await;
    let (mut missing, mut save) = (BTreeSet::new(), HashMap::new());
    for (t, r) in todo.into_iter().zip(res) {
        match r {
            Err(e) => {
                log::debug!("Sin datos financieros para {t}: {e}");
                missing.insert(t);
            }
            Ok((s, cacheable)) => {
                if cacheable {
                    let js = serde_json::to_string(&Stored { v: VERSION, info: Some(s.info.clone()), ts: s.ts.clone() })?;
                    save.insert(t.clone(), js);
                }
                out.insert(t, s);
            }
        }
    }
    repo::save_fundamentals(d, &save, &db::today())?;
    if !missing.is_empty() {
        log::warn!("{}", errs::DAT_NO_FUNDAMENTALS.msg(format!("Sin datos financieros para {} tickers", missing.len())));
        log::debug!("Sin datos financieros: {missing:?}");
    }
    Ok(out)
}

/// Sector de las empresas vigentes en el caché (sin pedir nada a Yahoo). Sirve a quien solo necesita ese dato, como el Visor.
pub fn sectors(d: &Connection, ttl_days: i64) -> HashMap<String, String> {
    let cutoff = dateutil::day(dateutil::today() - chrono::Duration::days(ttl_days));
    let cached = match repo::fresh_fundamentals(d, &cutoff) {
        Ok(c) => c,
        Err(e) => {
            log::debug!("Sin caché de sectores: {e}");
            return HashMap::new();
        }
    };
    cached
        .into_iter()
        .filter_map(|(t, js)| {
            let v: Value = serde_json::from_str(&js).ok()?;
            (v.get("v")?.as_i64()? == VERSION).then_some(())?;
            let sector = v.get("info")?.get("sector")?.as_str()?.to_string();
            (!sector.is_empty()).then_some((t, sector))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::testdb::mem;

    #[test]
    fn stored_format_roundtrips_and_rejects_other_versions() {
        let info = serde_json::json!({"sector": "Technology", "totalRevenue": 5.0});
        let js = serde_json::to_string(&serde_json::json!({"v": 4, "info": info, "ts": {"x": 1}})).unwrap();
        let s = parse(&js).unwrap();
        assert_eq!(s.info["sector"], "Technology");
        assert!(has_financials(&s.info));
        assert!(parse("{\"v\":3,\"info\":{}}").is_none());
        assert!(parse("{\"v\":4}").is_none());
        assert!(parse("basura").is_none());
        assert!(!has_financials(&Map::new()));
    }

    #[test]
    fn sectors_reads_fresh_cache_only() {
        let mut d = mem();
        let fresh = HashMap::from([
            ("AAPL".to_string(), "{\"v\":4,\"info\":{\"sector\":\"Technology\"},\"ts\":null}".to_string()),
            ("OLD".to_string(), "{\"v\":3,\"info\":{\"sector\":\"X\"}}".to_string()),
            ("NOSEC".to_string(), "{\"v\":4,\"info\":{},\"ts\":null}".to_string()),
        ]);
        repo::save_fundamentals(&mut d, &fresh, &db::today()).unwrap();
        let s = sectors(&d, 7);
        assert_eq!(s.len(), 1);
        assert_eq!(s["AAPL"], "Technology");
    }
}
