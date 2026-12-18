// Página del Visor: el backend arma la estructura (pestañas y encabezados con sus filtros) y, por sección, un JSON con los valores crudos
// y las celdas ya formateadas (public/visor/<sección>.json). visor.js baja la sección que se ve y pinta solo la página actual, así el
// HTML no lleva cientos de filas.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use anyhow::{bail, Result};
use regex::Regex;
use serde_json::{json, Value};

use super::table::nv;
use super::fmt::ticker_url;
use super::Builder;
use crate::visor::{Payload, Section};

const VISOR_DIR: &str = "visor";

const TEXT_COLS: [&str; 5] = ["ticker", "nombre", "sector", "categoria", "vs_spy"];

fn is_text(col: &str) -> bool {
    TEXT_COLS.contains(&col)
}

fn label(col: &str) -> String {
    if let Some(m) = Regex::new(r"^ret_(\d+)([my])$").expect("regex").captures(col) {
        return format!("{}{}", &m[1], if &m[2] == "y" { "a" } else { "m" });
    }
    if let Some(year) = col.strip_prefix("anio_") {
        return year.to_string();
    }
    match col {
        "ticker" => "Ticker",
        "nombre" => "Nombre",
        "sector" => "Sector",
        "categoria" => "Categoría",
        "market_cap_B" => "Cap. (B)",
        "aum_B" => "AUM (B)",
        "expense_ratio" => "TER %",
        "sharpe" => "Sharpe",
        "beta" => "Beta",
        "max_drawdown" => "Máx. caída 5a",
        "dist_max52" => "Dist. máx 52s",
        "vs_ma200" => "vs MA200",
        "rel_spy_1y" => "vs SPY 1a",
        "rel_spy_3y" => "vs SPY 3a",
        "dividend_yield" => "Dividendo",
        "ytd" => "YTD",
        "ytd_spy" => "YTD SPY",
        "ytd_vs_spy" => "YTD vs SPY",
        "vs_spy" => "vs SPY",
        "verdes" => "Verdes",
        "fundada" => "Fundada",
        "anualizado_5a" => "Anualizado 5a",
        "acumulado_5a" => "Acumulado 5a",
        _ => col,
    }
    .to_string()
}

/// Un número como lo imprime `fmt.Sprint` de Go: el más corto que lo recupera, con exponente desde 1e6 o bajo 1e-4.
fn sprint_f64(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    let e = format!("{x:e}");
    let (mant, exp) = e.split_once('e').expect("exponente");
    let exp: i32 = exp.parse().expect("exponente");
    if exp < -4 || exp >= 6 {
        return format!("{mant}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs());
    }
    crate::gojson::fixed(x)
}

/// Entero con el separador de miles «.» del locale «es», solo desde 5 dígitos (5122, 12.345).
fn group_es(n: f64) -> String {
    let r = n.round();
    let s = format!("{:.0}", r.abs());
    let mut out = String::new();
    if s.len() >= 5 {
        for (i, c) in s.chars().enumerate() {
            if i > 0 && (s.len() - i) % 3 == 0 {
                out.push('.');
            }
            out.push(c);
        }
    } else {
        out = s;
    }
    if r < 0.0 {
        format!("-{out}")
    } else {
        out
    }
}

fn format(sec: &Section, col: &str, v: &Value) -> String {
    let n = match v {
        Value::Null => return String::new(),
        Value::Number(n) => n.as_f64().expect("número"),
        Value::String(s) => return s.clone(),
        other => return other.to_string(),
    };
    match sec.fmt.get(col).map(String::as_str) {
        Some("pct") => format!("{n:.1}%"),
        Some("dec") => format!("{n:.2}"),
        Some("int") => group_es(n),
        _ => sprint_f64(n),
    }
}

fn compare(op: &str, a: f64, b: f64) -> bool {
    match op {
        ">" => a > b,
        ">=" => a >= b,
        "<=" => a <= b,
        _ => false,
    }
}

/// «pos», «neg» o "" según las reglas de la sección (signo, umbral o SUPERA / NO SUPERA).
fn cell_class(sec: &Section, col: &str, v: &Value) -> &'static str {
    if v.is_null() {
        return "";
    }
    let n = v.as_f64();
    if sec.sign.iter().any(|c| c == col) {
        return match n {
            Some(n) if n > 0.0 => "pos",
            Some(n) if n < 0.0 => "neg",
            _ => "",
        };
    }
    if let Some((op, limit)) = sec.thr.get(col) {
        return if n.is_some_and(|n| compare(op, n, *limit)) { "pos" } else { "" };
    }
    if col == "vs_spy" {
        match v.as_str() {
            Some("SUPERA") => return "pos",
            Some("NO SUPERA") => return "neg",
            _ => {}
        }
    }
    ""
}

fn align_class(col: &str) -> &'static str {
    match col {
        "nombre" => "name",
        c if !is_text(c) => "r",
        _ => "",
    }
}

