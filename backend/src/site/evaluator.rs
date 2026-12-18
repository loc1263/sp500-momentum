// Páginas del evaluador de empresas: el listado (filtros, orden y veredicto por categoría), la ficha de cada empresa
// (empresas/<TICKER>.json, que empresa.html muestra con Vue: métricas, minigráficos y comparación con pares), la tabla completa y el
// Excel del listado.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

use anyhow::Result;
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};

use super::flows::new_flows;
use super::fmt::{collate_es, es_num, esc, fnum, ticker_url, v_of, ND};
use super::table::{cols_json, nv, option, strings, Cell, Row, Tcol};
use super::Builder;
use crate::evaluator::{screen, Category, Company, Level, Metric, PeerTable};
use crate::xlsx::{self, Tone};

const FULL_TABLE_FILE: &str = "tablas/evaluador-completo.json";
const XLSX_FILE: &str = "evaluador.xlsx";
const XLSX_NOTE: &str = "Información de la página https://loc1263.github.io/sp500-momentum-top-n-golang/evaluador.html";

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Universe {
    pub id: String,
    pub label: String,
    pub count: i64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Section {
    pub id: String,
    pub title: String,
    pub intro: String,
    pub why: String,
    pub labels: [String; 3],
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct MetricDef {
    pub name: String,
    pub unit: String,
    pub why: String,
}

/// JSON del evaluador tal como lo deja `topwx evaluator`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Payload {
    pub generated_at: String,
    pub universes: Vec<Universe>,
    pub sections: Vec<Section>,
    pub metrics: HashMap<String, MetricDef>,
    pub companies: Vec<Company>,
}

fn lv(l: Level) -> &'static str {
    match l {
        Level::Good => "good",
        Level::Warn => "warn",
        Level::Bad => "bad",
        Level::Info => "info",
        Level::Na => "na",
    }
}

fn verdict_text(l: Level) -> &'static str {
    match l {
        Level::Good => "Bien",
        Level::Warn => "Atención",
        Level::Bad => "Alerta",
        Level::Na => "Sin datos",
        Level::Info => "info",
    }
}

fn level_order(l: Level) -> usize {
    match l {
        Level::Good | Level::Info => 0,
        Level::Warn => 1,
        Level::Bad => 2,
        Level::Na => 3,
    }
}

/// Monto abreviado: 1,2 M, 3,4 B; con la moneda detrás si hay.
pub fn money(p: Option<f64>, currency: &str) -> String {
    let Some(v) = p else { return ND.into() };
    let a = v.abs();
    let mut body = if a >= 1e9 {
        format!("{} B", es_num(a / 1e9, usize::from(a < 1e11)))
    } else if a >= 1e6 {
        format!("{} M", es_num(a / 1e6, usize::from(a < 1e8)))
    } else {
        es_num(a, 0)
    };
    if v < 0.0 {
        body.insert(0, '-');
    }
    if !currency.is_empty() {
        body.push(' ');
        body.push_str(currency);
    }
    body
}

fn price(p: Option<f64>, currency: &str) -> String {
    let Some(v) = p else { return ND.into() };
    let mut s = es_num(v, 2);
    if !currency.is_empty() {
        s.push(' ');
        s.push_str(currency);
    }
    s
}

/// Métricas en % que muestran el signo («+2,7 %»): potencial al precio objetivo y tendencia del precio.
fn signed_pct(id: &str) -> bool {
    matches!(id, "target_upside" | "sma200" | "ret_3m" | "ret_6m")
}

fn format_metric(m: &Metric, def: &MetricDef, fin_currency: &str) -> String {
    if !m.text.is_empty() {
        return m.text.clone();
    }
    let Some(mut v) = m.value else { return ND.into() };
    match def.unit.as_str() {
        "pct" if signed_pct(&m.id) => {
            let sign = if v > 0.0 {
                "+"
            } else if v < 0.0 {
                "-"
            } else {
                ""
            };
            format!("{sign}{} %", es_num(v.abs(), 1))
        }
        "pct" => format!("{} %", es_num(v, 1)),
        "x" => format!("{}×", es_num(v, 2)),
        "years" => format!("{} años", es_num(v, 1)),
        "money" => {
            if m.label == "Caja neta" {
                v = v.abs();
            }
            money(Some(v), fin_currency)
        }
        _ => es_num(v, 2),
    }
}

