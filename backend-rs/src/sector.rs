// Página Sectores: baja los precios diarios de los 11 ETF sectoriales SPDR y del SPY, calcula la señal de rotación mensual (los `top`
// ETF con mejor retorno de los últimos meses cerrados, contra la posición del cierre anterior) y el seguimiento de tendencia a 5 y
// 20 días, y escribe el JSON que lee `topwx site`.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{bail, Result};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use rohoo::{parallel_map, Client};
use serde::Serialize;

use crate::config::{self, Config};
use crate::pricecache::Cache;
use crate::{errs, jsonio};

/// Benchmark de comparación.
pub const BENCH: &str = "SPY";

/// Los 11 sectores SPDR. XLRE existe desde 2015 y XLC desde 2018: antes de cumplir los meses de la señal no entran al ranking.
pub const TICKERS: [&str; 11] = ["XLB", "XLC", "XLE", "XLF", "XLI", "XLK", "XLP", "XLRE", "XLU", "XLV", "XLY"];

pub fn nombre(tk: &str) -> &'static str {
    match tk {
        "XLB" => "Materiales",
        "XLC" => "Comunicaciones",
        "XLE" => "Energía",
        "XLF" => "Financieros",
        "XLI" => "Industriales",
        "XLK" => "Tecnología",
        "XLP" => "Consumo básico",
        "XLRE" => "Inmobiliario",
        "XLU" => "Servicios públicos",
        "XLV" => "Salud",
        "XLY" => "Consumo discrecional",
        _ => "",
    }
}

const VENTANA_SEMANA: usize = 5;
const VENTANA_MES: usize = 20;
const VENTANA_MEDIA: usize = 50;
const ATRAS_MES: usize = 20;
const UMBRAL_CAMBIO: f64 = 0.002;

const NOMBRES_MES: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];

/// Precio ajustado por día, con clave `AAAA-MM-DD`.
pub type Serie = BTreeMap<String, f64>;

#[derive(Debug, Serialize)]
pub struct Estado {
    pub tk: String,
    pub nombre: String,
    pub precio: f64,
    pub ret5: f64,
    pub ret5_ant: f64,
    pub ret20: f64,
    pub ret20_ant: f64,
    pub ret5_hace20: f64,
    pub ret20_hace20: f64,
    pub en_tendencia: bool,
    pub en_tendencia_ant: bool,
    pub cambio: String,
}

#[derive(Debug, Serialize)]
pub struct SerieSector {
    pub tk: String,
    pub nombre: String,
    pub px: Vec<Option<f64>>,
}

#[derive(Debug, Serialize)]
pub struct Referencia {
    pub tk: String,
    pub ret5: f64,
    pub ret20: f64,
    pub ret5_hace20: f64,
    pub ret20_hace20: f64,
    pub px: Vec<Option<f64>>,
}

#[derive(Debug, Serialize)]
pub struct Tendencia {
    pub ultima: String,
    pub referencia: String,
    pub fechas: Vec<String>,
    pub series: Vec<SerieSector>,
    pub sectores: Vec<Estado>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub omitidos: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bench: Option<Referencia>,
}

#[derive(Debug, Serialize)]
pub struct Candidato {
    pub tk: String,
    pub ret: f64,
}

#[derive(Debug, Serialize)]
pub struct Senal {
    pub estrategia: String,
    pub top: usize,
    pub cierre: String,
    pub ranking: Vec<Candidato>,
    pub actual: String,
    pub nueva: String,
    pub rotar: bool,
    pub revision: String,
    pub revision_mes: String,
}

#[derive(Debug, Serialize)]
pub struct Payload {
    pub generado: String,
    #[serde(flatten)]
    pub tendencia: Tendencia,
    pub senal: Senal,
}

impl Senal {
    fn accion(&self) -> String {
        if self.rotar {
            format!("{} -> {}", self.actual, self.nueva)
        } else {
            format!("mantener {}", self.actual)
        }
    }
}

