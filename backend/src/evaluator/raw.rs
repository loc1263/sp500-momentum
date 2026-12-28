// Datos crudos de una empresa (series de tiempo, monedas, calificaciones) para el evaluador, a partir del caché compartido de datos de
// Yahoo (módulo `company`).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use rohoo::{as_f64, as_string, point_on, timeseries_points};
use serde_json::{Map, Value};

use super::momentum::{Benchmark, Px};
use super::statements::{build_statements, Statement};
use super::NAN;
use crate::company::Snapshot;

/// Serie de los últimos años fiscales (del más antiguo al más reciente).
#[derive(Debug, Clone, Default)]
pub struct Trend {
    pub years: Vec<String>,
    pub revenue: Vec<f64>,
    pub net_income: Vec<f64>,
    pub eps: Vec<f64>,
    pub gross_margin: Vec<f64>,
    pub fcf: Vec<f64>,
    pub op_margin: Vec<f64>,
    pub debt: Vec<f64>,
}

#[derive(Debug, Clone)]
pub struct Raw {
    pub ticker: String,
    pub name: String,
    pub sector: String,
    pub industry: String,
    pub currency: String,
    pub fin_currency: String,
    pub rating: String,

    pub price: f64,
    pub market_cap: f64,
    pub beta: f64,
    pub w52_low: f64,
    pub w52_high: f64,
    pub pe: f64,
    pub fwd_pe: f64,
    pub eps: f64,
    pub dividend: f64,
    pub rev_growth: f64,
    pub eps_growth: f64,
    pub roe: f64,
    pub target: f64,
    pub revenue: f64,
    pub net_income: f64,
    pub ocf: f64,
    pub fcf: f64,
    pub capex: f64,
    pub debt: f64,
    pub cash: f64,
    pub current_ratio: f64,
    pub debt_to_equity: f64,
    pub ebitda: f64,
    pub ebit: f64,
    pub tax_rate: f64,
    pub invested_capital: f64,
    pub gross_margin: f64,
    pub pb: f64,
    pub peg: f64,
    pub payout: f64,
    pub sma200: f64,
    pub ret3m: f64,
    pub ret6m: f64,
    pub idx_ret3m: f64,
    pub idx_ret6m: f64,
    pub q_revenue: f64,
    pub q_op_income: f64,
    pub q_interest: f64,
    pub q_equity: f64,
    pub as_of: String,
    pub trend: Trend,
    pub statements: Vec<Statement>,
}

impl Default for Raw {
    /// Todos los números en NaN: «sin dato».
    fn default() -> Self {
        Raw {
            ticker: String::new(), name: String::new(), sector: String::new(), industry: String::new(), currency: String::new(), fin_currency: String::new(),
            rating: String::new(), price: NAN, market_cap: NAN, beta: NAN, w52_low: NAN, w52_high: NAN, pe: NAN, fwd_pe: NAN, eps: NAN, dividend: NAN,
            rev_growth: NAN, eps_growth: NAN, roe: NAN, target: NAN, revenue: NAN, net_income: NAN, ocf: NAN, fcf: NAN, capex: NAN, debt: NAN, cash: NAN,
            current_ratio: NAN, debt_to_equity: NAN, ebitda: NAN, ebit: NAN, tax_rate: NAN, invested_capital: NAN, gross_margin: NAN, pb: NAN, peg: NAN,
            payout: NAN, sma200: NAN, ret3m: NAN, ret6m: NAN, idx_ret3m: NAN, idx_ret6m: NAN, q_revenue: NAN, q_op_income: NAN, q_interest: NAN, q_equity: NAN,
            as_of: String::new(), trend: Trend::default(), statements: vec![],
        }
    }
}

const FINANCIAL_SECTOR: &str = "Financial Services";

impl Raw {
    pub fn same_currency(&self) -> bool {
        self.currency.is_empty() || self.fin_currency.is_empty() || self.currency == self.fin_currency
    }

    pub fn is_bank(&self) -> bool {
        self.sector == FINANCIAL_SECTOR && super::isnan(self.current_ratio)
    }

    /// Bancos y aseguradoras: sin caja ni deuda comparables.
    pub fn without_cash_and_debt(mut self) -> Self {
        for v in [&mut self.ocf, &mut self.fcf, &mut self.capex, &mut self.debt, &mut self.cash, &mut self.debt_to_equity, &mut self.q_interest, &mut self.ebitda, &mut self.ebit, &mut self.invested_capital] {
            *v = NAN;
        }
        self.trend.fcf = vec![NAN; self.trend.fcf.len()];
        self.trend.debt = vec![NAN; self.trend.debt.len()];
        self
    }
}

pub const TREND_YEARS: usize = 5;

fn rating_of(key: &str) -> &'static str {
    match key {
        "strong_buy" => "Strong Buy",
        "buy" => "Buy",
        "hold" => "Hold",
        "underperform" | "sell" => "Sell",
        "strong_sell" => "Strong Sell",
        _ => "",
    }
}

fn num(m: &Map<String, Value>, k: &str) -> f64 {
    m.get(k).and_then(as_f64).filter(|v| !v.is_nan()).unwrap_or(NAN)
}

