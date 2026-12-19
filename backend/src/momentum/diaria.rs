// Carteras de seguimiento del momentum: cada vez que la cartera de N acciones cambia nace una cartera seguida, armada ese día, y desde
// entonces solo cambia por reglas. A diario sale toda acción que cae el stop desde su entrada; cada `review_days` días salen las que están
// bajo su media móvil con rendimiento negativo. Las vacantes se llenan con las acciones de la cartera de ese día que no se tienen. Las
// carteras seguidas no se cierran y se miden por separado. Pesos iguales por ranura, sin costos.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-19

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;
use chrono::Duration;
use serde::{Deserialize, Serialize};

use super::meses::{precio_hasta, Serie};
use super::Posicion;
use crate::config::Tracking;
use crate::{dateutil, jsonio, panel};

const VERSION: i64 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motivo {
    Stop,
    Revision,
}

/// Una posición: una acción comprada en una ranura de la cartera y, si ya salió, cuándo y por qué.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tenencia {
    pub ticker: String,
    pub nombre: String,
    pub sector: String,
    pub ranura: usize,
    pub entrada: String,
    pub precio_entrada: f64,
    pub salida: Option<String>,
    pub precio_salida: Option<f64>,
    pub motivo: Option<Motivo>,
}

impl Tenencia {
    fn abierta(&self) -> bool {
        self.salida.is_none()
    }
}

/// Una cartera seguida: nace el día en que la cartera de N acciones cambia y conserva todas sus posiciones, abiertas y cerradas.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Seguida {
    /// La fecha de inicio, que la identifica.
    pub id: String,
    pub inicio: String,
    pub ultima: String,
    pub proxima_revision: String,
    /// Tickers de la cartera de N acciones con que se armó, en orden de ranking.
    pub apertura: Vec<String>,
    /// Acciones que salieron por el stop desde la última revisión: no vuelven a entrar hasta la siguiente.
    pub bloqueadas: Vec<String>,
    pub tenencias: Vec<Tenencia>,
}

/// Lo que se guarda entre corridas: las carteras seguidas, de la más antigua a la más reciente.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Estado {
    pub version: i64,
    pub carteras: Vec<Seguida>,
}

/// Qué hizo una actualización, para el log.
#[derive(Debug, Clone, Default)]
pub struct Cambio {
    pub primera: bool,
    pub revisada: bool,
    pub entran: Vec<String>,
    pub salen_stop: Vec<String>,
    pub salen_revision: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Abierta {
    pub ticker: String,
    pub nombre: String,
    pub sector: String,
    pub entrada: String,
    pub dias: i64,
    pub precio_entrada: f64,
    pub precio: f64,
    pub rendimiento: f64,
    /// Distancia del precio a su media móvil (positiva si está sobre ella).
    pub dist_sma: Option<f64>,
    pub peso: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cerrada {
    pub ticker: String,
    pub nombre: String,
    pub sector: String,
    pub entrada: String,
    pub salida: String,
    pub dias: i64,
    pub precio_entrada: f64,
    pub precio_salida: f64,
    pub rendimiento: f64,
    pub motivo: Motivo,
}

/// Valor de la cartera y del SPY en base 100 el día de inicio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Punto {
    pub fecha: String,
    pub cartera: f64,
    pub spy: f64,
}

/// Una cartera seguida tal como la muestra el sitio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VistaCartera {
    pub id: String,
    pub inicio: String,
    pub ultima: String,
    pub proxima_revision: String,
    pub dias: i64,
    pub rendimiento: f64,
    pub rendimiento_spy: f64,
    /// Parte del valor que está en caja por ranuras sin acción.
    pub caja: f64,
    pub apertura: Vec<String>,
    pub abiertas: Vec<Abierta>,
    pub cerradas: Vec<Cerrada>,
    pub curva: Vec<Punto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Diaria {
    pub acciones: usize,
    pub revision_dias: i64,
    pub stop_loss: f64,
    pub sma_dias: i64,
    pub ultima: String,
    /// De la más reciente a la más antigua.
    pub carteras: Vec<VistaCartera>,
}

pub fn cargar(path: &Path) -> Result<Estado> {
    match jsonio::read_opt(path)? {
        Some(s) => Ok(serde_json::from_str(&s)?),
        None => Ok(Estado::default()),
    }
}

pub fn guardar(path: &Path, e: &Estado) -> Result<()> {
    jsonio::write_atomic(path, &serde_json::to_string_pretty(e)?)
}

/// Tickers de las posiciones, como los pide Yahoo, para bajar sus precios aunque ya no estén en el índice.
pub fn tickers(e: &Estado) -> Vec<String> {
    e.carteras.iter().flat_map(|s| s.tenencias.iter().map(|t| &t.ticker).chain(&s.apertura)).map(|t| panel::simbolo_yahoo(t)).collect()
}

fn serie<'a>(series: &'a BTreeMap<String, Serie>, ticker: &str) -> Option<&'a Serie> {
    series.get(&panel::simbolo_yahoo(ticker))
}