impl Payload {
    /// Tabla que imprime el comando al terminar: datos al cierre, sectores y señal.
    pub fn table(&self) -> (Vec<String>, Vec<Vec<String>>) {
        let h = ["Datos al", "Sectores", "Señal del cierre", "Acción"].iter().map(|s| s.to_string()).collect();
        (h, vec![vec![self.tendencia.ultima.clone(), self.tendencia.sectores.len().to_string(), self.senal.cierre.clone(), self.senal.accion()]])
    }
}

pub async fn run(cfg: &Config, y: Client) -> Result<Payload> {
    let diarias = descargar(cfg, y).await?;
    let p = calcular(&cfg.sector, &diarias, Utc::now()).map_err(|e| errs::SEC_CALCULO.error(e.to_string()))?;
    jsonio::write_atomic(Path::new(&cfg.sector.output), &serde_json::to_string(&p)?)?;
    log::info!("Sectores: {} sectores al cierre del {}, señal del cierre {}: {}", p.tendencia.sectores.len(), p.tendencia.ultima, p.senal.cierre, p.senal.accion());
    Ok(p)
}

async fn descargar(cfg: &Config, y: Client) -> Result<BTreeMap<String, Serie>> {
    let todos: Vec<String> = std::iter::once(BENCH).chain(TICKERS).map(String::from).collect();
    log::info!("Sectores: bajando {} años de precios diarios de {} ETF...", cfg.sector.years, todos.len());
    let pc = Cache::new(cfg, y);
    let years = cfg.sector.years;
    let res = parallel_map(todos.clone(), cfg.data.shares_workers as usize, |tk| {
        let pc = &pc;
        async move {
            let ch = pc.get(&tk, years).await?;
            Ok::<Serie, crate::pricecache::GetError>(ch.dates.iter().cloned().zip(ch.adj.iter().copied()).collect())
        }
    })
    .await;
    pc.log_summary("Sectores");
    let mut diarias = BTreeMap::new();
    let mut sin_datos = BTreeSet::new();
    for (tk, r) in todos.iter().zip(res) {
        match r {
            Ok(s) if !s.is_empty() => {
                diarias.insert(tk.clone(), s);
            }
            other => {
                log::debug!("Sectores: sin precios de {tk}: {}", other.err().map_or("sin datos".into(), |e| e.to_string()));
                sin_datos.insert(tk.clone());
            }
        }
    }
    if !sin_datos.is_empty() {
        let l: Vec<&str> = sin_datos.iter().map(String::as_str).collect();
        log::warn!("{}", errs::SEC_SIN_DATOS.msg(format!("sin precios de {} de {} ETF: {}", l.len(), todos.len(), l.join(", "))));
    }
    if !diarias.contains_key(BENCH) {
        return Err(errs::SEC_POCOS.error(format!("sin precios del benchmark {BENCH}")));
    }
    let con_datos = diarias.len() - 1;
    if (con_datos as f64) < cfg.sector.min_coverage * TICKERS.len() as f64 {
        return Err(errs::SEC_POCOS.error(format!("solo {con_datos} de {} sectores tienen datos (mínimo {:.0}%)", TICKERS.len(), cfg.sector.min_coverage * 100.0)));
    }
    Ok(diarias)
}

/// Arma el resultado a partir de los precios diarios; separado de la descarga para poder probarlo.
pub fn calcular(c: &config::Sector, diarias: &BTreeMap<String, Serie>, ahora: DateTime<Utc>) -> Result<Payload> {
    let tendencia = calcular_tendencia(&TICKERS, BENCH, diarias)?;
    let senal = calcular_senal(&TICKERS, BENCH, diarias, c.lookback as usize, c.top as usize, ahora)?;
    Ok(Payload { generado: ahora.format("%Y-%m-%d %H:%M").to_string(), tendencia, senal })
}

