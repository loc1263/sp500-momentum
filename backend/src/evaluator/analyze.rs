// Analiza las métricas de una empresa, las clasifica por categoría y emite un veredicto global.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::momentum::trend_metrics;
use super::raw::Raw;
use super::statements::Statement;
use super::{isnan, ptr, NAN};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Good,
    Warn,
    Bad,
    Info,
    Na,
}

/// Nivel «bien» si `v` llega a `good`, «atención» si llega a `warn`, «alerta» si no.
pub fn hi(v: f64, good: f64, warn: f64) -> Level {
    if v >= good {
        Level::Good
    } else if v >= warn {
        Level::Warn
    } else {
        Level::Bad
    }
}

/// Nivel «bien» si `v` no pasa de `good`, «atención» si no pasa de `warn`, «alerta» si pasa.
pub fn lo(v: f64, good: f64, warn: f64) -> Level {
    if v <= good {
        Level::Good
    } else if v <= warn {
        Level::Warn
    } else {
        Level::Bad
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Metric {
    pub id: String,
    #[serde(rename = "v")]
    pub value: Option<f64>,
    #[serde(rename = "l")]
    pub level: Level,
    #[serde(default)]
    #[serde(rename = "lb", skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default)]
    #[serde(rename = "t", skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default)]
    #[serde(rename = "n", skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default)]
    #[serde(rename = "s", skip_serializing_if = "Vec::is_empty")]
    pub series: Vec<Option<f64>>,
    #[serde(default)]
    #[serde(rename = "lo", skip_serializing_if = "Option::is_none")]
    pub low: Option<f64>,
    #[serde(default)]
    #[serde(rename = "hi", skip_serializing_if = "Option::is_none")]
    pub high: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerRow {
    pub id: String,
    pub mine: Option<f64>,
    pub values: Vec<Option<f64>>,
    pub median: Option<f64>,
    #[serde(rename = "l")]
    pub level: Level,
    pub best: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerTable {
    pub tickers: Vec<String>,
    pub names: Vec<String>,
    pub rows: Vec<PeerRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    pub verdict: Level,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub metrics: Vec<Metric>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub years: Vec<String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peers: Option<PeerTable>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Company {
    pub ticker: String,
    pub name: String,
    pub universe: String,
    #[serde(default)]
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sector: String,
    #[serde(default)]
    #[serde(skip_serializing_if = "String::is_empty")]
    pub industry: String,
    #[serde(default)]
    #[serde(skip_serializing_if = "String::is_empty")]
    pub currency: String,
    #[serde(default)]
    #[serde(skip_serializing_if = "String::is_empty")]
    pub fin_currency: String,
    #[serde(default)]
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bank: bool,
    pub price: Option<f64>,
    pub market_cap: Option<f64>,
    #[serde(default)]
    #[serde(skip_serializing_if = "String::is_empty")]
    pub as_of: String,
    pub verdict: Level,
    pub categories: Vec<Category>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub statements: Vec<Statement>,

    #[serde(skip)]
    pub peer_vals: HashMap<&'static str, f64>,
}

/// Veredicto de un grupo de niveles: «bien» si el promedio llega a 1,5 y ninguno es alerta, «atención» desde 0,9, «alerta» debajo.
pub fn verdict(levels: &[Level]) -> Level {
    let (mut sum, mut n, mut any_bad) = (0, 0, false);
    for l in levels {
        match l {
            Level::Good => sum += 2,
            Level::Warn => sum += 1,
            Level::Bad => any_bad = true,
            _ => continue,
        }
        n += 1;
    }
    if n == 0 {
        return Level::Na;
    }
    let avg = sum as f64 / n as f64;
    if avg >= 1.5 && !any_bad {
        Level::Good
    } else if avg >= 0.9 {
        Level::Warn
    } else {
        Level::Bad
    }
}

fn metrics_verdict(ms: &[Metric]) -> Level {
    verdict(&ms.iter().map(|m| m.level).collect::<Vec<_>>())
}

/// Métrica con su valor redondeado; sin dato queda en «sin dato».
pub fn m(id: &str, v: f64, level: Level) -> Metric {
    let mut mt = Metric { id: id.into(), value: None, level: Level::Na, label: String::new(), text: String::new(), note: String::new(), series: vec![], low: None, high: None };
    if !isnan(v) {
        mt.value = ptr(v);
        mt.level = level;
    }
    mt
}

pub fn if_ok(v: f64, f: impl FnOnce() -> Level) -> Level {
    if isnan(v) {
        Level::Na
    } else {
        f()
    }
}

pub fn analyze(r: &Raw, universe: &str) -> Company {
    let bank = r.is_bank();
    let mut c = Company {
        ticker: r.ticker.clone(),
        name: r.name.clone(),
        universe: universe.into(),
        sector: r.sector.clone(),
        industry: r.industry.clone(),
        currency: r.currency.clone(),
        fin_currency: String::new(),
        bank,
        price: ptr(r.price),
        market_cap: ptr(r.market_cap),
        as_of: r.as_of.clone(),
        verdict: Level::Na,
        categories: vec![],
        statements: r.statements.clone(),
        peer_vals: HashMap::new(),
    };
    if !r.same_currency() {
        c.fin_currency = r.fin_currency.clone();
    }
    let r = if bank { r.clone().without_cash_and_debt() } else { r.clone() };

    let mut cats = vec![
        Category { id: "prof".into(), verdict: Level::Na, metrics: profitability(&r), years: vec![], peers: None },
        Category { id: "grow".into(), verdict: Level::Na, metrics: growth(&r), years: vec![], peers: None },
        Category { id: "cash".into(), verdict: Level::Na, metrics: cash_flow(&r), years: vec![], peers: None },
        Category { id: "debt".into(), verdict: Level::Na, metrics: leverage(&r), years: vec![], peers: None },
        Category { id: "val".into(), verdict: Level::Na, metrics: valuation_metrics(&r), years: vec![], peers: None },
        trend(&r),
    ];
    for c in &mut cats {
        c.verdict = metrics_verdict(&c.metrics);
    }
    c.categories = cats;
    c.peer_vals = HashMap::from([
        ("pe", pe_of(&r)),
        ("fwd_pe", r.fwd_pe),
        ("rev_growth", r.rev_growth),
        ("net_margin", net_margin_of(&r)),
        ("op_margin", op_margin_of(&r)),
        ("roe", roe_of(&r)),
        ("fcf_margin", fcf_margin_of(&r)),
        ("roic", roic_of(&r)),
        ("ev_ebitda", ev_ratio(ev_of(&r), r.ebitda)),
        ("ps", ps_of(&r)),
        ("pb", r.pb),
    ]);
    c.verdict = overall(&c.categories);
    c
}

// Valores derivados que usan varias categorías y la comparación con pares. NaN si falta algún dato.

fn pe_of(r: &Raw) -> f64 {
    if isnan(r.pe) && r.eps > 0.0 && r.price > 0.0 {
        r.price / r.eps
    } else {
        r.pe
    }
}

fn net_margin_of(r: &Raw) -> f64 {
    if !isnan(r.net_income) && r.revenue > 0.0 {
        r.net_income / r.revenue * 100.0
    } else {
        NAN
    }
}

fn op_margin_of(r: &Raw) -> f64 {
    if !isnan(r.q_op_income) && r.q_revenue > 0.0 {
        r.q_op_income / r.q_revenue * 100.0
    } else {
        NAN
    }
}

fn roe_of(r: &Raw) -> f64 {
    if isnan(r.roe) && !isnan(r.net_income) && r.q_equity > 0.0 {
        r.net_income / r.q_equity * 100.0
    } else {
        r.roe
    }
}

/// Valor empresarial: capitalización + deuda − caja. NaN si falta algún dato o las monedas difieren.
fn ev_of(r: &Raw) -> f64 {
    if r.market_cap > 0.0 && !isnan(r.debt) && !isnan(r.cash) && r.same_currency() {
        r.market_cap + r.debt - r.cash
    } else {
        NAN
    }
}

/// Divide el valor empresarial entre una medida de resultado. Con resultado negativo el cociente es negativo (se clasifica como «sin
/// utilidad»); con cero o sin dato no hay cociente.
fn ev_ratio(ev: f64, d: f64) -> f64 {
    if isnan(ev) || isnan(d) || d == 0.0 || ev <= 0.0 {
        NAN
    } else {
        ev / d
    }
}

fn ps_of(r: &Raw) -> f64 {
    if r.market_cap > 0.0 && r.revenue > 0.0 && r.same_currency() {
        r.market_cap / r.revenue
    } else {
        NAN
    }
}

/// Retorno sobre el capital invertido: EBIT después de impuestos ÷ capital invertido.
fn roic_of(r: &Raw) -> f64 {
    if isnan(r.ebit) || isnan(r.tax_rate) || !(r.invested_capital > 0.0) {
        return NAN;
    }
    r.ebit * (1.0 - r.tax_rate.max(0.0).min(1.0)) / r.invested_capital * 100.0
}

fn fcf_margin_of(r: &Raw) -> f64 {
    if !isnan(r.fcf) && r.revenue > 0.0 {
        r.fcf / r.revenue * 100.0
    } else {
        NAN
    }
}

/// Márgenes y retorno sobre patrimonio.
fn profitability(r: &Raw) -> Vec<Metric> {
    let (net_margin, op_margin, roe) = (net_margin_of(r), op_margin_of(r), roe_of(r));
    let mut prof = vec![
        m("net_margin", net_margin, if_ok(net_margin, || hi(net_margin, 15.0, 5.0))),
        m("op_margin", op_margin, if_ok(op_margin, || hi(op_margin, 15.0, 5.0))),
        m("roe", roe, if_ok(roe, || hi(roe, 15.0, 8.0))),
    ];
    if roe > 60.0 {
        prof[2].level = Level::Warn;
        prof[2].label = "Muy alto".into();
    }
    let roic = roic_of(r);
    prof.push(m("roic", roic, if_ok(roic, || hi(roic, 15.0, 10.0))));
    prof.push(m("gross_margin", r.gross_margin, Level::Info));
    prof
}

/// Crecimiento de ingresos y utilidad, y calidad de la utilidad (Forward P/E contra P/E).
fn growth(r: &Raw) -> Vec<Metric> {
    let pe = pe_of(r);
    let quality = if pe > 0.0 && r.fwd_pe > 0.0 { r.fwd_pe / pe } else { NAN };
    let mut grow = vec![
        m("rev_growth", r.rev_growth, if_ok(r.rev_growth, || hi(r.rev_growth, 10.0, 3.0))),
        m("eps_growth", r.eps_growth, if_ok(r.eps_growth, || hi(r.eps_growth, 10.0, 0.0))),
        m("earnings_quality", quality, Level::Good),
    ];
    if quality > 1.15 {
        grow[2].level = Level::Warn;
        grow[2].note = "El Forward P/E es mayor que el P/E: los analistas esperan una utilidad menor que la de los últimos 12 meses. Suele indicar ganancias puntuales que no se repetirán.".into();
    } else if quality < 0.85 {
        grow[2].note = "El Forward P/E es menor que el P/E: se espera que la utilidad siga creciendo.".into();
    } else if !isnan(quality) {
        grow[2].note = "Forward P/E parecido al P/E: se espera una utilidad estable.".into();
    }
    grow
}

/// Flujo de caja libre, su margen, la cobertura de la inversión y el rendimiento sobre la capitalización.
fn cash_flow(r: &Raw) -> Vec<Metric> {
    let (fcf, ocf, capex) = (r.fcf, r.ocf, r.capex);
    let fcf_margin = fcf_margin_of(r);
    let cover = if !isnan(ocf) && capex > 0.0 { ocf / capex } else { NAN };
    let fcf_yield = if !isnan(fcf) && r.market_cap > 0.0 && r.same_currency() { fcf / r.market_cap * 100.0 } else { NAN };
    let fcf_level = if fcf > 0.0 { Level::Good } else { Level::Bad };
    let payout = if isnan(r.dividend) || r.dividend == 0.0 || r.payout < 0.0 { NAN } else { r.payout };
    vec![
        m("fcf", fcf, fcf_level),
        m("fcf_margin", fcf_margin, if_ok(fcf_margin, || hi(fcf_margin, 8.0, 0.0))),
        m("capex_cover", cover, if_ok(cover, || hi(cover, 1.1, 0.8))),
        m("fcf_yield", fcf_yield, if_ok(fcf_yield, || hi(fcf_yield, 3.0, 0.0))),
        m("payout", payout, if_ok(payout, || lo(payout, 60.0, 80.0))),
    ]
}

/// Deuda neta, años de flujo para pagarla, cobertura de intereses, liquidez y deuda sobre patrimonio.
fn leverage(r: &Raw) -> Vec<Metric> {
    let ocf = r.ocf;
    let net_debt = if !isnan(r.debt) && !isnan(r.cash) { r.debt - r.cash } else { NAN };
    let net_debt_years = if !isnan(net_debt) && ocf > 0.0 { net_debt.max(0.0) / ocf } else { NAN };
    let net_debt_ebitda = if !isnan(net_debt) && r.ebitda > 0.0 { net_debt.max(0.0) / r.ebitda } else { NAN };
    let interest_cover = if !isnan(r.q_op_income) && r.q_interest > 0.0 { r.q_op_income / r.q_interest } else { NAN };
    let debt_equity = if !isnan(r.debt) && r.q_equity > 0.0 {
        r.debt / r.q_equity
    } else if !isnan(r.debt_to_equity) && r.debt_to_equity >= 0.0 {
        r.debt_to_equity / 100.0
    } else {
        NAN
    };
    let nd_level = if isnan(net_debt) {
        Level::Na
    } else if net_debt <= 0.0 {
        Level::Good
    } else if isnan(net_debt_years) {
        Level::Bad
    } else {
        lo(net_debt_years, 1.0, 3.0)
    };
    let mut nd = m("net_debt", net_debt, nd_level);
    if net_debt < 0.0 {
        nd.label = "Caja neta".into();
    }
    vec![
        nd,
        m("net_debt_ebitda", net_debt_ebitda, if_ok(net_debt_ebitda, || lo(net_debt_ebitda, 2.0, 3.0))),
        m("net_debt_years", net_debt_years, if_ok(net_debt_years, || lo(net_debt_years, 1.0, 3.0))),
        m("interest_cover", interest_cover, if_ok(interest_cover, || hi(interest_cover, 8.0, 3.0))),
        m("current_ratio", r.current_ratio, if_ok(r.current_ratio, || hi(r.current_ratio, 1.2, 1.0))),
        m("debt_equity", debt_equity, if_ok(debt_equity, || lo(debt_equity, 0.5, 1.0))),
    ]
}

/// Múltiplos de valoración, tendencia del precio, potencial hasta el precio objetivo, posición en el rango de 52 semanas, beta, dividendo y
/// opinión.
fn valuation_metrics(r: &Raw) -> Vec<Metric> {
    let pe = pe_of(r);
    let upside = if !isnan(r.target) && r.price > 0.0 { (r.target / r.price - 1.0) * 100.0 } else { NAN };
    let pos = if r.w52_high > r.w52_low && !isnan(r.price) { ((r.price - r.w52_low) / (r.w52_high - r.w52_low) * 100.0).max(0.0).min(100.0) } else { NAN };
    let pe_m = val_metric("pe", pe, 15.0, 30.0, "Sin utilidad");
    let fpe_m = val_metric("fwd_pe", r.fwd_pe, 15.0, 30.0, "Sin utilidad");
    let ev = ev_of(r);
    let ev_ebitda_m = val_metric("ev_ebitda", ev_ratio(ev, r.ebitda), 10.0, 18.0, "Sin utilidad");
    let ev_fcf_m = val_metric("ev_fcf", ev_ratio(ev, r.fcf), 15.0, 30.0, "Sin caja libre");
    let peg_m = val_metric("peg", r.peg, 1.0, 2.0, "Sin crecimiento");
    let (ps_m, pb_m) = (m("ps", ps_of(r), Level::Info), m("pb", r.pb, Level::Info));
    let mut up_m = m("target_upside", upside, if_ok(upside, || hi(upside, 15.0, 0.0)));
    if !isnan(upside) {
        up_m.label = if upside >= 15.0 {
            "Alza"
        } else if upside >= 0.0 {
            "Moderado"
        } else {
            "Bajo el precio"
        }
        .into();
    }
    let mut pos_m = m("range_52w", pos, Level::Info);
    if !isnan(pos) {
        pos_m.low = ptr(r.w52_low);
        pos_m.high = ptr(r.w52_high);
        pos_m.note = if pos > 80.0 {
            "Cerca del máximo del año."
        } else if pos < 20.0 {
            "Cerca del mínimo del año."
        } else {
            "En la zona media del rango del año."
        }
        .into();
    }
    let mut beta_m = m("beta", r.beta, if_ok(r.beta, || lo(r.beta, 1.0, 1.5)));
    if !isnan(r.beta) {
        beta_m.label = if r.beta <= 1.0 {
            "Estable"
        } else if r.beta <= 1.5 {
            "Algo volátil"
        } else {
            "Muy volátil"
        }
        .into();
    }
    let mut div_m = m("dividend", r.dividend, Level::Info);
    if isnan(r.dividend) || r.dividend == 0.0 {
        div_m = Metric { level: Level::Info, text: "No paga".into(), ..m("dividend", NAN, Level::Na) };
    }
    let rating_m = if r.rating.is_empty() { m("rating", NAN, Level::Na) } else { Metric { level: Level::Info, text: r.rating.clone(), ..m("rating", NAN, Level::Na) } };
    let mut out = vec![pe_m, fpe_m, ev_ebitda_m, ev_fcf_m, peg_m, ps_m, pb_m];
    out.extend(trend_metrics(r));
    out.extend([up_m, pos_m, beta_m, div_m, rating_m]);
    out
}

/// Clasifica un múltiplo de valoración: barato bajo `cheap`, medio hasta `fair`, caro por encima. Un valor no positivo (sin utilidad,
/// sin caja o sin crecimiento) es alerta con la etiqueta `none`.
fn valuation_band(v: f64, cheap: f64, fair: f64, none: &str) -> (Level, String) {
    if isnan(v) {
        (Level::Na, String::new())
    } else if v <= 0.0 {
        (Level::Bad, none.into())
    } else if v < cheap {
        (Level::Good, "Barato".into())
    } else if v <= fair {
        (Level::Warn, "Medio".into())
    } else {
        (Level::Bad, "Caro".into())
    }
}

fn val_metric(id: &str, v: f64, cheap: f64, fair: f64, none: &str) -> Metric {
    let mut mt = m(id, v, Level::Na);
    (mt.level, mt.label) = valuation_band(v, cheap, fair, none);
    mt
}

fn overall(cats: &[Category]) -> Level {
    verdict(&cats.iter().map(|c| c.verdict).collect::<Vec<_>>())
}

/// Primer y último valor con dato (y sus posiciones); `None` si hay menos de dos.
fn first_last(a: &[f64]) -> Option<(usize, usize, f64, f64)> {
    let valid: Vec<usize> = (0..a.len()).filter(|&k| !isnan(a[k])).collect();
    let (&i, &j) = (valid.first()?, valid.last()?);
    (i != j).then(|| (i, j, a[i], a[j]))
}

fn cagr(a: f64, b: f64, years: usize) -> f64 {
    if a > 0.0 && b > 0.0 && years > 0 {
        ((b / a).powf(1.0 / years as f64) - 1.0) * 100.0
    } else {
        NAN
    }
}

fn series(a: &[f64]) -> Vec<Option<f64>> {
    a.iter().map(|v| ptr(*v)).collect()
}

pub fn signed(v: f64, dec: usize) -> String {
    let p = 10f64.powi(dec as i32);
    let s = (v * p).round() / p;
    let out = format!("{s:.dec$}").replacen('.', ",", 1);
    if s >= 0.0 {
        format!("+{out}")
    } else {
        out
    }
}

fn pct_label(c: f64) -> String {
    if isnan(c) {
        String::new()
    } else {
        format!("{} %/año", signed(c, 1))
    }
}

fn trend(r: &Raw) -> Category {
    let mut cat = Category { id: "trend".into(), verdict: Level::Na, metrics: vec![], years: vec![], peers: None };
    let t = &r.trend;
    if t.years.is_empty() {
        return cat;
    }
    cat.years = t.years.clone();
    let span = |i: usize, j: usize| format!(" entre {} y {}", t.years[i], t.years[j]);
    let add = |cat: &mut Category, id: &str, vals: &[f64], value: f64, level: Level, note: String, label: String| {
        let mut mt = m(id, value, level);
        mt.series = series(vals);
        mt.note = note;
        mt.label = label;
        cat.metrics.push(mt);
    };

    let mut rev_cagr = NAN;
    if let Some((i, j, a, b)) = first_last(&t.revenue) {
        rev_cagr = cagr(a, b, j - i);
        add(&mut cat, "tr_revenue", &t.revenue, b, if_ok(rev_cagr, || hi(rev_cagr, 10.0, 3.0)), format!("Crecimiento anual compuesto de las ventas{}.", span(i, j)), pct_label(rev_cagr));
    }
    for (id, vals, what) in [("tr_net_income", &t.net_income, "la ganancia"), ("tr_eps", &t.eps, "la ganancia por acción")] {
        if let Some((i, j, a, b)) = first_last(vals) {
            let c = cagr(a, b, j - i);
            let lv = if isnan(c) {
                if b > 0.0 {
                    Level::Warn
                } else {
                    Level::Bad
                }
            } else {
                hi(c, 10.0, 3.0)
            };
            add(&mut cat, id, vals, b, lv, format!("Crecimiento anual compuesto de {what}{}.", span(i, j)), pct_label(c));
        } else if id == "tr_eps" {
            // Se muestra como «Sin datos» para que no parezca que la métrica no existe.
            cat.metrics.push(m(id, NAN, Level::Na));
        }
    }
    if let Some((i, j, a, b)) = first_last(&t.fcf) {
        let c = cagr(a, b, j - i);
        let lv = if b <= 0.0 {
            Level::Bad
        } else if isnan(c) {
            if b > a {
                Level::Good
            } else {
                Level::Warn
            }
        } else if c >= 5.0 {
            Level::Good
        } else if c >= -5.0 {
            Level::Warn
        } else {
            Level::Bad
        };
        let note = if b <= 0.0 { "El último año la empresa gasta más caja de la que genera.".to_string() } else { format!("Cómo evoluciona el efectivo que queda después de invertir{}.", span(i, j)) };
        add(&mut cat, "tr_fcf", &t.fcf, b, lv, note, pct_label(c));
    }
    for (id, vals, note) in [
        ("tr_op_margin", &t.op_margin, "Si el margen sube, la empresa gana más por cada dólar vendido"),
        ("tr_gross_margin", &t.gross_margin, "Si el margen bruto sube, la empresa conserva más de cada dólar vendido después de sus costos directos"),
    ] {
        if let Some((i, j, a, b)) = first_last(vals) {
            let d = b - a;
            let lv = if d >= 1.0 {
                Level::Good
            } else if d > -2.0 {
                Level::Warn
            } else {
                Level::Bad
            };
            add(&mut cat, id, vals, b, lv, format!("{note}{}.", span(i, j)), format!("{} pp", signed(d, 1)));
        }
    }
    if let Some((i, j, a, b)) = first_last(&t.debt) {
        let c = cagr(a, b, j - i);
        let lv = if b <= a {
            Level::Good
        } else if !isnan(rev_cagr) && !isnan(c) {
            if c <= rev_cagr {
                Level::Good
            } else if c <= rev_cagr + 10.0 {
                Level::Warn
            } else {
                Level::Bad
            }
        } else {
            Level::Warn
        };
        add(&mut cat, "tr_debt", &t.debt, b, lv, format!("La deuda debería crecer menos que el negocio{}.", span(i, j)), pct_label(c));
    }
    cat
}

const PEER_METRICS: [(&str, bool); 11] = [
    ("pe", true),
    ("fwd_pe", true),
    ("ev_ebitda", true),
    ("ps", true),
    ("pb", true),
    ("rev_growth", false),
    ("net_margin", false),
    ("op_margin", false),
    ("roe", false),
    ("roic", false),
    ("fcf_margin", false),
];

fn median(a: &[f64]) -> f64 {
    if a.is_empty() {
        return NAN;
    }
    let mut s = a.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len();
    if n % 2 == 1 {
        s[n / 2]
    } else {
        (s[n / 2 - 1] + s[n / 2]) / 2.0
    }
}

/// «Mejor» es más de 10 % mejor que la mediana de los competidores; «peor», más de 10 % peor.
fn compare(mine: f64, med: f64, lower_better: bool) -> Level {
    let tol = med.abs() * 0.1;
    let d = if lower_better { -(mine - med) } else { mine - med };
    if d > tol {
        Level::Good
    } else if d >= -tol {
        Level::Warn
    } else {
        Level::Bad
    }
}

fn value_or(m: &HashMap<&'static str, f64>, k: &str) -> f64 {
    m.get(k).copied().unwrap_or(NAN)
}

fn peer_table(c: &Company, peers: &[&Company]) -> PeerTable {
    let mut t = PeerTable { tickers: peers.iter().map(|p| p.ticker.clone()).collect(), names: peers.iter().map(|p| p.name.clone()).collect(), rows: vec![] };
    for (id, lower_better) in PEER_METRICS {
        let mine = value_or(&c.peer_vals, id);
        let vals: Vec<f64> = peers.iter().map(|p| value_or(&p.peer_vals, id)).collect();
        let have: Vec<f64> = vals.iter().copied().filter(|v| !isnan(*v)).collect();
        let med = median(&have);
        let level = if !isnan(mine) && !isnan(med) { compare(mine, med, lower_better) } else { Level::Na };
        let cand: Vec<f64> = std::iter::once(mine).chain(vals.iter().copied()).collect();
        let (mut best, mut n) = (-2i64, 0);
        for (i, v) in cand.iter().enumerate() {
            if isnan(*v) || (lower_better && *v <= 0.0) {
                continue;
            }
            n += 1;
            if best == -2 || (lower_better && *v < cand[(best + 1) as usize]) || (!lower_better && *v > cand[(best + 1) as usize]) {
                best = i as i64 - 1;
            }
        }
        t.rows.push(PeerRow { id: id.into(), mine: ptr(mine), values: vals.iter().map(|v| ptr(*v)).collect(), median: ptr(med), level, best: if n > 1 { best } else { -2 } });
    }
    t
}

/// Agrega a cada empresa la categoría «Vs. competidores» con hasta `n` empresas de su universo, de la misma industria (o sector) y la
/// capitalización más parecida, y recalcula su veredicto general.
pub fn attach_peers(cs: &mut [Company], n: usize) {
    for i in 0..cs.len() {
        let peers: Vec<usize> = pick_peers(cs, i, n);
        let peer_refs: Vec<&Company> = peers.iter().map(|&k| &cs[k]).collect();
        let mut cat = Category { id: "peers".into(), verdict: Level::Na, metrics: vec![], years: vec![], peers: None };
        if !peer_refs.is_empty() {
            let table = peer_table(&cs[i], &peer_refs);
            cat.verdict = verdict(&table.rows.iter().map(|r| r.level).collect::<Vec<_>>());
            cat.peers = Some(table);
        }
        cs[i].categories.push(cat);
        cs[i].verdict = overall(&cs[i].categories);
    }
}

fn pick_peers(cs: &[Company], me_idx: usize, n: usize) -> Vec<usize> {
    let me = &cs[me_idx];
    let levels: [&dyn Fn(&Company) -> bool; 2] = [&|o: &Company| !me.industry.is_empty() && o.industry == me.industry, &|o: &Company| !me.sector.is_empty() && o.sector == me.sector];
    let mut pool: Vec<usize> = vec![];
    for level in levels {
        pool = (0..cs.len()).filter(|&i| i != me_idx && cs[i].universe == me.universe && level(&cs[i])).collect();
        if !pool.is_empty() {
            break;
        }
    }
    let dist = |o: &Company| match (me.market_cap, o.market_cap) {
        (Some(a), Some(b)) if a > 0.0 && b > 0.0 => (b / a).ln().abs(),
        _ => f64::MAX,
    };
    pool.sort_by(|&a, &b| dist(&cs[a]).total_cmp(&dist(&cs[b])));
    pool.truncate(n);
    pool
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::evaluator::raw::Trend;

    pub fn healthy() -> Raw {
        let mut r = Raw::default();
        (r.ticker, r.name, r.sector, r.industry, r.currency, r.fin_currency) = ("OK".into(), "Ok Corp".into(), "Tech".into(), "Software".into(), "USD".into(), "USD".into());
        (r.price, r.market_cap, r.beta, r.w52_low, r.w52_high) = (100.0, 300e9, 0.9, 80.0, 110.0);
        (r.pe, r.fwd_pe, r.eps, r.dividend) = (12.0, 10.0, 8.0, 1.5);
        (r.rev_growth, r.eps_growth, r.roe, r.target) = (12.0, 15.0, 20.0, 130.0);
        (r.revenue, r.net_income, r.ocf, r.fcf, r.capex, r.debt, r.cash) = (100e9, 20e9, 30e9, 25e9, 5e9, 10e9, 40e9);
        r.current_ratio = 2.0;
        (r.sma200, r.ret3m, r.ret6m, r.idx_ret3m, r.idx_ret6m) = (90.0, 8.0, 12.0, 5.0, 6.0);
        (r.q_revenue, r.q_op_income, r.q_interest, r.q_equity) = (25e9, 7e9, 0.2e9, 50e9);
        (r.rating, r.as_of) = ("Buy".into(), "2026-09-30".into());
        r.trend = Trend {
            years: ["FY2022", "FY2023", "FY2024", "FY2025"].map(String::from).to_vec(),
            revenue: vec![70e9, 80e9, 90e9, 100e9],
            net_income: vec![10e9, 13e9, 16e9, 20e9],
            fcf: vec![10e9, 15e9, 20e9, 25e9],
            op_margin: vec![20.0, 22.0, 24.0, 28.0],
            debt: vec![12e9, 11e9, 10e9, 10e9],
            ..Default::default()
        };
        r
    }

    pub fn cat<'a>(c: &'a Company, id: &str) -> &'a Category {
        c.categories.iter().find(|k| k.id == id).unwrap_or_else(|| panic!("categoría {id}"))
    }

    pub fn metric<'a>(c: &'a Company, id: &str) -> Option<&'a Metric> {
        c.categories.iter().flat_map(|k| &k.metrics).find(|m| m.id == id)
    }

    fn val(c: &Company, id: &str) -> Option<f64> {
        metric(c, id).unwrap_or_else(|| panic!("métrica {id}")).value
    }

    fn near(got: Option<f64>, want: f64) {
        assert!(got.is_some_and(|g| (g - want).abs() < 1e-6), "{got:?} != {want}");
    }

    #[test]
    fn a_healthy_company_is_good_in_every_category() {
        let c = analyze(&healthy(), "sp500");
        for id in ["prof", "grow", "cash", "debt", "val", "trend"] {
            assert_eq!(cat(&c, id).verdict, Level::Good, "{id}");
        }
        assert_eq!(c.verdict, Level::Good);
        near(val(&c, "net_margin"), 20.0);
        near(val(&c, "op_margin"), 28.0);
        near(val(&c, "fcf_margin"), 25.0);
        near(val(&c, "capex_cover"), 6.0);
        near(val(&c, "fcf_yield"), 25.0 / 300.0 * 100.0);
        near(val(&c, "net_debt"), -30e9);
        assert_eq!(metric(&c, "net_debt").unwrap().label, "Caja neta");
        near(val(&c, "interest_cover"), 35.0);
        near(val(&c, "debt_equity"), 0.2);
        near(val(&c, "target_upside"), 30.0);
        near(val(&c, "range_52w"), 20.0 / 30.0 * 100.0);
    }

    #[test]
    fn missing_data_is_na_and_no_dividend_says_so() {
        let r = Raw { ticker: "X".into(), name: "X".into(), price: 10.0, ..Default::default() };
        let c = analyze(&r, "sp500");
        assert_eq!(c.verdict, Level::Na);
        assert!(c.categories.iter().flat_map(|k| &k.metrics).all(|m| !matches!(m.level, Level::Good | Level::Warn | Level::Bad)));
        assert_eq!(metric(&c, "dividend").unwrap().text, "No paga");
    }

    #[test]
    fn thresholds_flag_weak_numbers() {
        let mut r = healthy();
        (r.rev_growth, r.roe, r.pe) = (2.0, 70.0, 35.0);
        (r.ocf, r.fcf, r.capex) = (10e9, -5e9, 15e9);
        (r.debt, r.cash) = (50e9, 10e9);
        let c = analyze(&r, "sp500");
        assert_eq!(metric(&c, "rev_growth").unwrap().level, Level::Bad);
        let roe = metric(&c, "roe").unwrap();
        assert_eq!((roe.label.as_str(), roe.level), ("Muy alto", Level::Warn));
        let pe = metric(&c, "pe").unwrap();
        assert_eq!((pe.level, pe.label.as_str()), (Level::Bad, "Caro"));
        assert_eq!((metric(&c, "fcf").unwrap().level, metric(&c, "capex_cover").unwrap().level), (Level::Bad, Level::Bad));
        near(val(&c, "net_debt_years"), 4.0);
        assert_eq!(metric(&c, "net_debt_years").unwrap().level, Level::Bad);
    }

    #[test]
    fn earnings_quality_compares_forward_pe_to_pe() {
        let mut r = healthy();
        (r.pe, r.fwd_pe) = (10.0, 14.0);
        let q = analyze(&r, "sp500");
        assert_eq!(metric(&q, "earnings_quality").unwrap().level, Level::Warn);
        assert!(!metric(&q, "earnings_quality").unwrap().note.is_empty());
        r.fwd_pe = 8.0;
        assert_eq!(metric(&analyze(&r, "sp500"), "earnings_quality").unwrap().level, Level::Good);
    }

    #[test]
    fn derived_values_fall_back_when_yahoo_leaves_gaps() {
        let mut r = healthy();
        r.pe = NAN;
        near(val(&analyze(&r, "sp500"), "pe"), 12.5);
        let mut r = healthy();
        (r.currency, r.fin_currency) = ("EUR".into(), "USD".into());
        let c = analyze(&r, "sp500");
        let y = metric(&c, "fcf_yield").unwrap();
        assert!(y.value.is_none() && y.level == Level::Na);
        assert_eq!(c.fin_currency, "USD");
        assert_eq!(analyze(&healthy(), "sp500").fin_currency, "");
        let mut r = healthy();
        (r.q_equity, r.debt_to_equity) = (NAN, 150.0);
        near(val(&analyze(&r, "sp500"), "debt_equity"), 1.5);
    }

    #[test]
    fn banks_skip_cash_and_debt_but_keep_profitability() {
        let mut r = healthy();
        (r.sector, r.current_ratio) = ("Financial Services".into(), NAN);
        let c = analyze(&r, "sp500");
        assert!(c.bank);
        assert_eq!((cat(&c, "cash").verdict, cat(&c, "debt").verdict), (Level::Na, Level::Na));
        assert!(metric(&c, "tr_fcf").is_none() && metric(&c, "tr_debt").is_none());
        assert_eq!((metric(&c, "net_margin").unwrap().level, metric(&c, "roe").unwrap().level), (Level::Good, Level::Good));
        r.current_ratio = 1.1;
        assert!(!analyze(&r, "sp500").bank);
    }

    #[test]
    fn verdict_averages_levels_and_any_alert_blocks_good() {
        use Level::*;
        assert_eq!(verdict(&[Good, Good, Good]), Good);
        assert_eq!(verdict(&[Good, Good, Bad]), Warn);
        assert_eq!(verdict(&[Good, Warn, Warn]), Warn);
        assert_eq!(verdict(&[Good, Good, Good, Bad]), Warn);
        assert_eq!(verdict(&[Bad, Bad, Warn]), Bad);
        assert_eq!(verdict(&[Info, Na]), Na);
        assert_eq!(verdict(&[]), Na);
    }

    #[test]
    fn trend_reports_compound_growth_and_flags_cash_burn_and_debt() {
        let c = analyze(&healthy(), "sp500");
        let t = cat(&c, "trend");
        assert_eq!((t.years.len(), t.years[0].as_str()), (4, "FY2022"));
        let rev = metric(&c, "tr_revenue").unwrap();
        near(rev.value, 100e9);
        assert_eq!((rev.level, rev.label.as_str(), rev.series.len()), (Level::Good, "+12,6 %/año", 4));
        let mut r = healthy();
        r.trend.fcf = vec![10e9, 8e9, 3e9, -1e9];
        r.trend.debt = vec![10e9, 20e9, 40e9, 80e9];
        let c = analyze(&r, "sp500");
        assert_eq!((metric(&c, "tr_fcf").unwrap().level, metric(&c, "tr_debt").unwrap().level), (Level::Bad, Level::Bad));
        assert_eq!(metric(&c, "tr_fcf").unwrap().note, "El último año la empresa gasta más caja de la que genera.");
        assert!(cat(&analyze(&Raw::default(), "sp500"), "trend").metrics.is_empty());
    }

    fn company(ticker: &str, industry: &str, cap: f64, pe: f64) -> Company {
        let mut r = healthy();
        (r.ticker, r.industry, r.market_cap, r.pe) = (ticker.into(), industry.into(), cap, pe);
        analyze(&r, "sp500")
    }

    #[test]
    fn peers_are_the_closest_by_cap_within_the_same_industry() {
        let mut cs = vec![company("A", "Software", 100e9, 12.0), company("B", "Software", 90e9, 20.0), company("C", "Software", 10e9, 30.0), company("D", "Banks", 100e9, 8.0)];
        attach_peers(&mut cs, 1);
        let peers = cs[0].categories.last().unwrap().peers.as_ref().unwrap();
        assert_eq!(peers.tickers, ["B"]);
        assert_eq!(cs[3].categories.last().unwrap().peers.as_ref().unwrap().tickers, ["A"]);
    }

    #[test]
    fn peer_table_marks_the_best_value_and_the_level_against_the_median() {
        let mut cs = vec![company("A", "Software", 100e9, 12.0), company("B", "Software", 90e9, 20.0), company("C", "Software", 80e9, 30.0)];
        attach_peers(&mut cs, 2);
        let t = cs[0].categories.last().unwrap().peers.as_ref().unwrap();
        let pe = t.rows.iter().find(|r| r.id == "pe").unwrap();
        assert_eq!((pe.level, pe.best), (Level::Good, -1));
        near(pe.median, 25.0);
        let roe = t.rows.iter().find(|r| r.id == "roe").unwrap();
        assert_eq!(roe.level, Level::Warn);
        assert_eq!(compare(10.0, 10.0, false), Level::Warn);
        assert_eq!(compare(8.0, 10.0, false), Level::Bad);
        assert_eq!(median(&[3.0, 1.0, 2.0, 4.0]), 2.5);
        assert!(median(&[]).is_nan());
    }

    #[test]
    fn signed_uses_comma_decimals_and_explicit_plus() {
        assert_eq!((signed(12.64, 1).as_str(), signed(-0.5, 1).as_str(), signed(0.0, 1).as_str()), ("+12,6", "-0,5", "+0,0"));
        assert_eq!(pct_label(NAN), "");
    }
}
