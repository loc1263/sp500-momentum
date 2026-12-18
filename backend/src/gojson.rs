// Números JSON con el formato de Go (`1` y no `1.0`, exponente `e-7`): los archivos que se versionan en git no deben cambiar de texto.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

/// Un f64 como lo escribe `encoding/json` de Go; NaN e infinitos salen como `null`.
pub fn num(x: f64) -> String {
    if !x.is_finite() {
        return "null".into();
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let a = x.abs();
    let s = shortest(x);
    if !(1e-6..1e21).contains(&a) {
        // Go usa notación científica fuera de ese rango: 1e-07 se escribe 1e-7 y 1e21 como 1e+21.
        return match s.split_once('e') {
            Some((m, e)) if !e.starts_with('-') => format!("{m}e+{e}"),
            _ => s,
        };
    }
    let (m, e) = s.split_once('e').expect("exponente");
    plain(m, e.parse().expect("exponente"))
}

/// Dígitos más cortos que recuperan el número, como `{:e}`; en un empate exacto entre dos candidatos Go elige el dígito par (Rust, el mayor).
fn shortest(x: f64) -> String {
    let s = format!("{x:e}");
    let (m, e) = s.split_once('e').expect("exponente");
    let digits: String = m.chars().filter(char::is_ascii_digit).collect();
    let n = digits.len();
    let exact = format!("{x:.60e}");
    let (em, _) = exact.split_once('e').expect("exponente");
    let all: String = em.chars().filter(char::is_ascii_digit).collect();
    let last = digits.as_bytes()[n - 1] - b'0';
    let tie = all.len() > n && all[n..].starts_with('5') && all[n + 1..].bytes().all(|b| b == b'0');
    if tie && last % 2 == 1 && all[..n - 1] == digits[..n - 1] && all.as_bytes()[n - 1] - b'0' == last - 1 {
        let mut d = digits.into_bytes();
        d[n - 1] -= 1;
        let d = String::from_utf8(d).expect("ascii");
        let mant = if n > 1 { format!("{}.{}", &d[..1], &d[1..]) } else { d };
        return format!("{}{mant}e{e}", if x < 0.0 { "-" } else { "" });
    }
    s
}

/// Escribe `mantisa x 10^exp` sin notación científica.
fn plain(m: &str, exp: i32) -> String {
    let (neg, m) = m.strip_prefix('-').map_or((false, m), |r| (true, r));
    let digits: String = m.chars().filter(char::is_ascii_digit).collect();
    let point = 1 + exp; // posición de la coma decimal respecto del inicio de los dígitos
    let body = if point <= 0 {
        format!("0.{}{digits}", "0".repeat((-point) as usize))
    } else if point as usize >= digits.len() {
        format!("{digits}{}", "0".repeat(point as usize - digits.len()))
    } else {
        format!("{}.{}", &digits[..point as usize], &digits[point as usize..])
    };
    if neg {
        format!("-{body}")
    } else {
        body
    }
}

/// Como `strconv.FormatFloat(x, 'f', -1, 64)`: los dígitos más cortos que recuperan el número, sin notación científica.
pub fn fixed(x: f64) -> String {
    if !x.is_finite() {
        return x.to_string();
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let s = shortest(x);
    let (m, e) = s.split_once('e').expect("exponente");
    plain(m, e.parse().expect("exponente"))
}

pub fn opt(x: Option<f64>) -> String {
    x.map_or("null".into(), num)
}

pub fn string(s: &str) -> String {
    serde_json::to_string(s).expect("string")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_go_encoding() {
        assert_eq!(num(1.0), "1");
        assert_eq!(num(100.25), "100.25");
        assert_eq!(num(-0.5), "-0.5");
        assert_eq!(num(0.0), "0");
        assert_eq!(num(1e-7), "1e-7");
        assert_eq!(num(1.5e21), "1.5e+21");
        assert_eq!(num(123456789012.0), "123456789012");
        assert_eq!(num(0.000123), "0.000123");
        assert_eq!(num(-12.5), "-12.5");
        assert_eq!(num(200.10000610351562), "200.10000610351562");
        assert_eq!(fixed(1.5e21), "1500000000000000000000");
        assert_eq!(fixed(0.0000001), "0.0000001");
        assert_eq!(fixed(1234.5), "1234.5");
        assert_eq!(num(f64::NAN), "null");
        assert_eq!(opt(None), "null");
        assert_eq!(string("a\"b"), "\"a\\\"b\"");
    }
}
