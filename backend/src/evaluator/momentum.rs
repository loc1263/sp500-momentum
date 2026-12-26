// Indicadores de tendencia del precio que se muestran en Valoración: precio frente a su media de 200 ruedas, rendimiento de 3 y 6 meses
// (contra cero y contra el S&P 500) y distancia al máximo de 52 semanas. Salen del historial diario de un año que baja Yahoo.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use chrono::NaiveDate;
use rohoo::{ChartParams, Client};
use rusqlite::Connection;
use std::collections::HashMap;

use super::analyze::{if_ok, lo, m, Level, Metric};
use super::raw::Raw;
use super::{isnan, NAN};
use crate::market::OHLCV_FETCHED_KEY;
use crate::{dateutil, db, repo};

const BENCHMARK_TICKER: &str = "^GSPC";
const SMA_DAYS: usize = 200;
/// Distancia al máximo de 52 semanas: hasta `NEAR_HIGH` % es «Bien»; hasta `FAR_HIGH` %, «Atención».
const NEAR_HIGH: f64 = 10.0;
const FAR_HIGH: f64 = 15.0;

/// Cierre de un día.
#[derive(Debug, Clone, Copy)]
pub struct Px {
    pub date: NaiveDate,
    pub close: f64,
}

/// Rendimiento del índice de referencia (S&P 500) en los mismos plazos, en %. NaN si no se pudo bajar.
#[derive(Debug, Clone, Copy)]
pub struct Benchmark {
    pub ret3m: f64,
    pub ret6m: f64,
}

/// Último año de cierres de un ticker; vacío si Yahoo no responde.
pub async fn fetch_bars(y: &Client, ticker: &str) -> Vec<Px> {
    match y.chart_range(ticker, &ChartParams::with_range("1y", "1d")).await {
        Ok(res) => res.bars.iter().map(|b| Px { date: b.time.date_naive(), close: b.close }).collect(),
        Err(_) => vec![],
    }
}

/// Último año de cierres que el modelo por score guardó hoy junto con los precios, para no volver a pedirlos a Yahoo. Si el OHLCV no
/// es de hoy devuelve vacío y cada empresa baja su historial.
pub fn stored_bars(d: &Connection) -> HashMap<String, Vec<Px>> {
    if !db::fetched_today(d, OHLCV_FETCHED_KEY) {
        return HashMap::new();
    }
    let since = dateutil::day(dateutil::add_months_overflow(dateutil::today(), -12));
    match repo::ohlcv_closes(d, &since) {
        Err(e) => {
            log::debug!("Sin cierres guardados para el evaluador: {e}");
            HashMap::new()
        }
        Ok(closes) => closes
            .into_iter()
            .map(|(t, cs)| (t, cs.iter().filter_map(|c| dateutil::parse(&c.date).map(|date| Px { date, close: c.close })).collect()))
            .collect(),
    }
}

/// Historial del S&P 500, una sola vez para toda la corrida.
pub async fn fetch_benchmark(y: &Client) -> Benchmark {
    let bars = fetch_bars(y, BENCHMARK_TICKER).await;
    if bars.is_empty() {
        return Benchmark { ret3m: NAN, ret6m: NAN };
    }
    let (ret3m, ret6m) = returns_of(&bars);
    Benchmark { ret3m, ret6m }
}

/// Rendimiento de precio de 3 y 6 meses hasta la última barra.
pub fn returns_of(bars: &[Px]) -> (f64, f64) {
    (return_since(bars, 3), return_since(bars, 6))
}

/// Cambio porcentual del cierre desde la última rueda a o antes de la fecha de hace `months` meses; NaN si el historial no llega tan
/// atrás.
fn return_since(bars: &[Px], months: i32) -> f64 {
    let Some(last) = bars.last() else { return NAN };
    let target = dateutil::add_months_overflow(last.date, -months);
    for b in bars.iter().rev() {
        if b.date > target {
            continue;
        }
        return if b.close > 0.0 && !isnan(last.close) { (last.close / b.close - 1.0) * 100.0 } else { NAN };
    }
    NAN
}

/// Promedio simple de los últimos `n` cierres; NaN si hay menos de `n` o falta alguno.
fn sma(bars: &[Px], n: usize) -> f64 {
    if bars.len() < n {
        return NAN;
    }
    let tail = &bars[bars.len() - n..];
    if tail.iter().any(|b| isnan(b.close)) {
        return NAN;
    }
    tail.iter().map(|b| b.close).sum::<f64>() / n as f64
}

impl Raw {
    /// Completa los datos de tendencia de la empresa con su historial y el rendimiento del índice.
    pub fn apply_bars(&mut self, bars: &[Px], bench: &Benchmark) {
        self.idx_ret3m = bench.ret3m;
        self.idx_ret6m = bench.ret6m;
        (self.ret3m, self.ret6m) = returns_of(bars);
        self.sma200 = sma(bars, SMA_DAYS);
    }
}

fn comma(v: f64, dec: usize) -> String {
    format!("{v:.dec$}").replacen('.', ",", 1)
}

/// Clasifica un rendimiento: «Bien» si es positivo y no queda bajo el índice; «Atención» si solo cumple una de las dos cosas (sube
/// menos que el índice, o cae menos que él); «Alerta» si cae y además rinde menos que el índice. Sin índice, solo cuenta el signo.
pub fn return_level(ret: f64, idx: f64) -> (Level, &'static str) {
    if isnan(ret) {
        (Level::Na, "")
    } else if isnan(idx) && ret > 0.0 {
        (Level::Good, "Positivo")
    } else if isnan(idx) {
        (Level::Bad, "Negativo")
    } else if ret > 0.0 && ret >= idx {
        (Level::Good, "Positivo")
    } else if ret > 0.0 {
        (Level::Warn, "Bajo el índice")
    } else if ret >= idx {
        (Level::Warn, "Mejor que el índice")
    } else {
        (Level::Bad, "Negativo")
    }
}

