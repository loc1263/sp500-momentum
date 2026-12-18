// Ponderación por inverso de la volatilidad con tope por acción y por sector.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashMap;

const EPS: f64 = 1e-12;

/// Volatilidad diaria de los últimos `dias` retornos de la serie de precios (desviación estándar muestral); `None` si hay menos de
/// `dias + 1` precios válidos al final.
pub fn volatilidad(precios: &[f64], dias: usize) -> Option<f64> {
    let n = precios.len();
    if dias < 2 || n < dias + 1 {
        return None;
    }
    let tramo = &precios[n - dias - 1..];
    if tramo.iter().any(|p| !p.is_finite() || *p <= 0.0) {
        return None;
    }
    let r: Vec<f64> = tramo.windows(2).map(|w| w[1] / w[0] - 1.0).collect();
    let m = r.iter().sum::<f64>() / dias as f64;
    let v = (r.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (dias as f64 - 1.0)).sqrt();
    (v > 0.0).then_some(v)
}

/// Pesos proporcionales a `1 / vol` que suman 1 sin pasar de `tope_accion` por acción ni de `tope_sector` por sector. Lo que supera un
/// tope se reparte entre las acciones que todavía tienen margen; si ya no queda ninguna, el resto es caja (segundo valor).
pub fn pesos(vol: &[f64], sector: &[String], tope_accion: f64, tope_sector: f64) -> (Vec<f64>, f64) {
    let n = vol.len();
    let base: Vec<f64> = vol.iter().map(|v| 1.0 / v).collect();
    let mut w = vec![0.0; n];
    let mut en_sector: HashMap<&str, f64> = HashMap::new();
    for s in sector {
        en_sector.entry(s.as_str()).or_insert(0.0);
    }
    let mut libre = 1.0;
    for _ in 0..=n + sector.len() {
        let activas: Vec<usize> = (0..n).filter(|&i| w[i] < tope_accion - EPS && en_sector[sector[i].as_str()] < tope_sector - EPS).collect();
        if activas.is_empty() || libre < EPS {
            break;
        }
        let total: f64 = activas.iter().map(|&i| base[i]).sum();
        let inc: Vec<f64> = activas.iter().map(|&i| libre * base[i] / total).collect();
        let mut por_sector: HashMap<&str, f64> = HashMap::new();
        for (&i, x) in activas.iter().zip(&inc) {
            *por_sector.entry(sector[i].as_str()).or_default() += x;
        }
        let mut t: f64 = 1.0;
        for (&i, x) in activas.iter().zip(&inc) {
            t = t.min((tope_accion - w[i]) / x);
        }
        for (s, x) in &por_sector {
            t = t.min((tope_sector - en_sector[s]) / x);
        }
        for (&i, x) in activas.iter().zip(&inc) {
            w[i] += t * x;
            *en_sector.entry(sector[i].as_str()).or_default() += t * x;
        }
        libre -= t * libre;
    }
    (w, libre.max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn volatility_is_the_sample_std_of_the_last_returns() {
        let p = [100.0, 101.0, 99.99, 102.0, 103.0];
        let r = [0.01, 99.99 / 101.0 - 1.0, 102.0 / 99.99 - 1.0, 103.0 / 102.0 - 1.0];
        let m = r.iter().sum::<f64>() / 4.0;
        let esperada = (r.iter().map(|x| (x - m).powi(2)).sum::<f64>() / 3.0).sqrt();
        assert!((volatilidad(&p, 4).unwrap() - esperada).abs() < 1e-15);
        assert!(volatilidad(&p, 5).is_none());
        assert!(volatilidad(&[100.0, f64::NAN, 101.0], 2).is_none());
        assert!(volatilidad(&[100.0; 10], 5).is_none());
    }

    #[test]
    fn uncapped_weights_are_inverse_volatility() {
        let (w, caja) = pesos(&[0.01, 0.02, 0.04], &s(&["A", "B", "C"]), 1.0, 1.0);
        assert!(caja < 1e-9);
        assert!((w[0] - 4.0 / 7.0).abs() < 1e-12 && (w[1] - 2.0 / 7.0).abs() < 1e-12 && (w[2] - 1.0 / 7.0).abs() < 1e-12, "{w:?}");
    }

    #[test]
    fn stock_cap_moves_the_excess_to_the_others() {
        let vol = [0.005, 0.02, 0.02, 0.02, 0.02, 0.02];
        let sec = s(&["A", "B", "C", "D", "E", "F"]);
        let (w, caja) = pesos(&vol, &sec, 0.30, 1.0);
        assert!((w[0] - 0.30).abs() < 1e-9, "{w:?}");
        assert!(caja < 1e-9 && (w.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert!(w[1..].iter().all(|x| (x - 0.14).abs() < 1e-9), "{w:?}");
    }

    #[test]
    fn sector_cap_is_respected_and_infeasible_caps_leave_cash() {
        let vol = [0.01; 6];
        let sec = s(&["T", "T", "T", "T", "X", "Y"]);
        let (w, caja) = pesos(&vol, &sec, 1.0, 0.40);
        let tec: f64 = w[..4].iter().sum();
        assert!((tec - 0.40).abs() < 1e-9 && caja < 1e-9, "{w:?}");
        assert!((w[4] - 0.30).abs() < 1e-9 && (w[5] - 0.30).abs() < 1e-9, "{w:?}");
        // Dos sectores con tope 25 % no alcanzan a invertir todo.
        let (w, caja) = pesos(&[0.01; 4], &s(&["A", "A", "B", "B"]), 1.0, 0.25);
        assert!((w.iter().sum::<f64>() - 0.5).abs() < 1e-9 && (caja - 0.5).abs() < 1e-9, "{w:?} {caja}");
    }
}
