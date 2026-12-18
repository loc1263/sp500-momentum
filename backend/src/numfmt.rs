// Formato numérico de las tablas y los textos del proyecto (miles con coma, signo explícito).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

pub fn comma(x: f64, decimals: usize) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf" } else { "-inf" }.into();
    }
    let s = format!("{x:.decimals$}");
    let (neg, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest.to_string()),
        None => (false, s),
    };
    let (int_part, frac) = match s.split_once('.') {
        Some((i, f)) => (i.to_string(), Some(f.to_string())),
        None => (s, None),
    };
    let n = int_part.len();
    let mut out = String::new();
    for (i, c) in int_part.chars().enumerate() {
        if i > 0 && (n - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if let Some(f) = frac {
        out.push('.');
        out.push_str(&f);
    }
    if neg {
        out.insert(0, '-');
    }
    out
}

pub fn signed(x: f64, decimals: usize) -> String {
    let s = format!("{x:.decimals$}");
    if s.starts_with('-') {
        s
    } else {
        format!("+{s}")
    }
}

pub fn pct(x: f64) -> String {
    format!("{}%", signed(x, 1))
}

/// Representación más corta del número, como `FormatFloat(x, 'g', -1, 64)` en Go para los valores de uso común.
pub fn g(x: f64) -> String {
    format!("{x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comma_groups_thousands() {
        assert_eq!(comma(1234567.891, 2), "1,234,567.89");
        assert_eq!(comma(-1234.5, 1), "-1,234.5");
        assert_eq!(comma(12.0, 0), "12");
        assert_eq!(comma(f64::NAN, 2), "nan");
        assert_eq!(comma(f64::NEG_INFINITY, 2), "-inf");
    }

    #[test]
    fn signed_and_pct() {
        assert_eq!(signed(1.26, 1), "+1.3");
        assert_eq!(signed(-0.5, 1), "-0.5");
        assert_eq!(pct(12.34), "+12.3%");
        assert_eq!(g(200.0), "200");
    }
}