/// Último precio de cada mes cerrado (`AAAA-MM`); el mes en curso está incompleto y se descarta.
fn mensuales(diaria: &Serie, hoy: DateTime<Utc>) -> Serie {
    let limite = hoy.format("%Y-%m").to_string();
    let mut ultimo: BTreeMap<&str, &str> = BTreeMap::new();
    for d in diaria.keys() {
        if d.len() < 10 || d[..7] >= *limite {
            continue;
        }
        let e = ultimo.entry(&d[..7]).or_insert("");
        if d.as_str() > *e {
            *e = d;
        }
    }
    ultimo.into_iter().map(|(m, d)| (m.to_string(), diaria[d])).collect()
}

/// Pares (ticker, retorno de la ventana) de mejor a peor al cierre del mes de índice `i`.
fn ranking(tickers: &[&str], meses: &[String], mens: &BTreeMap<String, Serie>, i: usize, ventana: usize) -> Vec<Candidato> {
    let mut cs = Vec::new();
    for tk in tickers {
        let Some(m) = mens.get(*tk) else { continue };
        if let (Some(p0), Some(p1)) = (m.get(&meses[i - ventana]), m.get(&meses[i])) {
            if *p0 > 0.0 && !p0.is_nan() && !p1.is_nan() {
                cs.push(Candidato { tk: tk.to_string(), ret: p1 / p0 - 1.0 });
            }
        }
    }
    cs.sort_by(|a, b| if a.ret != b.ret { b.ret.total_cmp(&a.ret) } else { a.tk.cmp(&b.tk) });
    cs
}

/// Une los tickers de los `top` primeros del ranking, ordenados: `XLB+XLE`.
fn posicion(cs: &[Candidato], top: usize) -> String {
    let mut tks: Vec<&str> = cs.iter().take(top).map(|c| c.tk.as_str()).collect();
    tks.sort();
    tks.join("+")
}

/// Rankea los dos últimos meses cerrados sobre el calendario del benchmark.
fn calcular_senal(tickers: &[&str], bench: &str, diarias: &BTreeMap<String, Serie>, lookback: usize, top: usize, hoy: DateTime<Utc>) -> Result<Senal> {
    let mens: BTreeMap<String, Serie> = diarias.iter().map(|(tk, s)| (tk.clone(), mensuales(s, hoy))).collect();
    let meses: Vec<String> = mens.get(bench).map(|m| m.keys().cloned().collect()).unwrap_or_default();
    let n = meses.len();
    if n < lookback + 2 {
        bail!("la señal necesita {} meses cerrados y hay {n}", lookback + 2);
    }
    let nuevo = ranking(tickers, &meses, &mens, n - 1, lookback);
    let previo = ranking(tickers, &meses, &mens, n - 2, lookback);
    if nuevo.len() < top || previo.len() < top {
        bail!("la señal necesita al menos {top} sectores con {lookback} meses de historia");
    }
    let (actual, nueva) = (posicion(&previo, top), posicion(&nuevo, top));
    let (y, m) = (hoy.year(), hoy.month());
    let proxima = if m == 12 { NaiveDate::from_ymd_opt(y + 1, 1, 1) } else { NaiveDate::from_ymd_opt(y, m + 1, 1) }.expect("fecha");
    Ok(Senal {
        estrategia: format!("retorno de {lookback} meses"),
        top,
        cierre: meses[n - 1].clone(),
        rotar: actual != nueva,
        ranking: nuevo.into_iter().take(5).collect(),
        actual,
        nueva,
        revision: proxima.format("%Y-%m-%d").to_string(),
        revision_mes: format!("{} de {y}", NOMBRES_MES[m as usize - 1]),
    })
}

#[derive(Clone, Copy)]
struct RetornoPar {
    ret5: f64,
    ret20: f64,
}

struct Medida {
    par: RetornoPar,
    sobre_media: bool,
}

/// Retornos de 5 y 20 días al cierre del día `i`.
fn retornos(col: &[f64], i: usize) -> Option<RetornoPar> {
    if i < VENTANA_MES || i >= col.len() {
        return None;
    }
    let (a, b, c) = (col[i], col[i - VENTANA_SEMANA], col[i - VENTANA_MES]);
    if a.is_nan() || b.is_nan() || c.is_nan() {
        return None;
    }
    Some(RetornoPar { ret5: a / b - 1.0, ret20: a / c - 1.0 })
}

