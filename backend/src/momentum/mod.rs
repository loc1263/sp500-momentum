// Momentum residual del S&P 500: señal 12-2 sobre los residuos de una regresión de 36 meses contra factores, selección del quintil
// superior y ponderación por inverso de la volatilidad con topes por acción y por sector. Calcula la cartera de hoy; no simula el pasado.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

pub mod diaria;
mod historial;
mod meses;
mod ols;
mod pesos;
mod senal;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use rohoo::{parallel_map, Client};
use serde::{Deserialize, Serialize};

use crate::config::{self, Config};
use crate::panel::{self, Empresa};
use crate::pricecache::{Cache, GetError};
use crate::{console, dateutil, db, errs, jsonio};
use meses::{fines_de_mes, precio_hasta, retornos, Serie};
use senal::{Factores, Ventanas};

/// Cierres de la cartera anterior que se muestran en el seguimiento.
const SEGUIMIENTO_MAX: usize = 12;
const DIAS_ANIO: f64 = 252.0;
const SIN_SECTOR: &str = "Sin sector";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Posicion {
    pub rango: usize,
    pub ticker: String,
    pub nombre: String,
    pub sector: String,
    /// Retorno acumulado de los residuos de la formación.
    pub senal: f64,
    /// La señal en unidades de riesgo residual (estadístico t).
    pub ajustada: f64,
    /// Retorno de la misma ventana sin ajustar por factores.
    pub bruto: f64,
    pub vol_anual: f64,
    pub peso: f64,
    pub precio: f64,
}

/// Parámetros de la señal, comunes a todas las carteras.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Parametros {
    pub formacion: i64,
    pub salto: i64,
    pub regresion: i64,
    pub ajustada_por_riesgo: bool,
    pub vol_dias: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Universo {
    pub indice: usize,
    pub con_precios: usize,
    pub con_senal: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Cambios {
    pub entran: Vec<String>,
    pub salen: Vec<String>,
    pub mantienen: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PesoSector {
    pub sector: String,
    pub peso: f64,
    pub acciones: usize,
}

/// Una cartera anterior valorada hasta hoy (o hasta el rebalanceo siguiente): rendimiento de lo que se habría tenido.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Seguimiento {
    pub fecha_senal: String,
    pub entrada: String,
    pub hasta: String,
    pub dias: i64,
    pub cerrada: bool,
    pub acciones: usize,
    pub rendimiento: f64,
    pub rendimiento_spy: f64,
    /// Parte del peso de esa cartera que tenía precio en las dos fechas.
    pub cobertura: f64,
}

/// Una cartera: las mejores acciones por señal con sus pesos y topes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cartera {
    pub acciones: usize,
    pub tope_accion: f64,
    pub tope_sector: f64,
    /// Acciones por sector que admite la selección: `floor(acciones · tope_sector)`.
    pub cupo_sector: usize,
    pub previa: Option<String>,
    pub cambios: Option<Cambios>,
    pub posiciones: Vec<Posicion>,
    pub sectores: Vec<PesoSector>,
    pub caja: f64,
    pub seguimiento: Vec<Seguimiento>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Payload {
    pub generado: String,
    pub fecha_senal: String,
    pub fecha_operacion: String,
    pub proxima_senal: String,
    pub parametros: Parametros,
    pub universo: Universo,
    pub carteras: Vec<Cartera>,
    /// Seguimiento en el tiempo de una de las carteras (lo agrega `run`; `calcular` no toca el estado guardado).
    #[serde(default)]
    pub diaria: Option<diaria::Diaria>,
}

/// Cartera guardada de una corrida anterior: fecha de la señal y (ticker, peso).
#[derive(Debug, Clone)]
pub struct Previa {
    pub fecha: String,
    pub pesos: Vec<(String, f64)>,
}

pub struct Entrada<'a> {
    pub empresas: &'a [Empresa],
    pub series: &'a BTreeMap<String, Serie>,
    pub hoy: NaiveDate,
    /// Carteras guardadas de cada tamaño (por cantidad de acciones), de la más antigua a la más reciente.
    pub previas: &'a BTreeMap<i64, Vec<Previa>>,
}

fn dia_siguiente_habil(d: NaiveDate) -> NaiveDate {
    let mut x = d + Duration::days(1);
    while matches!(x.weekday(), Weekday::Sat | Weekday::Sun) {
        x += Duration::days(1);
    }
    x
}

fn ultimo_dia_habil_del_mes(d: NaiveDate) -> NaiveDate {
    let mut x = dateutil::add_months(NaiveDate::from_ymd_opt(d.year(), d.month(), 1).expect("mes"), 1) - Duration::days(1);
    while matches!(x.weekday(), Weekday::Sat | Weekday::Sun) {
        x -= Duration::days(1);
    }
    x
}