/// Texto del distintivo: el propio de la métrica, «Informativo», «Sin datos» o la etiqueta de la sección.
fn pill_text(level: Level, own: &str, labels: &[String; 3]) -> String {
    if !own.is_empty() {
        return own.into();
    }
    match level {
        Level::Info => return "Informativo".into(),
        Level::Na => return "Sin datos".into(),
        _ => {}
    }
    let idx = match level {
        Level::Good => 0,
        Level::Warn => 1,
        _ => 2,
    };
    if labels[idx].is_empty() {
        verdict_text(level).into()
    } else {
        labels[idx].clone()
    }
}

/// Minigráfico SVG de la serie corta: línea, puntos con título y línea de cero.
fn spark_svg(values: &[Option<f64>], years: &[String], label: &str) -> String {
    const W: f64 = 300.0;
    const PX: f64 = 12.0;
    const TOP: f64 = 10.0;
    const BOTTOM: f64 = 62.0;
    let denom = (values.len() as f64 - 1.0).max(1.0);
    let pts: Vec<(f64, f64, usize)> = values.iter().enumerate().filter_map(|(i, v)| v.map(|v| (PX + i as f64 * (W - 2.0 * PX) / denom, v, i))).collect();
    if pts.len() < 2 {
        return String::new();
    }
    let (mut lo, mut hi) = (pts[0].1, pts[0].1);
    for p in &pts {
        lo = lo.min(p.1);
        hi = hi.max(p.1);
    }
    let (low_v, high_v) = if hi == lo { (lo - 1.0, hi + 1.0) } else { (lo, hi) };
    let y = |v: f64| BOTTOM - (v - low_v) / (high_v - low_v) * (BOTTOM - TOP);
    let mut b = format!(r#"<svg viewBox="0 0 300 72" role="img" aria-label="Evolución de {}: {}">"#, esc(label), esc(&years.join(", ")));
    for g in [TOP, (TOP + BOTTOM) / 2.0, BOTTOM] {
        b.push_str(&format!(r#"<line class="grid" x1="0" x2="300" y1="{0}" y2="{0}"/>"#, crate::gojson::fixed(g)));
    }
    if lo < 0.0 && hi > 0.0 {
        b.push_str(&format!(r#"<line class="zero" x1="0" x2="300" y1="{0:.1}" y2="{0:.1}"/>"#, y(0.0)));
    }
    let coords: Vec<String> = pts.iter().map(|p| format!("{:.1},{:.1}", p.0, y(p.1))).collect();
    b.push_str(&format!(r#"<polyline points="{}"/>"#, coords.join(" ")));
    for (k, p) in pts.iter().enumerate() {
        let r = if k == pts.len() - 1 { 5 } else { 3 };
        let yr = years.get(p.2).map_or("", String::as_str);
        b.push_str(&format!(r#"<circle cx="{:.1}" cy="{:.1}" r="{r}"><title>{}: {}</title></circle>"#, p.0, y(p.1), esc(yr), esc(&es_num(p.1, 1))));
    }
    b.push_str(r#"</svg><div class="years">"#);
    for yr in years {
        b.push_str(&format!("<span>{}</span>", esc(yr)));
    }
    b.push_str("</div>");
    b
}

fn short_title(t: &str) -> String {
    t.replace(" (5 años)", "").replace("Vs. competidores", "Pares")
}

const SCREEN_HELP: &str = "Sólida: Rentabilidad y Caja en «Bien», deuda neta/EBITDA hasta 2× (o caja neta) y cobertura de intereses de 8× o más. Barata: al menos dos de P/E, EV/EBITDA y EV/FCF con dato y ninguno en «Caro». Es un filtro para revisar, no una recomendación.";

/// Celda de la columna «Sólida y barata»; `v` ordena primero las que cumplen las dos condiciones.
fn screen_cell(solid: bool, cheap: bool) -> Cell {
    match (solid, cheap) {
        (true, true) => Cell { pill_level: "good".into(), text: "Sólida y barata".into(), v: "0".into(), ..Default::default() },
        (true, false) => Cell { pill_level: "info".into(), text: "Sólida".into(), v: "1".into(), ..Default::default() },
        (false, true) => Cell { pill_level: "info".into(), text: "Barata".into(), v: "2".into(), ..Default::default() },
        _ => Cell { class: "muted".into(), text: "—".into(), v: "3".into(), ..Default::default() },
    }
}

/// Clave de una empresa en empresas/<TICKER>.json y en el hash de empresa.html: el ticker en mayúsculas con lo raro reemplazado por «_»
/// (empresa.js aplica la misma regla).
pub fn company_key(ticker: &str) -> String {
    Regex::new(r"[^A-Za-z0-9._-]").expect("regex").replace_all(&ticker.to_uppercase(), "_").into_owned()
}

fn company_href(ticker: &str) -> String {
    format!("empresa.html#{}", company_key(ticker))
}

fn company_row(c: &Company, p: &Payload) -> Row {
    let (solid, cheap) = screen(c);
    let attrs = BTreeMap::from([
        ("universe".to_string(), c.universe.clone()),
        ("sector".to_string(), c.sector.clone()),
        ("verdict".to_string(), lv(c.verdict).to_string()),
        ("solid".to_string(), super::fmt::flag(solid).to_string()),
        ("cheap".to_string(), super::fmt::flag(cheap).to_string()),
    ]);
    let mut cells = vec![
        Cell { text: c.ticker.clone(), href: company_href(&c.ticker), strong: true, ..Default::default() },
        Cell::text(c.name.clone()),
        Cell::class("muted", c.sector.clone()),
        Cell { class: "r".into(), text: money(c.market_cap, &c.currency), v: v_of(c.market_cap), ..Default::default() },
        Cell { pill_level: lv(c.verdict).into(), text: verdict_text(c.verdict).into(), v: level_order(c.verdict).to_string(), ..Default::default() },
        screen_cell(solid, cheap),
    ];
    for s in &p.sections {
        let mut v = Level::Na;
        for k in &c.categories {
            if k.id == s.id {
                v = k.verdict;
            }
        }
        cells.push(Cell { class: "cat".into(), dot: lv(v).into(), title: format!("{}: {}", s.title, verdict_text(v)), text: verdict_text(v).into(), ..Default::default() });
    }
    Row { href: company_href(&c.ticker), search: format!("{} {}", c.ticker, c.name).to_lowercase(), attrs: Some(attrs), cells, ..Default::default() }
}

/// De mayor a menor capitalización, dejando los datos faltantes al final.
fn cap_order(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => x > y,
        (Some(_), None) => true,
        _ => false,
    }
}

fn list_page(p: &Payload) -> (Value, Vec<Row>) {
    let parts: Vec<String> = p.universes.iter().map(|u| format!("{} de {}", u.count, u.label)).collect();
    let universe_opts: Vec<Value> = p.universes.iter().enumerate().map(|(i, u)| option(&u.id, &u.label, i == 0)).collect();
    let mut sectors: Vec<String> = vec![];
    for c in &p.companies {
        if !c.sector.is_empty() && !sectors.contains(&c.sector) {
            sectors.push(c.sector.clone());
        }
    }
    sectors.sort_by(|a, b| collate_es(a, b));
    let verdicts: Vec<Value> = [Level::Good, Level::Warn, Level::Bad, Level::Na].iter().map(|l| option(lv(*l), verdict_text(*l), false)).collect();
    let mut cols = vec![
        Tcol::new("Ticker", false, "asc"),
        Tcol::new("Empresa", false, "asc"),
        Tcol::new("Sector", false, "asc"),
        Tcol::new("Capitalización", true, "desc").initial("desc"),
        Tcol::new("Veredicto", true, "asc"),
        Tcol::new("Sólida y barata", true, "asc").help(SCREEN_HELP),
    ];
    let col_span = cols.len() + p.sections.len();
    let cat_cols: Vec<Value> = p.sections.iter().map(|s| json!({"Title": short_title(&s.title), "Why": s.why})).collect();
    let mut companies: Vec<&Company> = p.companies.iter().collect();
    companies.sort_by(|a, b| {
        if cap_order(a.market_cap, b.market_cap) {
            Ordering::Less
        } else if cap_order(b.market_cap, a.market_cap) {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    });
    let rows: Vec<Row> = companies.iter().map(|c| company_row(c, p)).collect();
    let body = json!({
        "Total": p.companies.len(), "Universes": parts.join(" · "), "Date": p.generated_at.chars().take(10).collect::<String>(),
        "Categories": p.sections.len(), "UniverseOp": nv(universe_opts), "Sectors": strings(&sectors), "Verdicts": verdicts,
        "Cols": cols_json(&std::mem::take(&mut cols)), "CatCols": nv(cat_cols), "ColSpan": col_span,
    });
    (body, rows)
}

// ---- Ficha de una empresa

fn pill(level: Level, text: &str) -> Value {
    json!({"Level": lv(level), "Text": text})
}

fn new_metric(m: &Metric, cat: &Category, section: &Section, p: &Payload, fin: &str) -> Value {
    let md = p.metrics.get(&m.id).cloned_default();
    let spark = if m.series.is_empty() { String::new() } else { spark_svg(&m.series, &cat.years, &md.name) };
    let (mut has_range, mut left, mut lo, mut hi) = (false, String::new(), String::new(), String::new());
    if let (Some(low), Some(high), Some(value)) = (m.low, m.high, m.value) {
        has_range = true;
        left = fnum(value.clamp(0.0, 100.0));
        lo = es_num(low, 2);
        hi = es_num(high, 2);
    }
    json!({"Name": md.name, "Why": md.why, "Value": format_metric(m, &md, fin), "Pill": pill(m.level, &pill_text(m.level, &m.label, &section.labels)),
        "Spark": spark, "HasRange": has_range, "Left": left, "Lo": lo, "Hi": hi, "Note": m.note})
}

trait ClonedDefault {
    fn cloned_default(self) -> MetricDef;
}

impl ClonedDefault for Option<&MetricDef> {
    fn cloned_default(self) -> MetricDef {
        self.map(|d| MetricDef { name: d.name.clone(), unit: d.unit.clone(), why: d.why.clone() }).unwrap_or_default()
    }
}

fn new_peers(ticker: &str, t: &PeerTable, p: &Payload) -> Value {
    let heads: Vec<Value> = t.tickers.iter().enumerate().map(|(i, tk)| json!({"Ticker": tk, "Name": t.names.get(i).unwrap_or(tk)})).collect();
    let value = |id: &str, v: Option<f64>| match v {
        None => "—".to_string(),
        Some(_) => format_metric(&Metric { id: id.into(), value: v, level: Level::Na, label: String::new(), text: String::new(), note: String::new(), series: vec![], low: None, high: None }, &p.metrics.get(id).cloned_default(), ""),
    };
    let rows: Vec<Value> = t
        .rows
        .iter()
        .map(|r| {
            let md = p.metrics.get(&r.id).cloned_default();
            let values: Vec<Value> = r.values.iter().enumerate().map(|(i, v)| json!({"Text": value(&r.id, *v), "Best": r.best == i as i64})).collect();
            let text = match r.level {
                Level::Na => "—",
                Level::Good => "Mejor",
                Level::Warn => "Similar",
                Level::Bad => "Peor",
                Level::Info => "",
            };
            json!({"Name": md.name, "Why": md.why, "Mine": value(&r.id, r.mine), "MineBest": r.best == -1, "Values": nv(values), "Median": value(&r.id, r.median), "Pill": pill(r.level, text)})
        })
        .collect();
    json!({"Ticker": ticker, "Heads": nv(heads), "Rows": nv(rows)})
}

fn company_page(c: &Company, p: &Payload) -> Value {
    let defs: HashMap<&str, &Section> = p.sections.iter().map(|s| (s.id.as_str(), s)).collect();
    let fin = if c.fin_currency.is_empty() { &c.currency } else { &c.fin_currency };
    let sector = if c.sector.is_empty() { "Sin sector" } else { &c.sector };
    let mut facts = sector.to_string();
    if !c.industry.is_empty() {
        facts.push_str(&format!(" · {}", c.industry));
    }
    facts.push_str(&format!(" · Precio {} · Capitalización {}", price(c.price, &c.currency), money(c.market_cap, &c.currency)));
    if !c.as_of.is_empty() {
        facts.push_str(&format!(" · Últimos resultados al {}", c.as_of));
    }
    if !c.fin_currency.is_empty() {
        facts.push_str(&format!(" · Estados financieros en {}", c.fin_currency));
    }
    let empty = Section::default();
    let sections: Vec<Value> = c
        .categories
        .iter()
        .map(|cat| {
            let def = defs.get(cat.id.as_str()).copied().unwrap_or(&empty);
            let (kind, intro, peers, metrics) = match (&cat.peers, cat.id.as_str()) {
                (Some(t), "peers") => ("peers", def.intro.as_str(), new_peers(&c.ticker, t, p), Value::Null),
                (_, "peers") => ("peers-none", "", Value::Null, Value::Null),
                _ if cat.metrics.is_empty() => ("empty", "", Value::Null, Value::Null),
                _ => ("metrics", "", Value::Null, Value::Array(cat.metrics.iter().map(|m| new_metric(m, cat, def, p, fin)).collect())),
            };
            json!({"ID": cat.id, "Title": def.title, "Why": def.why, "Wide": cat.id == "peers" || cat.id == "trend",
                "Pill": pill(cat.verdict, &pill_text(cat.verdict, "", &def.labels)), "Kind": kind, "Intro": intro, "Peers": peers, "Metrics": metrics})
        })
        .collect();
    json!({"Ticker": c.ticker, "Name": c.name, "TickerHref": ticker_url("acciones", &c.ticker), "Verdict": pill(c.verdict, verdict_text(c.verdict)),
        "Facts": facts, "Bank": c.bank, "Sections": nv(sections), "Flows": new_flows(c, fin)})
}

// ---- Excel del listado y tabla completa

fn level_tone(l: Level) -> Tone {
    match l {
        Level::Good => Tone::Good,
        Level::Warn => Tone::Warn,
        Level::Bad => Tone::Bad,
        _ => Tone::None,
    }
}

fn xlsx_format(unit: &str) -> &'static str {
    match unit {
        "pct" => r#"0.0"%""#,
        "x" => r#"0.00"×""#,
        "years" => r#"0.0" años""#,
        "money" => "#,##0",
        "num" => "0.00",
        _ => "",
    }
}

fn header_unit(unit: &str) -> &'static str {
    match unit {
        "pct" => "%",
        "x" => "×",
        "years" => "años",
        "money" => "moneda de reporte",
        _ => "",
    }
}

/// Métricas por categoría en el orden de las secciones y, dentro de ellas, en el de primera aparición. La comparación con competidores
/// no tiene métricas propias: repite las de otras categorías.
fn metric_columns(p: &Payload) -> Vec<(String, String)> {
    let mut cols = vec![];
    for s in &p.sections {
        let mut seen: Vec<&str> = vec![];
        for c in &p.companies {
            for k in c.categories.iter().filter(|k| k.id == s.id) {
                for m in &k.metrics {
                    if !seen.contains(&m.id.as_str()) {
                        seen.push(&m.id);
                        cols.push((s.id.clone(), m.id.clone()));
                    }
                }
            }
        }
    }
    cols
}

fn num_or_blank(p: Option<f64>) -> xlsx::Value {
    p.map_or(xlsx::Value::Blank, xlsx::Value::Num)
}

fn yes_no(b: bool, green: bool) -> xlsx::Cell {
    if !b {
        return xlsx::Cell::text("No");
    }
    xlsx::Cell { tone: if green { Tone::Good } else { Tone::None }, ..xlsx::Cell::text("Sí") }
}

/// Hoja con una fila de encabezado y una por empresa; la comparten el Excel y la tabla de la página.
fn evaluator_sheet(p: &Payload) -> xlsx::Sheet {
    // Columnas cuyo encabezado va en verde claro, para encontrarlas rápido: el veredicto de dos categorías y cuatro métricas.
    let marked_verdict = |id: &str| matches!(id, "prof" | "grow");
    let marked_metric = |s: &str, m: &str| matches!((s, m), ("prof", "net_margin") | ("cash", "fcf_margin") | ("val", "sma200") | ("val", "ret_3m"));
    let cols = metric_columns(p);
    let mut head: Vec<String> =
        ["Ticker", "Empresa", "Mercado", "Sector", "Industria", "Moneda", "Moneda de reporte", "Precio", "Capitalización", "Datos al", "Banco", "Veredicto", "Sólida", "Barata"]
            .map(String::from)
            .to_vec();
    let mut widths: Vec<f64> = vec![9.0, 32.0, 10.0, 22.0, 30.0, 9.0, 11.0, 11.0, 18.0, 12.0, 8.0, 12.0, 9.0, 9.0];
    let mut marked = vec![false; head.len()];
    for s in &p.sections {
        head.push(format!("Veredicto · {}", s.title));
        widths.push(13.0);
        marked.push(marked_verdict(&s.id));
    }
    let title: HashMap<&str, &str> = p.sections.iter().map(|s| (s.id.as_str(), s.title.as_str())).collect();
    for (section, id) in &cols {
        let def = p.metrics.get(id).cloned_default();
        let mut name = if def.name.is_empty() { id.clone() } else { def.name.clone() };
        let u = header_unit(&def.unit);
        if !u.is_empty() {
            name.push_str(&format!(" ({u})"));
        }
        head.push(format!("{} · {name}", title.get(section.as_str()).copied().unwrap_or("")));
        widths.push(16.0);
        marked.push(marked_metric(section, id));
    }
    let header: Vec<xlsx::Cell> =
        head.iter().zip(&marked).map(|(h, m)| xlsx::Cell { value: xlsx::Value::Text(h.clone()), tone: if *m { Tone::HeadGreen } else { Tone::Head }, ..Default::default() }).collect();
    let mut rows = vec![header];
    for c in &p.companies {
        let (solid, cheap) = screen(c);
        let t = |s: &str| xlsx::Cell::text(s);
        let mut row = vec![
            t(&c.ticker),
            t(&c.name),
            t(&c.universe),
            t(&c.sector),
            t(&c.industry),
            t(&c.currency),
            t(&c.fin_currency),
            xlsx::Cell { value: num_or_blank(c.price), format: "0.00".into(), ..Default::default() },
            xlsx::Cell { value: num_or_blank(c.market_cap), format: "#,##0".into(), ..Default::default() },
            t(&c.as_of),
            yes_no(c.bank, false),
            xlsx::Cell { tone: level_tone(c.verdict), ..t(verdict_text(c.verdict)) },
            yes_no(solid, true),
            yes_no(cheap, true),
        ];
        let mut metrics: HashMap<(&str, &str), &Metric> = HashMap::new();
        for k in &c.categories {
            for m in &k.metrics {
                metrics.insert((k.id.as_str(), m.id.as_str()), m);
            }
        }
        for s in &p.sections {
            let v = c.categories.iter().find(|k| k.id == s.id).map_or(Level::Na, |k| k.verdict);
            row.push(xlsx::Cell { tone: level_tone(v), ..t(&pill_text(v, "", &s.labels)) });
        }
        for (section, id) in &cols {
            let Some(m) = metrics.get(&(section.as_str(), id.as_str())) else {
                row.push(xlsx::Cell::default());
                continue;
            };
            let unit = p.metrics.get(id).map_or("", |d| d.unit.as_str());
            let mut cell = xlsx::Cell { value: num_or_blank(m.value), format: xlsx_format(unit).into(), tone: level_tone(m.level) };
            if !m.text.is_empty() {
                cell.value = xlsx::Value::Text(m.text.clone());
                cell.format = String::new();
            }
            row.push(cell);
        }
        rows.push(row);
    }
    xlsx::Sheet { name: "Empresas".into(), widths, rows, freeze_cols: 2 }
}

fn evaluator_xlsx(p: &Payload) -> Result<Vec<u8>> {
    let mut sh = evaluator_sheet(p);
    sh.rows.push(vec![]);
    sh.rows.push(vec![xlsx::Cell::text(XLSX_NOTE)]);
    xlsx::write(&sh)
}

fn full_cell(c: &xlsx::Cell) -> Value {
    let (mut t, mut n) = (String::new(), false);
    match &c.value {
        xlsx::Value::Text(s) => t = s.clone(),
        xlsx::Value::Num(v) => {
            let (digits, suffix) = match c.format.as_str() {
                r#"0.0"%""# => (1, " %"),
                r#"0.00"×""# => (2, "×"),
                r#"0.0" años""# => (1, " años"),
                "#,##0" => (0, ""),
                _ => (2, ""),
            };
            // El signo se antepone aunque es-AR ya lo trae: el sitio publicado muestra «--».
            t = format!("{}{}{suffix}", if *v < 0.0 { "-" } else { "" }, es_num(*v, digits));
            n = true;
        }
        xlsx::Value::Blank => {}
    }
    let k = match c.tone {
        Tone::Good => "good",
        Tone::Warn => "warn",
        Tone::Bad => "bad",
        _ => "",
    };
    let mut m = serde_json::Map::new();
    m.insert("t".into(), t.into());
    if n {
        m.insert("n".into(), true.into());
    }
    if !k.is_empty() {
        m.insert("k".into(), k.into());
    }
    Value::Object(m)
}

/// Tabla completa para la página: las mismas filas y columnas del Excel, con el color de cada celda y los encabezados destacados.
fn full_table(sh: &xlsx::Sheet) -> Value {
    let head: Vec<Value> = sh.rows[0]
        .iter()
        .map(|c| {
            let s = match &c.value {
                xlsx::Value::Text(s) => s.trim().to_string(),
                _ => String::new(),
            };
            if c.tone == Tone::HeadGreen {
                json!({"t": s, "g": true})
            } else {
                json!({"t": s})
            }
        })
        .collect();
    let rows: Vec<Value> = sh.rows[1..].iter().map(|r| Value::Array(r.iter().map(full_cell).collect())).collect();
    json!({"head": nv(head), "rows": nv(rows)})
}

impl Builder {
    pub(crate) fn evaluator(&self, p: Option<&Payload>) -> Result<()> {
        let Some(p) = p else {
            return self.missing("evaluador.html", "evaluador", "No se pudo cargar el JSON del evaluador. Ejecute topwx evaluator (o el pipeline) en backend/ y vuelva a generar el sitio.");
        };
        let (body, rows) = list_page(p);
        self.table_rows("evaluador", &rows)?;
        self.write("evaluador.html", "evaluador", "evaluador", body)?;
        self.write_public(FULL_TABLE_FILE, &full_table(&evaluator_sheet(p)))?;
        super::write_file(&self.public.join(XLSX_FILE), &evaluator_xlsx(p)?)?;
        self.companies(p)
    }

    /// Escribe empresa, la única página de detalle, y public/empresas/<TICKER>.json con la ficha ya formateada de cada empresa.
    fn companies(&self, p: &Payload) -> Result<()> {
        self.write("empresa.html", "empresa", "evaluador", Value::Null)?;
        self.reset_public("empresas")?;
        for c in &p.companies {
            self.write_public(&format!("empresas/{}.json", company_key(&c.ticker)), &company_page(c, p))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metric(id: &str, value: Option<f64>, level: Level) -> Metric {
        Metric { id: id.into(), value, level, label: String::new(), text: String::new(), note: String::new(), series: vec![], low: None, high: None }
    }

    fn def(unit: &str) -> MetricDef {
        MetricDef { name: "N".into(), unit: unit.into(), why: String::new() }
    }

    #[test]
    fn amounts_and_metric_units() {
        assert_eq!((money(Some(1.5e12), "USD"), money(Some(-2.5e8), ""), money(Some(1234.0), ""), money(None, "USD")), ("1.500 B USD".into(), "-250 M".into(), "1.234".into(), "n/d".into()));
        assert_eq!(money(Some(5e9), ""), "5,0 B");
        let m = metric("sma200", Some(2.74), Level::Good);
        assert_eq!(format_metric(&m, &def("pct"), ""), "+2,7 %");
        assert_eq!(format_metric(&metric("roe", Some(18.25), Level::Good), &def("pct"), ""), "18,2 %");
        assert_eq!(format_metric(&metric("x", Some(1.0), Level::Good), &def("x"), ""), "1,00×");
        assert_eq!(format_metric(&metric("x", Some(3.0), Level::Good), &def("years"), ""), "3,0 años");
        assert_eq!(format_metric(&metric("x", None, Level::Na), &def("pct"), ""), "n/d");
        let mut net = metric("net_cash", Some(-3e9), Level::Good);
        net.label = "Caja neta".into();
        assert_eq!(format_metric(&net, &def("money"), "USD"), "3,0 B USD");
        net.text = "texto".into();
        assert_eq!(format_metric(&net, &def("money"), "USD"), "texto");
    }

    #[test]
    fn pills_use_own_text_or_section_labels() {
        let labels = ["Barata".to_string(), "Media".to_string(), "Cara".to_string()];
        assert_eq!((pill_text(Level::Good, "", &labels), pill_text(Level::Bad, "", &labels), pill_text(Level::Warn, "Mi texto", &labels)), ("Barata".into(), "Cara".into(), "Mi texto".into()));
        assert_eq!((pill_text(Level::Info, "", &labels), pill_text(Level::Na, "", &labels)), ("Informativo".into(), "Sin datos".into()));
        assert_eq!(pill_text(Level::Good, "", &Default::default()), "Bien");
    }

    #[test]
    fn spark_needs_two_points_and_draws_the_zero_line() {
        assert_eq!(spark_svg(&[Some(1.0), None], &["a".into(), "b".into()], "x"), "");
        let svg = spark_svg(&[Some(-1.0), None, Some(2.0)], &["2023".into(), "2024".into(), "2025".into()], "Ingresos <b>");
        assert!(svg.starts_with(r#"<svg viewBox="0 0 300 72" role="img" aria-label="Evolución de Ingresos &lt;b&gt;: 2023, 2024, 2025">"#));
        assert!(svg.contains(r#"<line class="zero" x1="0" x2="300" y1="44.7" y2="44.7"/>"#), "{svg}");
        assert!(svg.contains(r#"<polyline points="12.0,62.0 288.0,10.0"/>"#), "{svg}");
        assert!(svg.contains(r#"<circle cx="288.0" cy="10.0" r="5"><title>2025: 2,0</title></circle>"#));
        assert!(svg.ends_with(r#"</svg><div class="years"><span>2023</span><span>2024</span><span>2025</span></div>"#));
    }

    #[test]
    fn company_keys_are_safe_file_names() {
        assert_eq!((company_key("brk-b"), company_key("A/B C")), ("BRK-B".into(), "A_B_C".into()));
        assert_eq!(company_href("x"), "empresa.html#X");
    }

    #[test]
    fn full_cells_keep_the_double_minus_of_the_published_site() {
        let c = xlsx::Cell { value: xlsx::Value::Num(-26.2), format: r#"0.0"%""#.into(), tone: Tone::Bad };
        assert_eq!(full_cell(&c).to_string(), r##"{"t":"--26,2 %","n":true,"k":"bad"}"##);
        let g = xlsx::Cell { value: xlsx::Value::Num(1234567.0), format: "#,##0".into(), tone: Tone::None };
        assert_eq!(full_cell(&g).to_string(), r#"{"t":"1.234.567","n":true}"#);
        assert_eq!(full_cell(&xlsx::Cell::default()).to_string(), r#"{"t":""}"#);
    }
}
