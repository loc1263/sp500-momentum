// Página «Modelo por score» (Quant): cómo se calcula, carteras de Markowitz con pesos por acción y por sector, y el ranking del S&P 500
// con tres vistas de columnas (indicadores, salud, técnico) que table.js alterna sin recargar.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

use super::fmt::{collate_es, dec, deref_or, es_num, fnum, pct_frac, share, sign_class, ticker_url, v_of};
use super::table::{cols_json, nv, option, strings, Cell, Row, Tcol};
use super::Builder;

/// Un `null` es un valor vacío.
fn null_default<'de, D, T>(d: D) -> std::result::Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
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
    #[serde(deserialize_with = "null_default")]
    pub weights: Vec<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Excluded {
    #[serde(rename = "sin_momentum")]
    #[serde(deserialize_with = "null_default")]
    pub no_momentum: Vec<String>,
    #[serde(rename = "sin_datos_financieros")]
    #[serde(deserialize_with = "null_default")]
    pub no_fundamentals: Vec<String>,
    #[serde(rename = "sin_datos_tecnicos")]
    #[serde(deserialize_with = "null_default")]
    pub no_technical: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Coverage {
    pub universe: i64,
    pub ranked: i64,
    pub excluded: Excluded,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Weight {
    pub ticker: String,
    pub weight: f64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct SectorWeight {
    pub sector: String,
    pub weight: f64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Portfolio {
    pub key: String,
    pub label: String,
    pub exp_return: f64,
    pub vol: f64,
    pub sharpe: f64,
    #[serde(deserialize_with = "null_default")]
    pub weights: Vec<Weight>,
    #[serde(deserialize_with = "null_default")]
    pub sectors: Vec<SectorWeight>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct MkTicker {
    pub ticker: String,
    pub exp_return: Option<f64>,
    pub vol: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Markowitz {
    #[serde(deserialize_with = "null_default")]
    pub tickers: Vec<MkTicker>,
    #[serde(deserialize_with = "null_default")]
    pub portfolios: Vec<Portfolio>,
    pub min_vol: f64,
    pub sector_max: f64,
    pub sector_relaxed: bool,
    pub main: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct RankRow {
    pub rank: usize,
    pub ticker: String,
    pub name: String,
    pub sector: String,
    pub score: Option<f64>,
    pub momentum: Option<f64>,
    pub health: Option<f64>,
    pub technical: Option<f64>,
    pub groups: i64,
    #[serde(deserialize_with = "null_default")]
    pub health_groups: HashMap<String, Option<f64>>,
    #[serde(deserialize_with = "null_default")]
    pub technical_groups: HashMap<String, Option<f64>>,
    pub rsi: Option<f64>,
    pub macd_hist: Option<f64>,
    pub vs_ema50: Option<f64>,
    pub vs_ema200: Option<f64>,
    #[serde(rename = "mom_12_1")]
    pub mom_12_1: Option<f64>,
    #[serde(rename = "mom_6_1")]
    pub mom_6_1: Option<f64>,
    pub roe: Option<f64>,
    pub operating_margin: Option<f64>,
    pub debt_to_equity: Option<f64>,
    pub current_ratio: Option<f64>,
    pub fcf_margin: Option<f64>,
    pub fcf_yield: Option<f64>,
    pub cash_conversion: Option<f64>,
    #[serde(rename = "fcf_positive_years")]
    pub fcf_positive: Option<f64>,
}

/// Bloque «quant» de report.json. Los números van como `Option` para distinguir «sin dato» (null) de cero.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct QuantData {
    pub as_of: String,
    pub settings: Settings,
    pub coverage: Coverage,
    #[serde(deserialize_with = "null_default")]
    pub ranking: Vec<RankRow>,
    pub markowitz: Markowitz,
}

fn short_sector(s: &str) -> Option<&'static str> {
    Some(match s {
        "Basic Materials" => "Materials",
        "Communication Services" => "Communication",
        "Consumer Cyclical" => "Cyclical",
        "Consumer Defensive" => "Defensive",
        "Financial Services" => "Financial",
        "Real Estate" => "Realty",
        _ => return None,
    })
}

fn sector_short(s: &str) -> String {
    short_sector(s).unwrap_or(s).to_string()
}

fn help(key: &str) -> &'static str {
    match key {
        "score" => "Score final, de 0 a 100: promedio de los scores de momentum, salud financiera y técnico.",
        "momentum" => "Score de 0 a 100 según cuánto subió la acción en 12 y 6 meses, sin contar el último. 100 = la mejor.",
        "health" => "Score de 0 a 100 de la calidad de los últimos balances: rentabilidad, solvencia, liquidez y caja.",
        "technical" => "Score de 0 a 100 del estado del precio y el volumen: tendencia, impulso, volumen y posición.",
        "mom_12_1" => "Retorno de los últimos 12 meses sin contar el último mes.",
        "mom_6_1" => "Retorno de los últimos 6 meses sin contar el último mes.",
        "roe" => "Rentabilidad sobre patrimonio: utilidad neta dividida por el patrimonio de los accionistas.",
        "operating_margin" => "Margen operativo: qué parte de las ventas queda como utilidad operativa.",
        "debt_to_equity" => "Deuda sobre patrimonio. Más bajo = menos apalancada.",
        "current_ratio" => "Liquidez corriente: activos corrientes sobre pasivos corrientes. Mide si puede pagar sus deudas de corto plazo.",
        "fcf_margin" => "Flujo de caja libre (FCF) sobre ventas: cuánta caja sobra por cada dólar vendido.",
        "fcf_yield" => "Flujo de caja libre sobre la capitalización de mercado: la caja que genera respecto de lo que cuesta la empresa.",
        "cash_conversion" => "Flujo de caja libre sobre utilidad neta: qué parte de la utilidad se convierte en caja.",
        "fcf_positive_years" => "Parte de los últimos 4 años con flujo de caja libre positivo.",
        "rsi" => "Índice de fuerza relativa (0-100). Alto = subió mucho últimamente; por encima de 70 suele indicar sobrecompra.",
        "vs_ema50" => "Distancia del precio a su media móvil exponencial de 50 ruedas. Positivo = por encima.",
        "vs_ema200" => "Distancia del precio a su media móvil exponencial de 200 ruedas. Positivo = por encima.",
        "macd_hist" => "Histograma MACD sobre el precio: positivo = impulso alcista, negativo = bajista.",
        "groups" => "Cantidad de grupos de indicadores financieros que se pudieron medir, de 4.",
        "hg_rentabilidad" => "Score de 0 a 100 de ROE, ROA y márgenes.",
        "hg_solvencia" => "Score de 0 a 100 de deuda/patrimonio, deuda neta/EBITDA y caja/deuda.",
        "hg_liquidez" => "Score de 0 a 100 de liquidez corriente y prueba ácida.",
        "hg_caja" => "Score de 0 a 100 del flujo libre y operativo, la conversión de utilidad y los años con flujo positivo.",
        "tg_tendencia" => "Score de 0 a 100 de las medias móviles de 20, 50 y 200 ruedas y el ADX.",
        "tg_impulso" => "Score de 0 a 100 de MACD, RSI, estocástico y Bollinger.",
        "tg_volumen" => "Score de 0 a 100 de OBV y MFI, que miden si el volumen acompaña al precio.",
        "tg_posicion" => "Score de 0 a 100 según el lugar del precio en su rango de 52 semanas.",
        _ => "",
    }
}

fn portfolio_help(key: &str) -> &'static str {
    match key {
        "max_return" => "Cartera con el mayor retorno esperado cuya volatilidad anual no supera el tope indicado.",
        "max_sharpe" => "Cartera con el mejor Sharpe: la que más retorno da por cada unidad de riesgo asumido.",
        "min_var" => "Cartera de mínima varianza: la de menor volatilidad posible con estas acciones.",
        _ => "",
    }
}

/// Columna del ranking: clave, etiqueta y vistas en que se muestra (vacío = siempre): «ind», «sal» y / o «tec».
const QUANT_COLS: [(&str, &str, &str); 31] = [
    ("rank", "#", ""),
    ("ticker", "Ticker", ""),
    ("name", "Empresa", ""),
    ("sector", "Sector", ""),
    ("score", "Score", ""),
    ("momentum", "Momentum", ""),
    ("health", "Salud", ""),
    ("technical", "Técnico", ""),
    ("mom_12_1", "Mom. 12-1", "ind"),
    ("mom_6_1", "Mom. 6-1", "ind"),
    ("roe", "ROE", "ind"),
    ("operating_margin", "Margen op.", "ind"),
    ("debt_to_equity", "Deuda/Patr.", "ind"),
    ("current_ratio", "Liq. corr.", "ind"),
    ("fcf_margin", "FCF/Ventas", "ind"),
    ("fcf_yield", "FCF/Cap.", "ind"),
    ("cash_conversion", "FCF/Utilidad", "ind"),
    ("fcf_positive_years", "Años FCF+", "ind"),
    ("rsi", "RSI", "ind tec"),
    ("vs_ema50", "vs EMA50", "ind tec"),
    ("vs_ema200", "vs EMA200", "ind tec"),
    ("macd_hist", "MACD", "ind tec"),
    ("groups", "Grupos medidos", "sal"),
    ("hg_rentabilidad", "Rentabilidad", "sal"),
    ("hg_solvencia", "Solvencia", "sal"),
    ("hg_liquidez", "Liquidez", "sal"),
    ("hg_caja", "Caja", "sal"),
    ("tg_tendencia", "Tendencia", "tec"),
    ("tg_impulso", "Impulso", "tec"),
    ("tg_volumen", "Volumen", "tec"),
    ("tg_posicion", "Posición", "tec"),
];

/// Decimales de los pesos: ninguno si el paso de redondeo es de 1% o más.
fn weight_digits(s: &Settings) -> usize {
    if s.w_step >= 0.01 {
        0
    } else {
        1
    }
}

fn weight_of(p: &Portfolio, ticker: &str) -> f64 {
    p.weights.iter().find(|w| w.ticker == ticker).map_or(0.0, |w| w.weight)
}

fn sector_weight_of(p: &Portfolio, sector: &str) -> f64 {
    p.sectors.iter().find(|w| w.sector == sector).map_or(0.0, |w| w.weight)
}

fn mk_cell(text: String, class: &str) -> Value {
    json!({"Text": text, "Class": class})
}

/// Textos de «Cómo se calcula» y de Markowitz: pesos del score, restricciones, estimación y avisos.
fn notes(q: &QuantData) -> (String, String, String, String, String) {
    let (s, mk) = (&q.settings, &q.markowitz);
    let mut weights_note = String::new();
    if !s.weights.is_empty() {
        let mut distinct: Vec<f64> = vec![];
        for w in &s.weights {
            if !distinct.contains(w) {
                distinct.push(*w);
            }
        }
        if distinct.len() > 1 {
            weights_note = format!(" (pesos {})", s.weights.iter().map(|w| fnum(*w)).collect::<Vec<_>>().join(" / "));
        }
    }
    let mut constraints = format!("Tres carteras sin posiciones cortas, con máximo de {} por acción y {} por sector", share(s.w_max, 0), share(mk.sector_max, 0));
    if s.w_min != 0.0 {
        constraints.push_str(&format!("; cada posición pesa 0 o al menos {}", share(s.w_min, 0)));
    }
    constraints.push_str(". Los pesos dependen sobre todo del riesgo: tómalos como orientativos.");
    let estimation = format!(
        "El retorno esperado de cada acción mezcla su retorno de 12 meses (peso {}) con un retorno de largo plazo de {} (tasa libre de riesgo más prima de mercado), \
porque el retorno pasado es muy ruidoso. La covarianza sale de los últimos 12 meses (Ledoit-Wolf).",
        share(s.mu_shrink, 0),
        share(s.prior, 0)
    );
    let relaxed = if mk.sector_relaxed {
        format!(
            "Con los sectores de estas {} acciones no se puede invertir todo con un máximo de {} por sector: el tope se subió a {}.",
            s.top_n,
            share(s.sector_max, 0),
            share(mk.sector_max, 0)
        )
    } else {
        String::new()
    };
    let no_max = if mk.portfolios.iter().any(|p| p.key == "max_return") {
        String::new()
    } else {
        format!(
            "No hay cartera de máximo retorno: con estas {} acciones la volatilidad mínima posible es {}, por encima del tope de {}.",
            s.top_n,
            share(mk.min_vol, 1),
            share(s.vol_target, 0)
        )
    };
    (weights_note, constraints, estimation, relaxed, no_max)
}

/// Tabla de las mejores acciones con el peso de cada una en cada cartera de Markowitz, y sus totales.
fn portfolios(q: &QuantData) -> (Value, Value, Value) {
    let (s, mk) = (&q.settings, &q.markowitz);
    let digits = weight_digits(s);
    let inputs: HashMap<&str, (Option<f64>, Option<f64>)> = mk.tickers.iter().map(|t| (t.ticker.as_str(), (t.exp_return, t.vol))).collect();
    let head: Vec<Value> = mk.portfolios.iter().map(|p| json!({"Label": p.label, "Help": portfolio_help(&p.key)})).collect();
    let top = &q.ranking[..q.ranking.len().min(s.top_n)];
    let mut rows = vec![];
    for r in top {
        let (ret, vol) = inputs.get(r.ticker.as_str()).copied().unwrap_or((None, None));
        let weights: Vec<Value> = mk
            .portfolios
            .iter()
            .map(|p| {
                let w = weight_of(p, &r.ticker);
                mk_cell(if w != 0.0 { share(w, digits) } else { String::new() }, if p.key == mk.main { "main" } else { "" })
            })
            .collect();
        rows.push(json!({"Ticker": r.ticker, "Href": ticker_url("acciones", &r.ticker), "Name": r.name, "Sector": sector_short(&r.sector),
            "SectorTitle": if short_sector(&r.sector).is_some() { r.sector.as_str() } else { "" }, "Score": dec(r.score, 1), "ExpRet": pct_frac(ret, 1),
            "ExpClass": sign_class(ret), "Vol": deref_or(vol, |v| share(v, 1)), "Weights": nv(weights)}));
    }
    let foot = |label: String, help: &str, cells: Vec<Value>| json!({"Label": label, "Help": help, "Cells": nv(cells)});
    let ps = &mk.portfolios;
    let foot_rows = vec![
        foot("Retorno esperado de la cartera".into(), "", ps.iter().map(|p| mk_cell(pct_frac(Some(p.exp_return), 1), sign_class(Some(p.exp_return)))).collect()),
        foot("Volatilidad anual".into(), "", ps.iter().map(|p| mk_cell(share(p.vol, 1), "")).collect()),
        foot(
            format!("Sharpe (tasa libre de riesgo de {})", share(s.risk_free, 0)),
            "Retorno por unidad de riesgo: (retorno esperado − tasa libre de riesgo) ÷ volatilidad. Más alto = mejor retorno para el riesgo asumido.",
            ps.iter().map(|p| mk_cell(es_num(p.sharpe, 2), "")).collect(),
        ),
    ];
    (nv(head), nv(rows), Value::Array(foot_rows))
}

/// Peso por sector de cada cartera, de mayor a menor en la primera.
fn sectors(q: &QuantData) -> (Value, String) {
    let mk = &q.markowitz;
    let digits = weight_digits(&q.settings);
    let mut names: Vec<String> = vec![];
    for p in &mk.portfolios {
        for x in &p.sectors {
            if !names.contains(&x.sector) {
                names.push(x.sector.clone());
            }
        }
    }
    names.sort_by(|a, b| {
        if let Some(first) = mk.portfolios.first() {
            let (x, y) = (sector_weight_of(first, a), sector_weight_of(first, b));
            if x != y {
                return y.partial_cmp(&x).unwrap_or(Ordering::Equal);
            }
        }
        collate_es(a, b)
    });
    let rows: Vec<Value> = names
        .iter()
        .map(|n| {
            let cells: Vec<Value> = mk
                .portfolios
                .iter()
                .map(|p| {
                    let w = sector_weight_of(p, n);
                    if w == 0.0 {
                        mk_cell(String::new(), "")
                    } else {
                        mk_cell(share(w, digits), if w >= mk.sector_max - 1e-4 { "atcap" } else { "" })
                    }
                })
                .collect();
            json!({"Name": n, "Cells": nv(cells)})
        })
        .collect();
    (nv(rows), share(mk.sector_max, 0))
}

impl RankRow {
    fn value(&self, key: &str) -> Option<f64> {
        if let Some(g) = key.strip_prefix("hg_") {
            return self.health_groups.get(g).copied().flatten();
        }
        if let Some(g) = key.strip_prefix("tg_") {
            return self.technical_groups.get(g).copied().flatten();
        }
        match key {
            "score" => self.score,
            "momentum" => self.momentum,
            "health" => self.health,
            "technical" => self.technical,
            "rsi" => self.rsi,
            "macd_hist" => self.macd_hist,
            "vs_ema50" => self.vs_ema50,
            "vs_ema200" => self.vs_ema200,
            "mom_12_1" => self.mom_12_1,
            "mom_6_1" => self.mom_6_1,
            "roe" => self.roe,
            "operating_margin" => self.operating_margin,
            "debt_to_equity" => self.debt_to_equity,
            "current_ratio" => self.current_ratio,
            "fcf_margin" => self.fcf_margin,
            "fcf_yield" => self.fcf_yield,
            "cash_conversion" => self.cash_conversion,
            "fcf_positive_years" => self.fcf_positive,
            _ => None,
        }
    }

    fn cell(&self, key: &str) -> Cell {
        let v = self.value(key);
        let num = |text: String, class: &str| Cell { class: format!("r {class}").trim().to_string(), text, v: v_of(v), ..Default::default() };
        match key {
            "rank" => Cell { text: self.rank.to_string(), v: self.rank.to_string(), ..Default::default() },
            "ticker" => Cell { text: self.ticker.clone(), href: ticker_url("acciones", &self.ticker), ext: true, ..Default::default() },
            "name" => Cell::text(self.name.clone()),
            "sector" => Cell {
                class: "muted".into(),
                text: sector_short(&self.sector),
                title: if short_sector(&self.sector).is_some() { self.sector.clone() } else { String::new() },
                ..Default::default()
            },
            "score" => num(dec(v, 1), "strong"),
            "groups" => Cell { v: self.groups.to_string(), title: "grupos de indicadores financieros medidos, de 4".into(), ..num(format!("{}/4", self.groups), "") },
            "mom_12_1" | "mom_6_1" | "roe" | "operating_margin" | "fcf_margin" | "vs_ema50" | "vs_ema200" | "fcf_yield" | "cash_conversion" => num(pct_frac(v, 0), sign_class(v)),
            "fcf_positive_years" => Cell { title: "parte de los últimos 4 años con flujo de caja libre positivo".into(), ..num(deref_or(v, |x| share(x, 0)), "") },
            "macd_hist" => Cell { title: "histograma MACD sobre el precio: positivo = impulso alcista".into(), ..num(pct_frac(v, 1), sign_class(v)) },
            "debt_to_equity" => num(deref_or(v, |x| share(x / 100.0, 0)), ""),
            "current_ratio" => num(dec(v, 2), ""),
            _ => num(dec(v, 1), ""),
        }
    }
}

/// Cuerpo de la página y filas del ranking.
fn page(q: &QuantData) -> (Value, Vec<Row>) {
    let (s, cov) = (&q.settings, &q.coverage);
    let (weights_note, constraints, estimation, relaxed, no_max) = notes(q);
    let (mk_head, mk_rows, mk_foot) = portfolios(q);
    let (sector_rows, sector_cap) = sectors(q);

    let mut note = format!("Las {} acciones con los tres scores, de mejor a peor score final.", cov.ranked);
    for (prefix, list) in [
        ("Sin un año de precios (no tienen momentum): ", &cov.excluded.no_momentum),
        ("Sin datos financieros: ", &cov.excluded.no_fundamentals),
        ("Sin datos técnicos: ", &cov.excluded.no_technical),
    ] {
        if !list.is_empty() {
            note.push_str(&format!(" {prefix}{}.", list.join(", ")));
        }
    }
    let mut sector_list: Vec<String> = vec![];
    for r in &q.ranking {
        if !sector_list.contains(&r.sector) {
            sector_list.push(r.sector.clone());
        }
    }
    sector_list.sort_by(|a, b| collate_es(a, b));
    let views = vec![option("ind", "Indicadores", true), option("sal", "Salud: score por grupo", false), option("tec", "Técnico: score por grupo", false)];

    let cols: Vec<Tcol> = QUANT_COLS.iter()
        .map(|(key, label, views)| {
            let numeric = !matches!(*key, "rank" | "ticker" | "name" | "sector");
            let mut c = Tcol::new(label, numeric, if numeric { "desc" } else { "asc" });
            c.views = views.to_string();
            c.help = help(key).to_string();
            if *key == "rank" {
                c.initial = "asc";
            }
            c
        })
        .collect();
    let rows: Vec<Row> = q
        .ranking
        .iter()
        .map(|r| Row {
            class: if r.rank <= s.top_n { "top".into() } else { String::new() },
            search: format!("{} {}", r.ticker, r.name).to_lowercase(),
            attrs: Some(BTreeMap::from([("sector".to_string(), r.sector.clone())])),
            cells: QUANT_COLS.iter()
                .map(|(key, _, views)| {
                    let mut c = r.cell(key);
                    c.views = views.to_string();
                    c
                })
                .collect(),
            ..Default::default()
        })
        .collect();
    let body = json!({
        "AsOf": q.as_of, "Ranked": cov.ranked.to_string(), "Universe": cov.universe.to_string(), "TopN": s.top_n,
        "WeightsNote": weights_note, "Constraints": constraints, "Estimation": estimation, "RelaxedNote": relaxed, "NoMaxReturnNote": no_max,
        "MkHead": mk_head.clone(), "MkRows": mk_rows, "MkFoot": mk_foot, "SectorHead": mk_head, "SectorRows": sector_rows, "SectorCap": sector_cap,
        "RankingNote": note, "Sectors": strings(&sector_list), "Views": views, "Cols": cols_json(&cols), "Total": q.ranking.len(), "ColSpan": cols.len(),
    });
    (body, rows)
}

/// Los datos de quant.html no se llaman quant.json: los bloqueadores de anuncios (uBO Lite) confunden ese nombre con un rastreador.
const DATOS: &str = "modelo.html";

impl Builder {
    pub(crate) fn quant(&self, q: Option<&QuantData>) -> Result<()> {
        let Some(q) = q else {
            return self.missing(DATOS, "quant", "Sin modelo por score. Ejecute topwx quant y topwx export (en backend/) y vuelva a generar el sitio.");
        };
        let (body, rows) = page(q);
        self.table_rows("modelo", &rows)?;
        self.write(DATOS, "quant", "quant", body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> QuantData {
        serde_json::from_str(
            r#"{"as_of":"2026-11-18",
 "settings":{"top_n":2,"vol_target":0.2,"w_max":0.2,"w_min":0.02,"w_step":0.01,"sector_max":0.4,"mu_shrink":0.5,"risk_free":0.04,"prior":0.1,"weights":[1,1,1]},
 "coverage":{"universe":500,"ranked":3,"excluded":{"sin_momentum":["NEW"],"sin_datos_financieros":[],"sin_datos_tecnicos":null}},
 "ranking":[
  {"rank":1,"ticker":"AAPL","name":"Apple","sector":"Technology","score":91.26,"momentum":80,"health":90,"technical":null,"groups":4,"health_groups":{"caja":70.5},"technical_groups":{},
   "rsi":55,"macd_hist":0.0123,"vs_ema50":0.05,"vs_ema200":-0.2,"mom_12_1":0.3,"mom_6_1":0.1,"roe":1.2,"operating_margin":0.3,"debt_to_equity":150,"current_ratio":1.234,"fcf_margin":0.25,"fcf_yield":0.03,"cash_conversion":1,"fcf_positive_years":1},
  {"rank":2,"ticker":"AMT","name":"AMT","sector":"Real Estate","score":80,"groups":2},
  {"rank":3,"ticker":"XOM","name":"Exxon","sector":"Energy","score":70,"groups":0}],
 "markowitz":{"tickers":[{"ticker":"AAPL","exp_return":0.12,"vol":0.3}],
  "portfolios":[{"key":"max_sharpe","label":"Máx. Sharpe","exp_return":0.15,"vol":0.18,"sharpe":0.61,"weights":[{"ticker":"AAPL","weight":0.2}],"sectors":[{"sector":"Technology","weight":0.4}]},
                {"key":"min_var","label":"Mín. varianza","exp_return":0.08,"vol":0.1,"sharpe":0.4,"weights":[],"sectors":[{"sector":"Real Estate","weight":0.25},{"sector":"Technology","weight":0.1}]}],
  "min_vol":0.1,"sector_max":0.4,"sector_relaxed":false,"main":"max_sharpe"}}"#,
        )
        .unwrap()
    }

    #[test]
    fn notes_describe_constraints_and_missing_max_return() {
        let (body, rows) = page(&data());
        assert_eq!(body["Constraints"], "Tres carteras sin posiciones cortas, con máximo de 20% por acción y 40% por sector; cada posición pesa 0 o al menos 2%. Los pesos dependen sobre todo del riesgo: tómalos como orientativos.");
        assert_eq!(body["WeightsNote"], "");
        assert_eq!(body["NoMaxReturnNote"], "No hay cartera de máximo retorno: con estas 2 acciones la volatilidad mínima posible es 10,0%, por encima del tope de 20%.");
        assert_eq!(body["RankingNote"], "Las 3 acciones con los tres scores, de mejor a peor score final. Sin un año de precios (no tienen momentum): NEW.");
        assert_eq!((body["Ranked"].as_str(), body["Total"].as_i64(), body["ColSpan"].as_i64()), (Some("3"), Some(3), Some(31)));
        assert_eq!(rows.len(), 3);
    }

    #[test]
    fn portfolio_tables_show_weights_and_footers() {
        let (body, _) = page(&data());
        let row = &body["MkRows"][0];
        assert_eq!((row["ExpRet"].as_str(), row["ExpClass"].as_str(), row["Vol"].as_str(), row["Score"].as_str()), (Some("+12,0%"), Some("pos"), Some("30,0%"), Some("91,3")));
        assert_eq!(row["Weights"][0], json!({"Text": "20%", "Class": "main"}));
        assert_eq!(row["Weights"][1], json!({"Text": "", "Class": ""}));
        assert_eq!(body["MkRows"][1]["SectorTitle"], "Real Estate");
        assert_eq!(body["MkRows"][1]["Sector"], "Realty");
        assert_eq!(body["MkRows"][1]["ExpRet"], "n/d");
        assert_eq!(body["MkFoot"][0]["Cells"][1], json!({"Text": "+8,0%", "Class": "pos"}));
        assert_eq!(body["MkFoot"][2]["Label"], "Sharpe (tasa libre de riesgo de 4%)");
        assert_eq!(body["MkFoot"][2]["Cells"][0]["Text"], "0,61");
        assert_eq!((body["SectorRows"][0]["Name"].as_str(), body["SectorRows"][1]["Name"].as_str()), (Some("Technology"), Some("Real Estate")));
        assert_eq!(body["SectorRows"][0]["Cells"][0], json!({"Text": "40%", "Class": "atcap"}));
        assert_eq!(body["SectorCap"], "40%");
    }

    #[test]
    fn ranking_rows_have_a_cell_per_column_and_view() {
        let (body, rows) = page(&data());
        let r = &rows[0];
        assert_eq!(r.cells.len(), 31);
        assert_eq!(r.class, "top");
        assert_eq!(rows[2].class, "");
        assert_eq!((r.cells[4].text.as_str(), r.cells[4].class.as_str(), r.cells[6].text.as_str()), ("91,3", "r strong", "90,0"));
        assert_eq!((r.cells[7].text.as_str(), r.cells[7].v.as_str()), ("n/d", ""));
        assert_eq!((r.cells[8].text.as_str(), r.cells[8].class.as_str(), r.cells[8].views.as_str()), ("+30%", "r pos", "ind"));
        assert_eq!((r.cells[12].text.as_str(), r.cells[13].text.as_str(), r.cells[17].text.as_str()), ("150%", "1,23", "100%"));
        assert_eq!((r.cells[19].text.as_str(), r.cells[20].class.as_str(), r.cells[21].text.as_str()), ("+5%", "r neg", "+1,2%"));
        assert_eq!((r.cells[22].text.as_str(), r.cells[22].v.as_str(), r.cells[26].text.as_str()), ("4/4", "4", "70,5"));
        assert_eq!(rows[1].cells[3].title, "Real Estate");
        assert_eq!(body["Cols"][0]["Initial"], "asc");
        assert_eq!(body["Cols"][4]["Dir"], "desc");
        assert_eq!(body["Cols"][8]["Views"], "ind");
        assert_eq!(body["Sectors"], json!(["Energy", "Real Estate", "Technology"]));
    }
}
