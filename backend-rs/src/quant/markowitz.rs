// Optimización de portafolio de Markowitz: covarianza de Ledoit-Wolf, frontera eficiente y límites por sector.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use super::qp::{dot, mat_vec, Mat, Qp};
use super::technical::DAY_YEAR;
use crate::model::Prices;
use crate::stats::{self, gmax, gmin};

/// Covarianza de Ledoit-Wolf (encogimiento hacia la identidad escalada), como `sklearn.covariance.ledoit_wolf`.
pub fn ledoit_wolf(x: &[Vec<f64>]) -> Mat {
    let (ns, nf) = (x.len(), x[0].len());
    let (nsf, nff) = (ns as f64, nf as f64);
    let mut mean = vec![0.0; nf];
    for row in x {
        for (j, v) in row.iter().enumerate() {
            mean[j] += v / nsf;
        }
    }
    let xc: Mat = x.iter().map(|row| row.iter().enumerate().map(|(j, v)| v - mean[j]).collect()).collect();
    let mut emp = vec![vec![0.0; nf]; nf];
    for row in &xc {
        for i in 0..nf {
            for j in 0..nf {
                emp[i][j] += row[i] * row[j] / nsf;
            }
        }
    }
    let mut shrinkage = 0.0;
    if nf > 1 {
        let mut emp_trace = vec![0.0; nf];
        for row in &xc {
            for (j, v) in row.iter().enumerate() {
                emp_trace[j] += v * v / nsf;
            }
        }
        let mu = stats::sum(&emp_trace) / nff;
        let (mut beta, mut delta) = (0.0, 0.0);
        for i in 0..nf {
            for j in 0..nf {
                let (mut b, mut d) = (0.0, 0.0);
                for row in &xc {
                    b += row[i] * row[i] * row[j] * row[j];
                    d += row[i] * row[j];
                }
                beta += b;
                delta += d * d;
            }
        }
        delta /= nsf * nsf;
        let mut b = 1.0 / (nff * nsf) * (beta / nsf - delta);
        let mut d = delta - 2.0 * mu * stats::sum(&emp_trace) + nff * mu * mu;
        d /= nff;
        b = gmin(b, d);
        if b != 0.0 {
            shrinkage = b / d;
        }
    }
    let trace: f64 = (0..nf).map(|i| emp[i][i]).sum();
    let mu = trace / nff;
    let mut out: Mat = emp.iter().map(|row| row.iter().map(|v| (1.0 - shrinkage) * v).collect()).collect();
    for (i, row) in out.iter_mut().enumerate() {
        row[i] += shrinkage * mu;
    }
    out
}

/// Retorno esperado anual (encogido hacia `prior`) y covarianza anual de los últimos 252 días.
pub fn inputs(prices: &Prices, mu_shrink: f64, prior: f64) -> (Vec<f64>, Mat) {
    let w = prices.tail(DAY_YEAR + 1);
    let n = prices.cols();
    let rows = w.rows() - 1;
    let returns: Mat = (0..rows).map(|i| (0..n).map(|j| w.at(i + 1, j) / w.at(i, j) - 1.0).collect()).collect();
    let mu: Vec<f64> = (0..n)
        .map(|j| {
            let col: Vec<f64> = returns.iter().map(|r| r[j]).collect();
            let mean = stats::mean_skip_nan(&col) * DAY_YEAR as f64;
            mu_shrink * stats::clip(mean, -1.0, 1.0) + (1.0 - mu_shrink) * prior
        })
        .collect();
    let mut sigma = ledoit_wolf(&returns);
    for row in &mut sigma {
        for v in row.iter_mut() {
            *v *= DAY_YEAR as f64;
        }
    }
    (mu, sigma)
}

/// Menor tope por sector (desde `sector_max`, de a 1 punto) con el que los pesos máximos permiten sumar 100 %.
pub fn feasible_sector_cap(sectors: &[String], w_max: f64, sector_max: f64) -> f64 {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for s in sectors {
        *count.entry(s).or_default() += 1;
    }
    let capacity = |c: f64| -> f64 { count.values().map(|size| gmin(c, *size as f64 * w_max)).sum() };
    let mut c = sector_max;
    while capacity(c) < 1.0 - 1e-9 && c < 1.0 {
        c = gmin(c + 0.01, 1.0);
    }
    c
}