/// Primer día con datos del benchmark después de `fecha`; si no hay, el siguiente día hábil.
fn operacion(spy: &Serie, fecha: &str) -> String {
    spy.range::<str, _>((std::ops::Bound::Excluded(fecha), std::ops::Bound::Unbounded)).next().map(|(d, _)| d.clone()).unwrap_or_else(|| {
        dateutil::parse(fecha).map(|d| dateutil::day(dia_siguiente_habil(d))).unwrap_or_default()
    })
}

/// Precios diarios hasta `fecha` (los últimos `n`), solo si el último es de esa semana.
fn cierres_hasta(s: &Serie, fecha: &str, n: usize) -> Vec<f64> {
    let mut v: Vec<f64> = s.range(..=fecha.to_string()).rev().take(n).map(|(_, p)| *p).collect();
    v.reverse();
    match precio_hasta(s, fecha) {
        Some(_) => v,
        None => vec![],
    }
}

/// Acciones que puede aportar un sector sin pasar del tope: con pesos parejos, `n · tope` (al menos una).
fn cupo_por_sector(n: usize, tope_sector: f64) -> usize {
    ((n as f64 * tope_sector + 1e-9).floor() as usize).max(1)
}

/// Recorre el ranking y toma las `n` primeras, saltando las de un sector que ya llegó a su cupo.
fn seleccionar<T>(ranking: &[T], n: usize, cupo: usize, sector: impl Fn(&T) -> &str) -> Vec<&T> {
    let mut por_sector: BTreeMap<&str, usize> = BTreeMap::new();
    let mut out = Vec::with_capacity(n);
    for x in ranking {
        let cuenta = por_sector.entry(sector(x)).or_default();
        if *cuenta < cupo {
            *cuenta += 1;
            out.push(x);
            if out.len() == n {
                break;
            }
        }
    }
    out
}

fn nombre_sector(e: &Empresa) -> String {
    if e.sector.is_empty() { SIN_SECTOR.to_string() } else { e.sector.clone() }
}

struct Cand<'a> {
    emp: &'a Empresa,
    sector: String,
    s: senal::Senal,
    vol: f64,
    precio: f64,
}

/// Arma una cartera con los candidatos ya ordenados por señal.
fn armar(p: &config::Portfolio, cands: &[Cand], previas: &[Previa], fecha: &str, spy: &Serie, series: &BTreeMap<String, Serie>) -> Cartera {
    let n = (p.top_n as usize).clamp(1, cands.len());
    let cupo = cupo_por_sector(n, p.max_sector_weight);
    let elegidas = seleccionar(cands, n, cupo, |x| x.sector.as_str());
    let vol: Vec<f64> = elegidas.iter().map(|x| x.vol).collect();
    let sectores: Vec<String> = elegidas.iter().map(|x| x.sector.clone()).collect();
    let (w, caja) = pesos::pesos(&vol, &sectores, p.max_weight, p.max_sector_weight);
    let posiciones: Vec<Posicion> = elegidas
        .iter()
        .zip(&w)
        .enumerate()
        .map(|(i, (x, w))| Posicion {
            rango: i + 1,
            ticker: x.emp.simbolo.clone(),
            nombre: x.emp.nombre.clone(),
            sector: x.sector.clone(),
            senal: x.s.residual,
            ajustada: x.s.ajustada,
            bruto: x.s.bruto,
            vol_anual: x.vol * DIAS_ANIO.sqrt(),
            peso: *w,
            precio: x.precio,
        })
        .collect();

    let mut por_sector: BTreeMap<&str, (f64, usize)> = BTreeMap::new();
    for p in &posiciones {
        let e = por_sector.entry(p.sector.as_str()).or_default();
        e.0 += p.peso;
        e.1 += 1;
    }
    let mut sectores_peso: Vec<PesoSector> = por_sector.into_iter().map(|(s, (p, n))| PesoSector { sector: s.into(), peso: p, acciones: n }).collect();
    sectores_peso.sort_by(|a, b| b.peso.total_cmp(&a.peso).then_with(|| a.sector.cmp(&b.sector)));

    let anteriores: Vec<&Previa> = previas.iter().filter(|p| p.fecha.as_str() < fecha).collect();
    let previa = anteriores.last();
    let cambios = previa.map(|p| {
        let antes: BTreeSet<&str> = p.pesos.iter().map(|(t, _)| t.as_str()).collect();
        let ahora: BTreeSet<&str> = posiciones.iter().map(|p| p.ticker.as_str()).collect();
        let lista = |it: Vec<&&str>| it.into_iter().map(|s| s.to_string()).collect();
        Cambios {
            entran: lista(ahora.difference(&antes).collect()),
            salen: lista(antes.difference(&ahora).collect()),
            mantienen: lista(ahora.intersection(&antes).collect()),
        }
    });
    Cartera {
        acciones: posiciones.len(),
        tope_accion: p.max_weight,
        tope_sector: p.max_sector_weight,
        cupo_sector: cupo,
        previa: previa.map(|p| p.fecha.clone()),
        cambios,
        seguimiento: seguimiento(&anteriores, spy, series),
        posiciones,
        sectores: sectores_peso,
        caja,
    }
}

