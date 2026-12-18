// Página «ETFs por gestora»: ranking de ETFs por score final (momentum + calidad), resumen por gestora y filtros. Las filas salen ya
// armadas; table.js solo filtra, ordena y pagina.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::BTreeMap;

use anyhow::Result;
use serde_json::{json, Value};

use super::fmt::{aum, collate_es, dec, es_num, fnum, num_class, pct_frac, share, ticker_url, v_of, ND};
use super::table::{cols_json, strings, Cell, Row, Tcol};
use super::Builder;
use crate::etfq::{Payload, Row as Etf, Settings};

fn reason(r: &Etf, s: &Settings) -> String {
    if r.excluded.is_empty() {
        return "sin TER ni AUM".into();
    }
    let parts: Vec<String> =
        r.excluded.iter().map(|e| if e == "ter" { format!("TER > {}%", es_num(s.max_ter, 2)) } else { format!("AUM < {} M", es_num(s.min_aum_millions, 0)) }).collect();
    parts.join(" y ")
}

fn row(r: &Etf, p: &Payload, s: &Settings) -> Row {
    let mut attrs = BTreeMap::new();
    attrs.insert("issuer".to_string(), r.issuer.clone());
    attrs.insert("category".to_string(), r.category.clone());
    attrs.insert("scored".to_string(), if r.rank.is_some() { "1" } else { "0" }.to_string());
    let rank = match r.rank {
        Some(n) => Cell { text: n.to_string(), v: n.to_string(), ..Default::default() },
        None => Cell::text("–"),
    };
    let fin = match r.fin {
        Some(f) => Cell { class: "r".into(), text: es_num(f, 1), v: fnum(f), strong: true, ..Default::default() },
        None => Cell::class("r muted why", reason(r, s)),
    };
    let flagged = |what: &str| if r.excluded.iter().any(|e| e == what) { " neg" } else { "" };
    let ter = Cell { class: format!("r{}", flagged("ter")), text: r.ter.map_or_else(|| ND.to_string(), |t| format!("{}%", es_num(t, 2))), v: v_of(r.ter), ..Default::default() };
    let mut cells = vec![
        rank,
        Cell { text: r.ticker.clone(), href: ticker_url("etf", &r.ticker), ext: true, ..Default::default() },
        Cell::text(r.name.clone()),
        Cell::class("muted", r.issuer.clone()),
        Cell { class: "muted".into(), text: r.category.clone(), title: format!("{} ETFs elegibles en esta categoría", r.group_size), ..Default::default() },
        fin,
        Cell { class: "r".into(), text: dec(r.momentum, 1), v: v_of(r.momentum), ..Default::default() },
        Cell { class: "r".into(), text: dec(r.quality, 1), v: v_of(r.quality), ..Default::default() },
        ter,
        Cell { class: format!("r{}", flagged("aum")), text: aum(r.aum), v: v_of(r.aum), ..Default::default() },
    ];
    for h in &p.horizons {
        let v = r.returns.get(&h.to_string()).copied();
        cells.push(Cell { class: num_class(v), text: pct_frac(v, 1), v: v_of(v), ..Default::default() });
    }
    Row {
        class: if r.rank.is_none() { "out".into() } else { String::new() },
        search: format!("{} {}", r.ticker, r.name).to_lowercase(),
        attrs: Some(attrs),
        cells,
        ..Default::default()
    }
}

