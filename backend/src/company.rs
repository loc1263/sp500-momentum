// Datos fundamentales crudos de cada empresa (Info y series de tiempo de los estados financieros): se bajan una sola vez de Yahoo y se
// guardan en SQLite. El modelo por score y el evaluador leen del mismo caché en lugar de pedir cada uno lo suyo.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeSet, HashMap};

use anyhow::Result;
use rohoo::{as_f64, parallel_map, point_on, timeseries_points, Client, InfoOptions};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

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
    "annualResearchAndDevelopment", "annualSellingGeneralAndAdministration", "annualPretaxIncome",
    "annualTaxProvision", "annualTotalOperatingIncomeAsReported", "annualStockBasedCompensation", "annualDepreciationAndAmortization",
    "annualOperatingCashFlow", "annualCapitalExpenditure", "annualRepurchaseOfCapitalStock", "annualCashDividendsPaid",
    "annualNetIssuancePaymentsOfDebt",
];

/// Series que Yahoo dejó de entregar, con su reemplazo. El EPS anual no tiene sustituto.
const ALTERNATES: &[(&str, &str)] = &[
    ("annualTotalRevenue", "annualOperatingRevenue"),
    ("quarterlyTotalRevenue", "quarterlyOperatingRevenue"),
    ("trailingEBITDA", "trailingNormalizedEBITDA"),
    ("annualDepreciationAndAmortization", "annualReconciledDepreciation"),
];

/// Ingresos totales reconstruidos como utilidad bruta + costo de ventas: (serie de ingresos, utilidad bruta, costo).
const REVENUE_PARTS: &[(&str, &str, &str)] = &[
    ("annualTotalRevenue", "annualGrossProfit", "annualCostOfRevenue"),
    ("quarterlyTotalRevenue", "quarterlyGrossProfit", "quarterlyCostOfRevenue"),
];

/// Lo que se pide a Yahoo: `TYPES` más las series de reemplazo.
fn requested_types() -> Vec<&'static str> {
    let mut types = TYPES.to_vec();
    let extra = ALTERNATES.iter().map(|a| a.1).chain(REVENUE_PARTS.iter().flat_map(|p| [p.1, p.2]));
    for t in extra {
        if !types.contains(&t) {
            types.push(t);
        }
    }
    types
}

/// Utilidad bruta + costo de ventas en las fechas que traen ambos. Vacío si no cubre todas las de la serie `covering`.
fn revenue_from_parts(ts: &Value, gross: &str, cost: &str, covering: &str) -> Vec<Value> {
    let costs = timeseries_points(ts, cost);
    let sums: Vec<_> = timeseries_points(ts, gross)
        .into_iter()
        .filter_map(|g| point_on(&costs, &g.date).map(|c| (g.value + c.value, g)))
        .collect();
    if !timeseries_points(ts, covering).iter().all(|p| sums.iter().any(|(_, g)| g.date == p.date)) {
        return vec![];
    }
    sums.into_iter()
        .map(|(v, g)| json!({"asOfDate": g.date, "periodType": g.period_type, "currencyCode": g.currency, "reportedValue": {"raw": v}}))
        .collect()
}

fn push_series(ts: &mut Value, typ: &str, points: Value) {
    if let Some(items) = ts.pointer_mut("/timeseries/result").and_then(Value::as_array_mut) {
        items.push(json!({ typ: points }));
    }
}

/// Completa bajo el nombre original las series que llegaron vacías. Cada serie sale entera de una sola fuente, sin mezclar puntos.
fn use_alternates(info: &Map<String, Value>, ts: &mut Value) {
    for &(original, alternate) in ALTERNATES {
        // El EBITDA normalizado excluye partidas extraordinarias: no debe reemplazar al que ya trae Info.
        let keep_info = original == "trailingEBITDA" && info.get("ebitda").and_then(as_f64).is_some();
        if keep_info || !timeseries_points(ts, original).is_empty() {
            continue;
        }
        if let Some(&(_, gross, cost)) = REVENUE_PARTS.iter().find(|p| p.0 == original) {
            let sums = revenue_from_parts(ts, gross, cost, alternate);
            if !sums.is_empty() {
                push_series(ts, original, Value::Array(sums));
                continue;
            }
        }
        if timeseries_points(ts, alternate).is_empty() {
            continue;
        }
        let Some(items) = ts.pointer_mut("/timeseries/result").and_then(Value::as_array_mut) else { return };
        if let Some(points) = items.iter_mut().find_map(|i| i.as_object_mut()?.remove(alternate)) {
            push_series(ts, original, points);
        }
    }
}

/// Distingue este formato del caché de la tabla `fundamentals` (que antes guardaba solo los campos del modelo por score).
const VERSION: i64 = 6;
/// El sector se lee igual desde este formato; así el Visor no lo pierde mientras se rehace el caché.
const SECTOR_MIN_VERSION: i64 = 4;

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

