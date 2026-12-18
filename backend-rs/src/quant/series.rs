// Operaciones sobre series (diferencias, desplazamientos, medias exponenciales y ventanas móviles) con la semántica de pandas.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

pub const NAN: f64 = f64::NAN;

pub fn diff(x: &[f64]) -> Vec<f64> {
    (0..x.len()).map(|i| if i == 0 { NAN } else { x[i] - x[i - 1] }).collect()
}

pub fn shift(x: &[f64], n: usize) -> Vec<f64> {
    (0..x.len()).map(|i| if i >= n { x[i - n] } else { NAN }).collect()
}

/// Media exponencial como `ewm(alpha, adjust=True, ignore_na=False)` de pandas; `minp` es el mínimo de observaciones.
pub fn ewm(x: &[f64], alpha: f64, minp: usize) -> Vec<f64> {
    let mut out = vec![NAN; x.len()];
    if x.is_empty() {
        return out;
    }
    let (old_wt_factor, new_wt) = (1.0 - alpha, alpha);
    let mut weighted = x[0];
    let mut nobs = usize::from(!weighted.is_nan());
    if nobs >= minp {
        out[0] = weighted;
    }
    let mut old_wt = 1.0;
    for i in 1..x.len() {
        let cur = x[i];
        let is_obs = !cur.is_nan();
        if is_obs {
            nobs += 1;
        }
        if !weighted.is_nan() {
            old_wt *= old_wt_factor;
            if is_obs {
                if weighted != cur {
                    weighted = (old_wt * weighted + new_wt * cur) / (old_wt + new_wt);
                }
                old_wt = 1.0;
            }
        } else if is_obs {
            weighted = cur;
        }
        if nobs >= minp {
            out[i] = weighted;
        }
    }
    out
}

pub fn ema_span(x: &[f64], span: usize) -> Vec<f64> {
    ewm(x, 2.0 / (span as f64 + 1.0), span)
}

/// Suavizado de Wilder (alpha = 1/n).
pub fn wilder(x: &[f64], n: usize) -> Vec<f64> {
    ewm(x, 1.0 / n as f64, n)
}

fn rolling(x: &[f64], n: usize, f: impl Fn(&[f64]) -> f64) -> Vec<f64> {
    (0..x.len())
        .map(|i| {
            if i + 1 < n {
                return NAN;
            }
            let w = &x[i + 1 - n..=i];
            if w.iter().any(|v| v.is_nan()) {
                NAN
            } else {
                f(w)
            }
        })
        .collect()
}

pub fn rolling_mean(x: &[f64], n: usize) -> Vec<f64> {
    rolling(x, n, |w| w.iter().sum::<f64>() / w.len() as f64)
}

pub fn rolling_std(x: &[f64], n: usize) -> Vec<f64> {
    rolling(x, n, |w| {
        let m = w.iter().sum::<f64>() / w.len() as f64;
        let s: f64 = w.iter().map(|v| (v - m) * (v - m)).sum();
        (s / (w.len() - 1) as f64).sqrt()
    })
}

pub fn rolling_min(x: &[f64], n: usize) -> Vec<f64> {
    rolling(x, n, |w| w.iter().copied().fold(w[0], f64::min))
}

pub fn rolling_max(x: &[f64], n: usize) -> Vec<f64> {
    rolling(x, n, |w| w.iter().copied().fold(w[0], f64::max))
}

pub fn zip2(a: &[f64], b: &[f64], f: impl Fn(f64, f64) -> f64) -> Vec<f64> {
    a.iter().zip(b).map(|(x, y)| f(*x, *y)).collect()
}

pub fn clip_lower(a: &[f64], lo: f64) -> Vec<f64> {
    a.iter().map(|v| if *v < lo { lo } else { *v }).collect()
}

/// Acota `v` a [lo, hi]; un NaN queda NaN.
pub fn clip_both(v: f64, lo: f64, hi: f64) -> f64 {
    if v.is_nan() {
        v
    } else {
        v.max(lo).min(hi)
    }
}

pub fn where_cond(a: &[f64], cond: &[bool], other: f64) -> Vec<f64> {
    a.iter().zip(cond).map(|(v, c)| if *c { *v } else { other }).collect()
}

/// Suma acumulada: un NaN queda NaN y no suma.
pub fn cumsum(x: &[f64]) -> Vec<f64> {
    let mut s = 0.0;
    x.iter()
        .map(|v| {
            if v.is_nan() {
                NAN
            } else {
                s += v;
                s
            }
        })
        .collect()
}

pub fn last(x: &[f64]) -> f64 {
    x.last().copied().unwrap_or(NAN)
}

pub fn sign(v: f64) -> f64 {
    if v.is_nan() {
        NAN
    } else if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: &[f64], b: &[f64]) {
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(b) {
            assert!((x.is_nan() && y.is_nan()) || (x - y).abs() < 1e-9, "{a:?} != {b:?}");
        }
    }

    #[test]
    fn diff_shift_cumsum() {
        close(&diff(&[1.0, 3.0, 6.0]), &[NAN, 2.0, 3.0]);
        close(&shift(&[1.0, 2.0, 3.0], 1), &[NAN, 1.0, 2.0]);
        close(&cumsum(&[1.0, NAN, 2.0]), &[1.0, NAN, 3.0]);
    }

    #[test]
    fn ewm_matches_pandas_adjust_false() {
        // pandas: pd.Series([1,2,3]).ewm(alpha=0.5, adjust=False, min_periods=1).mean() -> 1.0, 1.5, 2.25
        close(&ewm(&[1.0, 2.0, 3.0], 0.5, 1), &[1.0, 1.5, 2.25]);
        close(&ema_span(&[1.0, 2.0, 3.0], 3), &[NAN, NAN, 2.25]);
        close(&ewm(&[NAN, 2.0, 4.0], 0.5, 1), &[NAN, 2.0, 3.0]);
    }

    #[test]
    fn rolling_windows_need_full_and_clean_windows() {
        close(&rolling_mean(&[1.0, 2.0, 3.0, 4.0], 2), &[NAN, 1.5, 2.5, 3.5]);
        close(&rolling_mean(&[1.0, NAN, 3.0, 4.0], 2), &[NAN, NAN, NAN, 3.5]);
        close(&rolling_std(&[1.0, 3.0, 5.0], 2), &[NAN, 2f64.sqrt(), 2f64.sqrt()]);
        close(&rolling_min(&[3.0, 1.0, 2.0], 2), &[NAN, 1.0, 1.0]);
        close(&rolling_max(&[3.0, 1.0, 2.0], 2), &[NAN, 3.0, 2.0]);
    }

    #[test]
    fn small_helpers() {
        assert_eq!(clip_lower(&[-1.0, 2.0], 0.0), vec![0.0, 2.0]);
        assert!(clip_both(NAN, 0.0, 1.0).is_nan());
        assert_eq!(clip_both(3.0, 0.0, 1.0), 1.0);
        assert_eq!(where_cond(&[1.0, 2.0], &[true, false], 0.0), vec![1.0, 0.0]);
        assert!(last(&[]).is_nan());
        assert_eq!((sign(-2.0), sign(0.0), sign(4.0)), (-1.0, 0.0, 1.0));
        assert_eq!(zip2(&[1.0], &[2.0], |a, b| a + b), vec![3.0]);
    }
}