/// Rendimiento desde la entrada con los precios ajustados de hoy, así incluye dividendos como el del SPY.
fn rendimiento(s: &Serie, t: &Tenencia, fecha: &str) -> Option<f64> {
    Some(precio_hasta(s, fecha)? / precio_hasta(s, &t.entrada)? - 1.0)
}

fn media(s: &Serie, fecha: &str, n: usize) -> Option<f64> {
    precio_hasta(s, fecha)?;
    let v: Vec<f64> = s.range(..=fecha.to_string()).rev().take(n).map(|(_, p)| *p).collect();
    (v.len() == n).then(|| v.iter().sum::<f64>() / n as f64)
}

fn cerrar(t: &mut Tenencia, fecha: &str, precio: f64, motivo: Motivo) {
    t.salida = Some(fecha.to_string());
    t.precio_salida = Some(precio);
    t.motivo = Some(motivo);
}

/// Aplica un día a una cartera: la nueva solo se arma; las demás aplican el stop, la revisión si toca y llenan las vacantes.
fn avanzar(e: &mut Seguida, fecha: &str, hoy: chrono::NaiveDate, nueva: bool, top: &[Posicion], series: &BTreeMap<String, Serie>, c: &Tracking) -> Cambio {
    let mut cambio = Cambio { primera: nueva, ..Default::default() };
    e.ultima = fecha.to_string();

    if !cambio.primera {
        for t in e.tenencias.iter_mut().filter(|t| t.abierta()) {
            let Some(s) = serie(series, &t.ticker) else { continue };
            let (Some(r), Some(p)) = (rendimiento(s, t, fecha), precio_hasta(s, fecha)) else { continue };
            if r <= -c.stop_loss {
                cerrar(t, fecha, p, Motivo::Stop);
                cambio.salen_stop.push(t.ticker.clone());
                e.bloqueadas.push(t.ticker.clone());
            }
        }
        if fecha >= e.proxima_revision.as_str() {
            cambio.revisada = true;
            for t in e.tenencias.iter_mut().filter(|t| t.abierta()) {
                let Some(s) = serie(series, &t.ticker) else { continue };
                let (Some(r), Some(p), Some(m)) = (rendimiento(s, t, fecha), precio_hasta(s, fecha), media(s, fecha, c.sma_days as usize)) else { continue };
                if p < m && r < 0.0 {
                    cerrar(t, fecha, p, Motivo::Revision);
                    cambio.salen_revision.push(t.ticker.clone());
                }
            }
            let mut proxima = dateutil::parse(&e.proxima_revision).unwrap_or(hoy);
            while proxima <= hoy {
                proxima += Duration::days(c.review_days);
            }
            e.proxima_revision = dateutil::day(proxima);
        }
    }

    let n = c.portfolio as usize;
    let tenidas: BTreeSet<&str> = e.tenencias.iter().filter(|t| t.abierta()).map(|t| t.ticker.as_str()).collect();
    let vendidas: BTreeSet<&str> = e.tenencias.iter().filter(|t| t.salida.as_deref() == Some(fecha)).map(|t| t.ticker.as_str()).collect();
    let ocupadas: BTreeSet<usize> = e.tenencias.iter().filter(|t| t.abierta()).map(|t| t.ranura).collect();
    let libres = (0..n).filter(|r| !ocupadas.contains(r));
    let candidatas: Vec<(&Posicion, f64)> = top
        .iter()
        .filter(|p| !tenidas.contains(p.ticker.as_str()) && !vendidas.contains(p.ticker.as_str()) && !e.bloqueadas.contains(&p.ticker))
        .filter_map(|p| Some((p, precio_hasta(serie(series, &p.ticker)?, fecha)?)))
        .collect();
    let nuevas: Vec<Tenencia> = libres
        .zip(candidatas)
        .map(|(ranura, (p, precio))| Tenencia {
            ticker: p.ticker.clone(),
            nombre: p.nombre.clone(),
            sector: p.sector.clone(),
            ranura,
            entrada: fecha.to_string(),
            precio_entrada: precio,
            salida: None,
            precio_salida: None,
            motivo: None,
        })
        .collect();
    cambio.entran = nuevas.iter().map(|t| t.ticker.clone()).collect();
    e.tenencias.extend(nuevas);
    if cambio.revisada {
        e.bloqueadas.clear();
    }
    cambio
}

