// Factores mensuales (aproximados con ETF) y señal de momentum residual de una acción.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use super::meses::{retornos, tasa_hasta, Serie};
use super::ols;

/// Instrumentos que arman los factores: mercado, tamaño (pequeñas menos mercado), valor (value menos growth) y tasa libre de riesgo.
pub const MERCADO: &str = "SPY";
pub const PEQUENAS: &str = "IWM";
pub const VALOR: &str = "IWD";
pub const CRECIMIENTO: &str = "IWF";
pub const TASA: &str = "^IRX";

pub const PROXIES: [&str; 5] = [MERCADO, PEQUENAS, VALOR, CRECIMIENTO, TASA];

/// Retornos mensuales de los factores, uno por mes del calendario; `mkt` ya es exceso sobre la tasa libre.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Factores {
    pub mkt: Vec<f64>,
    pub smb: Vec<f64>,
    pub hml: Vec<f64>,
    pub rf: Vec<f64>,
}

impl Factores {
    pub fn meses(&self) -> usize {
        self.rf.len()
    }

    fn fila(&self, k: usize) -> Vec<f64> {
        vec![self.mkt[k], self.smb[k], self.hml[k]]
    }
}

/// La tasa mensual sale del rendimiento anual (%) de las letras a 13 semanas al inicio de cada mes.
pub fn factores(fines: &[String], proxy: &dyn Fn(&str) -> Option<Serie>) -> Option<Factores> {
    let r = |t: &str| proxy(t).map(|s| retornos(&s, fines));
    let (spy, iwm, iwd, iwf) = (r(MERCADO)?, r(PEQUENAS)?, r(VALOR)?, r(CRECIMIENTO)?);
    let irx = proxy(TASA)?;
    let rf: Vec<f64> = fines.iter().take(fines.len().saturating_sub(1)).map(|f| tasa_hasta(&irx, f) / 100.0 / 12.0).collect();
    Some(Factores {
        mkt: spy.iter().zip(&rf).map(|(m, r)| m - r).collect(),
        smb: iwm.iter().zip(&spy).map(|(s, m)| s - m).collect(),
        hml: iwd.iter().zip(&iwf).map(|(v, g)| v - g).collect(),
        rf,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ventanas {
    /// Meses de formación: 12 para «t-12 a t-2».
    pub formacion: usize,
    /// Meses recientes que se omiten.
    pub salto: usize,
    /// Meses de la regresión contra los factores.
    pub regresion: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Senal {
    /// Retorno acumulado de los residuos de la formación, sin el intercepto.
    pub residual: f64,
    /// Retorno acumulado sin ajustar de la misma ventana.
    pub bruto: f64,
    /// Desviación estándar mensual de los residuos de la regresión.
    pub sigma: f64,
    /// Señal en unidades de riesgo residual: el residuo acumulado sobre `sigma · √meses de la formación` (como un estadístico t).
    pub ajustada: f64,
}

/// Señal de la acción con sus retornos mensuales `ret` (alineados con los factores). Los meses se cuentan desde el último cerrado `n`: la
/// formación va de `n - formacion + 1` a `n - salto` y la regresión termina en `n - salto`. `None` si falta algún dato de la ventana.
pub fn senal(ret: &[f64], f: &Factores, v: Ventanas) -> Option<Senal> {
    let n = f.meses().checked_sub(1)?;
    if ret.len() != f.meses() || v.salto == 0 || v.formacion <= v.salto || v.regresion + 1 < v.formacion {
        return None;
    }
    let fin = n.checked_sub(v.salto)?;
    let ini_reg = (fin + 1).checked_sub(v.regresion)?;
    let ini_form = (n + 1).checked_sub(v.formacion)?;
    let meses: Vec<usize> = (ini_reg..=fin).collect();
    if meses.iter().any(|&k| !ret[k].is_finite() || !f.rf[k].is_finite() || !f.mkt[k].is_finite() || !f.smb[k].is_finite() || !f.hml[k].is_finite()) {
        return None;
    }
    let y: Vec<f64> = meses.iter().map(|&k| ret[k] - f.rf[k]).collect();
    let x: Vec<Vec<f64>> = meses.iter().map(|&k| f.fila(k)).collect();
    let ajuste = ols::ajustar(&y, &x)?;
    let grados = meses.len().checked_sub(x[0].len() + 1)?.max(1) as f64;
    let sigma = (meses.iter().zip(y.iter().zip(&x)).map(|(_, (yi, xi))| ajuste.residuo(*yi, xi).powi(2)).sum::<f64>() / grados).sqrt();
    let (mut residual, mut bruto) = (1.0, 1.0);
    for (k, r) in ret.iter().enumerate().take(fin + 1).skip(ini_form) {
        residual *= 1.0 + ajuste.residuo(r - f.rf[k], &f.fila(k));
        bruto *= 1.0 + r;
    }
    let residual = residual - 1.0;
    let ajustada = if sigma > 0.0 { residual / (sigma * ((fin + 1 - ini_form) as f64).sqrt()) } else { 0.0 };
    Some(Senal { residual, bruto: bruto - 1.0, sigma, ajustada })
}

#[cfg(test)]
mod tests {
    use super::*;

    const V: Ventanas = Ventanas { formacion: 12, salto: 1, regresion: 36 };

    fn pseudo(i: usize, s: f64) -> f64 {
        ((i as f64 * 12.9898 + s * 78.233).sin() * 43758.5453).fract() * 0.04
    }

    fn mundo(meses: usize) -> Factores {
        Factores {
            mkt: (0..meses).map(|i| pseudo(i, 1.0)).collect(),
            smb: (0..meses).map(|i| pseudo(i, 2.0)).collect(),
            hml: (0..meses).map(|i| pseudo(i, 3.0)).collect(),
            rf: vec![0.002; meses],
        }
    }

    #[test]
    fn a_stock_that_only_follows_the_factors_has_no_residual_signal() {
        let f = mundo(48);
        let ret: Vec<f64> = (0..48).map(|k| f.rf[k] + 0.001 + 1.2 * f.mkt[k] + 0.5 * f.smb[k] - 0.3 * f.hml[k]).collect();
        let s = senal(&ret, &f, V).unwrap();
        assert!(s.residual.abs() < 1e-9, "{s:?}");
        assert!(s.bruto.abs() > 1e-4);
    }

    #[test]
    fn extra_return_in_the_formation_window_raises_the_signal_and_the_alpha_is_removed() {
        let f = mundo(48);
        let base: Vec<f64> = (0..48).map(|k| f.rf[k] + 1.0 * f.mkt[k]).collect();
        let n = 47;
        let mut con_choque = base.clone();
        for k in n - 11..n {
            con_choque[k] += 0.02;
        }
        let a = senal(&base, &f, V).unwrap();
        let b = senal(&con_choque, &f, V).unwrap();
        assert!(b.residual > a.residual + 0.05, "{a:?} {b:?}");
        // Un alfa constante en toda la ventana de regresión no cuenta como señal.
        let alfa: Vec<f64> = base.iter().map(|r| r + 0.01).collect();
        assert!(senal(&alfa, &f, V).unwrap().residual.abs() < 1e-9);
    }

    #[test]
    fn the_same_extra_return_is_worth_more_when_the_stock_is_less_noisy() {
        let f = mundo(48);
        let n = 47;
        let ruido = |k: usize, escala: f64| f.rf[k] + f.mkt[k] + escala * pseudo(k, 9.0);
        let construir = |escala: f64| -> Vec<f64> {
            (0..48).map(|k| ruido(k, escala) + if (n - 11..n).contains(&k) { 0.02 } else { 0.0 }).collect()
        };
        let (quieta, ruidosa) = (senal(&construir(0.2), &f, V).unwrap(), senal(&construir(3.0), &f, V).unwrap());
        assert!(quieta.sigma < ruidosa.sigma && quieta.ajustada > ruidosa.ajustada, "{quieta:?} {ruidosa:?}");
        assert!(quieta.residual > 0.0 && ruidosa.residual > 0.0);
    }

    #[test]
    fn the_skipped_month_does_not_enter_the_signal() {
        let f = mundo(48);
        let base: Vec<f64> = (0..48).map(|k| f.rf[k] + f.mkt[k]).collect();
        let mut ultimo = base.clone();
        ultimo[47] += 0.5;
        assert_eq!(senal(&base, &f, V), senal(&ultimo, &f, V));
    }

    #[test]
    fn missing_data_or_short_history_gives_none() {
        let f = mundo(48);
        let mut ret: Vec<f64> = (0..48).map(|k| f.rf[k] + f.mkt[k]).collect();
        ret[20] = f64::NAN;
        assert!(senal(&ret, &f, V).is_none());
        let corto = mundo(30);
        assert!(senal(&vec![0.01; 30], &corto, V).is_none());
        assert!(senal(&vec![0.01; 48], &f, Ventanas { formacion: 12, salto: 0, regresion: 36 }).is_none());
    }

    #[test]
    fn factors_are_built_from_the_proxies() {
        let fines: Vec<String> = ["2026-01-30", "2026-02-27", "2026-03-31"].iter().map(|s| s.to_string()).collect();
        let s = |a: f64, b: f64, c: f64| -> Serie { fines.iter().cloned().zip([a, b, c]).collect() };
        let proxy = |t: &str| -> Option<Serie> {
            Some(match t {
                "SPY" => s(100.0, 110.0, 110.0),
                "IWM" => s(100.0, 120.0, 108.0),
                "IWD" => s(100.0, 105.0, 105.0),
                "IWF" => s(100.0, 110.0, 99.0),
                "^IRX" => s(4.8, 4.8, 4.8),
                _ => return None,
            })
        };
        let f = factores(&fines, &proxy).unwrap();
        assert_eq!(f.meses(), 2);
        assert!((f.rf[0] - 0.004).abs() < 1e-12);
        assert!((f.mkt[0] - (0.10 - 0.004)).abs() < 1e-12);
        assert!((f.smb[0] - 0.10).abs() < 1e-12);
        assert!((f.hml[1] - 0.10).abs() < 1e-12);
        assert!(factores(&fines, &|t| (t != "IWD").then(|| s(1.0, 1.0, 1.0))).is_none());
    }
}
