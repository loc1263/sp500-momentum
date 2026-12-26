// Tipos de datos compartidos (precios en matriz fechas x tickers) sin depender de otros módulos del proyecto.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::NaiveDate;

use crate::dateutil;

#[derive(Debug, Clone)]
pub struct PriceRow {
    pub ticker: String,
    pub date: String,
    pub close: f64,
}

/// Matriz de cierres: una fila por fecha y una columna por ticker; los huecos son NaN.
#[derive(Debug, Clone)]
pub struct Prices {
    pub dates: Vec<NaiveDate>,
    pub tickers: Vec<String>,
    pub px: Vec<f64>,
    col: HashMap<String, usize>,
}

impl Prices {
    pub fn new(dates: Vec<NaiveDate>, tickers: Vec<String>) -> Self {
        let px = vec![f64::NAN; dates.len() * tickers.len()];
        Self::with_px(dates, tickers, px)
    }

    fn with_px(dates: Vec<NaiveDate>, tickers: Vec<String>, px: Vec<f64>) -> Self {
        let col = tickers.iter().enumerate().map(|(j, t)| (t.clone(), j)).collect();
        Prices { dates, tickers, px, col }
    }

    pub fn from_rows(rows: &[PriceRow]) -> Self {
        let mut parsed: BTreeMap<&str, NaiveDate> = BTreeMap::new();
        let mut tickers = BTreeSet::new();
        let mut valid = Vec::with_capacity(rows.len());
        for r in rows {
            if !parsed.contains_key(r.date.as_str()) {
                match NaiveDate::parse_from_str(&r.date, dateutil::LAYOUT) {
                    Ok(d) => parsed.insert(&r.date, d),
                    Err(_) => continue,
                };
            }
            tickers.insert(r.ticker.as_str());
            valid.push(r);
        }
        let days: Vec<&str> = parsed.keys().copied().collect();
        let row_of: HashMap<&str, usize> = days.iter().enumerate().map(|(i, d)| (*d, i)).collect();
        let dates = days.iter().map(|d| parsed[d]).collect();
        let tickers: Vec<String> = tickers.into_iter().map(String::from).collect();
        let mut p = Prices::new(dates, tickers);
        let n = p.tickers.len();
        for r in valid {
            let (i, j) = (row_of[r.date.as_str()], p.col[&r.ticker]);
            p.px[i * n + j] = r.close;
        }
        p
    }

    pub fn rows(&self) -> usize {
        self.dates.len()
    }

    pub fn cols(&self) -> usize {
        self.tickers.len()
    }

    pub fn at(&self, i: usize, j: usize) -> f64 {
        self.px[i * self.tickers.len() + j]
    }

    pub fn set(&mut self, i: usize, j: usize, v: f64) {
        let n = self.tickers.len();
        self.px[i * n + j] = v;
    }

    pub fn col(&self, ticker: &str) -> Option<usize> {
        self.col.get(ticker).copied()
    }

    pub fn has(&self, ticker: &str) -> bool {
        self.col.contains_key(ticker)
    }

    pub fn series(&self, ticker: &str) -> Option<Vec<f64>> {
        let j = self.col(ticker)?;
        Some((0..self.rows()).map(|i| self.at(i, j)).collect())
    }

    /// Solo los tickers pedidos que existen, en el orden pedido.
    pub fn select(&self, tickers: &[String]) -> Prices {
        let keep: Vec<(String, usize)> = tickers.iter().filter_map(|t| self.col(t).map(|j| (t.clone(), j))).collect();
        let mut out = Prices::new(self.dates.clone(), keep.iter().map(|(t, _)| t.clone()).collect());
        let n = keep.len();
        for i in 0..self.rows() {
            for (k, (_, j)) in keep.iter().enumerate() {
                out.px[i * n + k] = self.at(i, *j);
            }
        }
        out
    }

    /// Columnas exactamente en el orden pedido; los tickers que faltan quedan en NaN.
    pub fn reindex(&self, tickers: &[String]) -> Prices {
        let mut out = Prices::new(self.dates.clone(), tickers.to_vec());
        let n = tickers.len();
        for (k, t) in tickers.iter().enumerate() {
            if let Some(j) = self.col(t) {
                for i in 0..self.rows() {
                    out.px[i * n + k] = self.at(i, j);
                }
            }
        }
        out
    }

    pub fn tail(&self, n: usize) -> Prices {
        self.slice(self.rows().saturating_sub(n), self.rows())
    }

    pub fn slice(&self, from: usize, to: usize) -> Prices {
        let c = self.tickers.len();
        Prices::with_px(self.dates[from..to].to_vec(), self.tickers.clone(), self.px[from * c..to * c].to_vec())
    }

    /// Quita las últimas filas con menos de la mitad de los tickers con precio (la cola casi vacía de un día en curso).
    pub fn trim_empty_tail(&self) -> Prices {
        let mut end = self.rows();
        while end > 0 {
            let priced = (0..self.cols()).filter(|&j| !self.at(end - 1, j).is_nan()).count();
            if priced * 2 >= self.cols() {
                break;
            }
            end -= 1;
        }
        self.slice(0, end)
    }

    pub fn drop_all_nan(&self) -> Prices {
        let keep: Vec<String> = (0..self.cols())
            .filter(|&j| (0..self.rows()).any(|i| !self.at(i, j).is_nan()))
            .map(|j| self.tickers[j].clone())
            .collect();
        self.select(&keep)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<PriceRow> {
        let r = |t: &str, d: &str, c: f64| PriceRow { ticker: t.into(), date: d.into(), close: c };
        vec![r("B", "2024-01-02", 2.0), r("A", "2024-01-02", 1.0), r("A", "2024-01-03", 1.5), r("A", "bad", 9.0)]
    }

    #[test]
    fn from_rows_sorts_and_leaves_gaps_nan() {
        let p = Prices::from_rows(&rows());
        assert_eq!(p.tickers, ["A", "B"]);
        assert_eq!(p.rows(), 2);
        assert_eq!(p.at(1, 0), 1.5);
        assert!(p.at(1, 1).is_nan());
        assert_eq!(p.series("B").unwrap()[0], 2.0);
        assert!(p.series("Z").is_none());
    }

    #[test]
    fn select_and_reindex() {
        let p = Prices::from_rows(&rows());
        let s = p.select(&["B".into(), "Z".into(), "A".into()]);
        assert_eq!(s.tickers, ["B", "A"]);
        assert_eq!(s.at(0, 1), 1.0);
        let r = p.reindex(&["Z".into(), "A".into()]);
        assert!(r.at(0, 0).is_nan());
        assert_eq!(r.at(1, 1), 1.5);
    }

    #[test]
    fn trim_tail_and_drop_all_nan() {
        let mut p = Prices::from_rows(&rows());
        p = p.trim_empty_tail();
        assert_eq!(p.rows(), 2);
        let d = Prices::new(vec![dateutil::must_parse("2024-01-01")], vec!["X".into(), "Y".into()]);
        assert_eq!(d.trim_empty_tail().rows(), 0);
        assert_eq!(d.drop_all_nan().cols(), 0);
    }
}
