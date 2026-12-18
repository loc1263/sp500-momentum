// Regresión de mínimos cuadrados con intercepto (ecuaciones normales sobre datos centrados).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

#[derive(Debug, Clone, PartialEq)]
pub struct Ajuste {
    pub alfa: f64,
    pub beta: Vec<f64>,
}

impl Ajuste {
    /// Residuo de una observación, sin el intercepto.
    pub fn residuo(&self, y: f64, x: &[f64]) -> f64 {
        y - self.alfa - self.beta.iter().zip(x).map(|(b, v)| b * v).sum::<f64>()
    }
}

/// `y = alfa + beta·x`; cada fila de `x` es una observación. `None` si faltan datos o los regresores son colineales.
pub fn ajustar(y: &[f64], x: &[Vec<f64>]) -> Option<Ajuste> {
    let n = y.len();
    let k = x.first()?.len();
    if n <= k + 1 || x.len() != n || x.iter().any(|f| f.len() != k) {
        return None;
    }
    let ym = y.iter().sum::<f64>() / n as f64;
    let xm: Vec<f64> = (0..k).map(|j| x.iter().map(|f| f[j]).sum::<f64>() / n as f64).collect();
    let mut a = vec![vec![0.0; k + 1]; k];
    for (fila, yi) in x.iter().zip(y) {
        for i in 0..k {
            let ci = fila[i] - xm[i];
            for j in 0..k {
                a[i][j] += ci * (fila[j] - xm[j]);
            }
            a[i][k] += ci * (yi - ym);
        }
    }
    let beta = resolver(a)?;
    let alfa = ym - beta.iter().zip(&xm).map(|(b, m)| b * m).sum::<f64>();
    Some(Ajuste { alfa, beta })
}

/// Eliminación gaussiana con pivote parcial sobre la matriz aumentada.
fn resolver(mut a: Vec<Vec<f64>>) -> Option<Vec<f64>> {
    let k = a.len();
    let escala = a.iter().enumerate().map(|(i, f)| f[i].abs()).fold(0.0, f64::max).max(f64::MIN_POSITIVE);
    for c in 0..k {
        let p = (c..k).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[p][c].abs() <= escala * 1e-12 {
            return None;
        }
        a.swap(c, p);
        for r in c + 1..k {
            let m = a[r][c] / a[c][c];
            let pivote = a[c].clone();
            for (x, y) in a[r].iter_mut().zip(&pivote).skip(c) {
                *x -= m * y;
            }
        }
    }
    let mut b = vec![0.0; k];
    for c in (0..k).rev() {
        let s: f64 = (c + 1..k).map(|j| a[c][j] * b[j]).sum();
        b[c] = (a[c][k] - s) / a[c][c];
    }
    b.iter().all(|v| v.is_finite()).then_some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovers_an_exact_linear_relation() {
        let x: Vec<Vec<f64>> = (0..20).map(|i| vec![(i as f64).sin(), (i as f64 * 0.7).cos(), (i % 5) as f64]).collect();
        let y: Vec<f64> = x.iter().map(|f| 0.5 + 2.0 * f[0] - 1.5 * f[1] + 0.25 * f[2]).collect();
        let a = ajustar(&y, &x).unwrap();
        assert!((a.alfa - 0.5).abs() < 1e-9, "{a:?}");
        for (b, e) in a.beta.iter().zip([2.0, -1.5, 0.25]) {
            assert!((b - e).abs() < 1e-9, "{a:?}");
        }
        assert!(x.iter().zip(&y).all(|(f, yi)| a.residuo(*yi, f).abs() < 1e-9));
    }

    #[test]
    fn matches_a_hand_computed_fit() {
        // Sxy = 19, Sxx = 10, medias 2 y 5: beta = 1,9 y alfa = 5 - 1,9 x 2 = 1,2.
        let x: Vec<Vec<f64>> = [0.0, 1.0, 2.0, 3.0, 4.0].iter().map(|v| vec![*v]).collect();
        let y = [1.5, 2.5, 5.5, 6.5, 9.0];
        let a = ajustar(&y, &x).unwrap();
        assert!((a.beta[0] - 1.9).abs() < 1e-12 && (a.alfa - 1.2).abs() < 1e-12, "{a:?}");
        let suma: f64 = x.iter().zip(&y).map(|(f, yi)| a.residuo(*yi, f)).sum();
        assert!(suma.abs() < 1e-12);
    }

    #[test]
    fn rejects_collinear_and_short_inputs() {
        let x: Vec<Vec<f64>> = (0..10).map(|i| vec![i as f64, 2.0 * i as f64]).collect();
        let y: Vec<f64> = (0..10).map(|i| i as f64).collect();
        assert!(ajustar(&y, &x).is_none());
        assert!(ajustar(&y[..2], &x[..2]).is_none());
        assert!(ajustar(&[], &[]).is_none());
    }
}
