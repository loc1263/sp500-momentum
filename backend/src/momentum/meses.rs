// Calendario mensual: último día con datos de cada mes y retornos entre cierres de mes.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::BTreeMap;

pub type Serie = BTreeMap<String, f64>;

/// Días de calendario que se aceptan entre el cierre de mes y el último dato de un instrumento (feriados propios).
const TOLERANCIA_DIAS: i64 = 7;

/// Último día con datos de cada mes cerrado, en orden. `hasta_mes` (`AAAA-MM`) deja fuera ese mes y los siguientes.
pub fn fines_de_mes<'a>(fechas: impl Iterator<Item = &'a str>, hasta_mes: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in fechas.filter(|f| f.len() == 10 && &f[..7] < hasta_mes) {
        match out.last_mut() {
            Some(l) if l[..7] == f[..7] => *l = f.to_string(),
            _ => out.push(f.to_string()),
        }
    }
    out
}

/// Último precio hasta `fecha` inclusive, si no es más viejo que la tolerancia.
pub fn precio_hasta(s: &Serie, fecha: &str) -> Option<f64> {
    let (d, p) = s.range(..=fecha.to_string()).next_back()?;
    let (a, b) = (crate::dateutil::parse(d)?, crate::dateutil::parse(fecha)?);
    (crate::dateutil::days_between(a, b) <= TOLERANCIA_DIAS && p.is_finite() && *p > 0.0).then_some(*p)
}

/// Último valor de una tasa hasta `fecha` inclusive (puede ser cero); NaN si es más viejo que la tolerancia.
pub fn tasa_hasta(s: &Serie, fecha: &str) -> f64 {
    let Some((d, v)) = s.range(..=fecha.to_string()).next_back() else { return f64::NAN };
    match (crate::dateutil::parse(d), crate::dateutil::parse(fecha)) {
        (Some(a), Some(b)) if crate::dateutil::days_between(a, b) <= TOLERANCIA_DIAS && v.is_finite() => v.max(0.0),
        _ => f64::NAN,
    }
}

/// Retorno de cada mes: del cierre de `fines[k]` al de `fines[k + 1]`; NaN si falta alguno de los dos precios.
pub fn retornos(s: &Serie, fines: &[String]) -> Vec<f64> {
    let precios: Vec<Option<f64>> = fines.iter().map(|f| precio_hasta(s, f)).collect();
    precios.windows(2).map(|w| match (w[0], w[1]) {
        (Some(a), Some(b)) => b / a - 1.0,
        _ => f64::NAN,
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn serie(v: &[(&str, f64)]) -> Serie {
        v.iter().map(|(d, p)| (d.to_string(), *p)).collect()
    }

    #[test]
    fn month_ends_skip_the_open_month() {
        let f = ["2026-09-29", "2026-09-30", "2026-10-01", "2026-10-30", "2026-11-02", "2026-11-30", "2026-12-01", "2026-12-17"];
        assert_eq!(fines_de_mes(f.iter().copied(), "2026-12"), ["2026-09-30", "2026-10-30", "2026-11-30"]);
        assert_eq!(fines_de_mes(f.iter().copied(), "2026-10"), ["2026-09-30"]);
    }

    #[test]
    fn monthly_returns_use_the_last_close_of_each_month() {
        let s = serie(&[("2026-09-30", 100.0), ("2026-10-29", 110.0), ("2026-11-30", 99.0)]);
        let fines: Vec<String> = ["2026-09-30", "2026-10-30", "2026-11-30"].iter().map(|s| s.to_string()).collect();
        let r = retornos(&s, &fines);
        assert!((r[0] - 0.10).abs() < 1e-12 && (r[1] + 0.10).abs() < 1e-12, "{r:?}");
    }

    #[test]
    fn stale_or_missing_prices_give_nan() {
        let s = serie(&[("2026-09-30", 100.0), ("2026-11-30", 90.0)]);
        let fines: Vec<String> = ["2026-09-30", "2026-10-30", "2026-11-30"].iter().map(|s| s.to_string()).collect();
        assert!(retornos(&s, &fines).iter().all(|r| r.is_nan()));
        assert!(precio_hasta(&s, "2026-08-01").is_none());
    }
}
