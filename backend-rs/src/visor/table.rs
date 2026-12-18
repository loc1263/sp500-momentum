// Tabla del Visor: perfiles de columnas, reglas de color, formato y secciones de instrumentos.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::metrics::{Metrics, MONTHS, REL_YEARS, YEARS};
use super::universe::Static;
use crate::config;

pub const STOCKS: &str = "acciones";
pub const ETFS: &str = "etf";
pub const VETERANS: &str = "veteranas";

/// Años calendario que muestra la sección de veteranas (y sobre los que se acumula y anualiza).
pub const CAL_YEARS_SHOWN: i32 = 5;

#[derive(Debug, Clone, Copy)]
pub struct Profile {
    pub id: &'static str,
    pub label: &'static str,
}

impl Profile {
    pub fn is_etf(&self) -> bool {
        self.id == ETFS
    }

    pub fn is_veteran(&self) -> bool {
        self.id == VETERANS
    }
}

pub const PROFILES: [Profile; 3] = [Profile { id: STOCKS, label: "Acciones" }, Profile { id: ETFS, label: "ETF" }, Profile { id: VETERANS, label: "Más de 50 años" }];

pub struct Rule {
    pub op: &'static str,
    pub limit: f64,
}

pub fn green_rule(col: &str) -> Option<Rule> {
    Some(match col {
        "sharpe" => Rule { op: ">", limit: 1.0 },
        "max_drawdown" => Rule { op: ">=", limit: -25.0 },
        "dist_max52" => Rule { op: ">=", limit: -10.0 },
        "dividend_yield" => Rule { op: ">=", limit: 2.0 },
        "expense_ratio" => Rule { op: "<=", limit: 0.20 },
        _ => return None,
    })
}

pub const BEATS: &str = "SUPERA";
pub const NOT_BEATS: &str = "NO SUPERA";

pub fn is_sign_col(col: &str) -> bool {
    ((col.starts_with("ret_") || col.starts_with("anio_") || col == "anualizado_5a" || col == "acumulado_5a" || col.starts_with("ytd") || col.starts_with("rel_spy")) && col != "ytd_spy")
        || col == "vs_ma200"
}

pub fn format_of(col: &str) -> &'static str {
    if col.starts_with("ret_")
        || col.starts_with("anio_")
        || col == "anualizado_5a"
        || col == "acumulado_5a"
        || col.starts_with("ytd")
        || col.starts_with("rel_spy")
        || ["max_drawdown", "dist_max52", "vs_ma200", "dividend_yield"].contains(&col)
    {
        "pct"
    } else if ["sharpe", "beta", "expense_ratio"].contains(&col) {
        "dec"
    } else if col == "market_cap_B" || col == "aum_B" {
        "int"
    } else {
        ""
    }
}