/// Lo que se ve al cierre del día `i`; `None` si falta algún precio de las ventanas.
fn medidas(col: &[f64], i: usize) -> Option<Medida> {
    if i + 1 < VENTANA_MEDIA {
        return None;
    }
    let ventana = col.get(i + 1 - VENTANA_MEDIA..=i)?;
    if ventana.iter().any(|v| v.is_nan()) {
        return None;
    }
    let suma: f64 = ventana.iter().sum();
    Some(Medida { par: retornos(col, i)?, sobre_media: col[i] > suma / VENTANA_MEDIA as f64 })
}

fn estado(tk: &str, col: &[f64], ult: usize, r: usize) -> Option<Estado> {
    let (hoy, antes, mes) = (medidas(col, ult)?, medidas(col, r)?, retornos(col, ult.checked_sub(ATRAS_MES)?)?);
    let d = hoy.par.ret20 - antes.par.ret20;
    let cambio = if d > UMBRAL_CAMBIO {
        "sube"
    } else if d < -UMBRAL_CAMBIO {
        "baja"
    } else {
        "igual"
    };
    Some(Estado {
        tk: tk.into(),
        nombre: nombre(tk).into(),
        precio: col[ult],
        ret5: hoy.par.ret5,
        ret5_ant: antes.par.ret5,
        ret20: hoy.par.ret20,
        ret20_ant: antes.par.ret20,
        ret5_hace20: mes.ret5,
        ret20_hace20: mes.ret20,
        en_tendencia: hoy.sobre_media,
        en_tendencia_ant: antes.sobre_media,
        cambio: cambio.into(),
    })
}

/// Redondea a 4 decimales para que el archivo pese poco.
fn px_json(col: &[f64]) -> Vec<Option<f64>> {
    col.iter().map(|v| (!v.is_nan()).then(|| (v * 1e4).round() / 1e4)).collect()
}

