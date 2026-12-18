// Criterio «sólida y barata» del listado del evaluador, calculado a partir de los niveles ya clasificados de cada empresa. Es un filtro
// para encontrar candidatas a revisar, no una recomendación.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashMap;

use super::analyze::{Company, Level};

/// Múltiplos que deciden si una empresa es barata: no se usa el veredicto de Valoración porque también promedia beta, potencial al
/// precio objetivo y consenso, que no miden el precio.
const CHEAP_METRICS: [&str; 3] = ["pe", "ev_ebitda", "ev_fcf"];

/// Dice si la empresa es sólida financieramente y si es barata.
///
/// - Sólida: Rentabilidad y Caja en «Bien», y solvencia en «Bien»: deuda neta/EBITDA hasta 2× (o caja neta) y, si hay dato, cobertura
///   de intereses de 8× o más. No se usa el veredicto de Deuda y liquidez: deuda/patrimonio se distorsiona con las recompras y la
///   liquidez corriente bajo 1 es normal en redes de pago como Visa y Mastercard. Los bancos y aseguradoras no tienen EBITDA, así que
///   no califican.
/// - Barata: al menos dos de P/E, EV/EBITDA y EV/FCF con dato y ninguno en «Caro» (ni sin utilidad, sin caja libre).
pub fn screen(c: &Company) -> (bool, bool) {
    let mut verdicts: HashMap<&str, Level> = HashMap::new();
    let mut levels: HashMap<&str, Level> = HashMap::new();
    for k in &c.categories {
        verdicts.insert(&k.id, k.verdict);
        if k.id == "val" || k.id == "debt" {
            levels.extend(k.metrics.iter().map(|m| (m.id.as_str(), m.level)));
        }
    }
    let level = |id: &str| levels.get(id).copied().unwrap_or(Level::Na);
    let solvent = level("net_debt_ebitda") == Level::Good && matches!(level("interest_cover"), Level::Good | Level::Na);
    let solid = verdicts.get("prof") == Some(&Level::Good) && verdicts.get("cash") == Some(&Level::Good) && solvent;

    let (mut have, mut any_bad) = (0, false);
    for id in CHEAP_METRICS {
        match level(id) {
            Level::Good | Level::Warn => have += 1,
            Level::Bad => {
                have += 1;
                any_bad = true;
            }
            _ => {}
        }
    }
    (solid, have >= 2 && !any_bad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evaluator::analyze::{analyze, tests::healthy};
    use crate::evaluator::NAN;

    #[test]
    fn solid_and_cheap_company_passes_both() {
        let mut r = healthy();
        (r.ebitda, r.pe, r.fwd_pe) = (30e9, 12.0, 10.0);
        r.fcf = 40e9;
        assert_eq!(screen(&analyze(&r, "sp500")), (true, true));
    }

    #[test]
    fn expensive_or_indebted_companies_fail() {
        let mut r = healthy();
        (r.ebitda, r.pe) = (30e9, 35.0);
        assert_eq!(screen(&analyze(&r, "sp500")), (true, false));
        let mut r = healthy();
        (r.ebitda, r.debt, r.cash) = (10e9, 60e9, 10e9);
        assert!(!screen(&analyze(&r, "sp500")).0);
        let mut r = healthy();
        (r.pe, r.eps, r.ebitda, r.fcf, r.cash) = (NAN, NAN, NAN, NAN, NAN);
        assert_eq!(screen(&analyze(&r, "sp500")), (false, false));
    }

    #[test]
    fn missing_interest_cover_does_not_block_solvency() {
        let mut r = healthy();
        (r.ebitda, r.q_interest) = (30e9, NAN);
        assert!(screen(&analyze(&r, "sp500")).0);
    }
}
