// Aritmética de fechas calendario (sin hora, en UTC).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use chrono::{Datelike, Duration, Local, NaiveDate};

pub const LAYOUT: &str = "%Y-%m-%d";

pub fn day(d: NaiveDate) -> String {
    d.format(LAYOUT).to_string()
}

/// Lee `AAAA-MM-DD`; ignora lo que siga a los 10 primeros caracteres.
pub fn parse(s: &str) -> Option<NaiveDate> {
    let head: String = s.chars().take(10).collect();
    NaiveDate::parse_from_str(&head, LAYOUT).ok()
}

pub fn must_parse(s: &str) -> NaiveDate {
    parse(s).unwrap_or_else(|| panic!("fecha inválida: {s}"))
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn add_months(d: NaiveDate, n: i32) -> NaiveDate {
    let total = d.year() * 12 + d.month0() as i32 + n;
    let (y, m) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
    NaiveDate::from_ymd_opt(y, m, d.day().min(days_in(y, m))).expect("fecha válida")
}

/// Suma meses con desborde: si el día no existe en el mes de destino, pasa al mes siguiente (31 de enero + 1 mes
/// es el 3 de marzo, no el 28 de febrero).
pub fn add_months_overflow(d: NaiveDate, n: i32) -> NaiveDate {
    let total = d.year() * 12 + d.month0() as i32 + n;
    let (y, m) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
    NaiveDate::from_ymd_opt(y, m, 1).expect("mes válido") + Duration::days(d.day() as i64 - 1)
}

fn days_in(y: i32, m: u32) -> u32 {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    (NaiveDate::from_ymd_opt(ny, nm, 1).expect("mes válido") - Duration::days(1)).day()
}

pub fn days_between(a: NaiveDate, b: NaiveDate) -> i64 {
    (b - a).num_days()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_months_clamps_to_month_end() {
        assert_eq!(day(add_months(must_parse("2024-01-31"), 1)), "2024-02-29");
        assert_eq!(day(add_months(must_parse("2024-03-15"), -3)), "2023-12-15");
        assert_eq!(day(add_months(must_parse("2024-11-30"), 3)), "2025-02-28");
    }

    #[test]
    fn add_months_overflow_overflows_like_go() {
        assert_eq!(day(add_months_overflow(must_parse("2026-03-31"), -1)), "2026-03-03");
        assert_eq!(day(add_months_overflow(must_parse("2026-12-18"), -6)), "2026-06-18");
        assert_eq!(day(add_months_overflow(must_parse("2024-02-29"), -12)), "2023-03-01");
    }

    #[test]
    fn parse_truncates_timestamps() {
        assert_eq!(day(parse("2024-05-06T10:00:00Z").unwrap()), "2024-05-06");
        assert!(parse("nope").is_none());
    }
}
