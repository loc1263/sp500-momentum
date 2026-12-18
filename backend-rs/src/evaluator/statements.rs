// Estado de resultados y flujo de caja anuales de una empresa, base de los gráficos de flujos (Sankey) de su ficha.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use rohoo::timeseries_points;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::raw::{fiscal_year, point_on_value};
use super::{isnan, ptr, NAN};

/// Cantidad máxima de ejercicios anuales que se conservan (Yahoo entrega cuatro).
pub const STATEMENT_YEARS: usize = 4;

/// Partidas de un ejercicio anual, en la moneda de los estados financieros. Las salidas de caja (CapEx, recompras, dividendos, pago de
/// deuda) van en positivo; un dato que Yahoo no informa queda sin valor.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Statement {
    pub date: String,
    pub label: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revenue: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_of_revenue: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gross_profit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rnd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sga: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operating_income: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pretax_income: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net_income: Option<f64>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_comp: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d_and_a: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ocf: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capex: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buybacks: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dividends: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debt_payment: Option<f64>,
}

/// Hasta `STATEMENT_YEARS` ejercicios, del más reciente al más antiguo, con las fechas de ingresos anuales.
pub fn build_statements(ts: &Value) -> Vec<Statement> {
    let mut base = timeseries_points(ts, "annualTotalRevenue");
    base.truncate(STATEMENT_YEARS);
    base.iter()
        .map(|b| {
            let at = |typ: &str| point_on_value(ts, typ, &b.date);
            Statement {
                date: b.date.clone(),
                label: fiscal_year(&b.date),
                revenue: ptr(b.value),
                cost_of_revenue: ptr(abs(at("annualCostOfRevenue"))),
                gross_profit: ptr(at("annualGrossProfit")),
                rnd: ptr(abs(at("annualResearchAndDevelopment"))),
                sga: ptr(abs(at("annualSellingGeneralAndAdministration"))),
                operating_income: ptr(first_valid(&[at("annualTotalOperatingIncomeAsReported"), at("annualOperatingIncome")])),
                pretax_income: ptr(at("annualPretaxIncome")),
                net_income: ptr(at("annualNetIncome")),
                stock_comp: ptr(at("annualStockBasedCompensation")),
                d_and_a: ptr(at("annualDepreciationAndAmortization")),
                ocf: ptr(at("annualOperatingCashFlow")),
                capex: ptr(abs(at("annualCapitalExpenditure"))),
                buybacks: ptr(outflow(at("annualRepurchaseOfCapitalStock"))),
                dividends: ptr(outflow(at("annualCashDividendsPaid"))),
                debt_payment: ptr(outflow(at("annualNetIssuancePaymentsOfDebt"))),
            }
        })
        .collect()
}

fn abs(v: f64) -> f64 {
    if isnan(v) {
        NAN
    } else {
        v.abs()
    }
}

/// Salida de caja (positiva) de una partida que Yahoo informa con signo; un valor positivo es un ingreso de caja.
fn outflow(v: f64) -> f64 {
    if isnan(v) {
        NAN
    } else {
        (-v).max(0.0)
    }
}

fn first_valid(vs: &[f64]) -> f64 {
    vs.iter().copied().find(|v| !isnan(*v)).unwrap_or(NAN)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ts(series: &[(&str, &[(&str, f64)])]) -> Value {
        let result: Vec<Value> = series
            .iter()
            .map(|(typ, pts)| {
                let list: Vec<Value> = pts.iter().map(|(d, v)| json!({"asOfDate": d, "periodType": "12M", "reportedValue": {"raw": v}})).collect();
                json!({ *typ: list })
            })
            .collect();
        json!({"timeseries": {"result": result}})
    }

    #[test]
    fn statements_normalize_signs_and_skip_missing_items() {
        let data = ts(&[
            ("annualTotalRevenue", &[("2025-06-30", 100.0), ("2024-06-30", 90.0)]),
            ("annualCostOfRevenue", &[("2025-06-30", -40.0)]),
            ("annualRepurchaseOfCapitalStock", &[("2025-06-30", -12.0)]),
            ("annualCashDividendsPaid", &[("2025-06-30", 5.0)]),
            ("annualOperatingIncome", &[("2025-06-30", 30.0)]),
            ("annualTotalOperatingIncomeAsReported", &[("2025-06-30", 28.0)]),
        ]);
        let s = build_statements(&data);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].label.as_str(), s[0].revenue, s[0].cost_of_revenue), ("FY2025", Some(100.0), Some(40.0)));
        assert_eq!((s[0].buybacks, s[0].dividends, s[0].operating_income), (Some(12.0), Some(0.0), Some(28.0)));
        assert!(s[1].cost_of_revenue.is_none() && s[1].operating_income.is_none());
        let v = serde_json::to_value(&s[1]).unwrap();
        assert_eq!(v.as_object().unwrap().len(), 3);
    }

    #[test]
    fn without_revenue_there_are_no_statements_and_years_are_capped() {
        assert!(build_statements(&ts(&[("annualNetIncome", &[("2025-06-30", 1.0)])])).is_empty());
        let many: Vec<(String, f64)> = (2018..2026).map(|y| (format!("{y}-12-31"), 1.0)).collect();
        let refs: Vec<(&str, f64)> = many.iter().map(|(d, v)| (d.as_str(), *v)).collect();
        assert_eq!(build_statements(&ts(&[("annualTotalRevenue", &refs)])).len(), STATEMENT_YEARS);
    }
}
