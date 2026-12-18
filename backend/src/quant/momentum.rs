// Retornos de 12 y 6 meses (salteando el último mes) y score de momentum.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use super::series::NAN;
use super::technical::DAY_YEAR;
use crate::model::Prices;
use crate::stats;

pub const MONTH: usize = 21;

/// Retorno de 12 meses y de 6 meses hasta un mes atrás de cada ticker; NaN si le faltan precios en el último año.
pub fn momentum_returns(prices: &Prices) -> (Vec<f64>, Vec<f64>) {
    let n = prices.cols();
    let (mut mom12, mut mom6) = (vec![NAN; n], vec![NAN; n]);
    let window = prices.tail(DAY_YEAR + 1);
    if window.rows() < DAY_YEAR + 1 {
        return (mom12, mom6);
    }
    let rows = window.rows();
    for j in 0..n {
        if (0..rows).any(|i| window.at(i, j).is_nan()) {
            continue;
        }
        let skip = window.at(rows - 1 - MONTH, j);
        mom12[j] = skip / window.at(0, j) - 1.0;
        mom6[j] = skip / window.at(rows - 127, j) - 1.0;
    }
    (mom12, mom6)
}

/// Percentil (0 a 100) del promedio de los percentiles de ambos retornos; NaN si falta alguno.
pub fn momentum_score(mom12: &[f64], mom6: &[f64]) -> Vec<f64> {
    let idx: Vec<usize> = (0..mom12.len()).filter(|&i| !mom12[i].is_nan() && !mom6[i].is_nan()).collect();
    let a: Vec<f64> = idx.iter().map(|&i| mom12[i]).collect();
    let b: Vec<f64> = idx.iter().map(|&i| mom6[i]).collect();
    let (ra, rb) = (stats::rank_pct(&a, true), stats::rank_pct(&b, true));
    let avg: Vec<f64> = ra.iter().zip(&rb).map(|(x, y)| (x + y) / 2.0).collect();
    let mut out = vec![NAN; mom12.len()];
    for (k, r) in stats::rank_pct(&avg, true).into_iter().enumerate() {
        out[idx[k]] = r * 100.0;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testutil::make_prices;

    #[test]
    fn returns_skip_the_last_month() {
        let p = make_prices("2023-01-02", 300, 3);
        let (m12, m6) = momentum_returns(&p);
        let w = p.tail(DAY_YEAR + 1);
        assert!((m12[0] - (w.at(w.rows() - 1 - MONTH, 0) / w.at(0, 0) - 1.0)).abs() < 1e-12);
        assert!(m12[2] > m12[0] && m6[2] > m6[0]);
        let short = make_prices("2023-01-02", 100, 3);
        assert!(momentum_returns(&short).0.iter().all(|v| v.is_nan()));
    }

    #[test]
    fn a_gap_in_the_year_removes_the_ticker() {
        let mut p = make_prices("2023-01-02", 300, 3);
        p.set(200, 1, f64::NAN);
        let (m12, _) = momentum_returns(&p);
        assert!(m12[1].is_nan() && !m12[0].is_nan());
    }

    #[test]
    fn score_is_a_percentile_and_nan_is_kept() {
        let s = momentum_score(&[0.1, 0.3, f64::NAN, 0.2], &[0.1, 0.3, 0.5, 0.2]);
        assert!(s[2].is_nan());
        assert!(s[1] > s[3] && s[3] > s[0]);
        assert_eq!(s[1], 100.0);
    }
}