/// Aplica un día a todas las carteras seguidas y abre una nueva si la cartera de N acciones de hoy es otra que con la que partió la
/// última. Devuelve lo que cambió en cada una, con su id.
pub fn actualizar(e: &mut Estado, fecha: &str, top: &[Posicion], series: &BTreeMap<String, Serie>, c: &Tracking) -> Vec<(String, Cambio)> {
    let Some(hoy) = dateutil::parse(fecha) else { return vec![] };
    e.version = VERSION;
    let mut out = Vec::new();
    for s in e.carteras.iter_mut().filter(|s| fecha >= s.ultima.as_str()) {
        out.push((s.id.clone(), avanzar(s, fecha, hoy, false, top, series, c)));
    }
    let apertura: Vec<String> = top.iter().take(c.portfolio as usize).map(|p| p.ticker.clone()).collect();
    let hoy_set: BTreeSet<&str> = apertura.iter().map(String::as_str).collect();
    let cambia = e.carteras.last().is_none_or(|s| fecha >= s.ultima.as_str() && s.apertura.iter().map(String::as_str).collect::<BTreeSet<_>>() != hoy_set);
    if cambia && !apertura.is_empty() {
        let mut s = Seguida { id: fecha.to_string(), inicio: fecha.to_string(), apertura, proxima_revision: dateutil::day(hoy + Duration::days(c.review_days)), ..Default::default() };
        let cambio = avanzar(&mut s, fecha, hoy, true, top, series, c);
        out.push((s.id.clone(), cambio));
        e.carteras.push(s);
    }
    out
}

/// Valor de una ranura (parte de 1/n) el día `d`: lo que rindieron sus posiciones una tras otra; sin acción queda en caja.
fn valor_ranura(e: &Seguida, ranura: usize, n: usize, series: &BTreeMap<String, Serie>, d: &str) -> (f64, bool) {
    let (mut v, mut invertida) = (1.0 / n as f64, false);
    for t in e.tenencias.iter().filter(|t| t.ranura == ranura && t.entrada.as_str() <= d) {
        let s = serie(series, &t.ticker);
        let p0 = s.and_then(|s| precio_hasta(s, &t.entrada)).unwrap_or(t.precio_entrada);
        let cerrada = t.salida.as_deref().filter(|x| *x <= d);
        invertida = cerrada.is_none();
        let p1 = match (cerrada, s) {
            (Some(x), Some(s)) => precio_hasta(s, x).or(t.precio_salida),
            (Some(_), None) => t.precio_salida,
            (None, Some(s)) => precio_hasta(s, d),
            (None, None) => None,
        };
        v *= p1.map_or(1.0, |p1| p1 / p0);
    }
    (v, invertida)
}

/// Evita un `-0,0 %` por el redondeo de punto flotante el día de inicio.
fn limpio(x: f64) -> f64 {
    if x.abs() < 1e-12 { 0.0 } else { x }
}

