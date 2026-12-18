// Página «Top actual» (Home): por cada universo, las acciones elegidas, los suplentes, los cambios contra la corrida anterior y el
// seguimiento de selecciones pasadas. Un selector muestra un universo a la vez (table.js, data-switch).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use anyhow::Result;
use serde_json::{json, Value};

use super::fmt::{billions, esc, fnum, num_class, pct_frac, share, sign_class, ticker_url, usd};
use super::table::{option, rows_json, Cell, Row};
use super::Builder;
use crate::dateutil;
use crate::report::{Actual, ActualPick, Report};

/// Clave de un universo: la capitalización mínima en miles de millones (0 = índice completo).
fn cap_key(min: Option<f64>) -> String {
    min.map_or_else(|| "0".to_string(), fnum)
}

fn cap_of(a: &Actual) -> f64 {
    a.min_cap_billions.unwrap_or(0.0)
}

fn list(tickers: &[String]) -> String {
    if tickers.is_empty() {
        "-".into()
    } else {
        tickers.join(", ")
    }
}

fn pick_row(p: &ActualPick, weight: Option<f64>) -> Row {
    let mut cells = vec![
        Cell::text(p.rank.to_string()),
        Cell { text: p.ticker.clone(), href: ticker_url("acciones", &p.ticker), ext: true, ..Default::default() },
        Cell::class(num_class(Some(p.ret)), pct_frac(Some(p.ret), 1)),
        Cell::class("r", billions(p.market_cap)),
        Cell::class("r", usd(Some(p.price))),
    ];
    if let Some(w) = weight {
        cells.push(Cell::class("r", share(w, 1)));
    }
    Row { cells, ..Default::default() }
}