/// Cuerpo de la página y filas de la tabla.
fn page(p: &Payload) -> (Value, Vec<Row>) {
    let s = &p.settings;
    let scored = p.rows.iter().filter(|r| r.rank.is_some()).count();
    let excluded = p.rows.iter().filter(|r| !r.excluded.is_empty()).count();
    let listed: usize = p.issuers.iter().map(|i| i.funds).sum();
    let mut elig = if s.max_ter > 0.0 { format!("TER ≤ {}%", es_num(s.max_ter, 2)) } else { "Sin tope de TER".to_string() };
    if s.min_aum_millions > 0.0 {
        elig.push_str(&format!(", AUM ≥ US$ {} M", es_num(s.min_aum_millions, 0)));
    } else {
        elig.push_str(", Sin mínimo de AUM");
    }
    let overview = json!({"AsOf": p.as_of, "Listed": listed.to_string(), "IssuerCount": p.issuers.len().to_string(), "Scored": scored.to_string(),
        "Excluded": excluded.to_string(), "Eligibility": elig, "RiskFree": p.risk_free.clone().unwrap_or_default()});
    let intro = format!(
        "Score final = {} momentum + {} calidad. «Momentum» es la posición (0-100) del score de retorno ajustado por riesgo entre los ETFs elegibles. \
«Calidad» promedia la posición del TER (menos es mejor, peso {}) y del AUM (más es mejor, peso {}) dentro de su misma categoría, sea cual sea la gestora. \
Los ETFs que no pasan el filtro de TER o AUM quedan fuera del ranking final; los que no informan TER ni AUM no puntúan.",
        share(1.0 - s.quality_weight, 0),
        share(s.quality_weight, 0),
        es_num(s.ter_weight, 0),
        es_num(s.aum_weight, 0)
    );
    let issuer_names: Vec<String> = p.issuers.iter().map(|i| i.name.clone()).collect();
    let mut categories: Vec<String> = vec![];
    for r in &p.rows {
        if !categories.contains(&r.category) {
            categories.push(r.category.clone());
        }
    }
    categories.sort_by(|a, b| collate_es(a, b));

    let mut cols = vec![
        Tcol::new("#", false, "asc").initial("asc"),
        Tcol::new("Ticker", false, "asc"),
        Tcol::new("Nombre", false, "asc"),
        Tcol::new("Gestora", false, "asc"),
        Tcol::new("Categoría", false, "asc"),
        Tcol::new("Final", true, "desc"),
        Tcol::new("Momentum", true, "desc"),
        Tcol::new("Calidad", true, "desc"),
        Tcol::new("TER", true, "asc"),
        Tcol::new("AUM", true, "desc"),
    ];
    cols.extend(p.horizons.iter().map(|h| Tcol::new(&format!("Ret. {h}m"), true, "desc")));
    let rows: Vec<Row> = p.rows.iter().map(|r| row(r, p, s)).collect();
    let body = json!({
        "Overview": overview, "Intro": intro, "Issuers": serde_json::to_value(&p.issuers).expect("gestoras"), "IssuerNames": strings(&issuer_names),
        "Categories": strings(&categories), "Cols": cols_json(&cols), "Total": p.rows.len(), "NotRanked": p.not_ranked, "ColSpan": cols.len(),
    });
    (body, rows)
}

impl Builder {
    pub(crate) fn etfq(&self, p: Option<&Payload>) -> Result<()> {
        let Some(p) = p else {
            return self.missing("etfq.html", "etfq", "Sin ETFs por gestora. Ejecute topwx etfq y topwx export (en backend/) y vuelva a generar el sitio.");
        };
        let (body, rows) = page(p);
        self.table_rows("etfq", &rows)?;
        self.write("etfq.html", "etfq", "etfq", body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload() -> Payload {
        serde_json::from_str(
            r#"{"as_of":"2026-11-18","horizons":[3,12],"risk_free":"VUSB",
 "settings":{"max_ter":0.5,"min_aum_millions":100,"quality_weight":0.25,"ter_weight":4,"aum_weight":1},
 "issuers":[{"name":"iShares","funds":2,"ranked":2,"scored":1}],"not_ranked":3,
 "rows":[
  {"rank":1,"ticker":"IVV","name":"iShares <Core>","issuer":"iShares","category":"Large Blend","group_size":5,"returns":{"3":0.05,"12":0.2},"ter":0.03,"aum":5e11,"quality":80,"momentum":90,"final":87,"excluded":[]},
  {"rank":null,"ticker":"XYZ","name":"Xyz","issuer":"iShares","category":"Árbol","group_size":1,"returns":{"3":-0.02},"ter":0.9,"aum":5e7,"excluded":["ter","aum"]}
 ]}"#,
        )
        .unwrap()
    }

    #[test]
    fn overview_columns_and_eligibility() {
        let (body, rows) = page(&payload());
        assert_eq!(body["Overview"]["Eligibility"], "TER ≤ 0,50%, AUM ≥ US$ 100 M");
        assert_eq!((body["Overview"]["Scored"].as_str(), body["Overview"]["Excluded"].as_str(), body["Overview"]["RiskFree"].as_str()), (Some("1"), Some("1"), Some("VUSB")));
        assert_eq!((body["Total"].as_i64(), body["ColSpan"].as_i64(), body["NotRanked"].as_i64()), (Some(2), Some(12), Some(3)));
        assert_eq!(body["Categories"], json!(["Árbol", "Large Blend"]));
        assert!(body["Intro"].as_str().unwrap().starts_with("Score final = 75% momentum + 25% calidad."));
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn rows_flag_excluded_funds() {
        let (_, rows) = page(&payload());
        assert_eq!((rows[0].cells[5].text.as_str(), rows[0].cells[9].text.as_str(), rows[0].cells[10].text.as_str()), ("87,0", "500,0 B", "+5,0%"));
        let out = &rows[1];
        assert_eq!((out.class.as_str(), out.cells[0].text.as_str(), out.cells[5].text.as_str()), ("out", "–", "TER > 0,50% y AUM < 100 M"));
        assert_eq!((out.cells[8].class.as_str(), out.cells[9].class.as_str(), out.cells[12 - 1].text.as_str()), ("r neg", "r neg", "n/d"));
        assert_eq!(out.attrs.as_ref().unwrap()["scored"], "0");
    }
}
