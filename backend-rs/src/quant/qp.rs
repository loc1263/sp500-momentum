// Resolutor de programación cuadrática (punto interior de Mehrotra) usado por la optimización de portafolio.
//
// Minimiza ½ xᵀHx + cᵀx sujeto a A x = b y G x ≤ h.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use crate::stats::{gmax, gmin};

pub type Mat = Vec<Vec<f64>>;

pub struct Qp<'a> {
    pub h: &'a Mat,
    pub c: &'a [f64],
    pub a: &'a Mat,
    pub b: &'a [f64],
    pub g: &'a Mat,
    pub hv: &'a [f64],
}

pub const NO_CONVERGE: &str = "el optimizador no convergió";

/// Resuelve `m x = rhs` por eliminación gaussiana con pivoteo parcial.
fn solve_linear(m: &Mat, rhs: &[f64]) -> Result<Vec<f64>, String> {
    let n = rhs.len();
    let mut a: Mat = (0..n).map(|i| m[i].iter().copied().chain([rhs[i]]).collect()).collect();
    for col in 0..n {
        let mut piv = col;
        for r in col + 1..n {
            if a[r][col].abs() > a[piv][col].abs() {
                piv = r;
            }
        }
        if a[piv][col].abs() < 1e-300 {
            return Err("sistema singular".into());
        }
        a.swap(col, piv);
        for r in col + 1..n {
            let f = a[r][col] / a[col][col];
            if f == 0.0 {
                continue;
            }
            for k in col..=n {
                let v = a[col][k];
                a[r][k] -= f * v;
            }
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let mut s = a[i][n];
        for k in i + 1..n {
            s -= a[i][k] * x[k];
        }
        x[i] = s / a[i][i];
    }
    Ok(x)
}

pub fn mat_vec(m: &Mat, x: &[f64]) -> Vec<f64> {
    m.iter().map(|row| row.iter().zip(x).map(|(v, xj)| v * xj).sum()).collect()
}

fn mat_t_vec(m: &Mat, y: &[f64], n: usize) -> Vec<f64> {
    let mut out = vec![0.0; n];
    for (i, row) in m.iter().enumerate() {
        for (j, v) in row.iter().enumerate() {
            out[j] += v * y[i];
        }
    }
    out
}

fn inf_norm(x: &[f64]) -> f64 {
    x.iter().fold(0.0, |m, v| gmax(m, v.abs()))
}

pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn max_step(v: &[f64], dv: &[f64]) -> f64 {
    let mut alpha: f64 = 1.0;
    for i in 0..v.len() {
        if dv[i] < 0.0 {
            alpha = gmin(alpha, -v[i] / dv[i]);
        }
    }
    alpha
}

impl Qp<'_> {
    pub fn solve(&self, x0: &[f64]) -> Result<Vec<f64>, String> {
        let (n, p, m) = (self.c.len(), self.a.len(), self.g.len());
        let mut x = x0.to_vec();
        let mut y = vec![0.0; p];
        let (mut s, mut z) = (vec![0.0; m], vec![0.0; m]);
        let gx = mat_vec(self.g, &x);
        for i in 0..m {
            s[i] = gmax(self.hv[i] - gx[i], 1.0);
            z[i] = 1.0;
        }
        let scale = 1.0 + inf_norm(self.c);
        for _ in 0..200 {
            let hx = mat_vec(self.h, &x);
            let (aty, gtz) = (mat_t_vec(self.a, &y, n), mat_t_vec(self.g, &z, n));
            let rd: Vec<f64> = (0..n).map(|i| hx[i] + self.c[i] + aty[i] + gtz[i]).collect();
            let re: Vec<f64> = mat_vec(self.a, &x).iter().zip(self.b).map(|(v, b)| v - b).collect();
            let gx = mat_vec(self.g, &x);
            let ri: Vec<f64> = (0..m).map(|i| gx[i] + s[i] - self.hv[i]).collect();
            let mu = dot(&s, &z) / m as f64;
            if inf_norm(&rd) < 1e-11 * scale && inf_norm(&re) < 1e-11 && inf_norm(&ri) < 1e-11 && mu < 1e-13 {
                return Ok(x);
            }

            let size = n + p;
            let mut k: Mat = vec![vec![0.0; size]; size];
            for i in 0..n {
                k[i][..n].copy_from_slice(&self.h[i]);
                k[i][i] += 1e-13;
            }
            for r in 0..m {
                let d = z[r] / s[r];
                for i in 0..n {
                    if self.g[r][i] == 0.0 {
                        continue;
                    }
                    for j in 0..n {
                        k[i][j] += d * self.g[r][i] * self.g[r][j];
                    }
                }
            }
            for kk in 0..p {
                for j in 0..n {
                    k[n + kk][j] = self.a[kk][j];
                    k[j][n + kk] = self.a[kk][j];
                }
            }
            let newton = |rc: &[f64]| -> Result<(Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>), String> {
                let t: Vec<f64> = (0..m).map(|r| rc[r] / s[r] - z[r] / s[r] * ri[r]).collect();
                let gt = mat_t_vec(self.g, &t, n);
                let mut rhs = vec![0.0; size];
                for i in 0..n {
                    rhs[i] = -rd[i] + gt[i];
                }
                for kk in 0..p {
                    rhs[n + kk] = -re[kk];
                }
                let sol = solve_linear(&k, &rhs)?;
                let (dx, dy) = (sol[..n].to_vec(), sol[n..].to_vec());
                let gdx = mat_vec(self.g, &dx);
                let ds: Vec<f64> = (0..m).map(|r| -ri[r] - gdx[r]).collect();
                let dz: Vec<f64> = (0..m).map(|r| -(rc[r] + z[r] * ds[r]) / s[r]).collect();
                Ok((dx, dy, ds, dz))
            };

            let mut rc: Vec<f64> = (0..m).map(|r| s[r] * z[r]).collect();
            let (_, _, ds_a, dz_a) = newton(&rc)?;
            let mut alpha = gmin(max_step(&s, &ds_a), max_step(&z, &dz_a));
            let mut mu_aff = 0.0;
            for r in 0..m {
                mu_aff += (s[r] + alpha * ds_a[r]) * (z[r] + alpha * dz_a[r]);
            }
            mu_aff /= m as f64;
            let sigma = (mu_aff / mu).powi(3);
            for r in 0..m {
                rc[r] = s[r] * z[r] + ds_a[r] * dz_a[r] - sigma * mu;
            }
            let (dx, dy, ds, dz) = newton(&rc)?;
            let tau = gmax(0.99, 1.0 - mu);
            alpha = gmin(1.0, tau * gmin(max_step(&s, &ds), max_step(&z, &dz)));
            for i in 0..n {
                x[i] += alpha * dx[i];
            }
            for i in 0..p {
                y[i] += alpha * dy[i];
            }
            for r in 0..m {
                s[r] += alpha * ds[r];
                z[r] += alpha * dz[r];
            }
            if x.iter().any(|v| !v.is_finite()) {
                return Err(NO_CONVERGE.into());
            }
        }
        Err(NO_CONVERGE.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_solver_and_singular_system() {
        let m = vec![vec![2.0, 1.0], vec![1.0, 3.0]];
        let x = solve_linear(&m, &[3.0, 5.0]).unwrap();
        assert!((x[0] - 0.8).abs() < 1e-12 && (x[1] - 1.4).abs() < 1e-12);
        assert!(solve_linear(&vec![vec![1.0, 2.0], vec![2.0, 4.0]], &[1.0, 2.0]).is_err());
    }

    #[test]
    fn minimizes_variance_with_budget_and_box_limits() {
        // min w'Σw con Σ = diag(1, 4), suma 1, 0 <= w <= 1: w = (0.8, 0.2).
        let h = vec![vec![2.0, 0.0], vec![0.0, 8.0]];
        let g = vec![vec![-1.0, 0.0], vec![1.0, 0.0], vec![0.0, -1.0], vec![0.0, 1.0]];
        let q = Qp { h: &h, c: &[0.0, 0.0], a: &vec![vec![1.0, 1.0]], b: &[1.0], g: &g, hv: &[0.0, 1.0, 0.0, 1.0] };
        let w = q.solve(&[0.5, 0.5]).unwrap();
        assert!((w[0] - 0.8).abs() < 1e-6 && (w[1] - 0.2).abs() < 1e-6, "{w:?}");
    }

    #[test]
    fn active_upper_bound_is_respected() {
        // Con w0 <= 0.5 la solución de varianza mínima pasa a (0.5, 0.5).
        let h = vec![vec![2.0, 0.0], vec![0.0, 8.0]];
        let g = vec![vec![-1.0, 0.0], vec![1.0, 0.0], vec![0.0, -1.0], vec![0.0, 1.0]];
        let q = Qp { h: &h, c: &[0.0, 0.0], a: &vec![vec![1.0, 1.0]], b: &[1.0], g: &g, hv: &[0.0, 0.5, 0.0, 1.0] };
        let w = q.solve(&[0.5, 0.5]).unwrap();
        assert!((w[0] - 0.5).abs() < 1e-6, "{w:?}");
    }
}
