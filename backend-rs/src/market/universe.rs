// Universos de acciones por capitalización mínima, con sus etiquetas y títulos.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashMap;

use crate::config::Config;

pub const LARGE_CAP_B: f64 = 10.0;
pub const MEGA_CAP_B: f64 = 200.0;
pub const FULL_INDEX_LABEL: &str = "índice completo";

pub struct Universe {
    pub shares: HashMap<String, f64>,
    pub min_cap_billions: f64,
}

impl Universe {
    pub fn min_cap_usd(&self) -> f64 {
        self.min_cap_billions * 1e9
    }

    /// Tickers con capitalización (precio x acciones) de al menos el mínimo.
    pub fn select(&self, tickers: &[String], prices: &[f64]) -> Vec<String> {
        tickers
            .iter()
            .zip(prices)
            .filter(|(t, p)| !p.is_nan() && self.shares.get(*t).is_some_and(|sh| **p * sh >= self.min_cap_usd()))
            .map(|(t, _)| t.clone())
            .collect()
    }
}

/// Umbral pedido por la línea de comandos: `--min-cap-billions` manda sobre `--large-cap`.
pub fn explicit_min_cap(cfg: &Config, large_cap: bool, min_cap_billions: Option<f64>) -> (f64, bool) {
    if let Some(v) = min_cap_billions {
        return (v, true);
    }
    if large_cap {
        return (cfg.universe.min_cap_billions, true);
    }
    (0.0, false)
}

pub fn label(min_cap_b: f64) -> String {
    if min_cap_b == 0.0 {
        FULL_INDEX_LABEL.into()
    } else if min_cap_b >= MEGA_CAP_B {
        "mega-cap".into()
    } else if min_cap_b >= LARGE_CAP_B {
        "large-cap + mega-cap".into()
    } else {
        format!("cap. ≥ US$ {} B", crate::numfmt::g(min_cap_b))
    }
}

pub fn title(min_cap_b: f64) -> String {
    if min_cap_b == 0.0 {
        String::new()
    } else {
        format!(" {}", label(min_cap_b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(label(0.0), "índice completo");
        assert_eq!(label(200.0), "mega-cap");
        assert_eq!(label(10.0), "large-cap + mega-cap");
        assert_eq!(label(5.5), "cap. ≥ US$ 5.5 B");
        assert_eq!(title(0.0), "");
        assert_eq!(title(10.0), " large-cap + mega-cap");
    }

    #[test]
    fn select_filters_by_cap_and_skips_unknowns() {
        let u = Universe { shares: HashMap::from([("A".to_string(), 1e9), ("B".to_string(), 1e6)]), min_cap_billions: 10.0 };
        let t: Vec<String> = ["A", "B", "C", "A"].iter().map(|s| s.to_string()).collect();
        assert_eq!(u.select(&t, &[20.0, 20.0, 20.0, f64::NAN]), ["A"]);
    }

    #[test]
    fn explicit_cap_precedence() {
        let c = Config::default();
        assert_eq!(explicit_min_cap(&c, true, Some(50.0)), (50.0, true));
        assert_eq!(explicit_min_cap(&c, true, None), (10.0, true));
        assert_eq!(explicit_min_cap(&c, false, None), (0.0, false));
    }
}