fn return_metric(id: &str, ret: f64, idx: f64) -> Metric {
    let mut mt = m(id, ret, Level::Na);
    let (level, label) = return_level(ret, idx);
    mt.level = level;
    mt.label = label.into();
    if !isnan(idx) && !isnan(ret) {
        mt.note = format!("S&P 500 en el mismo plazo: {} %.", super::analyze::signed(idx, 1));
    }
    mt
}

/// Indicadores de tendencia del precio de Valoración.
pub fn trend_metrics(r: &Raw) -> Vec<Metric> {
    let vs_sma = if r.price > 0.0 && r.sma200 > 0.0 { (r.price / r.sma200 - 1.0) * 100.0 } else { NAN };
    let mut sma_m = m("sma200", vs_sma, Level::Na);
    if !isnan(vs_sma) {
        (sma_m.level, sma_m.label) = if vs_sma > 0.0 { (Level::Good, "Sobre la SMA 200".into()) } else { (Level::Bad, "Bajo la SMA 200".into()) };
        sma_m.note = format!("Media simple de los últimos 200 días: {} {}.", comma(r.sma200, 2), r.currency);
    }
    let off = if r.w52_high > 0.0 && !isnan(r.price) { ((r.w52_high - r.price) / r.w52_high * 100.0).max(0.0) } else { NAN };
    let mut off_m = m("off_high", off, if_ok(off, || lo(off, NEAR_HIGH, FAR_HIGH)));
    if !isnan(off) {
        off_m.label = if off <= NEAR_HIGH {
            "Cerca del máximo"
        } else if off <= FAR_HIGH {
            "A media distancia"
        } else {
            "Lejos del máximo"
        }
        .into();
    }
    vec![sma_m, return_metric("ret_3m", r.ret3m, r.idx_ret3m), return_metric("ret_6m", r.ret6m, r.idx_ret6m), off_m]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bars(start: &str, closes: &[f64]) -> Vec<Px> {
        let d0 = dateutil::must_parse(start);
        closes.iter().enumerate().map(|(i, c)| Px { date: d0 + chrono::Duration::days(i as i64), close: *c }).collect()
    }

    #[test]
    fn returns_use_the_last_bar_on_or_before_the_target_date() {
        let b = bars("2026-06-01", &(0..200).map(|i| 100.0 + i as f64).collect::<Vec<_>>());
        let last = b.last().unwrap();
        assert_eq!(dateutil::day(last.date), "2026-12-17");
        let (r3, r6) = returns_of(&b);
        let base3 = b.iter().find(|x| dateutil::day(x.date) == "2026-09-17").unwrap().close;
        assert!((r3 - (last.close / base3 - 1.0) * 100.0).abs() < 1e-9);
        assert!(!r6.is_nan());
        assert!(returns_of(&b[100..]).1.is_nan() && !returns_of(&b[100..]).0.is_nan());
        assert!(returns_of(&[]).0.is_nan());
    }

    #[test]
    fn sma_needs_a_full_clean_window() {
        let b = bars("2026-01-01", &[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(sma(&b, 2), 3.5);
        assert!(sma(&b, 5).is_nan());
        let mut g = b.clone();
        g[3].close = NAN;
        assert!(sma(&g, 2).is_nan());
    }

    #[test]
    fn return_levels_follow_the_sign_and_the_index() {
        assert_eq!(return_level(NAN, 5.0).0, Level::Na);
        assert_eq!(return_level(8.0, 5.0), (Level::Good, "Positivo"));
        assert_eq!(return_level(3.0, 5.0), (Level::Warn, "Bajo el índice"));
        assert_eq!(return_level(-2.0, -5.0), (Level::Warn, "Mejor que el índice"));
        assert_eq!(return_level(-8.0, -5.0), (Level::Bad, "Negativo"));
        assert_eq!(return_level(4.0, NAN), (Level::Good, "Positivo"));
        assert_eq!(return_level(-4.0, NAN), (Level::Bad, "Negativo"));
    }

    #[test]
    fn trend_metrics_describe_the_price_against_its_average_and_high() {
        let r = Raw { price: 100.0, sma200: 90.0, w52_high: 105.0, currency: "USD".into(), ret3m: 8.0, idx_ret3m: 5.0, ret6m: NAN, ..Default::default() };
        let t = trend_metrics(&r);
        assert_eq!(t.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["sma200", "ret_3m", "ret_6m", "off_high"]);
        assert_eq!((t[0].level, t[0].label.as_str()), (Level::Good, "Sobre la SMA 200"));
        assert_eq!(t[0].note, "Media simple de los últimos 200 días: 90,00 USD.");
        assert_eq!(t[1].note, "S&P 500 en el mismo plazo: +5,0 %.");
        assert_eq!(t[2].level, Level::Na);
        assert_eq!((t[3].level, t[3].label.as_str()), (Level::Good, "Cerca del máximo"));
        let low = Raw { price: 80.0, sma200: 90.0, w52_high: 105.0, ..Default::default() };
        assert_eq!(trend_metrics(&low)[0].level, Level::Bad);
        assert_eq!(trend_metrics(&low)[3].label, "Lejos del máximo");
    }
}
