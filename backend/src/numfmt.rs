// Formato numérico de los textos del proyecto (signo explícito y representación corta).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

pub fn signed(x: f64, decimals: usize) -> String {
    let s = format!("{x:.decimals$}");
    if s.starts_with('-') {
        s
    } else {
        format!("+{s}")
    }
}

/// Representación más corta del número (sin decimales sobrantes).
pub fn g(x: f64) -> String {
    format!("{x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_and_short() {
        assert_eq!(signed(1.26, 1), "+1.3");
        assert_eq!(signed(-0.5, 1), "-0.5");
        assert_eq!(g(200.0), "200");
    }
}