/// Una cartera seguida: posiciones abiertas y cerradas y la curva contra el SPY desde su inicio.
fn vista_cartera(e: &Seguida, series: &BTreeMap<String, Serie>, spy: &Serie, c: &Tracking) -> Option<VistaCartera> {
    let n = c.portfolio as usize;
    let valor = |d: &str| -> f64 { (0..n).map(|r| valor_ranura(e, r, n, series, d).0).sum() };
    let spy0 = precio_hasta(spy, &e.inicio)?;
    let curva: Vec<Punto> = spy
        .range(e.inicio.clone()..=e.ultima.clone())
        .filter(|(_, p)| p.is_finite())
        .map(|(d, p)| Punto { fecha: d.clone(), cartera: valor(d) * 100.0, spy: p / spy0 * 100.0 })
        .collect();
    let total = valor(&e.ultima);
    let spy1 = precio_hasta(spy, &e.ultima)?;
    let (ini, fin) = (dateutil::parse(&e.inicio)?, dateutil::parse(&e.ultima)?);
    let dias_desde = |d: &str| dateutil::parse(d).map_or(0, |x| dateutil::days_between(x, fin));

    let mut caja = 0.0;
    let mut abiertas = Vec::new();
    for r in 0..n {
        let (v, invertida) = valor_ranura(e, r, n, series, &e.ultima);
        let Some(t) = e.tenencias.iter().rev().find(|t| t.ranura == r && t.abierta()).filter(|_| invertida) else {
            caja += v;
            continue;
        };
        let s = serie(series, &t.ticker);
        let precio = s.and_then(|s| precio_hasta(s, &e.ultima)).unwrap_or(t.precio_entrada);
        abiertas.push(Abierta {
            ticker: t.ticker.clone(),
            nombre: t.nombre.clone(),
            sector: t.sector.clone(),
            entrada: t.entrada.clone(),
            dias: dias_desde(&t.entrada),
            precio_entrada: t.precio_entrada,
            precio,
            rendimiento: s.and_then(|s| rendimiento(s, t, &e.ultima)).unwrap_or(0.0),
            dist_sma: s.and_then(|s| media(s, &e.ultima, c.sma_days as usize)).map(|m| precio / m - 1.0),
            peso: v / total,
        });
    }
    abiertas.sort_by(|a, b| b.peso.total_cmp(&a.peso).then_with(|| a.ticker.cmp(&b.ticker)));

    let mut cerradas: Vec<Cerrada> = e
        .tenencias
        .iter()
        .filter_map(|t| {
            let (salida, precio_salida, motivo) = (t.salida.clone()?, t.precio_salida?, t.motivo?);
            let r = serie(series, &t.ticker).and_then(|s| Some(precio_hasta(s, &salida)? / precio_hasta(s, &t.entrada)? - 1.0)).unwrap_or(precio_salida / t.precio_entrada - 1.0);
            let dias = dateutil::parse(&t.entrada).zip(dateutil::parse(&salida)).map_or(0, |(a, b)| dateutil::days_between(a, b));
            Some(Cerrada { ticker: t.ticker.clone(), nombre: t.nombre.clone(), sector: t.sector.clone(), entrada: t.entrada.clone(), salida, dias, precio_entrada: t.precio_entrada, precio_salida, rendimiento: r, motivo })
        })
        .collect();
    cerradas.sort_by(|a, b| b.salida.cmp(&a.salida).then_with(|| a.ticker.cmp(&b.ticker)));

    Some(VistaCartera {
        id: e.id.clone(),
        inicio: e.inicio.clone(),
        ultima: e.ultima.clone(),
        proxima_revision: e.proxima_revision.clone(),
        dias: dateutil::days_between(ini, fin),
        rendimiento: limpio(total - 1.0),
        rendimiento_spy: limpio(spy1 / spy0 - 1.0),
        caja: caja / total,
        apertura: e.apertura.clone(),
        abiertas,
        cerradas,
        curva,
    })
}

