// Estadísticas del ranking de ETFs y del modelo por score: media, desvío muestral y percentiles con empates promediados.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

pub fn mean(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        return f64::NAN;
    }
    sum(xs) / xs.len() as f64
}

pub fn mean_skip_nan(xs: &[f64]) -> f64 {
    let valid: Vec<f64> = xs.iter().copied().filter(|x| !x.is_nan()).collect();
    mean(&valid)
}

pub fn std(xs: &[f64]) -> f64 {
    let n = xs.len();
    if n < 2 {
        return f64::NAN;
    }
    let m = mean(xs);
    let s: f64 = xs.iter().map(|x| (x - m) * (x - m)).sum();
    (s / (n - 1) as f64).sqrt()
}

pub fn pct_change(xs: &[f64]) -> Vec<f64> {
    xs.windows(2).map(|w| w[1] / w[0] - 1.0).collect()
}

/// Percentil de cada valor dentro del conjunto (empates con el rango promedio); los NaN quedan NaN.
pub fn rank_pct(vals: &[f64], ascending: bool) -> Vec<f64> {
    let mut idx: Vec<usize> = (0..vals.len()).filter(|&i| !vals[i].is_nan()).collect();
    idx.sort_by(|&a, &b| {
        let o = vals[a].total_cmp(&vals[b]);
        if ascending {
            o
        } else {
            o.reverse()
        }
    });
    let mut out = vec![f64::NAN; vals.len()];
    let n = idx.len() as f64;
    let mut i = 0;
    while i < idx.len() {
        let mut j = i;
        while j < idx.len() && vals[idx[j]] == vals[idx[i]] {
            j += 1;
        }
        let avg = (i + 1 + j) as f64 / 2.0;
        for &k in &idx[i..j] {
            out[k] = avg / n;
        }
        i = j;
    }
    out
}

pub fn sum(xs: &[f64]) -> f64 {
    xs.iter().sum()
}

/// Mínimo con la semántica de `math.Min` de Go: si alguno es NaN, el resultado es NaN.
pub fn gmin(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// Máximo con la semántica de `math.Max` de Go: si alguno es NaN, el resultado es NaN.
pub fn gmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

pub fn clip(x: f64, lo: f64, hi: f64) -> f64 {
    gmin(gmax(x, lo), hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mean_and_std() {
        assert!(mean(&[]).is_nan());
        assert_eq!(mean(&[1.0, 2.0, 3.0]), 2.0);
        assert!((std(&[1.0, 2.0, 3.0, 4.0]) - 1.2909944487358056).abs() < 1e-12);
        assert!(std(&[1.0]).is_nan());
        assert_eq!(mean_skip_nan(&[1.0, f64::NAN, 3.0]), 2.0);
    }

    #[test]
    fn rank_pct_averages_ties_and_skips_nan() {
        let r = rank_pct(&[10.0, 20.0, 20.0, f64::NAN], true);
        assert!((r[0] - 1.0 / 3.0).abs() < 1e-12);
        assert!((r[1] - 2.5 / 3.0).abs() < 1e-12);
        assert_eq!(r[1], r[2]);
        assert!(r[3].is_nan());
        assert_eq!(rank_pct(&[1.0, 2.0], false), vec![1.0, 0.5]);
    }

    #[test]
    fn clip_propagates_nan_like_go() {
        assert!(clip(f64::NAN, 0.0, 1.0).is_nan());
        assert_eq!(clip(5.0, 0.0, 1.0), 1.0);
        assert_eq!(clip(-5.0, 0.0, 1.0), 0.0);
    }

    #[test]
    fn pct_change_basic() {
        assert!((pct_change(&[100.0, 110.0])[0] - 0.1).abs() < 1e-12);
        assert!(pct_change(&[1.0]).is_empty());
    }
}