impl Rule {
    fn ok(&self, v: f64) -> bool {
        match self.op {
            ">" => v > self.limit,
            ">=" => v >= self.limit,
            _ => v <= self.limit,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Instrument {
    pub ticker: String,
    pub sector: String,
    pub category: String,
    pub stat: Static,
    pub leveraged: bool,
    pub m: Metrics,
}

pub struct Ref {
    /// Último año calendario completo (el de las columnas `anio_` de las veteranas).
    pub last_year: i32,
    pub ytd: f64,
    pub rets: BTreeMap<usize, Option<f64>>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Section {
    pub id: String,
    pub label: String,
    pub cols: Vec<String>,
    pub rows: Vec<Vec<Value>>,
    pub fmt: BTreeMap<String, String>,
    pub sign: Vec<String>,
    pub thr: BTreeMap<String, (String, f64)>,
    pub search: Vec<usize>,
}

const TEXT_COLS: [&str; 5] = ["ticker", "nombre", "sector", "categoria", "vs_spy"];

fn columns(p: &Profile, r: &Ref) -> Vec<String> {
    let mut cols: Vec<String> = if p.is_veteran() {
        let mut c: Vec<String> = ["ticker", "nombre", "sector", "fundada"].map(String::from).to_vec();
        c.extend((r.last_year - CAL_YEARS_SHOWN + 1..=r.last_year).map(|y| format!("anio_{y}")));
        c.extend(["ytd", "anualizado_5a", "acumulado_5a", "market_cap_B"].map(String::from));
        return c;
    } else {
        vec!["ticker".into(), "nombre".into()]
    };
    if p.is_etf() {
        cols.extend(["categoria", "aum_B", "expense_ratio"].map(String::from));
    } else {
        cols.extend(["sector", "categoria", "market_cap_B"].map(String::from));
    }
    cols.extend(MONTHS.iter().map(|m| format!("ret_{m}m")));
    cols.extend(YEARS.iter().map(|y| format!("ret_{y}y")));
    cols.extend(["sharpe", "beta", "max_drawdown", "dist_max52", "vs_ma200"].map(String::from));
    cols.extend(REL_YEARS.iter().map(|y| format!("rel_spy_{y}y")));
    cols.extend(["dividend_yield", "ytd", "ytd_spy", "ytd_vs_spy", "vs_spy", "verdes"].map(String::from));
    cols
}

pub fn build(p: &Profile, ins: &[Instrument], r: &Ref, cfg: &config::Visor, explicit: &std::collections::HashSet<String>) -> Section {
    let cols = columns(p, r);
    let mut sec = Section { id: p.id.into(), label: p.label.into(), cols: cols.clone(), rows: vec![], fmt: BTreeMap::new(), sign: vec![], thr: BTreeMap::new(), search: vec![] };
    for (i, c) in cols.iter().enumerate() {
        let f = format_of(c);
        if !f.is_empty() {
            sec.fmt.insert(c.clone(), f.into());
        }
        if is_sign_col(c) {
            sec.sign.push(c.clone());
        }
        if let Some(rule) = green_rule(c) {
            sec.thr.insert(c.clone(), (rule.op.into(), rule.limit));
        }
        if TEXT_COLS.contains(&c.as_str()) {
            sec.search.push(i);
        }
    }
    let mut rows: Vec<(f64, Vec<Value>)> = Vec::new();
    for inst in ins {
        let size = if p.is_etf() {
            if inst.leveraged && !explicit.contains(&inst.ticker) && !cfg.include_leveraged {
                continue;
            }
            inst.stat.aum
        } else {
            let cap_min = if p.is_veteran() { cfg.veteran_cap_min_billions } else { cfg.cap_min_billions };
            match inst.stat.market_cap {
                Some(c) if c >= cap_min * 1e9 => Some(c),
                _ => continue,
            }
        };
        let mut v = values(p, inst, r, cfg);
        if !p.is_veteran() {
            let g = greens(&v);
            v.insert("verdes".into(), json!(g));
        }
        rows.push((size.unwrap_or(-1.0), cols.iter().map(|c| v.get(c).cloned().unwrap_or(Value::Null)).collect()));
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    sec.rows = rows.into_iter().map(|(_, r)| r).collect();
    sec
}

fn num(v: Option<f64>) -> Value {
    v.map_or(Value::Null, Value::from)
}

fn text(s: &str) -> Value {
    if s.is_empty() {
        Value::Null
    } else {
        Value::from(s)
    }
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn veteran_values(inst: &Instrument, r: &Ref) -> HashMap<String, Value> {
    let mut v: HashMap<String, Value> = HashMap::new();
    v.insert("ticker".into(), inst.ticker.clone().into());
    v.insert("nombre".into(), truncate(&inst.stat.name, 40).into());
    v.insert("sector".into(), text(&inst.sector));
    if inst.stat.founded > 0 {
        v.insert("fundada".into(), inst.stat.founded.into());
    }
    for y in r.last_year - CAL_YEARS_SHOWN + 1..=r.last_year {
        if let Some(x) = inst.m.cal_years.get(&y) {
            v.insert(format!("anio_{y}"), (*x).into());
        }
    }
    v.insert("ytd".into(), num(inst.m.ytd));
    let (cum, ann) = super::metrics::compound_returns(&inst.m.cal_years, r.last_year - CAL_YEARS_SHOWN + 1, r.last_year);
    v.insert("anualizado_5a".into(), num(ann));
    v.insert("acumulado_5a".into(), num(cum));
    v.insert("market_cap_B".into(), num(inst.stat.market_cap.map(|c| c / 1e9)));
    v
}

fn values(p: &Profile, inst: &Instrument, r: &Ref, cfg: &config::Visor) -> HashMap<String, Value> {
    if p.is_veteran() {
        return veteran_values(inst, r);
    }
    let m = &inst.m;
    let mut v: HashMap<String, Value> = HashMap::new();
    v.insert("ticker".into(), inst.ticker.clone().into());
    v.insert("nombre".into(), truncate(&inst.stat.name, 40).into());
    if p.is_etf() {
        v.insert("categoria".into(), inst.category.clone().into());
        v.insert("aum_B".into(), num(inst.stat.aum.map(|a| a / 1e9)));
        v.insert("expense_ratio".into(), num(inst.stat.expense_ratio));
    } else {
        v.insert("sector".into(), text(&inst.sector));
        let cap = inst.stat.market_cap.unwrap_or(0.0);
        v.insert("categoria".into(), if cap >= cfg.cap_mega_billions * 1e9 { "Mega cap" } else { "Super large cap" }.into());
        v.insert("market_cap_B".into(), num(inst.stat.market_cap.map(|c| c / 1e9)));
    }
    for k in MONTHS {
        v.insert(format!("ret_{k}m"), num(m.ret_months.get(&k).copied().flatten()));
    }
    for y in YEARS {
        v.insert(format!("ret_{y}y"), num(m.ret_years.get(&y).copied().flatten()));
    }
    if let (Some(cagr), Some(vol)) = (m.cagr3, m.volatility) {
        if vol != 0.0 {
            v.insert("sharpe".into(), ((cagr - cfg.rf) / vol).into());
        }
    }
    v.insert("beta".into(), num(m.beta));
    v.insert("max_drawdown".into(), num(m.max_drawdown));
    v.insert("dist_max52".into(), num(m.dist_max52));
    v.insert("vs_ma200".into(), num(m.vs_ma200));
    v.insert("dividend_yield".into(), num(m.div_yield));
    v.insert("ytd".into(), num(m.ytd));
    for y in REL_YEARS {
        if let (Some(Some(ret)), Some(Some(spy))) = (m.ret_years.get(&y), r.rets.get(&y)) {
            v.insert(format!("rel_spy_{y}y"), (ret - spy).into());
        }
    }
    v.insert("ytd_spy".into(), r.ytd.into());
    if let Some(y) = m.ytd {
        let diff = y - r.ytd;
        v.insert("ytd_vs_spy".into(), diff.into());
        v.insert("vs_spy".into(), if diff > 0.0 { BEATS } else { NOT_BEATS }.into());
    }
    v
}

/// Cantidad de columnas «verdes» de una fila, con las mismas reglas que aplica el frontend.
pub fn greens(v: &HashMap<String, Value>) -> usize {
    v.iter()
        .filter(|(c, x)| {
            if is_sign_col(c) {
                x.as_f64().is_some_and(|f| f > 0.0)
            } else if c.as_str() == "vs_spy" {
                x.as_str() == Some(BEATS)
            } else {
                green_rule(c).is_some_and(|rule| x.as_f64().is_some_and(|f| rule.ok(f)))
            }
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use std::collections::HashSet;

    fn inst(ticker: &str, over: impl Fn(&mut Instrument)) -> Instrument {
        let mut i = Instrument {
            ticker: ticker.into(),
            stat: Static { name: "Demo".into(), market_cap: Some(250e9), ..Default::default() },
            m: Metrics {
                ytd: Some(12.0),
                cagr3: Some(13.0),
                volatility: Some(10.0),
                max_drawdown: Some(-20.0),
                ret_years: BTreeMap::from([(1, Some(20.0)), (3, Some(60.0))]),
                ..Default::default()
            },
            ..Default::default()
        };
        over(&mut i);
        i
    }

    fn test_ref() -> Ref {
        Ref { last_year: 2025, ytd: 8.0, rets: BTreeMap::from([(1, Some(10.0)), (3, Some(40.0))]) }
    }

    fn col(s: &Section, name: &str) -> usize {
        s.cols.iter().position(|c| c == name).unwrap()
    }

    #[test]
    fn stocks_are_filtered_classified_and_sorted_by_market_cap() {
        let ins = [inst("AAA", |i| i.stat.market_cap = Some(150e9)), inst("BBB", |_| {}), inst("CCC", |i| i.stat.market_cap = Some(50e9)), inst("PREF", |i| i.stat.market_cap = None)];
        let sec = build(&PROFILES[0], &ins, &test_ref(), &Config::default().visor, &HashSet::new());
        assert_eq!(sec.rows.iter().map(|r| r[0].as_str().unwrap()).collect::<Vec<_>>(), ["BBB", "AAA"]);
        let c = col(&sec, "categoria");
        assert_eq!((sec.rows[0][c].as_str(), sec.rows[1][c].as_str()), (Some("Mega cap"), Some("Super large cap")));
        let row = &sec.rows[0];
        assert!((row[col(&sec, "sharpe")].as_f64().unwrap() - 1.0).abs() < 1e-9);
        assert_eq!((row[col(&sec, "ytd_vs_spy")].as_f64(), row[col(&sec, "vs_spy")].as_str()), (Some(4.0), Some(BEATS)));
        assert_eq!((row[col(&sec, "rel_spy_1y")].as_f64(), row[col(&sec, "rel_spy_3y")].as_f64()), (Some(10.0), Some(20.0)));
        assert_eq!(sec.thr["sharpe"], (">".to_string(), 1.0));
        assert_eq!(sec.fmt["ytd"], "pct");
    }

    #[test]
    fn etfs_drop_leveraged_unless_requested_or_configured() {
        let etf = |tk: &str, aum: f64, lev: bool| inst(tk, move |i| {
            i.stat.market_cap = None;
            i.stat.aum = Some(aum);
            i.leveraged = lev;
        });
        let ins = [etf("SPY", 800e9, false), etf("LEV", 30e9, true), etf("MINE", 20e9, true)];
        let tickers = |s: &Section| s.rows.iter().map(|r| r[0].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let mut cfg = Config::default().visor;
        let sec = build(&PROFILES[1], &ins, &test_ref(), &cfg, &HashSet::from(["MINE".to_string()]));
        assert_eq!(tickers(&sec), ["SPY", "MINE"]);
        cfg.include_leveraged = true;
        assert_eq!(tickers(&build(&PROFILES[1], &ins, &test_ref(), &cfg, &HashSet::new())).len(), 3);
    }

    #[test]
    fn greens_follow_the_frontend_rules() {
        let v: HashMap<String, Value> = [
            ("ret_1m", json!(5.0)),
            ("ret_2m", json!(-2.0)),
            ("ret_3m", Value::Null),
            ("sharpe", json!(1.0)),
            ("max_drawdown", json!(-20.0)),
            ("expense_ratio", json!(0.1)),
            ("dividend_yield", json!(1.0)),
            ("vs_spy", json!(BEATS)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        assert_eq!(greens(&v), 4);
    }

    #[test]
    fn column_kinds_and_formats() {
        for c in ["ret_3m", "ytd", "rel_spy_1y", "vs_ma200", "ytd_vs_spy"] {
            assert!(is_sign_col(c), "{c}");
        }
        assert!(!is_sign_col("ytd_spy") && !is_sign_col("sharpe"));
        assert_eq!((format_of("aum_B"), format_of("sharpe"), format_of("dividend_yield"), format_of("nombre")), ("int", "dec", "pct", ""));
    }

    #[test]
    fn veteran_section_shows_five_calendar_years_and_compounds_them() {
        let cal: BTreeMap<i32, f64> = (2021..=2025).map(|y| (y, 10.0)).collect();
        let i = inst("OLD", |i| {
            i.stat.founded = 1900;
            i.m.cal_years = cal.clone();
            i.sector = "Industrials".into();
        });
        let sec = build(&PROFILES[2], &[i], &test_ref(), &Config::default().visor, &HashSet::new());
        assert_eq!(sec.cols[4..9], ["anio_2021", "anio_2022", "anio_2023", "anio_2024", "anio_2025"]);
        let row = &sec.rows[0];
        assert_eq!(row[col(&sec, "fundada")], json!(1900));
        assert!((row[col(&sec, "acumulado_5a")].as_f64().unwrap() - (1.1f64.powi(5) - 1.0) * 100.0).abs() < 1e-9);
        assert!((row[col(&sec, "anualizado_5a")].as_f64().unwrap() - 10.0).abs() < 1e-9);
        assert!(!sec.cols.contains(&"verdes".to_string()));
    }
}
