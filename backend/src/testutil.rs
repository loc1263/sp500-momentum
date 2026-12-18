// Datos sintéticos para las pruebas: calendarios de días hábiles y precios crecientes.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use chrono::{Datelike, Duration, NaiveDate, Weekday};

use crate::model::Prices;

pub fn bdays_n(start: NaiveDate, n: usize) -> Vec<NaiveDate> {
    let mut out = Vec::with_capacity(n);
    let mut d = start;
    while out.len() < n {
        if !matches!(d.weekday(), Weekday::Sat | Weekday::Sun) {
            out.push(d);
        }
        d += Duration::days(1);
    }
    out
}

/// Precios crecientes: el ticker i sube `0.05 %` x (i+1) por rueda.
pub fn make_prices(start: &str, n_days: usize, n: usize) -> Prices {
    let dates = bdays_n(crate::dateutil::must_parse(start), n_days);
    let tickers = (0..n).map(|i| format!("T{i:02}")).collect();
    let mut p = Prices::new(dates, tickers);
    for i in 0..n {
        for k in 0..n_days {
            p.set(k, i, 100.0 * (1.0 + 0.0005 * (i + 1) as f64).powi(k as i32));
        }
    }
    p
}
