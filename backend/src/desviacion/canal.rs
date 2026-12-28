// Canal de desviación estándar: regresión lineal del precio, bandas a ±1..±4σ y cálculo de la fila y la serie de cada instrumento.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use serde::Serialize;

use super::universo::Empresa;

/// Ventanas del canal de ~10, ~5, ~3 y ~1 años.
pub const SESIONES_LARGO: usize = 2500;
pub const SESIONES_CORTO: usize = 1250;
pub const SESIONES3: usize = 750;
pub const SESIONES1: usize = 250;
/// Deja fuera a los instrumentos con muy poca historia.
pub const MIN_SESIONES: usize = 500;
/// Submuestrea la serie del gráfico: un punto por semana.
const PASO: usize = 5;

/// Línea de la tabla; los nombres son las claves que lee la página.
#[derive(Debug, Clone, Serialize)]
pub struct Fila {
    pub rank: usize,
    pub ticker: String,
    pub name: String,
    pub sector: String,
    pub mcap_bn: Option<f64>,
    pub close: f64,
    pub mid: f64,
    pub sd: f64,
    pub z: f64,
    pub banda: String,
    pub m3: f64,
    pub m4: f64,
    pub dist_m3_pct: Option<f64>,
    pub dist_m4_pct: Option<f64>,
    pub z5: f64,
    pub banda5: String,
    #[serde(rename = "m3_5")]
    pub m3_5: f64,
    #[serde(rename = "m4_5")]
    pub m4_5: f64,
    pub slope5_yr_pct: f64,
    pub z3: f64,
    pub banda3: String,
    #[serde(rename = "m3_3")]
    pub m3_3: f64,
    #[serde(rename = "m4_3")]
    pub m4_3: f64,
    pub slope3_yr_pct: f64,
    pub z1: f64,
    pub banda1: String,
    #[serde(rename = "m3_1")]
    pub m3_1: f64,
    #[serde(rename = "m4_1")]
    pub m4_1: f64,
    pub slope1_yr_pct: f64,
    pub z_log: f64,
    pub slope_yr_pct: f64,
    pub bajista: bool,
    pub sesiones: usize,
    pub historia_corta: bool,
}

/// Datos del gráfico de un instrumento: precios semanales y los coeficientes de cada regresión (x = índice de sesión).
#[derive(Debug, Clone, Serialize)]
pub struct Serie {
    pub d: Vec<String>,
    pub x: Vec<usize>,
    pub c: Vec<f64>,
    pub a: f64,
    pub b: f64,
    pub sd: f64,
    pub s5: usize,
    pub a5: f64,
    pub b5: f64,
    pub sd5: f64,
    pub s3: usize,
    pub a3: f64,
    pub b3: f64,
    pub sd3: f64,
    pub s1: usize,
    pub a1: f64,
    pub b1: f64,
    pub sd1: f64,
}

/// Ajusta y = a + b·x (x = 0..n-1) en forma cerrada; `sd` usa ddof = 1 como el indicador de TradingView.
pub fn regresion(y: &[f64]) -> (f64, f64, f64) {
    let n = y.len() as f64;
    let media = y.iter().sum::<f64>() / n;
    let (mut sxy, mut sxx) = (0.0, 0.0);
    for (i, v) in y.iter().enumerate() {
        let xc = i as f64 - (n - 1.0) / 2.0;
        sxy += xc * (v - media);
        sxx += xc * xc;
    }
    let b = sxy / sxx;
    let a = media - b * (n - 1.0) / 2.0;
    let ss: f64 = y.iter().enumerate().map(|(i, v)| (v - (a + b * i as f64)).powi(2)).sum();
    (a, b, (ss / (n - 1.0)).sqrt())
}

/// Tramo del canal en el que cae el z.
pub fn banda(z: f64) -> &'static str {
    if z <= -4.0 {
        "≤ -4σ"
    } else if z <= -3.0 {
        "-3σ a -4σ"
    } else if z <= -2.0 {
        "-2σ a -3σ"
    } else if z <= -1.0 {
        "-1σ a -2σ"
    } else if z < 1.0 {
        "-1σ a +1σ"
    } else if z < 2.0 {
        "+1σ a +2σ"
    } else if z < 3.0 {
        "+2σ a +3σ"
    } else {
        "≥ +3σ"
    }
}

impl Fila {
    /// Todos los números de la fila son finitos; un precio plano (σ = 0) o no positivo (log) da NaN o infinito, que JSON no admite.
    pub fn valida(&self) -> bool {
        [
            self.close, self.mid, self.sd, self.z, self.m3, self.m4, self.z5, self.m3_5, self.m4_5, self.slope5_yr_pct, self.z3, self.m3_3, self.m4_3,
            self.slope3_yr_pct, self.z1, self.m3_1, self.m4_1, self.slope1_yr_pct, self.z_log, self.slope_yr_pct,
        ]
        .iter()
        .all(|v| v.is_finite())
    }
}