/// Cálculo completo a partir de las series ya descargadas: una señal y una cartera por cada `[[momentum.portfolios]]`.
pub fn calcular(c: &config::Momentum, e: &Entrada) -> Result<Payload> {
    let spy = e.series.get(senal::MERCADO).ok_or_else(|| errs::MOM_SIN_FACTORES.error("sin precios de SPY"))?;
    let hasta_mes = format!("{:04}-{:02}", e.hoy.year(), e.hoy.month());
    let fines = fines_de_mes(spy.keys().map(String::as_str), &hasta_mes);
    let v = Ventanas { formacion: c.formation_months as usize, salto: c.skip_months as usize, regresion: c.regression_months as usize };
    if fines.len() < v.regresion + 2 {
        return Err(errs::MOM_HISTORIA_CORTA.error(format!("hay {} cierres de mes y se necesitan {}", fines.len(), v.regresion + 2)));
    }
    let proxy = |t: &str| e.series.get(t).cloned();
    let f: Factores = senal::factores(&fines, &proxy).ok_or_else(|| errs::MOM_SIN_FACTORES.error(format!("faltan precios de {}", senal::PROXIES.join(", "))))?;
    let fecha = fines.last().cloned().unwrap_or_default();

    let (mut con_precios, mut cands) = (0usize, Vec::new());
    for emp in e.empresas {
        let Some(serie) = e.series.get(&panel::simbolo_yahoo(&emp.simbolo)) else { continue };
        con_precios += 1;
        let ret = retornos(serie, &fines);
        let (Some(s), Some(vol), Some(precio)) =
            (senal::senal(&ret, &f, v), pesos::volatilidad(&cierres_hasta(serie, &fecha, c.vol_days as usize + 1), c.vol_days as usize), precio_hasta(serie, &fecha))
        else {
            continue;
        };
        cands.push(Cand { emp, sector: nombre_sector(emp), s, vol, precio });
    }
    let total = e.empresas.len();
    if (cands.len() as f64) < c.min_coverage * total as f64 {
        return Err(errs::MOM_POCOS.error(format!("solo {} de {total} acciones tienen señal (mínimo {:.0}%)", cands.len(), c.min_coverage * 100.0)));
    }
    let sin_sector = cands.iter().filter(|x| x.sector == SIN_SECTOR).count();
    if sin_sector > 0 {
        log::warn!("{}", errs::MOM_SIN_SECTOR.msg(format!("{sin_sector} acciones")));
    }
    let clave = |x: &Cand| if c.risk_adjusted { x.s.ajustada } else { x.s.residual };
    cands.sort_by(|a, b| clave(b).total_cmp(&clave(a)).then_with(|| a.emp.simbolo.cmp(&b.emp.simbolo)));

    let sin = Vec::new();
    let carteras = c.portfolios.iter().map(|p| armar(p, &cands, e.previas.get(&p.top_n).unwrap_or(&sin), &fecha, spy, e.series)).collect();
    Ok(Payload {
        generado: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
        fecha_operacion: operacion(spy, &fecha),
        proxima_senal: dateutil::day(ultimo_dia_habil_del_mes(e.hoy)),
        parametros: Parametros { formacion: c.formation_months, salto: c.skip_months, regresion: c.regression_months, ajustada_por_riesgo: c.risk_adjusted, vol_dias: c.vol_days },
        universo: Universo { indice: total, con_precios, con_senal: cands.len() },
        fecha_senal: fecha,
        carteras,
        diaria: None,
    })
}

