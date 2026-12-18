// Estadística básica sobre series con datos ausentes (NaN), con la misma semántica de pandas: los NaN se omiten y, sin datos suficientes,
// el resultado queda vacío.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

pub const NAN: f64 = f64::NAN;

pub fn es_nan(x: f64) -> bool {
    x.is_nan()
}

pub fn validos(xs: &[f64]) -> Vec<f64> {
    xs.iter().copied().filter(|x| !x.is_nan()).collect()
}

/// Media sin los NaN; NaN si no queda ninguno.
pub fn media(xs: &[f64]) -> f64 {
    let v = validos(xs);
    if v.is_empty() {
        NAN
    } else {
        v.iter().sum::<f64>() / v.len() as f64
    }
}

/// Varianza con ddof = 1 sobre los valores válidos; NaN con menos de 2.
pub fn var_muestral(xs: &[f64]) -> f64 {
    let v = validos(xs);
    if v.len() < 2 {
        return NAN;
    }
    let m = media(&v);
    v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (v.len() - 1) as f64
}

pub fn desv_muestral(xs: &[f64]) -> f64 {
    var_muestral(xs).sqrt()
}

pub fn mediana(xs: &[f64]) -> f64 {
    let mut v = validos(xs);
    if v.is_empty() {
        return NAN;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

/// Pares sin NaN en ninguno de los dos lados.
pub fn pares(a: &[f64], b: &[f64]) -> (Vec<f64>, Vec<f64>) {
    a.iter().zip(b).filter(|(x, y)| !x.is_nan() && !y.is_nan()).map(|(x, y)| (*x, *y)).unzip()
}

pub fn cov_muestral(a: &[f64], b: &[f64]) -> f64 {
    let (x, y) = pares(a, b);
    if x.len() < 2 {
        return NAN;
    }
    let (mx, my) = (media(&x), media(&y));
    x.iter().zip(&y).map(|(a, b)| (a - mx) * (b - my)).sum::<f64>() / (x.len() - 1) as f64
}

pub fn corr(a: &[f64], b: &[f64]) -> f64 {
    let (x, y) = pares(a, b);
    if x.len() < 2 {
        return NAN;
    }
    let (mx, my) = (media(&x), media(&y));
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for i in 0..x.len() {
        let (dx, dy) = (x[i] - mx, y[i] - my);
        sxy += dx * dy;
        sxx += dx * dx;
        syy += dy * dy;
    }
    if sxx == 0.0 || syy == 0.0 {
        NAN
    } else {
        sxy / (sxx * syy).sqrt()
    }
}

/// Rango (desde 1) de cada valor con el promedio en los empates; los NaN quedan NaN.
pub fn rango_promedio(vals: &[f64]) -> Vec<f64> {
    let mut idx: Vec<usize> = (0..vals.len()).filter(|&i| !vals[i].is_nan()).collect();
    idx.sort_by(|&a, &b| vals[a].total_cmp(&vals[b]));
    let mut out = vec![NAN; vals.len()];
    let mut i = 0;
    while i < idx.len() {
        let mut j = i;
        while j < idx.len() && vals[idx[j]] == vals[idx[i]] {
            j += 1;
        }
        let r = (i + 1 + j) as f64 / 2.0;
        for &k in &idx[i..j] {
            out[k] = r;
        }
        i = j;
    }
    out
}

/// Rango de mayor a menor con el mínimo en los empates (1 + valores estrictamente mayores).
pub fn rango_min_desc(vals: &[f64]) -> Vec<f64> {
    vals.iter()
        .map(|v| {
            if v.is_nan() {
                NAN
            } else {
                1.0 + vals.iter().filter(|w| !w.is_nan() && **w > *v).count() as f64
            }
        })
        .collect()
}

/// Redondea a `dec` decimales con el valor exacto de la representación binaria, igual que `round()` de Python.
pub fn redondear(x: f64, dec: usize) -> f64 {
    format!("{x:.dec$}").parse().unwrap_or(x)
}

/// Valor redondeado para el JSON; `None` (null) si el dato falta o no es finito.
pub fn fp(x: f64, dec: usize) -> Option<f64> {
    x.is_finite().then(|| redondear(x, dec))
}

pub fn cuenta(xs: &[f64]) -> usize {
    xs.iter().filter(|x| !x.is_nan()).count()
}

pub fn zero_si_nan(x: f64) -> f64 {
    if x.is_nan() {
        0.0
    } else {
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_statistics_skip_nan() {
        let xs = [1.0, NAN, 3.0, 5.0];
        assert_eq!(media(&xs), 3.0);
        assert_eq!(var_muestral(&xs), 4.0);
        assert_eq!(mediana(&xs), 3.0);
        assert_eq!(mediana(&[4.0, 1.0, 2.0, 3.0]), 2.5);
        assert!(media(&[NAN]).is_nan() && var_muestral(&[1.0]).is_nan() && mediana(&[]).is_nan());
        assert_eq!(cuenta(&xs), 3);
    }

    #[test]
    fn correlation_and_covariance_use_complete_pairs() {
        let (a, b) = ([1.0, 2.0, 3.0, NAN, 5.0], [2.0, 4.0, 6.0, 8.0, 10.0]);
        assert!((corr(&a, &b) - 1.0).abs() < 1e-12);
        assert!((cov_muestral(&a, &b) - 17.5 / 3.0).abs() < 1e-9);
        assert!(corr(&[1.0, 1.0, 1.0], &[1.0, 2.0, 3.0]).is_nan());
        assert!(corr(&[1.0], &[1.0]).is_nan());
    }

    #[test]
    fn ranks_handle_ties_and_nan() {
        assert_eq!(rango_promedio(&[10.0, 20.0, 20.0, NAN]).iter().take(3).copied().collect::<Vec<_>>(), [1.0, 2.5, 2.5]);
        assert!(rango_promedio(&[NAN])[0].is_nan());
        assert_eq!(rango_min_desc(&[10.0, 30.0, 30.0, 20.0]), [4.0, 1.0, 1.0, 3.0]);
    }

    #[test]
    fn rounding_matches_python_round_of_the_exact_value() {
        assert_eq!(redondear(2.675, 2), 2.67);
        assert_eq!(redondear(0.125, 2), 0.12);
        assert_eq!(fp(1.23456789, 4), Some(1.2346));
        assert_eq!(fp(NAN, 2), None);
        assert_eq!(fp(f64::INFINITY, 2), None);
    }
}
