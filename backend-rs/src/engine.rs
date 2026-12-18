// Ranking de acciones por retorno sobre la matriz de precios (Top actual).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::ops::Deref;
use std::sync::OnceLock;

use chrono::NaiveDate;

use crate::model::Prices;
use crate::{dateutil, errs};

/// Matriz de precios con los NaN acumulados por columna, para saber en O(1) si una ventana está completa.
pub struct Matrix {
    p: Prices,
    nan_cum: Vec<i32>,
    ffilled: OnceLock<Vec<f64>>,
}

impl Deref for Matrix {
    type Target = Prices;

    fn deref(&self) -> &Prices {
        &self.p
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ranked {
    pub ticker: String,
    pub ret: f64,
}

impl Matrix {
    pub fn new(p: Prices) -> Self {
        let (rows, cols) = (p.rows(), p.cols());
        let mut nan = vec![0i32; (rows + 1) * cols];
        for i in 0..rows {
            for j in 0..cols {
                nan[(i + 1) * cols + j] = nan[i * cols + j] + i32::from(p.px[i * cols + j].is_nan());
            }
        }
        Matrix { p, nan_cum: nan, ffilled: OnceLock::new() }
    }

    /// Cantidad de filas con fecha hasta `when` inclusive.
    pub fn rows_until(&self, when: NaiveDate) -> usize {
        self.p.dates.partition_point(|d| *d <= when)
    }

    fn complete(&self, from: usize, to: usize, col: usize) -> bool {
        let c = self.p.cols();
        self.nan_cum[to * c + col] == self.nan_cum[from * c + col]
    }

    /// Retorno de las últimas `lookback` ruedas hasta `when`, de mayor a menor; `None` si no hay ruedas suficientes. Los tickers con
    /// huecos en la ventana no entran.
    pub fn returns(&self, tickers: &[String], when: NaiveDate, lookback: usize) -> Option<Vec<Ranked>> {
        let end = self.rows_until(when);
        let start = end.checked_sub(lookback + 1)?;
        let mut out: Vec<Ranked> = tickers
            .iter()
            .filter_map(|t| {
                let j = self.p.col(t)?;
                if !self.complete(start, end, j) {
                    return None;
                }
                let r = self.p.at(end - 1, j) / self.p.at(start, j) - 1.0;
                (!r.is_nan()).then(|| Ranked { ticker: t.clone(), ret: r })
            })
            .collect();
        out.sort_by(|a, b| b.ret.total_cmp(&a.ret));
        Some(out)
    }

    /// Último precio conocido de cada ticker hasta `when` (arrastrando el anterior sobre los huecos).
    pub fn last_prices(&self, tickers: &[String], when: NaiveDate) -> Vec<f64> {
        let (rows, cols) = (self.p.rows(), self.p.cols());
        let ff = self.ffilled.get_or_init(|| {
            let mut ff = self.p.px.clone();
            for i in 1..rows {
                for j in 0..cols {
                    if ff[i * cols + j].is_nan() {
                        ff[i * cols + j] = ff[(i - 1) * cols + j];
                    }
                }
            }
            ff
        });
        let row = self.rows_until(when).checked_sub(1);
        tickers
            .iter()
            .map(|t| match (self.p.col(t), row) {
                (Some(j), Some(r)) => ff[r * cols + j],
                _ => f64::NAN,
            })
            .collect()
    }
}

/// Ordena los tickers por retorno de las últimas `lookback` ruedas hasta `when`; `None` si no hay ruedas suficientes.
pub fn rank_returns(m: &Matrix, tickers: &[String], when: NaiveDate, lookback: usize) -> Option<Vec<Ranked>> {
    let rows = m.rows_until(when);
    let needed = lookback + 1;
    if rows < needed {
        log::warn!(
            "{}",
            errs::BKT_SHORT_WINDOW.msg(format!("Ventana de precios insuficiente en {}, se omite (solo {rows} filas de precios, <{needed})", dateutil::day(when)))
        );
        return None;
    }
    m.returns(tickers, when, lookback)
}

#[cfg(test)]
pub(crate) mod testutil {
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
}

#[cfg(test)]
mod tests {
    use super::testutil::make_prices;
    use super::*;

    #[test]
    fn rank_orders_and_requires_history() {
        let p = make_prices("2023-01-02", 520, 4);
        let m = Matrix::new(p.clone());
        let got = rank_returns(&m, &p.tickers, dateutil::must_parse("2024-06-03"), 21).unwrap();
        assert_eq!((got[0].ticker.as_str(), got[3].ticker.as_str()), ("T03", "T00"));
        assert!(rank_returns(&m, &p.tickers, dateutil::must_parse("2023-01-10"), 21).is_none());
    }

    #[test]
    fn gaps_exclude_a_ticker_and_last_price_forward_fills() {
        let mut p = make_prices("2023-01-02", 60, 3);
        p.set(30, 1, f64::NAN);
        let m = Matrix::new(p.clone());
        let when = *p.dates.last().unwrap();
        let r = m.returns(&p.tickers, when, 40).unwrap();
        assert_eq!(r.len(), 2);
        let last = m.last_prices(&["T01".into(), "ZZ".into()], p.dates[30]);
        assert_eq!(last[0], p.at(29, 1));
        assert!(last[1].is_nan());
        assert!(m.last_prices(&["T00".into()], dateutil::must_parse("2000-01-01"))[0].is_nan());
        assert_eq!(m.rows_until(p.dates[9]), 10);
    }
}