/// Tasa anual compuesta (%) de la pendiente `b` de una regresión de ln(precio); nunca baja de -100 %. Sumar 0 evita un «-0,0».
fn pendiente_anual(b: f64) -> f64 {
    redondear((b * 252.0).exp_m1() * 100.0, 1) + 0.0
}

fn redondear(v: f64, dec: i32) -> f64 {
    let p = 10f64.powi(dec);
    (v * p).round() / p
}

/// Fila y serie de `e` con sus últimas `n` sesiones (n ≥ MIN_SESIONES). `mcap` en moneda local, NaN si no hay dato.
pub fn calcular(e: &Empresa, fechas: &[String], px: &[f64], n: usize) -> (Fila, Serie) {
    let fechas = &fechas[fechas.len() - n..];
    let y = &px[px.len() - n..];
    let last = y[n - 1];
    let (a, b, sd) = regresion(y);
    let mid = a + b * (n - 1) as f64;
    let z = (last - mid) / sd;

    let ly: Vec<f64> = y.iter().map(|v| v.ln()).collect();
    let (la, lb, lsd) = regresion(&ly);
    let zl = (last.ln() - (la + lb * (n - 1) as f64)) / lsd;

    let (m3, m4) = (mid - 3.0 * sd, mid - 4.0 * sd);
    let ventana = |len: usize| {
        let m = len.min(n);
        let (a, b, sd) = regresion(&y[n - m..]);
        let mid = a + b * (m - 1) as f64;
        (m, a, b, sd, mid, (last - mid) / sd, pendiente_anual(regresion(&ly[n - m..]).1))
    };
    let (m5, a5, b5, sd5, mid5, z5, pend5) = ventana(SESIONES_CORTO);
    let (m3y, a3, b3, sd3, mid3, z3, pend3) = ventana(SESIONES3);
    let (m1y, a1, b1, sd1, mid1, z1, pend1) = ventana(SESIONES1);
    let pend = pendiente_anual(lb);

    let f = Fila {
        rank: 0,
        ticker: e.ticker.clone(),
        name: e.name.clone(),
        sector: e.sector.clone(),
        mcap_bn: (!e.mcap.is_nan()).then(|| redondear(e.mcap / 1e9, 1)),
        close: redondear(last, 2),
        mid: redondear(mid, 2),
        sd: redondear(sd, 2),
        z: redondear(z, 2),
        banda: banda(z).into(),
        m3: redondear(m3, 2),
        m4: redondear(m4, 2),
        dist_m3_pct: (m3 > 0.0).then(|| redondear((m3 / last - 1.0) * 100.0, 1)),
        dist_m4_pct: (m4 > 0.0).then(|| redondear((m4 / last - 1.0) * 100.0, 1)),
        z5: redondear(z5, 2),
        banda5: banda(z5).into(),
        m3_5: redondear(mid5 - 3.0 * sd5, 2),
        m4_5: redondear(mid5 - 4.0 * sd5, 2),
        slope5_yr_pct: pend5,
        z3: redondear(z3, 2),
        banda3: banda(z3).into(),
        m3_3: redondear(mid3 - 3.0 * sd3, 2),
        m4_3: redondear(mid3 - 4.0 * sd3, 2),
        slope3_yr_pct: pend3,
        z1: redondear(z1, 2),
        banda1: banda(z1).into(),
        m3_1: redondear(mid1 - 3.0 * sd1, 2),
        m4_1: redondear(mid1 - 4.0 * sd1, 2),
        slope1_yr_pct: pend1,
        z_log: redondear(zl, 2),
        slope_yr_pct: pend,
        bajista: pend < 0.0,
        sesiones: n,
        historia_corta: n < SESIONES_LARGO,
    };

    let mut k: Vec<usize> = (0..n).step_by(PASO).collect();
    if k[k.len() - 1] != n - 1 {
        k.push(n - 1);
    }
    let s = Serie {
        d: k.iter().map(|&i| fechas[i].clone()).collect(),
        c: k.iter().map(|&i| redondear(y[i], 2)).collect(),
        x: k,
        a: redondear(a, 4),
        b: redondear(b, 6),
        sd: redondear(sd, 4),
        s5: n - m5,
        a5: redondear(a5, 4),
        b5: redondear(b5, 6),
        sd5: redondear(sd5, 4),
        s3: n - m3y,
        a3: redondear(a3, 4),
        b3: redondear(b3, 6),
        sd3: redondear(sd3, 4),
        s1: n - m1y,
        a1: redondear(a1, 4),
        b1: redondear(b1, 6),
        sd1: redondear(sd1, 4),
    };
    (f, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emp(mcap: f64) -> Empresa {
        Empresa { ticker: "AAA".into(), yf: "AAA".into(), name: "Triple A".into(), sector: "Tech".into(), mcap }
    }

    fn fechas(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("d{i:05}")).collect()
    }

    #[test]
    fn regression_recovers_a_noiseless_line_and_uses_ddof_1() {
        let y: Vec<f64> = (0..100).map(|i| 10.0 + 0.5 * i as f64).collect();
        let (a, b, sd) = regresion(&y);
        assert!((a - 10.0).abs() < 1e-9 && (b - 0.5).abs() < 1e-12 && sd < 1e-9);
        let (_, _, sd) = regresion(&[1.0, -1.0, 1.0, -1.0]);
        assert!(sd > 0.9 && sd < 1.2);
    }

    #[test]
    fn bands_cover_the_whole_axis() {
        let casos = [(-4.5, "≤ -4σ"), (-4.0, "≤ -4σ"), (-3.5, "-3σ a -4σ"), (-2.5, "-2σ a -3σ"), (-1.0, "-1σ a -2σ"), (0.0, "-1σ a +1σ"), (1.0, "+1σ a +2σ"), (2.0, "+2σ a +3σ"), (3.0, "≥ +3σ")];
        for (z, b) in casos {
            assert_eq!(banda(z), b, "{z}");
        }
    }

    #[test]
    fn row_and_series_for_an_exponential_uptrend() {
        let n = 800;
        let px: Vec<f64> = (0..n).map(|i| 100.0 * 1.0004f64.powi(i as i32) * (1.0 + 0.01 * ((i as f64) * 0.9).sin())).collect();
        let (f, s) = calcular(&emp(5e11), &fechas(n), &px, n);
        assert!(f.valida() && !f.bajista && f.historia_corta);
        assert_eq!((f.sesiones, f.mcap_bn), (n, Some(500.0)));
        assert_eq!(s.x.first(), Some(&0));
        assert_eq!(s.x.last(), Some(&(n - 1)));
        assert_eq!((s.d.len(), s.c.len(), s.s5, s.s3, s.s1), (s.x.len(), s.x.len(), 0, 50, 550));
        assert!(f.slope_yr_pct > 5.0 && f.z_log.abs() < 3.0);
        assert!(f.dist_m3_pct.is_some_and(|d| d < 0.0));
    }

    #[test]
    fn slopes_are_the_compound_annual_rate_of_each_window() {
        for g in [1.001f64, 0.99] {
            let px: Vec<f64> = (0..2600).map(|i| 100.0 * g.powi(i) * (1.0 + 1e-6 * f64::from(i % 2))).collect();
            let (f, _) = calcular(&emp(1e9), &fechas(2600), &px, 2500);
            let tasa = (g.powi(252) - 1.0) * 100.0;
            for p in [f.slope_yr_pct, f.slope5_yr_pct, f.slope3_yr_pct, f.slope1_yr_pct] {
                assert!((p - tasa).abs() < 0.1 && p > -100.0, "{g}: {p} {tasa}");
            }
            assert_eq!(f.bajista, g < 1.0);
        }
    }

    #[test]
    fn the_bearish_mark_follows_the_shown_slope_not_the_drawn_line() {
        // La recta lineal sube (media final 100,5 contra 100) y la logarítmica baja por los precios cercanos a 1.
        let px: Vec<f64> = (0..600).map(|i| if i < 300 { 100.0 } else if i % 2 == 0 { 1.0 } else { 200.0 }).collect();
        let (f, s) = calcular(&emp(1e9), &fechas(600), &px, 600);
        assert!(s.b > 0.0 && f.slope_yr_pct < 0.0 && f.bajista);
    }

    #[test]
    fn a_slope_that_rounds_to_zero_is_neither_negative_nor_bearish() {
        assert_eq!(pendiente_anual(-1e-7).to_bits(), 0.0f64.to_bits());
    }

    #[test]
    fn flat_and_non_positive_prices_are_invalid_and_no_mcap_is_null() {
        let (f, _) = calcular(&emp(f64::NAN), &fechas(600), &vec![10.0; 600], 600);
        assert!(!f.valida() && f.mcap_bn.is_none());
        let (g, _) = calcular(&emp(1e9), &fechas(600), &(0..600).map(|i| i as f64 - 300.0).collect::<Vec<_>>(), 600);
        assert!(!g.valida());
    }
}