#[derive(Debug, Clone, Serialize)]
pub struct Weight {
    pub ticker: String,
    pub weight: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SectorWeight {
    pub sector: String,
    pub weight: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Portfolio {
    pub key: String,
    pub label: String,
    pub exp_return: f64,
    pub vol: f64,
    pub sharpe: f64,
    pub weights: Vec<Weight>,
    pub sectors: Vec<SectorWeight>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Frontier {
    pub portfolios: Vec<Portfolio>,
    pub min_vol: f64,
    pub vol_target: f64,
    pub w_max: f64,
    pub sector_max: f64,
    pub sector_relaxed: bool,
}

fn quad_form(cov: &Mat, w: &[f64]) -> f64 {
    dot(w, &mat_vec(cov, w))
}

pub fn vol_of(cov: &Mat, w: &[f64]) -> f64 {
    gmax(quad_form(cov, w), 0.0).sqrt()
}

/// Restricciones `G w <= h`: pesos entre 0 y `w_max` y suma por sector hasta `sector_max`. Con `homog` los límites se escriben
/// sin término constante (versión homogénea para el problema de máximo Sharpe).
fn limits(n: usize, w_max: f64, sector_max: f64, groups: &[Vec<usize>], homog: bool) -> (Mat, Vec<f64>) {
    let (mut g, mut h): (Mat, Vec<f64>) = (vec![], vec![]);
    for i in 0..n {
        let mut lo = vec![0.0; n];
        lo[i] = -1.0;
        g.push(lo);
        h.push(0.0);
        let mut hi = vec![0.0; n];
        hi[i] = 1.0;
        if homog {
            for v in hi.iter_mut() {
                *v -= w_max;
            }
            g.push(hi);
            h.push(0.0);
        } else {
            g.push(hi);
            h.push(w_max);
        }
    }
    if sector_max < 1.0 {
        for idx in groups {
            let mut r = vec![0.0; n];
            for &i in idx {
                r[i] = 1.0;
            }
            if homog {
                for v in r.iter_mut() {
                    *v -= sector_max;
                }
                g.push(r);
                h.push(0.0);
            } else {
                g.push(r);
                h.push(sector_max);
            }
        }
    }
    (g, h)
}

fn uniform(n: usize) -> Vec<f64> {
    vec![1.0 / n as f64; n]
}

fn normalize(w: &[f64]) -> Vec<f64> {
    let out: Vec<f64> = w.iter().map(|v| gmax(*v, 0.0)).collect();
    let sum: f64 = out.iter().sum();
    out.iter().map(|v| v / sum).collect()
}

struct Solved {
    min_var: Vec<f64>,
    max_sharpe: Option<Vec<f64>>,
    max_return: Option<Vec<f64>>,
    min_vol: f64,
    sector_max: f64,
}

/// Sectores en orden de aparición y los índices de cada uno.
fn sector_groups(sectors: &[String]) -> (Vec<String>, Vec<Vec<usize>>) {
    let mut order: Vec<String> = Vec::new();
    let mut by: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, s) in sectors.iter().enumerate() {
        if !by.contains_key(s.as_str()) {
            order.push(s.clone());
        }
        by.entry(s).or_default().push(i);
    }
    let groups = order.iter().map(|s| by[s.as_str()].clone()).collect();
    (order, groups)
}

#[allow(clippy::too_many_arguments)]
pub fn optimize_min(
    tickers: &[String],
    mu: &[f64],
    sigma: &Mat,
    vol_target: f64,
    w_max: f64,
    risk_free: f64,
    sectors: Option<&[String]>,
    sector_max: f64,
    w_min: f64,
    w_step: f64,
) -> Result<Frontier, String> {
    let n = mu.len();
    let w_max = gmax(w_max, 1.0 / n as f64 + 1e-9);
    let sectors: Vec<String> = sectors.map_or_else(|| vec!["todas".to_string(); n], <[String]>::to_vec);
    let requested = sector_max;
    let full = solve_set(mu, sigma, vol_target, w_max, risk_free, &sectors, sector_max)?;
    let mut cap_used = full.sector_max;
    let (order, _) = sector_groups(&sectors);

    // Quita de a una la posición de menor peso por debajo de `w_min` y vuelve a optimizar (heurística, no el óptimo exacto).
    let mut refine = |w: Option<Vec<f64>>, pick: &dyn Fn(&Solved) -> Option<Vec<f64>>| -> Option<Vec<f64>> {
        let mut w = w?;
        if w_min <= 0.0 {
            return Some(w);
        }
        let mut active: Vec<usize> = (0..n).collect();
        loop {
            let mut worst: Option<usize> = None;
            for (i, v) in w.iter().enumerate() {
                if *v > 1e-4 && *v < w_min - 1e-6 && worst.is_none_or(|k| *v < w[k]) {
                    worst = Some(i);
                }
            }
            let Some(worst) = worst else { return Some(w) };
            let kept: Vec<usize> = active.iter().copied().filter(|i| *i != worst).collect();
            let sub_mu: Vec<f64> = kept.iter().map(|&i| mu[i]).collect();
            let sub_sec: Vec<String> = kept.iter().map(|&i| sectors[i].clone()).collect();
            let sub_sigma: Mat = kept.iter().map(|&i| kept.iter().map(|&j| sigma[i][j]).collect()).collect();
            let Ok(sub) = solve_set(&sub_mu, &sub_sigma, vol_target, w_max, risk_free, &sub_sec, sector_max) else { return Some(w) };
            let Some(picked) = pick(&sub) else { return Some(w) };
            let mut nw = vec![0.0; n];
            for (a, &i) in kept.iter().enumerate() {
                nw[i] = picked[a];
            }
            active = kept;
            w = nw;
            cap_used = gmax(cap_used, sub.sector_max);
        }
    };
    let mut min_var = refine(Some(full.min_var.clone()), &|x| Some(x.min_var.clone()));
    let mut max_sharpe = refine(full.max_sharpe.clone(), &|x| x.max_sharpe.clone());
    let mut max_return = refine(full.max_return.clone(), &|x| x.max_return.clone());
    if w_step > 0.0 {
        min_var = min_var.map(|w| round_weights(&w, w_step, w_min, w_max, &sectors, cap_used));
        max_sharpe = max_sharpe.map(|w| round_weights(&w, w_step, w_min, w_max, &sectors, cap_used));
        max_return = max_return.map(|w| round_weights(&w, w_step, w_min, w_max, &sectors, cap_used));
    }
    let min_vol = full.min_vol;
    let sector_max = cap_used;

    let mut portfolios = Vec::new();
    let candidates = [
        ("max_return", format!("Max. Ret. Volatilidad {:.0}%", vol_target * 100.0), max_return),
        ("max_sharpe", "Max. Sharpe".to_string(), max_sharpe),
        ("min_var", "Min. varianza".to_string(), min_var),
    ];
    for (key, label, w) in candidates {
        let Some(w) = w else { continue };
        let (ret, risk) = (dot(mu, &w), vol_of(sigma, &w));
        let mut weights: Vec<Weight> = w.iter().enumerate().filter(|(_, v)| **v > 1e-4).map(|(i, v)| Weight { ticker: tickers[i].clone(), weight: *v }).collect();
        weights.sort_by(|a, b| b.weight.total_cmp(&a.weight));
        let mut sum: HashMap<&str, f64> = HashMap::new();
        for (i, v) in w.iter().enumerate() {
            *sum.entry(&sectors[i]).or_default() += v;
        }
        let mut secs: Vec<SectorWeight> = order.iter().filter(|s| sum[s.as_str()] > 1e-4).map(|s| SectorWeight { sector: s.clone(), weight: sum[s.as_str()] }).collect();
        secs.sort_by(|a, b| b.weight.total_cmp(&a.weight));
        portfolios.push(Portfolio { key: key.into(), label, exp_return: ret, vol: risk, sharpe: (ret - risk_free) / risk, weights, sectors: secs });
    }
    if portfolios.is_empty() {
        return Err("no se pudo armar ninguna cartera".into());
    }
    Ok(Frontier { portfolios, min_vol, vol_target, w_max, sector_max, sector_relaxed: sector_max > requested + 1e-9 })
}

fn solve_set(mu: &[f64], sigma: &Mat, vol_target: f64, w_max: f64, risk_free: f64, sectors: &[String], sector_max: f64) -> Result<Solved, String> {
    let n = mu.len();
    let w_max = gmax(w_max, 1.0 / n as f64 + 1e-9);
    let sector_max = feasible_sector_cap(sectors, w_max, sector_max);
    let (_, groups) = sector_groups(sectors);
    let (g, h) = limits(n, w_max, sector_max, &groups, false);
    let eq: Mat = vec![vec![1.0; n]];
    let one = [1.0];
    let start = uniform(n);
    let zeros = vec![0.0; n];

    let hh: Mat = sigma.iter().map(|row| row.iter().map(|v| 2.0 * v).collect()).collect();
    let min_var_w = Qp { h: &hh, c: &zeros, a: &eq, b: &one, g: &g, hv: &h }.solve(&start).map_err(|e| format!("mínima varianza: {e}"))?;
    let min_var = normalize(&min_var_w);
    let min_vol = vol_of(sigma, &min_var);

    let mut max_sharpe = None;
    let a_row: Mat = vec![mu.iter().map(|m| m - risk_free).collect()];
    let (gh, hh2) = limits(n, w_max, sector_max, &groups, true);
    if let Ok(y) = (Qp { h: &hh, c: &zeros, a: &a_row, b: &one, g: &gh, hv: &hh2 }).solve(&start) {
        if stats::sum(&y) > 0.0 {
            max_sharpe = Some(normalize(&y));
        }
    }

    let mut max_return = None;
    if min_vol <= vol_target {
        let c: Vec<f64> = mu.iter().map(|m| -m).collect();
        let at_lambda = |lambda: f64| -> Result<Vec<f64>, String> {
            let hl: Mat = sigma.iter().map(|row| row.iter().map(|v| 2.0 * lambda * v).collect()).collect();
            let w = Qp { h: &hl, c: &c, a: &eq, b: &one, g: &g, hv: &h }.solve(&min_var)?;
            Ok(normalize(&w))
        };
        let (mut lo, mut hi) = (1e-9, 1.0);
        match at_lambda(lo) {
            Ok(w) if vol_of(sigma, &w) <= vol_target => max_return = Some(w),
            Ok(_) => {
                let mut w_hi: Option<Vec<f64>> = None;
                let mut failed = false;
                while hi < 1e12 {
                    match at_lambda(hi) {
                        Err(_) => {
                            failed = true;
                            w_hi = None;
                            break;
                        }
                        Ok(w) => {
                            let ok = vol_of(sigma, &w) <= vol_target;
                            w_hi = Some(w);
                            if ok {
                                break;
                            }
                        }
                    }
                    lo = hi;
                    hi *= 4.0;
                }
                if !failed {
                    if let Some(mut best) = w_hi.filter(|w| vol_of(sigma, w) <= vol_target) {
                        let mut k = 0;
                        while k < 200 && hi / lo > 1.0 + 1e-13 {
                            let mid = (lo * hi).sqrt();
                            let Ok(wm) = at_lambda(mid) else { break };
                            if vol_of(sigma, &wm) <= vol_target {
                                hi = mid;
                                best = wm;
                            } else {
                                lo = mid;
                            }
                            k += 1;
                        }
                        max_return = Some(best);
                    }
                }
            }
            Err(_) => {}
        }
    }
    Ok(Solved { min_var, max_sharpe, max_return, min_vol, sector_max })
}

/// Redondea los pesos a múltiplos de `step` con suma exacta 100 %, respetando el mínimo, el máximo y el tope por sector; si no
/// logra sumar 100 % deja los pesos como estaban.
fn round_weights(w: &[f64], step: f64, w_min: f64, w_max: f64, sectors: &[String], sector_max: f64) -> Vec<f64> {
    const EPS: f64 = 1e-6;
    let units = (1.0 / step).round() as i64;
    let min_u = (w_min / step - EPS).ceil() as i64;
    let max_u = (w_max / step + EPS).floor() as i64;
    let sec_u = (sector_max / step + EPS).floor() as i64;
    let (mut base, mut rem) = (vec![0i64; w.len()], vec![0.0; w.len()]);
    let mut sec_sum: BTreeMap<&str, i64> = BTreeMap::new();
    let mut total = 0;
    for (i, v) in w.iter().enumerate() {
        let x = v / step;
        base[i] = (x + EPS).floor() as i64;
        rem[i] = x - base[i] as f64;
        if *v > 1e-4 && base[i] < min_u {
            base[i] = min_u;
            rem[i] = 0.0;
        }
        *sec_sum.entry(&sectors[i]).or_default() += base[i];
        total += base[i];
    }
    let mut by_rem: Vec<usize> = (0..w.len()).collect();
    by_rem.sort_by(|&a, &b| rem[b].total_cmp(&rem[a]));
    for &i in &by_rem {
        if total >= units {
            break;
        }
        if w[i] > 1e-4 && base[i] < max_u && sec_sum[sectors[i].as_str()] < sec_u {
            base[i] += 1;
            *sec_sum.get_mut(sectors[i].as_str()).expect("sector") += 1;
            total += 1;
        }
    }
    for &i in by_rem.iter().rev() {
        if total <= units {
            break;
        }
        if base[i] > min_u && base[i] > 0 {
            base[i] -= 1;
            *sec_sum.get_mut(sectors[i].as_str()).expect("sector") -= 1;
            total -= 1;
        }
    }
    if total != units {
        return w.to_vec();
    }
    base.iter().map(|b| *b as f64 * step).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sectors(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    fn cov(vols: &[f64]) -> Mat {
        let n = vols.len();
        (0..n).map(|i| (0..n).map(|j| if i == j { vols[i] * vols[i] } else { 0.3 * vols[i] * vols[j] }).collect()).collect()
    }

    fn weights_of(p: &Portfolio) -> f64 {
        p.weights.iter().map(|w| w.weight).sum()
    }

    #[test]
    fn ledoit_wolf_shrinks_toward_a_scaled_identity() {
        let x: Vec<Vec<f64>> = (0..30).map(|i| vec![(i as f64 * 0.7).sin() * 0.01, (i as f64 * 1.3).cos() * 0.02, (i as f64 * 0.2).sin() * 0.015]).collect();
        let c = ledoit_wolf(&x);
        assert!((c[0][1] - c[1][0]).abs() < 1e-18);
        assert!(c[0][0] > 0.0 && c[1][1] > c[0][0]);
        let single = ledoit_wolf(&[vec![0.01], vec![-0.01]]);
        assert!((single[0][0] - 1e-4).abs() < 1e-12);
    }

    #[test]
    fn frontier_respects_budget_caps_and_the_volatility_target() {
        let tickers = sectors(&["A", "B", "C", "D", "E", "F"]);
        let mu = [0.20, 0.15, 0.12, 0.10, 0.08, 0.06];
        let sigma = cov(&[0.30, 0.25, 0.20, 0.18, 0.15, 0.12]);
        let sec = sectors(&["x", "x", "y", "y", "z", "z"]);
        let f = optimize_min(&tickers, &mu, &sigma, 0.20, 0.35, 0.04, Some(&sec), 0.60, 0.0, 0.0).unwrap();
        assert_eq!(f.portfolios.len(), 3);
        for p in &f.portfolios {
            assert!((weights_of(p) - 1.0).abs() < 1e-6, "{}: {}", p.key, weights_of(p));
            assert!(p.weights.iter().all(|w| w.weight <= 0.35 + 1e-6));
            assert!(p.sectors.iter().all(|s| s.weight <= f.sector_max + 1e-6));
        }
        let by = |k: &str| f.portfolios.iter().find(|p| p.key == k).unwrap();
        assert!(by("max_return").vol <= 0.20 + 1e-6);
        assert!(by("min_var").vol <= by("max_return").vol + 1e-9);
        assert!(by("max_return").exp_return >= by("min_var").exp_return);
        assert_eq!(by("max_return").label, "Max. Ret. Volatilidad 20%");
        assert!(f.min_vol <= by("min_var").vol + 1e-9);
        assert!(!f.sector_relaxed);
    }

    #[test]
    fn rounding_gives_whole_percentages_that_add_to_100_with_a_minimum_position() {
        let tickers = sectors(&["A", "B", "C", "D", "E"]);
        let mu = [0.20, 0.15, 0.12, 0.10, 0.08];
        let sigma = cov(&[0.30, 0.25, 0.20, 0.18, 0.15]);
        let f = optimize_min(&tickers, &mu, &sigma, 0.22, 0.40, 0.04, None, 1.0, 0.10, 0.01).unwrap();
        for p in &f.portfolios {
            assert!((weights_of(p) - 1.0).abs() < 1e-9, "{}", p.key);
            for w in &p.weights {
                assert!(w.weight >= 0.10 - 1e-9, "{} {:?}", p.key, w);
                assert!(((w.weight * 100.0).round() - w.weight * 100.0).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn sector_cap_is_relaxed_when_infeasible() {
        let sec = sectors(&["x", "x", "y"]);
        // Con w_max 0.4 los sectores x e y suman como máximo 0.8 + 0.4: con tope 0.3 por sector no se llega a 100 %.
        let c = feasible_sector_cap(&sec, 0.4, 0.3);
        assert!(c > 0.3 && c <= 0.61, "{c}");
        assert_eq!(feasible_sector_cap(&sec, 0.5, 0.9), 0.9);
    }

    #[test]
    fn inputs_blend_history_with_the_prior() {
        let p = crate::engine::testutil::make_prices("2023-01-02", 300, 3);
        let (mu, sigma) = inputs(&p, 0.25, 0.09);
        assert_eq!(mu.len(), 3);
        assert!(mu[2] > mu[0]);
        assert!(mu.iter().all(|m| *m > 0.0 && *m < 0.5));
        assert_eq!(sigma.len(), 3);
        assert!(sigma[0][0] >= 0.0);
    }
}