fn scale(v: f64, by: f64) -> f64 {
    if v.is_nan() {
        NAN
    } else {
        v * by
    }
}

fn text(m: &Map<String, Value>, k: &str) -> String {
    m.get(k).map(as_string).unwrap_or_default()
}

/// Arma los datos crudos de una empresa con sus datos fundamentales y su historial de precios de un año.
pub fn from_snapshot(ticker: &str, snap: &Snapshot, bars: &[Px], bench: &Benchmark) -> Result<Raw, String> {
    let mut r = build_raw(ticker, &snap.info, &snap.ts);
    if r.price.is_nan() && r.market_cap.is_nan() {
        return Err("sin datos de precios: no encontrado".into());
    }
    r.apply_bars(bars, bench);
    Ok(r)
}

pub fn build_raw(ticker: &str, info: &Map<String, Value>, ts: &Value) -> Raw {
    let mut r = Raw {
        ticker: ticker.into(),
        name: text(info, "longName"),
        sector: text(info, "sector"),
        industry: text(info, "industry"),
        currency: text(info, "currency"),
        fin_currency: text(info, "financialCurrency"),
        rating: rating_of(&text(info, "recommendationKey").to_lowercase()).into(),
        price: num(info, "regularMarketPrice"),
        market_cap: num(info, "marketCap"),
        beta: num(info, "beta"),
        w52_low: num(info, "fiftyTwoWeekLow"),
        w52_high: num(info, "fiftyTwoWeekHigh"),
        pe: num(info, "trailingPE"),
        fwd_pe: num(info, "forwardPE"),
        eps: num(info, "trailingEps"),
        dividend: num(info, "dividendYield"),
        rev_growth: scale(num(info, "revenueGrowth"), 100.0),
        eps_growth: scale(num(info, "earningsGrowth"), 100.0),
        roe: scale(num(info, "returnOnEquity"), 100.0),
        target: num(info, "targetMeanPrice"),
        revenue: num(info, "totalRevenue"),
        net_income: num(info, "netIncomeToCommon"),
        ocf: num(info, "operatingCashflow"),
        fcf: num(info, "freeCashflow"),
        debt: num(info, "totalDebt"),
        cash: num(info, "totalCash"),
        current_ratio: num(info, "currentRatio"),
        debt_to_equity: num(info, "debtToEquity"),
        ebitda: num(info, "ebitda"),
        gross_margin: scale(num(info, "grossMargins"), 100.0),
        pb: num(info, "priceToBook"),
        peg: num(info, "pegRatio"),
        payout: scale(num(info, "payoutRatio"), 100.0),
        ..Default::default()
    };
    if r.gross_margin == 0.0 {
        // Yahoo informa 0 en bancos y aseguradoras, que no tienen costo de ventas.
        r.gross_margin = NAN;
    }
    if r.name.is_empty() {
        r.name = text(info, "shortName");
    }
    if r.name.is_empty() {
        r.name = ticker.into();
    }
    if r.price.is_nan() {
        r.price = num(info, "currentPrice");
    }
    if ts.is_null() {
        return r;
    }
    let qrev = timeseries_points(ts, "quarterlyTotalRevenue");
    if let Some(first) = qrev.first() {
        r.as_of = first.date.clone();
        r.q_revenue = first.value;
        r.q_op_income = point_on_value(ts, "quarterlyOperatingIncome", &r.as_of);
        r.q_interest = point_on_value(ts, "quarterlyInterestExpense", &r.as_of).abs();
        r.q_equity = point_on_value(ts, "quarterlyStockholdersEquity", &r.as_of);
    }
    // info.freeCashflow de Yahoo no cuadra con los estados financieros (MSFT: 3 mil millones contra 60 reales); las series de 12 meses
    // sí, así que mandan y info queda de respaldo.
    if let Some(v) = latest(ts, "trailingOperatingCashFlow") {
        r.ocf = v;
    }
    if let Some(v) = latest(ts, "trailingFreeCashFlow") {
        r.fcf = v;
    }
    if let Some(v) = latest(ts, "trailingCapitalExpenditure") {
        r.capex = v.abs();
    }
    for (typ, dst) in [("trailingEBITDA", &mut r.ebitda), ("trailingEBIT", &mut r.ebit), ("quarterlyInvestedCapital", &mut r.invested_capital), ("quarterlyTaxRateForCalcs", &mut r.tax_rate)] {
        if let Some(v) = latest(ts, typ) {
            *dst = v;
        }
    }
    r.trend = build_trend(ts);
    r.statements = build_statements(ts);
    r
}

fn latest(ts: &Value, typ: &str) -> Option<f64> {
    timeseries_points(ts, typ).first().map(|p| p.value).filter(|v| !v.is_nan())
}

pub(super) fn point_on_value(ts: &Value, typ: &str, date: &str) -> f64 {
    point_on(&timeseries_points(ts, typ), date).map_or(NAN, |p| p.value)
}