/// Sin resumen financiero o sin ingresos anuales la respuesta está incompleta y se vuelve a pedir en la siguiente corrida.
fn is_complete(info: &Map<String, Value>, ts: &Value) -> bool {
    has_financials(info) && !timeseries_points(ts, "annualTotalRevenue").is_empty()
}

/// Baja una empresa. Sin Info no hay snapshot; las series de tiempo son opcionales. El booleano indica si el resultado está completo
/// y conviene guardarlo.
async fn fetch(y: &Client, ticker: &str) -> rohoo::Result<(Snapshot, bool)> {
    let info = y.info(ticker, &InfoOptions::default().percent_yield()).await?;
    let mut ts = y.fundamentals_timeseries(ticker, &requested_types()).await.unwrap_or(Value::Null);
    use_alternates(&info, &mut ts);
    let ok = is_complete(&info, &ts);
    Ok((Snapshot { info, ts }, ok))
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
            (v.get("v")?.as_i64()? >= SECTOR_MIN_VERSION).then_some(())?;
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
        let js = serde_json::to_string(&serde_json::json!({"v": VERSION, "info": info, "ts": {"x": 1}})).unwrap();
        let s = parse(&js).unwrap();
        assert_eq!(s.info["sector"], "Technology");
        assert!(has_financials(&s.info));
        assert!(parse("{\"v\":4,\"info\":{}}").is_none());
        assert!(parse("{\"v\":5}").is_none());
        assert!(parse("basura").is_none());
        assert!(!has_financials(&Map::new()));
    }

    fn series(typ: &str, date: &str, v: f64) -> Value {
        json!({ typ: [{"asOfDate": date, "reportedValue": {"raw": v}}] })
    }

    fn ts_of(items: Vec<Value>) -> Value {
        json!({"timeseries": {"result": items}})
    }

    fn values(ts: &Value, typ: &str) -> Vec<f64> {
        timeseries_points(ts, typ).iter().map(|p| p.value).collect()
    }

    #[test]
    fn alternates_only_replace_missing_series() {
        let mut ts = ts_of(vec![
            json!({"meta": {"type": ["annualTotalRevenue"]}}),
            series("annualOperatingRevenue", "2025-12-31", 10.0),
            series("trailingEBITDA", "2024-12-31", 5.0),
            series("trailingNormalizedEBITDA", "2025-12-31", 7.0),
        ]);
        use_alternates(&Map::new(), &mut ts);
        assert_eq!(values(&ts, "annualTotalRevenue"), [10.0]);
        assert_eq!(values(&ts, "trailingEBITDA"), [5.0]);
        assert!(values(&ts, "quarterlyTotalRevenue").is_empty());
        let mut null = Value::Null;
        use_alternates(&Map::new(), &mut null);
        assert!(null.is_null());
    }

    #[test]
    fn revenue_is_rebuilt_from_its_parts_only_when_they_cover_every_date() {
        let mut ts = ts_of(vec![
            series("annualOperatingRevenue", "2025-12-31", 58.0),
            series("annualGrossProfit", "2025-12-31", 40.0),
            series("annualCostOfRevenue", "2025-12-31", 6.0),
            series("quarterlyOperatingRevenue", "2025-12-31", 9.0),
            series("quarterlyGrossProfit", "2025-09-30", 4.0),
            series("quarterlyCostOfRevenue", "2025-09-30", 1.0),
        ]);
        use_alternates(&Map::new(), &mut ts);
        assert_eq!(values(&ts, "annualTotalRevenue"), [46.0]);
        assert_eq!(values(&ts, "quarterlyTotalRevenue"), [9.0]);

        let mut only_parts = ts_of(vec![series("annualGrossProfit", "2025-12-31", 3.0), series("annualCostOfRevenue", "2025-12-31", 2.0)]);
        use_alternates(&Map::new(), &mut only_parts);
        assert_eq!(values(&only_parts, "annualTotalRevenue"), [5.0]);
        assert!(requested_types().contains(&"quarterlyCostOfRevenue"));
    }

    #[test]
    fn normalized_ebitda_only_fills_a_missing_info_value() {
        let data = ts_of(vec![series("trailingNormalizedEBITDA", "2025-12-31", 7.0)]);
        let (mut with, mut without) = (data.clone(), data);
        use_alternates(json!({"ebitda": 5.0}).as_object().unwrap(), &mut with);
        use_alternates(&Map::new(), &mut without);
        assert!(values(&with, "trailingEBITDA").is_empty());
        assert_eq!(values(&without, "trailingEBITDA"), [7.0]);
    }

    #[test]
    fn a_response_without_revenue_is_not_complete() {
        let info = json!({"totalRevenue": 5.0});
        let info = info.as_object().unwrap();
        assert!(is_complete(info, &ts_of(vec![series("annualTotalRevenue", "2025-12-31", 1.0)])));
        assert!(!is_complete(info, &ts_of(vec![series("annualNetIncome", "2025-12-31", 1.0)])));
        assert!(!is_complete(info, &Value::Null));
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