/// Rendimiento de cada cartera anterior desde el cierre siguiente a su señal hasta el de la siguiente (o hasta el último dato).
fn seguimiento(previas: &[&Previa], spy: &Serie, series: &BTreeMap<String, Serie>) -> Vec<Seguimiento> {
    let ultimo = spy.keys().next_back().cloned().unwrap_or_default();
    let mut out = Vec::new();
    for (i, p) in previas.iter().enumerate() {
        let entrada = operacion(spy, &p.fecha);
        let (hasta, cerrada) = match previas.get(i + 1) {
            Some(sig) => (operacion(spy, &sig.fecha), true),
            None => (ultimo.clone(), false),
        };
        let (Some(a), Some(b)) = (dateutil::parse(&entrada), dateutil::parse(&hasta)) else { continue };
        if b <= a {
            continue;
        }
        let total: f64 = p.pesos.iter().map(|(_, w)| w).sum();
        let (mut cubierto, mut r, mut n) = (0.0, 0.0, 0usize);
        for (t, w) in &p.pesos {
            let Some(s) = series.get(t) else { continue };
            if let (Some(p0), Some(p1)) = (precio_hasta(s, &entrada), precio_hasta(s, &hasta)) {
                cubierto += w;
                r += w * (p1 / p0 - 1.0);
                n += 1;
            }
        }
        let Some(spy_r) = precio_hasta(spy, &entrada).zip(precio_hasta(spy, &hasta)).map(|(p0, p1)| p1 / p0 - 1.0) else { continue };
        if cubierto <= 0.0 || total <= 0.0 {
            continue;
        }
        out.push(Seguimiento {
            fecha_senal: p.fecha.clone(),
            entrada,
            hasta,
            dias: dateutil::days_between(a, b),
            cerrada,
            acciones: n,
            rendimiento: r / cubierto,
            rendimiento_spy: spy_r,
            cobertura: cubierto / total,
        });
    }
    out.reverse();
    out.truncate(SEGUIMIENTO_MAX);
    out
}

async fn descargar(cfg: &Config, y: Client, tickers: Vec<String>) -> BTreeMap<String, Serie> {
    let pc = Cache::new(cfg, y);
    let years = cfg.momentum.years;
    log::info!("Momentum: bajando {years} años de precios diarios de {} instrumentos...", tickers.len());
    let res = parallel_map(tickers.clone(), cfg.data.shares_workers as usize, |tk| {
        let pc = &pc;
        async move {
            let ch = pc.get(&tk, years).await?;
            Ok::<Serie, GetError>(ch.dates.iter().cloned().zip(ch.adj.iter().copied()).collect())
        }
    })
    .await;
    pc.log_summary("Momentum");
    let mut out = BTreeMap::new();
    let mut sin_datos = Vec::new();
    for (tk, r) in tickers.into_iter().zip(res) {
        match r {
            Ok(s) if !s.is_empty() => {
                out.insert(tk, s);
            }
            other => {
                log::debug!("Momentum: sin precios de {tk}: {}", other.err().map_or("sin datos".into(), |e| e.to_string()));
                sin_datos.push(tk);
            }
        }
    }
    if !sin_datos.is_empty() {
        log::warn!("Momentum: {} instrumentos sin precios: {}", sin_datos.len(), sin_datos.join(", "));
    }
    out
}

pub async fn run(cfg: &Config, y: Client) -> Result<Payload> {
    let mut d = db::open(Path::new(&cfg.data.db_path))?;
    let empresas = panel::empresas(cfg, &panel::Opciones::default()).await?;
    let previas = historial::previas(&d)?;
    let ruta = Path::new(&cfg.momentum.tracking.file);
    let mut estado = diaria::cargar(ruta)?;
    let mut tickers: BTreeSet<String> = empresas.iter().map(|e| panel::simbolo_yahoo(&e.simbolo)).collect();
    tickers.extend(senal::PROXIES.iter().map(|s| s.to_string()));
    tickers.extend(previas.values().flatten().flat_map(|p| p.pesos.iter().map(|(t, _)| t.clone())));
    tickers.extend(diaria::tickers(&estado));
    let series = descargar(cfg, y, tickers.into_iter().collect()).await;
    let hoy = dateutil::today();
    let mut p = calcular(&cfg.momentum, &Entrada { empresas: &empresas, series: &series, hoy, previas: &previas })?;
    let t = &cfg.momentum.tracking;
    let spy = series.get(senal::MERCADO).ok_or_else(|| errs::MOM_SIN_FACTORES.error("sin precios de SPY"))?;
    let cambios = match (spy.keys().next_back(), p.carteras.iter().find(|c| c.acciones as i64 == t.portfolio)) {
        (Some(fecha), Some(c)) => diaria::actualizar(&mut estado, fecha, &c.posiciones, &series, t),
        _ => vec![],
    };
    diaria::guardar(ruta, &estado)?;
    p.diaria = diaria::vista(&estado, &series, spy, t);
    historial::guardar(&mut d, &chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(), &p)?;
    jsonio::write_atomic(Path::new(&cfg.momentum.output), &serde_json::to_string(&p)?)?;
    let tamanos: Vec<String> = p.carteras.iter().map(|c| c.acciones.to_string()).collect();
    log::info!("Momentum: carteras de {} acciones al cierre del {}", tamanos.join(" y "), p.fecha_senal);
    log::info!("Momentum: {} de {} con señal; JSON en {}", p.universo.con_senal, p.universo.indice, cfg.momentum.output);
    console::momentum(&p, &cambios);
    Ok(p)
}

#[cfg(test)]
mod tests;