fn build_trend(ts: &Value) -> Trend {
    let mut base = timeseries_points(ts, "annualTotalRevenue");
    base.truncate(TREND_YEARS);
    let mut t = Trend::default();
    for b in base.iter().rev() {
        let d = &b.date;
        let op = point_on_value(ts, "annualOperatingIncome", d);
        let margin = if !super::isnan(op) && b.value != 0.0 { op / b.value * 100.0 } else { NAN };
        t.years.push(fiscal_year(d));
        t.revenue.push(b.value);
        t.net_income.push(point_on_value(ts, "annualNetIncome", d));
        t.eps.push(point_on_value(ts, "annualDilutedEPS", d));
        let gp = point_on_value(ts, "annualGrossProfit", d);
        // Si Yahoo solo trae ingresos operacionales, la utilidad bruta puede superarlos.
        t.gross_margin.push(if !super::isnan(gp) && b.value != 0.0 && gp <= b.value { gp / b.value * 100.0 } else { NAN });
        t.fcf.push(point_on_value(ts, "annualFreeCashFlow", d));
        t.op_margin.push(margin);
        t.debt.push(point_on_value(ts, "annualTotalDebt", d));
    }
    t
}

pub(super) fn fiscal_year(date: &str) -> String {
    if date.len() >= 4 {
        format!("FY{}", &date[..4])
    } else {
        date.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ts_of(series: &[(&str, &[(&str, f64)])]) -> Value {
        let result: Vec<Value> = series
            .iter()
            .map(|(typ, pts)| {
                let list: Vec<Value> = pts.iter().map(|(d, v)| json!({"asOfDate": d, "periodType": "12M", "currencyCode": "USD", "reportedValue": {"raw": v}})).collect();
                json!({"meta": {"type": [typ]}, *typ: list})
            })
            .collect();
        json!({"timeseries": {"result": result}})
    }

    #[test]
    fn info_is_converted_with_percent_scale_and_fallbacks() {
        let info = json!({"shortName": "Acme Co", "sector": "Technology", "currentPrice": 50.0, "marketCap": 1e9, "revenueGrowth": 0.12, "returnOnEquity": 0.2,
                           "grossMargins": 0, "recommendationKey": "UNDERPERFORM", "trailingPE": "n/a"});
        let r = build_raw("ACME", info.as_object().unwrap(), &Value::Null);
        assert_eq!((r.name.as_str(), r.price, r.rating.as_str()), ("Acme Co", 50.0, "Sell"));
        assert!((r.rev_growth - 12.0).abs() < 1e-9 && (r.roe - 20.0).abs() < 1e-9);
        assert!(r.gross_margin.is_nan() && r.pe.is_nan() && r.ebitda.is_nan());
        assert_eq!(build_raw("X", &Map::new(), &Value::Null).name, "X");
    }

    #[test]
    fn statements_override_info_for_cash_flow_and_fill_the_trend() {
        let info = json!({"longName": "Big", "regularMarketPrice": 10.0, "freeCashflow": 3e9, "financialCurrency": "USD", "currency": "USD"});
        let ts = ts_of(&[
            ("trailingFreeCashFlow", &[("2025-12-31", 60e9)]),
            ("trailingCapitalExpenditure", &[("2025-12-31", -20e9)]),
            ("annualTotalRevenue", &[("2025-06-30", 200.0), ("2024-06-30", 180.0), ("2023-06-30", 150.0)]),
            ("annualOperatingIncome", &[("2025-06-30", 80.0), ("2024-06-30", 60.0)]),
            ("quarterlyTotalRevenue", &[("2025-12-31", 50.0)]),
            ("quarterlyInterestExpense", &[("2025-12-31", -2.0)]),
        ]);
        let r = build_raw("BIG", info.as_object().unwrap(), &ts);
        assert_eq!((r.fcf, r.capex, r.as_of.as_str(), r.q_interest), (60e9, 20e9, "2025-12-31", 2.0));
        assert_eq!(r.trend.years, ["FY2023", "FY2024", "FY2025"]);
        assert_eq!(r.trend.revenue, [150.0, 180.0, 200.0]);
        assert!(r.trend.op_margin[0].is_nan() && (r.trend.op_margin[2] - 40.0).abs() < 1e-9);
        assert_eq!(r.statements.len(), 3);
    }

    #[test]
    fn banks_lose_cash_and_debt_but_keep_the_rest() {
        let mut r = Raw { sector: FINANCIAL_SECTOR.into(), debt: 5.0, ocf: 1.0, revenue: 7.0, ..Default::default() };
        r.trend.fcf = vec![1.0, 2.0];
        assert!(r.is_bank());
        let b = r.without_cash_and_debt();
        assert!(b.debt.is_nan() && b.ocf.is_nan() && b.trend.fcf.iter().all(|v| v.is_nan()));
        assert_eq!(b.revenue, 7.0);
        assert!(!Raw { sector: FINANCIAL_SECTOR.into(), current_ratio: 1.2, ..Default::default() }.is_bank());
    }

    #[test]
    fn from_snapshot_needs_a_price_or_market_cap() {
        let snap = Snapshot { info: Map::new(), ts: Value::Null };
        assert!(from_snapshot("X", &snap, &[], &Benchmark { ret3m: NAN, ret6m: NAN }).is_err());
    }
}
