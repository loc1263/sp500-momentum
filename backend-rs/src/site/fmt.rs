// Formato numérico es-AR de las páginas (el frontend no reformatea: pinta lo que arma el backend): coma decimal, punto de miles desde
// 4 dígitos, porcentajes con signo y montos abreviados (M / B).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::cmp::Ordering;

use crate::gojson;
use crate::visor;

pub const ND: &str = "n/d";

/// Formatea con exactamente `digits` decimales: 1234.567 -> «1.234,57».
pub fn es_num(v: f64, digits: usize) -> String {
    let s = format!("{:.*}", digits, v.abs());
    let (int_part, frac) = s.split_once('.').map_or((s.as_str(), ""), |(i, f)| (i, f));
    let mut out = String::new();
    for (i, c) in int_part.chars().enumerate() {
        if i > 0 && (int_part.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    if !frac.is_empty() {
        out.push(',');
        out.push_str(frac);
    }
    if v < 0.0 && !s.trim_matches(|c| c == '0' || c == '.').is_empty() {
        out.insert(0, '-');
    }
    out
}

pub fn deref_or(p: Option<f64>, f: impl Fn(f64) -> String) -> String {
    p.map_or_else(|| ND.to_string(), f)
}

/// Una fracción como porcentaje con signo explícito (0,123 -> «+12,3%»).
pub fn pct_frac(p: Option<f64>, digits: usize) -> String {
    deref_or(p, |v| format!("{}{}%", if v < 0.0 { "-" } else { "+" }, es_num((v * 100.0).abs(), digits)))
}

/// Una fracción como porcentaje sin signo (0,25 -> «25,0%»).
pub fn share(v: f64, digits: usize) -> String {
    format!("{}%", es_num(v * 100.0, digits))
}

pub fn dec(p: Option<f64>, digits: usize) -> String {
    deref_or(p, |v| es_num(v, digits))
}

pub fn usd(p: Option<f64>) -> String {
    dec(p, 2)
}

pub fn billions(p: Option<f64>) -> String {
    deref_or(p, |v| es_num(v / 1e9, 0))
}

/// Abrevia un patrimonio: 12,3 B (miles de millones) o 450 M.
pub fn aum(p: Option<f64>) -> String {
    deref_or(p, |v| if v >= 1e9 { format!("{} B", es_num(v / 1e9, 1)) } else { format!("{} M", es_num(v / 1e6, 0)) })
}

pub fn sign_class(p: Option<f64>) -> &'static str {
    match p {
        Some(v) if v > 0.0 => "pos",
        Some(v) if v < 0.0 => "neg",
        _ => "",
    }
}

/// Clase de una celda numérica alineada a la derecha, con el color del signo: «r», «r pos» o «r neg».
pub fn num_class(p: Option<f64>) -> String {
    match sign_class(p) {
        "" => "r".into(),
        c => format!("r {c}"),
    }
}

/// Valor crudo para ordenar (data-v): decimal con punto, sin formato.
pub fn fnum(v: f64) -> String {
    gojson::fixed(v)
}

pub fn v_of(p: Option<f64>) -> String {
    p.map_or_else(String::new, fnum)
}

/// Enlace de un ticker en stockanalysis.com (acciones o ETFs).
pub fn ticker_url(section_id: &str, ticker: &str) -> String {
    let kind = if section_id == visor::ETFS { "etf" } else { "stocks" };
    format!("https://stockanalysis.com/{kind}/{}/", ticker.to_lowercase().replace('-', "."))
}

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn accents(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => "a".to_string(),
            'é' => "e".to_string(),
            'í' => "i".to_string(),
            'ó' => "o".to_string(),
            'ú' | 'ü' => "u".to_string(),
            'ñ' => "n{".to_string(),
            c => c.to_string(),
        })
        .collect()
}

/// Compara textos como `localeCompare('es')` en lo básico: sin distinguir mayúsculas ni acentos, con la ñ después de la n.
pub fn collate_es(a: &str, b: &str) -> Ordering {
    accents(a).cmp(&accents(b))
}

pub fn flag(b: bool) -> &'static str {
    if b {
        "1"
    } else {
        "0"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanish_numbers() {
        assert_eq!(es_num(1234.567, 2), "1.234,57");
        assert_eq!(es_num(-0.001, 2), "0,00");
        assert_eq!(es_num(-1234.0, 0), "-1.234");
        assert_eq!(es_num(12.0, 0), "12");
        assert_eq!(es_num(1234567.5, 1), "1.234.567,5");
    }

    #[test]
    fn percentages_and_amounts() {
        assert_eq!(pct_frac(Some(0.123), 1), "+12,3%");
        assert_eq!(pct_frac(Some(-0.5), 0), "-50%");
        assert_eq!(pct_frac(None, 1), "n/d");
        assert_eq!(share(0.25, 1), "25,0%");
        assert_eq!(aum(Some(12.3e9)), "12,3 B");
        assert_eq!(aum(Some(450e6)), "450 M");
        assert_eq!(num_class(Some(-1.0)), "r neg");
        assert_eq!(num_class(None), "r");
    }

    #[test]
    fn urls_and_collation() {
        assert_eq!(ticker_url("acciones", "BRK-B"), "https://stockanalysis.com/stocks/brk.b/");
        assert_eq!(ticker_url("etf", "SPY"), "https://stockanalysis.com/etf/spy/");
        assert_eq!(collate_es("Ñandú", "Zorro"), Ordering::Less);
        assert_eq!(collate_es("Árbol", "arbol"), Ordering::Equal);
        assert_eq!(collate_es("nube", "ñu"), Ordering::Less);
    }
}
