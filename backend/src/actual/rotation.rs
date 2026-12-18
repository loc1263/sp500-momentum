// Cambios de la selección contra la corrida anterior y calendario del próximo rebalanceo.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::dateutil;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Changes {
    pub entered: Vec<String>,
    pub exited: Vec<String>,
    pub kept: Vec<String>,
}

pub fn diff_picks(previous: &[String], current: &[String]) -> Changes {
    let mut c = Changes::default();
    for t in current {
        if previous.contains(t) {
            c.kept.push(t.clone());
        } else {
            c.entered.push(t.clone());
        }
    }
    c.exited = previous.iter().filter(|t| !current.contains(t)).cloned().collect();
    c
}

/// Primer inicio de mes de la grilla «cada N meses» (contada desde `anchor`) que no es anterior a `today`.
pub fn next_rebalance(anchor: &str, months: i64, today: NaiveDate) -> Option<NaiveDate> {
    let a = dateutil::parse(anchor)?;
    let mut d = NaiveDate::from_ymd_opt(a.year(), a.month(), 1)?;
    while d < today {
        d = dateutil::add_months(d, months as i32);
    }
    Some(d)
}

fn or_dash(list: &[String]) -> String {
    if list.is_empty() {
        "-".into()
    } else {
        list.join(", ")
    }
}

pub fn describe(previous_as_of: &str, changes: &Changes, anchor: &str, months: i64, today: NaiveDate) -> Vec<String> {
    let mut lines = Vec::new();
    if previous_as_of.is_empty() {
        lines.push("Cambios: primera corrida guardada, sin selección anterior para comparar.".to_string());
    } else if changes.entered.is_empty() && changes.exited.is_empty() {
        lines.push(format!("Cambios vs. {previous_as_of}: ninguno, la selección se mantiene."));
    } else {
        lines.push(format!(
            "Cambios vs. {previous_as_of}: entran {}; salen {}; se mantienen {}.",
            or_dash(&changes.entered),
            or_dash(&changes.exited),
            or_dash(&changes.kept)
        ));
    }
    if !anchor.is_empty() {
        if let Some(next) = next_rebalance(anchor, months, today) {
            lines.push(format!("Próximo rebalanceo: {} (cada {months} meses desde la primera corrida guardada, {anchor}).", dateutil::day(next)));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn diff_splits_entered_exited_kept() {
        let c = diff_picks(&v(&["A", "B"]), &v(&["B", "C"]));
        assert_eq!((c.entered, c.exited, c.kept), (v(&["C"]), v(&["A"]), v(&["B"])));
    }

    #[test]
    fn next_rebalance_walks_the_grid() {
        let today = dateutil::must_parse("2026-12-18");
        assert_eq!(dateutil::day(next_rebalance("2026-10-28", 3, today).unwrap()), "2027-01-01");
        assert_eq!(dateutil::day(next_rebalance("2026-12-18", 3, today).unwrap()), "2027-03-01");
        assert_eq!(dateutil::day(next_rebalance("2026-12-01", 3, dateutil::must_parse("2026-12-01")).unwrap()), "2026-12-01");
        assert!(next_rebalance("x", 3, today).is_none());
    }

    #[test]
    fn describe_covers_the_three_cases() {
        let today = dateutil::must_parse("2026-12-18");
        let first = describe("", &Changes::default(), "", 3, today);
        assert_eq!(first, ["Cambios: primera corrida guardada, sin selección anterior para comparar."]);
        let same = describe("2026-12-01", &Changes { kept: v(&["A"]), ..Default::default() }, "2026-10-28", 3, today);
        assert_eq!(same[0], "Cambios vs. 2026-12-01: ninguno, la selección se mantiene.");
        assert!(same[1].starts_with("Próximo rebalanceo: 2027-01-01 (cada 3 meses"));
        let ch = describe("2026-12-01", &diff_picks(&v(&["A"]), &v(&["B"])), "", 3, today);
        assert_eq!(ch[0], "Cambios vs. 2026-12-01: entran B; salen A; se mantienen -.");
    }
}