/// Seguimiento de los tickers, con `bench` como referencia, sobre el calendario que forman sus fechas. Un ticker sin historia
/// suficiente (50 días más los 5 de comparación) queda en `omitidos`.
fn calcular_tendencia(tickers: &[&str], bench: &str, datos: &BTreeMap<String, Serie>) -> Result<Tendencia> {
    let fechas: Vec<String> = std::iter::once(bench)
        .chain(tickers.iter().copied())
        .filter_map(|tk| datos.get(tk))
        .flat_map(|s| s.keys().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let n = fechas.len();
    if n < VENTANA_MEDIA + VENTANA_SEMANA {
        bail!("no hay datos suficientes para el seguimiento");
    }
    let (ult, r) = (n - 1, n - 1 - VENTANA_SEMANA);
    let columna = |tk: &str| -> Vec<f64> { fechas.iter().map(|d| datos.get(tk).and_then(|s| s.get(d)).copied().unwrap_or(f64::NAN)).collect() };
    let col_bench = columna(bench);
    let bench_ref = retornos(&col_bench, ult).and_then(|h| {
        let m = retornos(&col_bench, ult.checked_sub(ATRAS_MES)?)?;
        Some(Referencia { tk: bench.into(), ret5: h.ret5, ret20: h.ret20, ret5_hace20: m.ret5, ret20_hace20: m.ret20, px: px_json(&col_bench) })
    });
    let (mut sectores, mut series, mut omitidos) = (Vec::new(), Vec::new(), Vec::new());
    for tk in tickers {
        let col = columna(tk);
        match estado(tk, &col, ult, r) {
            None => omitidos.push(tk.to_string()),
            Some(e) => {
                sectores.push(e);
                series.push(SerieSector { tk: tk.to_string(), nombre: nombre(tk).into(), px: px_json(&col) });
            }
        }
    }
    if sectores.is_empty() {
        bail!("ningún sector tiene historia suficiente ({omitidos:?})");
    }
    sectores.sort_by(|a, b| if a.ret20 != b.ret20 { b.ret20.total_cmp(&a.ret20) } else { a.tk.cmp(&b.tk) });
    Ok(Tendencia { ultima: fechas[ult].clone(), referencia: fechas[r].clone(), fechas, series, sectores, omitidos, bench: bench_ref })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone, Weekday};

    /// `n` días hábiles terminando el 2026-12-18, con un precio que crece `drift` por día.
    fn serie(n: usize, base: f64, drift: f64) -> Serie {
        let mut days = Vec::new();
        let mut d = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        while days.len() < n {
            if !matches!(d.weekday(), Weekday::Sat | Weekday::Sun) {
                days.push(d);
            }
            d -= Duration::days(1);
        }
        days.reverse();
        days.iter().enumerate().map(|(i, d)| (d.format("%Y-%m-%d").to_string(), base * (1.0 + drift).powi(i as i32))).collect()
    }

    fn datos(n: usize) -> BTreeMap<String, Serie> {
        let mut m = BTreeMap::new();
        m.insert("SPY".to_string(), serie(n, 100.0, 0.0005));
        for (i, tk) in TICKERS.iter().enumerate() {
            m.insert(tk.to_string(), serie(n, 50.0, 0.0001 * (i as f64 + 1.0)));
        }
        m
    }

    fn hoy() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 18, 12, 0, 0).unwrap()
    }

    fn conf() -> config::Sector {
        Config::default().sector
    }

    #[test]
    fn trend_orders_sectors_by_20_day_return_and_flags_the_benchmark() {
        let p = calcular(&conf(), &datos(400), hoy()).unwrap();
        let t = &p.tendencia;
        assert_eq!(t.ultima, "2026-12-18");
        assert_eq!(t.sectores[0].tk, "XLY");
        assert!(t.sectores.windows(2).all(|w| w[0].ret20 >= w[1].ret20));
        assert!(t.omitidos.is_empty() && t.bench.is_some());
        assert!(t.sectores.iter().all(|s| s.en_tendencia));
        assert_eq!(t.series.len(), 11);
        assert_eq!(t.series[0].px.len(), t.fechas.len());
    }

    #[test]
    fn signal_keeps_the_position_when_the_ranking_is_stable() {
        let p = calcular(&conf(), &datos(400), hoy()).unwrap();
        let s = &p.senal;
        assert_eq!(s.cierre, "2026-11");
        assert_eq!(s.actual, s.nueva);
        assert!(!s.rotar);
        assert_eq!(s.revision, "2027-01-01");
        assert_eq!(s.revision_mes, "diciembre de 2026");
        assert_eq!(s.ranking.len(), 5);
        assert_eq!(s.estrategia, "retorno de 12 meses");
    }

    #[test]
    fn short_history_is_an_error_and_young_etfs_are_skipped() {
        assert!(calcular(&conf(), &datos(30), hoy()).is_err());
        let mut d = datos(400);
        d.insert("XLC".into(), serie(40, 50.0, 0.001));
        let p = calcular(&conf(), &d, hoy()).unwrap();
        assert_eq!(p.tendencia.omitidos, ["XLC"]);
        assert_eq!(p.tendencia.sectores.len(), 10);
    }

    #[test]
    fn monthly_prices_drop_the_current_month_and_use_the_last_day() {
        let m = mensuales(&Serie::from([("2026-10-30".into(), 1.0), ("2026-10-31".into(), 2.0), ("2026-11-02".into(), 3.0), ("2026-12-10".into(), 4.0)]), hoy());
        assert_eq!(m, Serie::from([("2026-10".into(), 2.0), ("2026-11".into(), 3.0)]));
    }

    #[test]
    fn json_omits_empty_optional_fields_and_flattens_the_trend() {
        let p = calcular(&conf(), &datos(400), hoy()).unwrap();
        let v: serde_json::Value = serde_json::to_value(&p).unwrap();
        assert!(v.get("omitidos").is_none());
        assert!(v.get("ultima").is_some() && v.get("senal").is_some() && v.get("generado").is_some());
        assert_eq!(v["generado"], "2026-12-18 12:00");
    }

    use crate::config::Config;
}