/// Lo que muestra el sitio: todas las carteras seguidas, la más reciente primero.
pub fn vista(e: &Estado, series: &BTreeMap<String, Serie>, spy: &Serie, c: &Tracking) -> Option<Diaria> {
    let mut carteras: Vec<VistaCartera> = e.carteras.iter().filter_map(|s| vista_cartera(s, series, spy, c)).collect();
    carteras.reverse();
    let ultima = carteras.first()?.ultima.clone();
    Some(Diaria { acciones: c.portfolio as usize, revision_dias: c.review_days, stop_loss: c.stop_loss, sma_dias: c.sma_days, ultima, carteras })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracking() -> Tracking {
        Tracking { portfolio: 3, file: "x.json".into(), review_days: 30, stop_loss: 0.20, sma_days: 5 }
    }

    fn pos(t: &str) -> Posicion {
        Posicion { rango: 1, ticker: t.into(), nombre: format!("{t} Inc"), sector: "Tecnología".into(), senal: 0.0, ajustada: 0.0, bruto: 0.0, vol_anual: 0.0, peso: 0.0, precio: 0.0 }
    }

    fn top(ts: &[&str]) -> Vec<Posicion> {
        ts.iter().map(|t| pos(t)).collect()
    }

    /// Serie diaria desde `desde` (calendario, sin saltar fines de semana) con un precio por día.
    fn serie_de(desde: &str, precios: &[f64]) -> Serie {
        let d0 = dateutil::must_parse(desde);
        precios.iter().enumerate().map(|(i, p)| (dateutil::day(d0 + Duration::days(i as i64)), *p)).collect()
    }

    fn mundo(l: &[(&str, &[f64])]) -> BTreeMap<String, Serie> {
        l.iter().map(|(t, p)| (t.to_string(), serie_de("2026-01-01", p))).collect()
    }

    fn dia(i: i64) -> String {
        dateutil::day(dateutil::must_parse("2026-01-01") + Duration::days(i))
    }

    fn abiertas(e: &Seguida) -> Vec<&str> {
        e.tenencias.iter().filter(|t| t.abierta()).map(|t| t.ticker.as_str()).collect()
    }

    #[test]
    fn the_first_day_buys_the_top_in_rank_order_and_the_same_top_adds_nothing() {
        let s = mundo(&[("A", &[10.0; 40]), ("B", &[10.0; 40]), ("C", &[10.0; 40]), ("D", &[10.0; 40])]);
        let (mut e, c) = (Estado::default(), tracking());
        let r = actualizar(&mut e, &dia(0), &top(&["A", "B", "C", "D"]), &s, &c);
        assert!(r[0].1.primera);
        let u = &e.carteras[0];
        assert_eq!((abiertas(u), u.proxima_revision.as_str(), u.apertura.iter().map(String::as_str).collect::<Vec<_>>()), (vec!["A", "B", "C"], "2026-01-31", vec!["A", "B", "C"]));
        let r = actualizar(&mut e, &dia(1), &top(&["A", "B", "C", "D"]), &s, &c);
        assert!(!r[0].1.primera && r[0].1.entran.is_empty() && r.len() == 1);
        assert_eq!((e.carteras.len(), e.carteras[0].tenencias.len()), (1, 3));
    }

    #[test]
    fn a_new_portfolio_opens_only_when_the_top_changes_and_the_old_one_keeps_running() {
        let s = mundo(&[("A", &[10.0; 40]), ("B", &[10.0; 40]), ("C", &[10.0; 40]), ("D", &[10.0; 40])]);
        let (mut e, c) = (Estado::default(), tracking());
        actualizar(&mut e, &dia(0), &top(&["A", "B", "C"]), &s, &c);
        // El mismo conjunto en otro orden no es una cartera nueva.
        actualizar(&mut e, &dia(1), &top(&["C", "A", "B"]), &s, &c);
        assert_eq!(e.carteras.len(), 1);
        let r = actualizar(&mut e, &dia(3), &top(&["A", "B", "D"]), &s, &c);
        assert_eq!((e.carteras.len(), r.len(), r[1].0.as_str(), r[1].1.primera), (2, 2, "2026-01-04", true));
        assert_eq!((e.carteras[1].apertura.iter().map(String::as_str).collect::<Vec<_>>(), abiertas(&e.carteras[1])), (vec!["A", "B", "D"], vec!["A", "B", "D"]));
        // La primera conserva sus acciones y no recibe a D (no tiene vacantes).
        assert_eq!((abiertas(&e.carteras[0]), e.carteras[0].inicio.as_str()), (vec!["A", "B", "C"], "2026-01-01"));
        actualizar(&mut e, &dia(4), &top(&["A", "B", "D"]), &s, &c);
        assert_eq!(e.carteras.len(), 2);
    }

    #[test]
    fn a_stop_loss_sells_at_any_time_and_blocks_the_ticker_until_the_next_review() {
        let mut a = vec![10.0; 40];
        a[5] = 7.9;
        let s = mundo(&[("A", &a), ("B", &[10.0; 40]), ("C", &[10.0; 40]), ("D", &[10.0; 40])]);
        let (mut e, c) = (Estado::default(), tracking());
        actualizar(&mut e, &dia(0), &top(&["A", "B", "C", "D"]), &s, &c);
        let r = actualizar(&mut e, &dia(5), &top(&["A", "B", "C", "D"]), &s, &c);
        assert_eq!((r[0].1.salen_stop.clone(), r[0].1.entran.clone()), (vec!["A".to_string()], vec!["D".to_string()]));
        let vendida = e.carteras[0].tenencias.iter().find(|t| t.ticker == "A").unwrap();
        assert_eq!((vendida.motivo, vendida.ranura), (Some(Motivo::Stop), 0));
        // A sigue en la cartera del día pero no vuelve a entrar; D ocupa su ranura.
        actualizar(&mut e, &dia(6), &top(&["A", "B", "C", "D"]), &s, &c);
        let u = &e.carteras[0];
        assert_eq!(abiertas(u), vec!["B", "C", "D"]);
        assert_eq!(u.tenencias.iter().find(|t| t.ticker == "D").unwrap().ranura, 0);
    }

    #[test]
    fn the_review_sells_only_what_is_below_the_average_with_a_negative_return() {
        // A termina 10 % abajo y bajo su media; B termina 5 % abajo pero sobre su media (viene de un mínimo); C sube.
        let tramo = |fin: &[f64]| {
            let mut v = vec![10.0; 26];
            v.extend_from_slice(fin);
            v.extend([10.0; 10]);
            v
        };
        let (a, b, cc) = (tramo(&[9.5, 9.4, 9.3, 9.2, 9.0]), tramo(&[8.2, 8.3, 8.5, 9.0, 9.5]), tramo(&[11.0; 5]));
        let s = mundo(&[("A", &a), ("B", &b), ("C", &cc), ("D", &[10.0; 41])]);
        let (mut e, c) = (Estado::default(), tracking());
        actualizar(&mut e, &dia(0), &top(&["A", "B", "C"]), &s, &c);
        let antes = actualizar(&mut e, &dia(29), &top(&["C", "D", "A", "B"]), &s, &c);
        assert!(!antes[0].1.revisada && antes[0].1.salen_revision.is_empty());
        let r = actualizar(&mut e, &dia(30), &top(&["C", "D", "A", "B"]), &s, &c);
        assert!(r[0].1.revisada);
        assert_eq!((r[0].1.salen_revision.clone(), r[0].1.entran.clone()), (vec!["A".to_string()], vec!["D".to_string()]));
        assert_eq!((abiertas(&e.carteras[0]), e.carteras[0].proxima_revision.as_str()), (vec!["B", "C", "D"], "2026-03-02"));
    }

    #[test]
    fn without_candidates_the_slot_waits_in_cash_and_is_filled_when_one_appears() {
        let mut a = vec![10.0; 40];
        a[3] = 7.0;
        let s = mundo(&[("A", &a), ("B", &[10.0; 40]), ("C", &[10.0; 40]), ("D", &[10.0; 40])]);
        let (mut e, c) = (Estado::default(), tracking());
        actualizar(&mut e, &dia(0), &top(&["A", "B", "C"]), &s, &c);
        let r = actualizar(&mut e, &dia(3), &top(&["A", "B", "C"]), &s, &c);
        assert_eq!((r[0].1.salen_stop.len(), r[0].1.entran.len(), abiertas(&e.carteras[0]).len()), (1, 0, 2));
        let r = actualizar(&mut e, &dia(4), &top(&["B", "C", "D"]), &s, &c);
        assert_eq!((r[0].1.entran.clone(), abiertas(&e.carteras[0])), (vec!["D".to_string()], vec!["B", "C", "D"]));
    }

    #[test]
    fn an_older_date_changes_nothing_and_a_rerun_of_the_same_day_is_idempotent() {
        let s = mundo(&[("A", &[10.0; 40]), ("B", &[10.0; 40]), ("C", &[10.0; 40])]);
        let (mut e, c) = (Estado::default(), tracking());
        actualizar(&mut e, &dia(5), &top(&["A", "B", "C"]), &s, &c);
        actualizar(&mut e, &dia(5), &top(&["A", "B", "C"]), &s, &c);
        actualizar(&mut e, &dia(2), &top(&["C", "B", "A"]), &s, &c);
        assert_eq!((e.carteras.len(), e.carteras[0].tenencias.len(), e.carteras[0].ultima.as_str()), (1, 3, "2026-01-06"));
    }

    #[test]
    fn the_curve_starts_at_100_and_a_replacement_inherits_the_proceeds_of_the_sold_slot() {
        // A cae 25 % (stop) y D entra con lo que quedó; D luego sube 10 %.
        let mut a = vec![10.0; 40];
        let mut d = vec![20.0; 40];
        for x in a[3..].iter_mut() {
            *x = 7.5;
        }
        for x in d[10..].iter_mut() {
            *x = 22.0;
        }
        let s = mundo(&[("A", &a), ("B", &[10.0; 40]), ("C", &[10.0; 40]), ("D", &d)]);
        let spy = serie_de("2026-01-01", &[100.0; 40]);
        let (mut e, c) = (Estado::default(), tracking());
        for i in 0..12 {
            actualizar(&mut e, &dia(i), &top(&["A", "B", "C", "D"]), &s, &c);
        }
        let d = vista(&e, &s, &spy, &c).unwrap();
        let v = &d.carteras[0];
        assert_eq!((v.curva.first().unwrap().cartera, v.curva.first().unwrap().spy), (100.0, 100.0));
        // 1/3 · 0,75 · 1,10 + 2/3 = 0,94167
        assert!((v.rendimiento - (1.0 / 3.0 * 0.75 * 1.1 + 2.0 / 3.0 - 1.0)).abs() < 1e-9, "{}", v.rendimiento);
        assert_eq!((v.abiertas.len(), v.cerradas.len(), v.caja), (3, 1, 0.0));
        assert_eq!(v.cerradas[0].ticker, "A");
        assert!((v.cerradas[0].rendimiento + 0.25).abs() < 1e-9);
        assert!((v.abiertas.iter().map(|x| x.peso).sum::<f64>() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn the_view_lists_the_newest_portfolio_first_and_measures_each_from_its_own_start() {
        let mut d = vec![10.0; 40];
        for x in d[10..].iter_mut() {
            *x = 12.0;
        }
        let s = mundo(&[("A", &[10.0; 40]), ("B", &[10.0; 40]), ("C", &[10.0; 40]), ("D", &d)]);
        let spy = serie_de("2026-01-01", &[100.0; 40]);
        let (mut e, c) = (Estado::default(), tracking());
        actualizar(&mut e, &dia(0), &top(&["A", "B", "C"]), &s, &c);
        for i in 5..=12 {
            actualizar(&mut e, &dia(i), &top(&["A", "B", "D"]), &s, &c);
        }
        let v = vista(&e, &s, &spy, &c).unwrap();
        assert_eq!(v.carteras.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), vec!["2026-01-06", "2026-01-01"]);
        // La nueva parte con D a 10 y sube 20 % en un tercio; la primera no tiene a D y queda en 0.
        assert!((v.carteras[0].rendimiento - 0.2 / 3.0).abs() < 1e-9 && v.carteras[1].rendimiento.abs() < 1e-9);
        assert_eq!((v.carteras[0].dias, v.carteras[1].dias, v.ultima.as_str()), (7, 12, "2026-01-13"));
    }

    #[test]
    fn the_state_survives_a_round_trip_through_the_file() {
        let s = mundo(&[("A", &[10.0; 10]), ("B", &[10.0; 10]), ("C", &[10.0; 10])]);
        let (mut e, c) = (Estado::default(), tracking());
        actualizar(&mut e, &dia(0), &top(&["A", "B", "C"]), &s, &c);
        let p = std::env::temp_dir().join(format!("topwx_diaria_{}.json", std::process::id()));
        guardar(&p, &e).unwrap();
        let leido = cargar(&p).unwrap();
        std::fs::remove_file(&p).unwrap();
        assert_eq!((leido.carteras.len(), leido.carteras[0].inicio.as_str(), leido.version), (1, "2026-01-01", VERSION));
        assert!(cargar(Path::new("no/existe.json")).unwrap().carteras.is_empty());
    }
}