fn view(a: &Actual, hidden: bool) -> Value {
    let weight = if a.picks.is_empty() { 0.0 } else { 1.0 / a.picks.len() as f64 };
    let from = dateutil::parse(&a.as_of).filter(|_| a.as_of.len() == 10).map(|d| dateutil::day(dateutil::go_add_months(d, -(a.months as i32)))).unwrap_or_default();
    let (mut changes, mut first_run) = (Value::Null, false);
    match (&a.changes, &a.previous_as_of) {
        (Some(c), prev) => {
            changes = json!({"Previous": prev.clone().unwrap_or_default(), "None": c.entered.is_empty() && c.exited.is_empty(),
                "Entered": list(&c.entered), "Exited": list(&c.exited), "Kept": list(&c.kept)});
        }
        (None, None) => first_run = true,
        _ => {}
    }
    let picks: Vec<Row> = a.picks.iter().map(|p| pick_row(p, Some(weight))).collect();
    let alternates: Vec<Row> = a.alternates.iter().map(|p| pick_row(p, None)).collect();
    let tracking: Vec<Row> = a
        .tracking
        .iter()
        .map(|t| {
            let status = if t.closed { "cerrada" } else { "en curso" };
            let picks: Vec<String> =
                t.picks.iter().map(|p| format!(r#"{} <span class="{}">{}</span>"#, esc(&p.ticker), sign_class(Some(p.ret)), pct_frac(Some(p.ret), 1))).collect();
            Row {
                cells: vec![
                    Cell::text(t.as_of.clone()),
                    Cell::text(t.until.clone()),
                    Cell::class("r", t.days.to_string()),
                    Cell::text(status),
                    Cell { html: picks.join(", "), ..Default::default() },
                    Cell::class(num_class(Some(t.ret)), pct_frac(Some(t.ret), 1)),
                ],
                ..Default::default()
            }
        })
        .collect();
    json!({
        "Key": cap_key(a.min_cap_billions), "Hidden": hidden, "AsOf": a.as_of, "Months": a.months, "PickCount": a.picks.len(),
        "Weight": share(weight, 1), "NextRebalance": a.next_rebalance, "Anchor": a.anchor.clone().unwrap_or_default(), "From": from,
        "Changes": changes, "FirstRun": first_run, "PreviousAsOf": "",
        "Picks": rows_json(&picks), "Alternates": rows_json(&alternates), "Tracking": rows_json(&tracking),
    })
}

fn page(list: &[Actual]) -> Value {
    let mut best = 0;
    for (i, a) in list.iter().enumerate() {
        if cap_of(a) > cap_of(&list[best]) {
            best = i;
        }
    }
    let options: Vec<Value> = list.iter().enumerate().map(|(i, a)| option(&cap_key(a.min_cap_billions), &a.label, i == best)).collect();
    let universe: Vec<Value> = list.iter().enumerate().map(|(i, a)| view(a, i != best)).collect();
    json!({"Options": options, "Universe": universe})
}

impl Builder {
    pub(crate) fn actual(&self, r: Option<&Report>) -> Result<()> {
        match r.filter(|r| !r.actual.is_empty()) {
            None => self.missing("index.html", "actual", "Sin Top actual. Ejecute topwx actual y topwx export (en backend/) y vuelva a generar el sitio."),
            Some(r) => self.write("index.html", "actual", "actual", page(&r.actual)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn actual(json: &str) -> Vec<Actual> {
        serde_json::from_str(json).unwrap()
    }

    const TWO: &str = r#"[
     {"min_cap_billions":null,"label":"índice completo","months":4,"as_of":"2026-11-18","previous_as_of":null,"changes":null,"anchor":"2026-10-01","next_rebalance":"2027-02-01",
      "picks":[{"rank":1,"ticker":"AAPL","return":0.25,"price":200.5,"market_cap":3e12}],
      "alternates":[{"rank":2,"ticker":"MSFT","return":-0.1,"price":400,"market_cap":null}],
      "tracking":[{"as_of":"2026-10-01","until":"2026-11-18","days":48,"closed":false,"picks":[{"ticker":"AAPL","price":1,"now":2,"return":0.05}],"return":0.05}]},
     {"min_cap_billions":200,"label":"mega-cap","months":4,"as_of":"2026-11-18","previous_as_of":"2026-10-01","changes":{"entered":["NVDA"],"exited":[],"kept":["AAPL"]},
      "picks":[],"alternates":[],"tracking":[]}]"#;

    #[test]
    fn the_largest_universe_is_visible_and_changes_are_described() {
        let p = page(&actual(TWO));
        assert_eq!(p["Options"][1]["Selected"], true);
        assert_eq!(p["Options"][1]["Value"], "200");
        assert_eq!(p["Options"][0]["Value"], "0");
        let (full, mega) = (&p["Universe"][0], &p["Universe"][1]);
        assert_eq!((full["Hidden"].as_bool(), full["FirstRun"].as_bool(), full["From"].as_str()), (Some(true), Some(true), Some("2026-07-18")));
        assert_eq!(mega["Changes"]["Entered"], "NVDA");
        assert_eq!((mega["Changes"]["Exited"].as_str(), mega["Changes"]["None"].as_bool()), (Some("-"), Some(false)));
        assert!(mega["Picks"].is_null() && mega["Tracking"].is_null());
    }

    #[test]
    fn pick_rows_and_tracking_html() {
        let p = page(&actual(TWO));
        let full = &p["Universe"][0];
        let cells = full["Picks"][0]["Cells"].as_array().unwrap();
        assert_eq!(cells.len(), 6);
        assert_eq!((cells[2]["Text"].as_str(), cells[2]["Class"].as_str(), cells[3]["Text"].as_str()), (Some("+25,0%"), Some("r pos"), Some("3.000")));
        assert_eq!((cells[4]["Text"].as_str(), cells[5]["Text"].as_str()), (Some("200,50"), Some("100,0%")));
        assert_eq!(full["Alternates"][0]["Cells"].as_array().unwrap().len(), 5);
        assert_eq!(full["Alternates"][0]["Cells"][3]["Text"], "n/d");
        assert_eq!(full["Tracking"][0]["Cells"][4]["HTML"], r#"AAPL <span class="pos">+5,0%</span>"#);
        assert_eq!(full["Tracking"][0]["Cells"][3]["Text"], "en curso");
    }
}