/// Cuerpo de la página y un JSON por sección.
fn page(p: &Payload) -> Result<(Value, Vec<(String, Value)>)> {
    let mut sections = vec![];
    let mut data = vec![];
    for s in &p.sections {
        let mut cols = vec![];
        let mut text = vec![];
        for c in &s.cols {
            let kind = match () {
                _ if c == "vs_spy" => "select",
                _ if is_text(c) => "text",
                _ => "range",
            };
            cols.push(json!({"Name": c, "Label": label(c), "Text": is_text(c), "Kind": kind}));
            text.push(is_text(c));
        }
        let mut cells = vec![];
        for (i, r) in s.rows.iter().enumerate() {
            if r.len() != s.cols.len() {
                bail!("sección {}: la fila {i} tiene {} celdas y hay {} columnas", s.id, r.len(), s.cols.len());
            }
            let row: Vec<Value> = s
                .cols
                .iter()
                .zip(r)
                .map(|(col, v)| {
                    let t = format(s, col, v);
                    let mut cell = serde_json::Map::new();
                    cell.insert("t".into(), t.clone().into());
                    let class = format!("{} {}", cell_class(s, col, v), align_class(col));
                    if !class.trim().is_empty() {
                        cell.insert("c".into(), class.trim().into());
                    }
                    match col.as_str() {
                        "ticker" => drop(cell.insert("h".into(), ticker_url(&s.id, &t).into())),
                        "nombre" => drop(cell.insert("n".into(), t.into())),
                        _ => {}
                    }
                    Value::Object(cell)
                })
                .collect();
            cells.push(Value::Array(row));
        }
        sections.push(json!({"ID": s.id, "Label": s.label, "Count": s.rows.len(), "Cols": cols}));
        data.push((s.id.clone(), json!({"id": s.id, "cols": s.cols, "text": nv(text.into_iter().map(Value::Bool).collect()), "search": s.search, "rows": s.rows, "cells": nv(cells)})));
    }
    Ok((json!({"Date": p.date, "Sections": nv(sections)}), data))
}

impl Builder {
    pub(crate) fn visor(&self, p: Option<&Payload>) -> Result<()> {
        let Some(p) = p else {
            return self.missing("visor.html", "visor", "No se pudo cargar el JSON del Visor. Ejecute topwx visor (o el pipeline) en backend/ y vuelva a generar el sitio.");
        };
        let (body, data) = page(p)?;
        self.reset_public(VISOR_DIR)?;
        for (id, sd) in data {
            self.write_public(&format!("{VISOR_DIR}/{id}.json"), &sd)?;
        }
        self.write("visor.html", "visor", "visor", body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload() -> Payload {
        serde_json::from_str(
            r#"{"generated_at":"2026-11-18T20:30:04","date":"2026-11-18","ref":"SPY","ref_ytd":1,"rf":0.04,"sections":[
 {"id":"acciones","label":"Acciones","cols":["ticker","nombre","market_cap_B","ret_3m","ret_1y","sharpe","vs_spy","fundada"],
  "rows":[["AAPL","Apple",3500.4,12.34,-1.26,1.5,"SUPERA",1976],["MSFT","Microsoft",12345.6,null,0,0.5,"NO SUPERA",1975]],
  "fmt":{"market_cap_B":"int","ret_3m":"pct","ret_1y":"pct","sharpe":"dec"},"sign":["ret_3m","ret_1y"],"thr":{"sharpe":[">",1]},"search":[0,1]}]}"#,
        )
        .unwrap()
    }

    #[test]
    fn labels_and_kinds() {
        assert_eq!((label("ret_3m"), label("ret_5y"), label("anio_2024"), label("market_cap_B"), label("x")), ("3m".into(), "5a".into(), "2024".into(), "Cap. (B)".into(), "x".into()));
        let (body, data) = page(&payload()).unwrap();
        assert_eq!(body["Sections"][0]["Count"], 2);
        assert_eq!(body["Sections"][0]["Cols"][6], json!({"Name": "vs_spy", "Label": "vs SPY", "Text": true, "Kind": "select"}));
        assert_eq!(body["Sections"][0]["Cols"][3]["Kind"], "range");
        assert_eq!(data[0].1["text"][0], true);
    }

    #[test]
    fn cells_are_formatted_and_colored() {
        let (_, data) = page(&payload()).unwrap();
        let c = &data[0].1["cells"];
        assert_eq!(c[0][0], json!({"t": "AAPL", "h": "https://stockanalysis.com/stocks/aapl/"}));
        assert_eq!(c[0][1], json!({"t": "Apple", "c": "name", "n": "Apple"}));
        assert_eq!(c[0][2], json!({"t": "3500", "c": "r"}));
        assert_eq!(c[1][2], json!({"t": "12.346", "c": "r"}));
        assert_eq!(c[0][3], json!({"t": "12.3%", "c": "pos r"}));
        assert_eq!(c[0][4], json!({"t": "-1.3%", "c": "neg r"}));
        assert_eq!(c[1][3], json!({"t": "", "c": "r"}));
        assert_eq!(c[1][4], json!({"t": "0.0%", "c": "r"}));
        assert_eq!(c[0][5], json!({"t": "1.50", "c": "pos r"}));
        assert_eq!(c[1][5], json!({"t": "0.50", "c": "r"}));
        assert_eq!(c[0][6], json!({"t": "SUPERA", "c": "pos"}));
        assert_eq!(c[1][6]["c"], "neg");
        assert_eq!(c[0][7], json!({"t": "1976", "c": "r"}));
        assert_eq!(data[0].1["rows"][0][2], 3500.4);
    }

    #[test]
    fn rows_must_match_columns() {
        let mut p = payload();
        p.sections[0].rows[1].pop();
        assert!(page(&p).unwrap_err().to_string().contains("la fila 1 tiene 7 celdas y hay 8 columnas"));
    }

    #[test]
    fn go_style_number_printing() {
        assert_eq!((sprint_f64(1892.0), sprint_f64(0.5), sprint_f64(1e21), sprint_f64(1.5e-7), sprint_f64(-3.25)), ("1892".into(), "0.5".into(), "1e+21".into(), "1.5e-07".into(), "-3.25".into()));
        assert_eq!((sprint_f64(123456.0), sprint_f64(1234567.0)), ("123456".into(), "1.234567e+06".into()));
        assert_eq!((group_es(5122.4), group_es(-12345.0), group_es(999.0)), ("5122".into(), "-12.345".into(), "999".into()));
    }
}
