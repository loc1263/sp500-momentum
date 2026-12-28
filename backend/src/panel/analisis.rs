// Etapa de análisis: calcula el screening de calidad y valor, el riesgo y retorno, las fichas por empresa y las carteras de los gestores, y
// escribe los JSON que lee `topwx site` en `[panel] output_dir/web`. No descarga nada.
//
// Los datos ausentes o no finitos salen como null (nunca NaN) y los números se redondean como en el proyecto original.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::Instant;

use anyhow::{anyhow, Result};
use chrono::NaiveDate;
use serde::Serialize;

use super::carteras::construir_carteras;
use super::empresas::Empresa;
use super::estadistica::*;
use super::indicadores::{leer_splits, Split, ACCIONES_DILUIDO, ACCIONES_SIN_VERIFICAR};
use super::{leer_csv, Informe, Opciones, FECHA, FILE_CARTERAS, FILE_EMPRESAS, FILE_INDICADORES, FILE_PRECIOS, FILE_REFERENCIAS, FILE_SPLITS, FILE_VALORACION};
use crate::config::{Config, Metric, MetricGroup, Panel, PanelAlerts, PanelRisk, PanelScreening};
use crate::{errs, jsonio, logx};

/// Formato de los JSON; un cambio incompatible exige subirla junto con la vista que los lee.
pub const VERSION_CONTRATO: i64 = 1;

/// Subcarpeta de `[panel] output_dir` con los JSON del sitio.
pub const DIR_WEB: &str = "web";

/// Alertas informativas: no dejan la empresa sin capitalización, así que no se registran como aviso.
const ALERTAS_INFORMATIVAS: [&str; 2] = ["acciones s/verificar", "acciones: promedio diluido"];

fn es_informativa(a: &str) -> bool {
    ALERTAS_INFORMATIVAS.contains(&a)
}

/// Indica si alguna alerta es un valor extremo (y no un aviso de acciones o de precio): esa empresa no debe encabezar un ranking.
pub fn datos_dudosos(alertas: &[String]) -> bool {
    alertas.iter().any(|a| !es_informativa(a) && a != "precio desactualizado")
}

// ---- carga de datos ---------------------------------------------------------------------------------------------------------

/// CSV leído completo, con acceso por nombre de columna.
struct Tabla {
    col: HashMap<String, usize>,
    filas: Vec<csv::StringRecord>,
}

fn leer_tabla(ruta: &Path, etapa: &str) -> Result<Tabla> {
    let mut recs = leer_csv(ruta, etapa)?;
    if recs.is_empty() {
        return Err(anyhow!("{}: vacío", ruta.display()));
    }
    let cab = recs.remove(0);
    Ok(Tabla { col: cab.iter().enumerate().map(|(i, h)| (h.to_string(), i)).collect(), filas: recs })
}

impl Tabla {
    fn texto<'a>(&self, f: &'a csv::StringRecord, c: &str) -> &'a str {
        self.col.get(c).and_then(|i| f.get(*i)).unwrap_or("")
    }

    fn num(&self, f: &csv::StringRecord, c: &str) -> f64 {
        self.texto(f, c).parse().unwrap_or(NAN)
    }

    /// Columnas salvo las de texto y fecha dadas, ordenadas.
    fn columnas_numericas(&self, excluir: &[&str]) -> Vec<String> {
        let mut out: Vec<String> = self.col.keys().filter(|c| !excluir.contains(&c.as_str())).cloned().collect();
        out.sort();
        out
    }
}

struct ValRow {
    fecha_precio: Option<NaiveDate>,
    acciones: String,
    n: HashMap<String, f64>,
}

struct IndRow {
    period_end: NaiveDate,
    fiscal: String,
    n: HashMap<String, f64>,
}

fn fecha_opt(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, FECHA).ok()
}

/// Todas las entradas del análisis. Los precios se alinean a las fechas del conjunto (unión de las sesiones de todos los símbolos); un
/// símbolo sin dato en una fecha queda en NaN, sin rellenar.
struct Datos {
    empresas: Vec<Empresa>,
    val: HashMap<String, ValRow>,
    ind: HashMap<String, Vec<IndRow>>,
    fechas: Vec<NaiveDate>,
    /// Columnas de precios, en orden alfabético.
    simbolos: Vec<String>,
    cierre: HashMap<String, Vec<f64>>,
    ajustado: HashMap<String, Vec<f64>>,
    /// Símbolo de referencia → fecha → Close.
    refs: HashMap<String, HashMap<String, f64>>,
    /// Fechas de las referencias, ascendentes.
    ref_fecha: Vec<String>,
    splits: HashMap<String, Vec<Split>>,
    /// `None` si no se descargaron.
    carteras: Option<Vec<csv::StringRecord>>,
}

fn cargar_datos(cfg: &Config, o: &Opciones) -> Result<Datos> {
    let te = leer_tabla(&o.ruta(cfg, FILE_EMPRESAS), "precios")?;
    let empresas: Vec<Empresa> = te
        .filas
        .iter()
        .map(|f| Empresa { simbolo: te.texto(f, "Symbol").into(), nombre: te.texto(f, "Name").into(), sector: te.texto(f, "Sector").into(), subindustria: te.texto(f, "SubIndustry").into() })
        .collect();

    let tv = leer_tabla(&o.ruta(cfg, FILE_VALORACION), "indicadores")?;
    let cols_val = tv.columnas_numericas(&["Symbol", "PriceDate", "PeriodEnd", "SharesCheck"]);
    let mut val = HashMap::new();
    for f in &tv.filas {
        let mut r = ValRow { fecha_precio: fecha_opt(tv.texto(f, "PriceDate")), acciones: tv.texto(f, "SharesCheck").into(), n: HashMap::new() };
        for c in &cols_val {
            r.n.insert(c.clone(), tv.num(f, c));
        }
        // Rendimiento al accionista: dividendos más recompras; vacío solo si faltan ambos.
        let (div, rec) = (r.n["DividendYield"], r.n["BuybackYield"]);
        r.n.insert("RendimientoAccionista".into(), if es_nan(div) && es_nan(rec) { NAN } else { zero_si_nan(div) + zero_si_nan(rec) });
        val.insert(tv.texto(f, "Symbol").to_string(), r);
    }

    let ti = leer_tabla(&o.ruta(cfg, FILE_INDICADORES), "indicadores")?;
    let cols_ind = ti.columnas_numericas(&["Symbol", "PeriodEnd", "FiscalPeriod"]);
    let mut ind: HashMap<String, Vec<IndRow>> = HashMap::new();
    for f in &ti.filas {
        let mut r = IndRow { period_end: fecha_opt(ti.texto(f, "PeriodEnd")).unwrap_or_default(), fiscal: ti.texto(f, "FiscalPeriod").into(), n: HashMap::new() };
        for c in &cols_ind {
            r.n.insert(c.clone(), ti.num(f, c));
        }
        ind.entry(ti.texto(f, "Symbol").to_string()).or_default().push(r);
    }
    for filas in ind.values_mut() {
        filas.sort_by_key(|r| r.period_end);
        agregar_derivadas(filas, &cfg.panel.screening);
    }

    let mut d = Datos {
        empresas,
        val,
        ind,
        fechas: vec![],
        simbolos: vec![],
        cierre: HashMap::new(),
        ajustado: HashMap::new(),
        refs: HashMap::new(),
        ref_fecha: vec![],
        splits: leer_splits(&o.ruta(cfg, FILE_SPLITS))?,
        // Las carteras son opcionales: sin ellas el sitio omite esa sección.
        carteras: leer_csv(&o.ruta(cfg, FILE_CARTERAS), "carteras").ok(),
    };
    d.cargar_precios(cfg, o)?;
    Ok(d)
}

/// Crecimiento de los últimos 12 meses y estabilidad del margen por símbolo. Un año atrás son 4 trimestres fiscales, y solo vale si las
/// fechas distan cerca de un año.
fn agregar_derivadas(filas: &mut [IndRow], s: &PanelScreening) {
    let bases = [("Crec_Ingresos_TTM", "Revenue_TTM"), ("Crec_UtilidadOp_TTM", "OperatingIncome_TTM"), ("Crec_Utilidad_TTM", "NetIncome_TTM")];
    for i in 0..filas.len() {
        let mismo = i >= 4 && {
            let sep = (filas[i].period_end - filas[i - 4].period_end).num_days();
            (340..=390).contains(&sep)
        };
        for (destino, base) in bases {
            let mut v = NAN;
            if mismo {
                let previo = filas[i - 4].n.get(base).copied().unwrap_or(NAN);
                if previo > 0.0 {
                    v = filas[i].n.get(base).copied().unwrap_or(NAN) / previo - 1.0;
                }
            }
            filas[i].n.insert(destino.into(), v);
        }
    }
    // Desviación estándar del margen trimestral en la ventana configurada (menor = más estable).
    for (destino, utilidad) in [("Estab_MargenOp", "OperatingIncome_Q"), ("Estab_MargenNeto", "NetIncome_Q")] {
        let margen: Vec<f64> = filas
            .iter()
            .map(|f| {
                let ing = f.n.get("Revenue_Q").copied().unwrap_or(NAN);
                if ing > 0.0 {
                    f.n.get(utilidad).copied().unwrap_or(NAN) / ing
                } else {
                    NAN
                }
            })
            .collect();
        for i in 0..filas.len() {
            let ventana = &margen[(i + 1).saturating_sub(s.stability_quarters as usize)..=i];
            let v = if cuenta(ventana) as i64 >= s.min_stability_quarters { desv_muestral(ventana) } else { NAN };
            filas[i].n.insert(destino.into(), v);
        }
    }
}

impl Datos {
    fn cargar_precios(&mut self, cfg: &Config, o: &Opciones) -> Result<()> {
        let tp = leer_tabla(&o.ruta(cfg, FILE_PRECIOS), "precios")?;
        let fs: Vec<String> = tp.filas.iter().map(|f| tp.texto(f, "Date").to_string()).collect::<BTreeSet<_>>().into_iter().collect();
        let pos: HashMap<&str, usize> = fs.iter().enumerate().map(|(i, f)| (f.as_str(), i)).collect();
        self.fechas = fs.iter().map(|f| fecha_opt(f).unwrap_or_default()).collect();
        for f in &tp.filas {
            let s = tp.texto(f, "Symbol");
            if !self.cierre.contains_key(s) {
                self.cierre.insert(s.to_string(), vec![NAN; fs.len()]);
                self.ajustado.insert(s.to_string(), vec![NAN; fs.len()]);
                self.simbolos.push(s.to_string());
            }
            let i = pos[tp.texto(f, "Date")];
            self.cierre.get_mut(s).expect("columna")[i] = tp.num(f, "Close");
            self.ajustado.get_mut(s).expect("columna")[i] = tp.num(f, "AdjClose");
        }
        self.simbolos.sort();

        // Referencias (índice y tasa): pueden faltar y el análisis usa su alternativa.
        if let Ok(tr) = leer_tabla(&o.ruta(cfg, FILE_REFERENCIAS), "precios") {
            let mut fechas_ref = BTreeSet::new();
            for f in &tr.filas {
                let (s, dt) = (tr.texto(f, "Symbol"), tr.texto(f, "Date"));
                let mapa = self.refs.entry(s.to_string()).or_default();
                let x = tr.num(f, "Close");
                if !es_nan(x) {
                    mapa.insert(dt.to_string(), x);
                    fechas_ref.insert(dt.to_string());
                }
            }
            self.ref_fecha = fechas_ref.into_iter().collect();
        }
        Ok(())
    }

    /// Último trimestre fiscal reportado de un símbolo; `None` si no tiene indicadores.
    fn ultimo_periodo(&self, simbolo: &str) -> Option<&IndRow> {
        self.ind.get(simbolo).and_then(|f| f.last())
    }
}

// ---- screening --------------------------------------------------------------------------------------------------------------

/// Empresa con sus métricas, percentiles y puntajes.
struct FilaScreening {
    e: Empresa,
    fecha_precio: Option<NaiveDate>,
    acciones: String,
    ultimo_periodo: Option<NaiveDate>,
    /// Métricas de valoración, del último trimestre y derivadas.
    n: HashMap<String, f64>,
    /// Percentiles de cada métrica y promedios de cada grupo (clave `Grupo_<nombre>`).
    pct: HashMap<String, f64>,
    calidad: f64,
    valor: f64,
    puntaje: f64,
    alertas: Vec<String>,
    rank_global: f64,
    rank_sector: f64,
    empresas_sector: f64,
}

impl FilaScreening {
    fn n(&self, c: &str) -> f64 {
        self.n.get(c).copied().unwrap_or(NAN)
    }
}

/// Percentil (0-100) de cada valor entre los de su sector; mayor = mejor. Con menos de `min_sector` datos válidos en el sector se compara
/// contra todo el universo.
fn percentil(valores: &[f64], sectores: &[&str], min_sector: i64) -> Vec<f64> {
    let mut grupos: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, s) in sectores.iter().enumerate() {
        grupos.entry(s).or_default().push(i);
    }
    let (mut p_sector, mut n_sector) = (vec![0.0; valores.len()], vec![0usize; valores.len()]);
    for idx in grupos.values() {
        let sub: Vec<f64> = idx.iter().map(|&i| valores[i]).collect();
        let (rangos, n) = (rango_promedio(&sub), cuenta(&sub));
        for (k, &i) in idx.iter().enumerate() {
            n_sector[i] = n;
            p_sector[i] = (rangos[k] - 0.5) / n as f64;
        }
    }
    let (rangos_universo, n_universo) = (rango_promedio(valores), cuenta(valores));
    valores
        .iter()
        .enumerate()
        .map(|(i, v)| {
            if v.is_nan() {
                return NAN;
            }
            let p = if (n_sector[i] as i64) < min_sector { (rangos_universo[i] - 0.5) / n_universo as f64 } else { p_sector[i] };
            p * 100.0
        })
        .collect()
}

fn percentil_metrica(filas: &[FilaScreening], m: &Metric, min_sector: i64) -> Vec<f64> {
    let sectores: Vec<&str> = filas.iter().map(|f| f.e.sector.as_str()).collect();
    let v: Vec<f64> = filas
        .iter()
        .map(|f| {
            let mut x = f.n(&m.column);
            if (m.positive_only && !(x > 0.0)) || m.not_applicable.contains(&f.e.sector) {
                x = NAN;
            }
            if !m.higher_is_better {
                x = -x;
            }
            x
        })
        .collect();
    percentil(&v, &sectores, min_sector)
}

/// Puntaje del eje (promedio de sus grupos); guarda en cada fila los percentiles de cada métrica y de cada grupo.
fn puntaje_eje(filas: &mut [FilaScreening], grupos: &[MetricGroup], min_sector: i64, min_grupos: i64) -> Vec<f64> {
    let mut por_grupo: Vec<Vec<f64>> = Vec::new();
    for grupo in grupos {
        let pcts: Vec<Vec<f64>> = grupo.metrics.iter().map(|m| percentil_metrica(filas, m, min_sector)).collect();
        for (m, metrica) in grupo.metrics.iter().enumerate() {
            for (i, f) in filas.iter_mut().enumerate() {
                f.pct.insert(metrica.column.clone(), pcts[m][i]);
            }
        }
        let medias: Vec<f64> = (0..filas.len()).map(|i| media(&pcts.iter().map(|p| p[i]).collect::<Vec<_>>())).collect();
        for (f, m) in filas.iter_mut().zip(&medias) {
            f.pct.insert(format!("Grupo_{}", grupo.name), *m);
        }
        por_grupo.push(medias);
    }
    (0..filas.len())
        .map(|i| {
            let fila: Vec<f64> = por_grupo.iter().map(|g| g[i]).collect();
            if cuenta(&fila) as i64 >= min_grupos {
                media(&fila)
            } else {
                NAN
            }
        })
        .collect()
}

/// Fecha de precio más frecuente (en un empate, la más reciente): la referencia para marcar un precio como desactualizado, que no se
/// mueve porque un solo símbolo esté adelantado.
fn fecha_precio_moda(filas: &[FilaScreening]) -> Option<NaiveDate> {
    let mut n: HashMap<Option<NaiveDate>, usize> = HashMap::new();
    let mut moda: Option<NaiveDate> = None;
    for f in filas {
        *n.entry(f.fecha_precio).or_default() += 1;
        let (nf, nm) = (n[&f.fecha_precio], n.get(&moda).copied().unwrap_or(0));
        if nf > nm || (nf == nm && f.fecha_precio > moda) {
            moda = f.fecha_precio;
        }
    }
    moda
}

fn porcentaje(x: f64) -> String {
    format!("{:.0}%", x * 100.0)
}

/// Valores extremos de una empresa, para revisarlos antes de confiar en el puntaje.
fn alertas_de(f: &FilaScreening, max_fecha: Option<NaiveDate>, a: &PanelAlerts) -> Vec<String> {
    let mut out = Vec::new();
    let pe = f.n("PE");
    if pe > 0.0 && pe < a.pe_min {
        out.push(format!("P/E < {}x", crate::numfmt::g(a.pe_min)));
    }
    if pe > 0.0 && pe < a.pe_low_fcf_negative && f.n("FCFYield") < 0.0 {
        out.push("P/E bajo con FCF negativo".into());
    }
    if f.n("FCFYield") > a.fcf_yield_max {
        out.push(format!("FCF yield > {}", porcentaje(a.fcf_yield_max)));
    }
    if f.n("Crec_Ingresos_TTM") > a.revenue_growth_max {
        out.push(format!("crec. ingresos > {}", porcentaje(a.revenue_growth_max)));
    }
    if f.n("ROE") > a.roe_max {
        out.push(format!("ROE > {}", porcentaje(a.roe_max)));
    }
    if f.acciones == ACCIONES_SIN_VERIFICAR {
        out.push("acciones s/verificar".into());
    }
    if f.acciones == ACCIONES_DILUIDO {
        out.push("acciones: promedio diluido".into());
    }
    if f.fecha_precio < max_fecha {
        out.push("precio desactualizado".into());
    }
    out
}

/// Marca de las empresas sin año fiscal completo: figuran sin puntaje en lugar de desaparecer.
const SIN_FUNDAMENTALES: &str = "sin_fundamentales";

/// Arma el ranking: una fila por empresa, ordenadas de mayor a menor puntaje (sin puntaje al final).
fn calcular_screening(d: &Datos, cfg: &Panel) -> Vec<FilaScreening> {
    let sc = &cfg.screening;
    let mut filas: Vec<FilaScreening> = Vec::new();
    for e in &d.empresas {
        let (fecha_precio, acciones, n) = match d.val.get(&e.simbolo) {
            Some(v) => (v.fecha_precio, v.acciones.clone(), v.n.clone()),
            None => {
                let ultimo = d.cierre.get(&e.simbolo).and_then(|c| c.iter().zip(&d.fechas).rev().find(|(x, _)| !x.is_nan()));
                (ultimo.map(|(_, t)| *t), SIN_FUNDAMENTALES.to_string(), ultimo.map(|(x, _)| ("Price".to_string(), *x)).into_iter().collect())
            }
        };
        let mut f = FilaScreening {
            e: e.clone(),
            fecha_precio,
            acciones,
            ultimo_periodo: None,
            n,
            pct: HashMap::new(),
            calidad: NAN,
            valor: NAN,
            puntaje: NAN,
            alertas: vec![],
            rank_global: NAN,
            rank_sector: NAN,
            empresas_sector: NAN,
        };
        if let Some(u) = d.ultimo_periodo(&e.simbolo) {
            f.ultimo_periodo = Some(u.period_end);
            f.n.extend(u.n.iter().map(|(k, x)| (k.clone(), *x)));
        }
        filas.push(f);
    }
    let calidad = puntaje_eje(&mut filas, &cfg.quality, sc.min_sector_companies, sc.min_quality_groups);
    let valor = puntaje_eje(&mut filas, &cfg.value, sc.min_sector_companies, sc.min_value_groups);
    let max_fecha = fecha_precio_moda(&filas);
    let mut puntajes = Vec::with_capacity(filas.len());
    for i in 0..filas.len() {
        let f = &mut filas[i];
        (f.calidad, f.valor) = (calidad[i], valor[i]);
        f.puntaje = sc.quality_weight * calidad[i] + sc.value_weight * valor[i];
        puntajes.push(f.puntaje);
    }
    for f in filas.iter_mut().filter(|f| f.acciones != SIN_FUNDAMENTALES) {
        f.alertas = alertas_de(f, max_fecha, &cfg.alerts);
    }
    let global = rango_min_desc(&puntajes);
    let mut por_sector: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, f) in filas.iter().enumerate() {
        por_sector.entry(f.e.sector.as_str()).or_default().push(i);
    }
    let mut asignaciones: Vec<(usize, f64, f64)> = Vec::new();
    for idx in por_sector.values() {
        let sub: Vec<f64> = idx.iter().map(|&i| puntajes[i]).collect();
        let (rangos, n) = (rango_min_desc(&sub), cuenta(&sub) as f64);
        asignaciones.extend(idx.iter().enumerate().map(|(k, &i)| (i, rangos[k], n)));
    }
    for (i, r, n) in asignaciones {
        (filas[i].rank_sector, filas[i].empresas_sector) = (r, n);
    }
    for (i, f) in filas.iter_mut().enumerate() {
        f.rank_global = global[i];
    }
    filas.sort_by(|a, b| match (a.puntaje.is_nan(), b.puntaje.is_nan()) {
        (true, true) => std::cmp::Ordering::Equal,
        (true, false) => std::cmp::Ordering::Greater,
        (false, true) => std::cmp::Ordering::Less,
        _ => b.puntaje.total_cmp(&a.puntaje),
    });
    filas
}

// ---- riesgo y retorno -------------------------------------------------------------------------------------------------------

/// Cambio porcentual entre sesiones consecutivas del conjunto de fechas.
fn retornos_diarios(px: &[f64]) -> Vec<f64> {
    (0..px.len()).map(|i| if i == 0 { NAN } else { px[i] / px[i - 1] - 1.0 }).collect()
}

/// Valor no vacío de una columna con el índice de su fecha.
#[derive(Clone, Copy)]
struct PuntoSerie {
    i: usize,
    x: f64,
}

fn sin_nan(xs: &[f64]) -> Vec<PuntoSerie> {
    xs.iter().enumerate().filter(|(_, x)| !x.is_nan()).map(|(i, x)| PuntoSerie { i, x: *x }).collect()
}

fn valores_de(ps: &[PuntoSerie]) -> Vec<f64> {
    ps.iter().map(|p| p.x).collect()
}

/// Retorno anual compuesto entre la primera y la última sesión con dato.
fn cagr(ps: &[PuntoSerie], fechas: &[String]) -> f64 {
    if ps.len() < 2 || !(ps[0].x > 0.0) {
        return NAN;
    }
    let (a, b) = (fecha_opt(&fechas[ps[0].i]).unwrap_or_default(), fecha_opt(&fechas[ps[ps.len() - 1].i]).unwrap_or_default());
    let anios = (b - a).num_days() as f64 / 365.25;
    if !(anios > 0.0) {
        return NAN;
    }
    (ps[ps.len() - 1].x / ps[0].x).powf(1.0 / anios) - 1.0
}

/// Distancia al máximo previo en cada sesión con dato.
fn curva_caida(ps: &[PuntoSerie]) -> Vec<f64> {
    let mut maximo = f64::NEG_INFINITY;
    ps.iter()
        .map(|p| {
            maximo = maximo.max(p.x);
            p.x / maximo - 1.0
        })
        .collect()
}

fn caida_maxima(ps: &[PuntoSerie]) -> f64 {
    if ps.is_empty() {
        return NAN;
    }
    curva_caida(ps).into_iter().fold(0.0, f64::min)
}

fn retorno_ventana(ps: &[PuntoSerie], sesiones: usize) -> f64 {
    if ps.len() <= sesiones {
        NAN
    } else {
        ps[ps.len() - 1].x / ps[ps.len() - 1 - sesiones].x - 1.0
    }
}

/// Beta y correlación frente al mercado sobre las sesiones en común; sin 30 sesiones o con mercado plano quedan vacías.
fn beta(r: &[f64], mercado: &[f64]) -> (f64, f64) {
    let (x, y) = pares(r, mercado);
    if x.len() < 30 || var_muestral(&y) == 0.0 {
        return (NAN, NAN);
    }
    (cov_muestral(&x, &y) / var_muestral(&y), corr(&x, &y))
}

/// Mercado contra el que se miden la beta y la correlación, y la tasa libre de riesgo del Sharpe.
struct Referencia {
    nombre: String,
    /// Retornos diarios alineados a las fechas del conjunto.
    mercado: Vec<f64>,
    /// Nivel en base 100, para graficar.
    indice: Vec<f64>,
    tasa_libre: f64,
    fuente_tasa: String,
}

/// Usa el índice de `[panel.risk]` si tiene sesiones suficientes; si no, el promedio simple de todas las acciones. La tasa libre sale del
/// promedio del período de la tasa configurada y, si falta, de la fija.
fn calcular_referencia(d: &Datos, fechas: &[String], ret: &HashMap<String, Vec<f64>>, r: &PanelRisk) -> Referencia {
    let n = fechas.len();
    let nivel = d.refs.get(&r.index);
    let (mercado, indice, nombre);
    if nivel.is_some_and(|n| n.len() as i64 > r.min_sessions) {
        let nivel = nivel.expect("hay nivel");
        let pos: HashMap<&str, usize> = fechas.iter().enumerate().map(|(i, f)| (f.as_str(), i)).collect();
        let (mut m, mut ix) = (vec![NAN; n], vec![NAN; n]);
        let (mut previo, mut primero) = (0.0, 0.0);
        for (k, f) in d.ref_fecha.iter().enumerate() {
            let Some(x) = nivel.get(f) else { continue };
            if primero == 0.0 {
                primero = *x;
            }
            if let Some(&i) = pos.get(f.as_str()) {
                ix[i] = x / primero * 100.0;
                if k > 0 && previo != 0.0 {
                    m[i] = x / previo - 1.0;
                }
            }
            previo = *x;
        }
        (mercado, indice, nombre) = (m, ix, format!("S&P 500 ({})", r.index));
    } else {
        let mut m = vec![NAN; n];
        let mut ix = vec![NAN; n];
        let mut acum = 100.0;
        for i in 0..n {
            let col: Vec<f64> = d.simbolos.iter().map(|s| ret[s][i]).collect();
            m[i] = media(&col);
            acum *= 1.0 + zero_si_nan(m[i]);
            ix[i] = acum;
        }
        (mercado, indice, nombre) = (m, ix, "promedio simple del universo".to_string());
    }
    let (mut tasa_libre, mut fuente_tasa) = (r.risk_free_fixed, format!("fija ({:.1}%)", r.risk_free_fixed * 100.0));
    if r.risk_free_mode == "irx" {
        if let Some(serie) = d.refs.get(&r.risk_free_symbol).filter(|s| !s.is_empty()) {
            let xs: Vec<f64> = d.ref_fecha.iter().filter_map(|f| serie.get(f).copied()).collect();
            (tasa_libre, fuente_tasa) = (media(&xs) / 100.0, format!("{}, promedio del período", r.risk_free_symbol));
        }
    }
    Referencia { nombre, mercado, indice, tasa_libre, fuente_tasa }
}

/// Estadísticas de riesgo y retorno de un símbolo.
struct EstRiesgo {
    e: Empresa,
    sesiones: usize,
    retorno_1a: f64,
    retorno_3a: f64,
    cagr: f64,
    vol: f64,
    vol_1a: f64,
    sharpe: f64,
    max_dd: f64,
    calmar: f64,
    beta: f64,
    corr_mercado: f64,
    mov_extremos: usize,
}

fn estadisticas_riesgo(d: &Datos, fechas: &[String], r: &PanelRisk) -> (Vec<EstRiesgo>, Referencia, HashMap<String, Vec<f64>>) {
    let k = r.trading_days_year as usize;
    let ret: HashMap<String, Vec<f64>> = d.simbolos.iter().map(|s| (s.clone(), retornos_diarios(&d.ajustado[s]))).collect();
    let rf = calcular_referencia(d, fechas, &ret, r);
    let info: HashMap<&str, &Empresa> = d.empresas.iter().map(|e| (e.simbolo.as_str(), e)).collect();
    let mut out = Vec::new();
    for s in &d.simbolos {
        let p = sin_nan(&d.ajustado[s]);
        let rs = valores_de(&sin_nan(&ret[s]));
        let (b, c) = beta(&ret[s], &rf.mercado);
        let crec = cagr(&p, fechas);
        let mut e = EstRiesgo {
            e: info.get(s.as_str()).map(|e| (*e).clone()).unwrap_or_default(),
            sesiones: p.len(),
            retorno_1a: NAN,
            retorno_3a: NAN,
            cagr: crec,
            vol: NAN,
            vol_1a: NAN,
            sharpe: NAN,
            max_dd: NAN,
            calmar: NAN,
            beta: b,
            corr_mercado: c,
            mov_extremos: 0,
        };
        e.e.simbolo = s.clone();
        if rs.len() > 2 {
            e.vol = desv_muestral(&rs) * (k as f64).sqrt();
        }
        if rs.len() > k {
            e.vol_1a = desv_muestral(&rs[rs.len() - k..]) * (k as f64).sqrt();
        }
        let dd = caida_maxima(&p);
        e.retorno_1a = retorno_ventana(&p, k);
        e.retorno_3a = retorno_ventana(&p, 3 * k);
        e.max_dd = dd;
        if e.vol > 0.0 {
            e.sharpe = (crec - rf.tasa_libre) / e.vol;
        }
        if dd < 0.0 {
            e.calmar = crec / dd.abs();
        }
        e.mov_extremos = rs.iter().filter(|x| x.abs() > r.daily_alert_threshold).count();
        // Con pocas sesiones las métricas anuales no son confiables.
        if (e.sesiones as i64) < r.min_sessions {
            (e.retorno_1a, e.retorno_3a, e.cagr, e.vol, e.vol_1a, e.sharpe, e.calmar, e.beta, e.corr_mercado) = (NAN, NAN, NAN, NAN, NAN, NAN, NAN, NAN, NAN);
        }
        // El CAGR de una acción con historia más corta que la del conjunto cubre otra ventana y distorsiona Sharpe y Calmar.
        if (e.sesiones as f64) < r.min_history_share * fechas.len() as f64 {
            (e.cagr, e.sharpe, e.calmar) = (NAN, NAN, NAN);
        }
        out.push(e);
    }
    (out, rf, ret)
}

/// Mediana de las estadísticas de las empresas de cada sector.
struct ResumenSector {
    sector: String,
    empresas: usize,
    cagr: f64,
    vol: f64,
    sharpe: f64,
    max_dd: f64,
    beta: f64,
}

fn calcular_resumen_sector(est: &[EstRiesgo]) -> Vec<ResumenSector> {
    let mut por: BTreeMap<&str, Vec<&EstRiesgo>> = BTreeMap::new();
    for e in est.iter().filter(|e| !e.e.sector.is_empty()) {
        por.entry(&e.e.sector).or_default().push(e);
    }
    por.into_iter()
        .map(|(s, es)| {
            let col = |f: fn(&EstRiesgo) -> f64| mediana(&es.iter().map(|e| f(e)).collect::<Vec<_>>());
            ResumenSector { sector: s.to_string(), empresas: es.len(), cagr: col(|e| e.cagr), vol: col(|e| e.vol), sharpe: col(|e| e.sharpe), max_dd: col(|e| e.max_dd), beta: col(|e| e.beta) }
        })
        .collect()
}

/// Correlación entre los retornos diarios promedio de cada sector.
fn correlacion_sectores(d: &Datos, est: &[EstRiesgo], ret: &HashMap<String, Vec<f64>>, n: usize) -> (Vec<String>, Vec<Vec<f64>>) {
    let sector_de: HashMap<&str, &str> = est.iter().map(|e| (e.e.simbolo.as_str(), e.e.sector.as_str())).collect();
    let mut grupos: BTreeMap<&str, Vec<&String>> = BTreeMap::new();
    for s in &d.simbolos {
        if let Some(sec) = sector_de.get(s.as_str()).filter(|s| !s.is_empty()) {
            grupos.entry(sec).or_default().push(s);
        }
    }
    let sectores: Vec<String> = grupos.keys().map(|s| s.to_string()).collect();
    let serie: Vec<Vec<f64>> = grupos.values().map(|ss| (0..n).map(|t| media(&ss.iter().map(|s| ret[*s][t]).collect::<Vec<_>>())).collect()).collect();
    let m = (0..sectores.len()).map(|i| (0..sectores.len()).map(|j| corr(&serie[i], &serie[j])).collect()).collect();
    (sectores, m)
}

// ---- JSON del sitio ---------------------------------------------------------------------------------------------------------

#[derive(Serialize)]
struct EmpresaJson {
    simbolo: String,
    nombre: String,
    sector: String,
    subindustria: String,
    precio: Option<f64>,
    fecha_precio: Option<String>,
    capitalizacion: Option<f64>,
    acciones: String,
    ultimo_periodo: Option<String>,
    puntaje: Option<f64>,
    calidad: Option<f64>,
    valor: Option<f64>,
    rank_global: Option<f64>,
    rank_sector: Option<f64>,
    empresas_sector: i64,
    pe: Option<f64>,
    ps: Option<f64>,
    pb: Option<f64>,
    ev_ebitda: Option<f64>,
    fcf_yield: Option<f64>,
    rend_dividendo: Option<f64>,
    rend_recompras: Option<f64>,
    rend_accionista: Option<f64>,
    roe: Option<f64>,
    roa: Option<f64>,
    margen_bruto: Option<f64>,
    margen_operativo: Option<f64>,
    margen_neto: Option<f64>,
    margen_fcf: Option<f64>,
    deuda_neta_ebitda: Option<f64>,
    cobertura_intereses: Option<f64>,
    pasivos_activos: Option<f64>,
    razon_corriente: Option<f64>,
    crec_ingresos: Option<f64>,
    crec_utilidad_op: Option<f64>,
    estab_margen_op: Option<f64>,
    alertas: Vec<String>,
    sesiones: Option<usize>,
    retorno_1a: Option<f64>,
    retorno_3a: Option<f64>,
    cagr: Option<f64>,
    vol: Option<f64>,
    vol_1a: Option<f64>,
    sharpe: Option<f64>,
    max_dd: Option<f64>,
    calmar: Option<f64>,
    beta: Option<f64>,
    corr_mercado: Option<f64>,
    mov_extremos: Option<usize>,
}

fn fecha_texto(t: Option<NaiveDate>) -> Option<String> {
    t.map(|d| d.format(FECHA).to_string())
}

fn json_de_empresa(f: &FilaScreening, r: Option<&EstRiesgo>) -> EmpresaJson {
    let n = |c: &str| fp(f.n(c), 6);
    let mut e = EmpresaJson {
        simbolo: f.e.simbolo.clone(),
        nombre: f.e.nombre.clone(),
        sector: f.e.sector.clone(),
        subindustria: f.e.subindustria.clone(),
        precio: n("Price"),
        fecha_precio: fecha_texto(f.fecha_precio),
        capitalizacion: n("MarketCap"),
        acciones: f.acciones.clone(),
        ultimo_periodo: fecha_texto(f.ultimo_periodo),
        puntaje: fp(f.puntaje, 6),
        calidad: fp(f.calidad, 6),
        valor: fp(f.valor, 6),
        rank_global: fp(f.rank_global, 6),
        rank_sector: fp(f.rank_sector, 6),
        empresas_sector: if f.empresas_sector.is_nan() { 0 } else { f.empresas_sector as i64 },
        pe: n("PE"),
        ps: n("PS"),
        pb: n("PB"),
        ev_ebitda: n("EV_EBITDA"),
        fcf_yield: n("FCFYield"),
        rend_dividendo: n("DividendYield"),
        rend_recompras: n("BuybackYield"),
        rend_accionista: n("RendimientoAccionista"),
        roe: n("ROE"),
        roa: n("ROA"),
        margen_bruto: n("GrossMargin"),
        margen_operativo: n("OperatingMargin"),
        margen_neto: n("NetMargin"),
        margen_fcf: n("FCFMargin"),
        deuda_neta_ebitda: n("NetDebtToEBITDA"),
        cobertura_intereses: n("InterestCoverage"),
        pasivos_activos: n("LiabilitiesToAssets"),
        razon_corriente: n("CurrentRatio"),
        crec_ingresos: n("Crec_Ingresos_TTM"),
        crec_utilidad_op: n("Crec_UtilidadOp_TTM"),
        estab_margen_op: n("Estab_MargenOp"),
        alertas: f.alertas.clone(),
        sesiones: None,
        retorno_1a: None,
        retorno_3a: None,
        cagr: None,
        vol: None,
        vol_1a: None,
        sharpe: None,
        max_dd: None,
        calmar: None,
        beta: None,
        corr_mercado: None,
        mov_extremos: None,
    };
    if let Some(r) = r {
        e.sesiones = Some(r.sesiones);
        e.mov_extremos = Some(r.mov_extremos);
        (e.retorno_1a, e.retorno_3a, e.cagr, e.vol, e.vol_1a) = (fp(r.retorno_1a, 6), fp(r.retorno_3a, 6), fp(r.cagr, 6), fp(r.vol, 6), fp(r.vol_1a, 6));
        (e.sharpe, e.max_dd, e.calmar, e.beta, e.corr_mercado) = (fp(r.sharpe, 6), fp(r.max_dd, 6), fp(r.calmar, 6), fp(r.beta, 6), fp(r.corr_mercado, 6));
    }
    e
}

#[derive(Serialize)]
struct TrimestreJson {
    fin: String,
    periodo: String,
    ingresos_q: Option<f64>,
    utilidad_neta_q: Option<f64>,
    margen_bruto: Option<f64>,
    margen_operativo: Option<f64>,
    margen_neto: Option<f64>,
    margen_fcf: Option<f64>,
    utilidad_neta_ttm: Option<f64>,
    fcf_ttm: Option<f64>,
    ebitda_ttm: Option<f64>,
    deuda_neta_ebitda: Option<f64>,
    razon_corriente: Option<f64>,
    cobertura_intereses: Option<f64>,
}

#[derive(Serialize)]
struct PerfilJson {
    eje: String,
    grupo: String,
    metrica: String,
    percentil: Option<f64>,
}

#[derive(Serialize)]
struct PrecioJson {
    cierre: Vec<Option<f64>>,
    ajustado: Vec<Option<f64>>,
}

#[derive(Serialize)]
struct FichaJson {
    simbolo: String,
    precio: PrecioJson,
    trimestres: Vec<TrimestreJson>,
    perfil: Vec<PerfilJson>,
}

/// Valores de una columna en cada fecha, con null donde no hay dato.
fn alinear(xs: &[f64], dec: usize) -> Vec<Option<f64>> {
    xs.iter().map(|x| fp(*x, dec)).collect()
}

fn json_de_ficha(f: &FilaScreening, d: &Datos, cfg: &Panel) -> FichaJson {
    let trimestres = d
        .ind
        .get(&f.e.simbolo)
        .map(|rs| {
            rs.iter()
                .map(|r| {
                    let n = |c: &str| fp(r.n.get(c).copied().unwrap_or(NAN), 6);
                    TrimestreJson {
                        fin: r.period_end.format(FECHA).to_string(),
                        periodo: r.fiscal.clone(),
                        ingresos_q: n("Revenue_Q"),
                        utilidad_neta_q: n("NetIncome_Q"),
                        margen_bruto: n("GrossMargin"),
                        margen_operativo: n("OperatingMargin"),
                        margen_neto: n("NetMargin"),
                        margen_fcf: n("FCFMargin"),
                        utilidad_neta_ttm: n("NetIncome_TTM"),
                        fcf_ttm: n("FCF_TTM"),
                        ebitda_ttm: n("EBITDA_TTM"),
                        deuda_neta_ebitda: n("NetDebtToEBITDA"),
                        razon_corriente: n("CurrentRatio"),
                        cobertura_intereses: n("InterestCoverage"),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let mut perfil = Vec::new();
    for (eje, grupos) in [("Calidad", &cfg.quality), ("Valor", &cfg.value)] {
        for g in grupos {
            for m in &g.metrics {
                if let Some(p) = f.pct.get(&m.column).filter(|p| !p.is_nan()) {
                    perfil.push(PerfilJson { eje: eje.into(), grupo: g.name.clone(), metrica: m.column.clone(), percentil: fp(*p, 1) });
                }
            }
        }
    }
    let vacio = Vec::new();
    FichaJson {
        simbolo: f.e.simbolo.clone(),
        precio: PrecioJson { cierre: alinear(d.cierre.get(&f.e.simbolo).unwrap_or(&vacio), 4), ajustado: alinear(d.ajustado.get(&f.e.simbolo).unwrap_or(&vacio), 4) },
        trimestres,
        perfil,
    }
}

#[derive(Serialize)]
struct SectorResumenJson {
    sector: String,
    empresas: usize,
    cagr: Option<f64>,
    vol: Option<f64>,
    sharpe: Option<f64>,
    max_dd: Option<f64>,
    beta: Option<f64>,
}

#[derive(Serialize)]
struct ReferenciaJson {
    nombre: String,
    tasa_libre: Option<f64>,
    fuente_tasa: String,
}

#[derive(Serialize)]
struct CorrelacionJson {
    sectores: Vec<String>,
    matriz: Vec<Vec<Option<f64>>>,
}

#[derive(Serialize)]
struct MercadoJson {
    referencia: ReferenciaJson,
    indice: Vec<Option<f64>>,
    caida: Vec<Option<f64>>,
    sectores: Vec<SectorResumenJson>,
    correlacion: CorrelacionJson,
}

fn json_de_mercado(d: &Datos, est: &[EstRiesgo], rf: &Referencia, ret: &HashMap<String, Vec<f64>>, n: usize) -> MercadoJson {
    // Caída desde el máximo previo del índice, solo en las sesiones con dato.
    let mut caida = vec![NAN; n];
    let ps = sin_nan(&rf.indice);
    for (k, c) in curva_caida(&ps).into_iter().enumerate() {
        caida[ps[k].i] = c;
    }
    let (sectores, matriz) = correlacion_sectores(d, est, ret, n);
    MercadoJson {
        referencia: ReferenciaJson { nombre: rf.nombre.clone(), tasa_libre: fp(rf.tasa_libre, 6), fuente_tasa: rf.fuente_tasa.clone() },
        indice: alinear(&rf.indice, 3),
        caida: alinear(&caida, 4),
        sectores: calcular_resumen_sector(est)
            .into_iter()
            .map(|r| SectorResumenJson { sector: r.sector, empresas: r.empresas, cagr: fp(r.cagr, 6), vol: fp(r.vol, 6), sharpe: fp(r.sharpe, 6), max_dd: fp(r.max_dd, 6), beta: fp(r.beta, 6) })
            .collect(),
        correlacion: CorrelacionJson { sectores, matriz: matriz.iter().map(|f| alinear(f, 3)).collect() },
    }
}

#[derive(Serialize)]
struct ParametrosJson {
    peso_calidad: f64,
    peso_valor: f64,
    grupos_calidad: Vec<String>,
    grupos_valor: Vec<String>,
    tasa_libre_riesgo: Option<f64>,
    dias_bolsa_anio: i64,
    min_sesiones: i64,
    umbral_alerta_diaria: f64,
    top_general: i64,
    top_por_sector: i64,
    cantidad_extremos: i64,
}

#[derive(Serialize)]
struct MetaJson {
    version: i64,
    fecha_datos: String,
    empresas: usize,
    con_puntaje: usize,
    tiene_carteras: bool,
    fechas: Vec<String>,
    sectores: Vec<String>,
    parametros: ParametrosJson,
}

fn json_de_meta(filas: &[FilaScreening], rf: &Referencia, cfg: &Panel, fechas: &[String], hay_carteras: bool) -> MetaJson {
    let sectores: BTreeSet<&str> = filas.iter().map(|f| f.e.sector.as_str()).filter(|s| !s.is_empty()).collect();
    MetaJson {
        version: VERSION_CONTRATO,
        fecha_datos: fechas[fechas.len() - 1].clone(),
        empresas: filas.len(),
        con_puntaje: cuenta(&filas.iter().map(|f| f.puntaje).collect::<Vec<_>>()),
        tiene_carteras: hay_carteras,
        fechas: fechas.to_vec(),
        sectores: sectores.into_iter().map(String::from).collect(),
        parametros: ParametrosJson {
            peso_calidad: cfg.screening.quality_weight,
            peso_valor: cfg.screening.value_weight,
            grupos_calidad: cfg.quality.iter().map(|g| g.name.clone()).collect(),
            grupos_valor: cfg.value.iter().map(|g| g.name.clone()).collect(),
            tasa_libre_riesgo: fp(rf.tasa_libre, 6),
            dias_bolsa_anio: cfg.risk.trading_days_year,
            min_sesiones: cfg.risk.min_sessions,
            umbral_alerta_diaria: cfg.risk.daily_alert_threshold,
            top_general: cfg.screening.top_general,
            top_por_sector: cfg.screening.top_per_sector,
            cantidad_extremos: cfg.risk.extremes_count,
        },
    }
}

fn escribir_json<T: Serialize>(ruta: &Path, v: &T) -> Result<()> {
    jsonio::write_atomic(ruta, &serde_json::to_string(v)?)
}

/// Deja `nuevo` en lugar de `dir`; ante un error a medio camino no queda una mezcla de corridas.
fn reemplazar_dir(dir: &Path, nuevo: &Path) -> Result<()> {
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    Ok(std::fs::rename(nuevo, dir)?)
}

// ---- etapa ------------------------------------------------------------------------------------------------------------------

/// Corre la etapa.
pub fn analisis(cfg: &Config, o: &Opciones) -> Result<Informe> {
    let inicio = Instant::now();
    let pc = &cfg.panel;
    let entrada = |e: anyhow::Error| errs::PAN_FALTA_ENTRADA.error(e.to_string());
    let d = cargar_datos(cfg, o).map_err(entrada)?;
    if d.fechas.is_empty() {
        return Err(errs::PAN_FALTA_ENTRADA.error(format!("sin precios en {}", o.ruta(cfg, FILE_PRECIOS).display())));
    }
    let fechas: Vec<String> = d.fechas.iter().map(|t| t.format(FECHA).to_string()).collect();
    log::info!("Panel: análisis: {} empresas con valoración, {} símbolos con precios hasta {}", d.val.len(), d.simbolos.len(), fechas[fechas.len() - 1]);

    let filas = calcular_screening(&d, pc);
    let (est, rf, ret) = estadisticas_riesgo(&d, &fechas, &pc.risk);
    let est_por: HashMap<&str, &EstRiesgo> = est.iter().map(|e| (e.e.simbolo.as_str(), e)).collect();

    let mut alertas: Vec<Vec<String>> = Vec::new();
    let (mut con_puntaje, mut sin_puntaje): (usize, Vec<&str>) = (0, vec![]);
    let mut extremas: BTreeMap<&str, usize> = BTreeMap::new();
    for f in &filas {
        if f.puntaje.is_nan() {
            sin_puntaje.push(&f.e.simbolo);
        } else {
            con_puntaje += 1;
        }
        let graves: Vec<&str> = f.alertas.iter().map(String::as_str).filter(|a| !es_informativa(a)).collect();
        for a in &graves {
            *extremas.entry(a).or_default() += 1;
        }
        if !graves.is_empty() {
            alertas.push(vec![f.e.simbolo.clone(), graves.join(" · ")]);
        }
    }
    logx::warn_table(&["Símbolo", "Alertas"], &alertas, &errs::PAN_DATO.msg(format!("screening: {} empresas con alertas a revisar", alertas.len())));
    if !extremas.is_empty() {
        let partes: Vec<String> = extremas.iter().map(|(k, n)| format!("{k} {n}")).collect();
        log::warn!("{}", errs::PAN_DATO.msg(format!("screening: valores a revisar: {}", partes.join(" · "))));
    }
    if !sin_puntaje.is_empty() {
        log::warn!("{}", errs::PAN_DATO.msg(format!("screening: {} empresas sin puntaje (faltan datos de valor o de calidad): {}", sin_puntaje.len(), sin_puntaje.join(", "))));
    }
    let movs: Vec<Vec<String>> = est.iter().filter(|e| e.mov_extremos > 0).map(|e| vec![e.e.simbolo.clone(), e.mov_extremos.to_string()]).collect();
    let cortas: Vec<&str> = est.iter().filter(|e| e.sharpe.is_nan()).map(|e| e.e.simbolo.as_str()).collect();
    logx::warn_table(&["Símbolo", "Días extremos"], &movs, &errs::PAN_DATO.msg(format!("riesgo: {} acciones con movimientos diarios extremos", movs.len())));
    if !cortas.is_empty() {
        log::warn!("{}", errs::PAN_DATO.msg(format!("riesgo: {} acciones con menos de {} sesiones o sin Sharpe: {}", cortas.len(), pc.risk.min_sessions, cortas.join(", "))));
    }

    // Todo se escribe en una carpeta nueva que reemplaza a la anterior al terminar: una corrida interrumpida no deja una mezcla.
    let web = Path::new(&pc.output_dir).join(o.nombre(DIR_WEB));
    let mut tmp = web.as_os_str().to_os_string();
    tmp.push(".nuevo");
    let tmp = std::path::PathBuf::from(tmp);
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    let mut empresas = Vec::with_capacity(filas.len());
    for f in &filas {
        empresas.push(json_de_empresa(f, est_por.get(f.e.simbolo.as_str()).copied()));
        escribir_json(&tmp.join("fichas").join(format!("{}.json", f.e.simbolo)), &json_de_ficha(f, &d, pc))?;
    }
    escribir_json(&tmp.join("empresas.json"), &empresas)?;
    escribir_json(&tmp.join("mercado.json"), &json_de_mercado(&d, &est, &rf, &ret, fechas.len()))?;
    let mut detalle = vec![format!("{con_puntaje} de {} empresas con puntaje", filas.len())];
    let hay_carteras = d.carteras.as_ref().is_some_and(|c| c.len() > 1);
    if hay_carteras {
        let rc = construir_carteras(d.carteras.as_ref().expect("hay carteras"), &d.empresas, &d.splits, pc);
        escribir_json(&tmp.join("carteras.json"), &rc.resumen)?;
        let mut vigentes = 0;
        let mut sin_vigencia: Vec<Vec<String>> = Vec::new();
        for g in &rc.resumen.gestores {
            escribir_json(&tmp.join("carteras").join(format!("{}.json", g.id)), &rc.gestor[&g.id])?;
            if g.vigente {
                vigentes += 1;
            } else {
                sin_vigencia.push(vec![g.nombre.clone(), g.ultimo_periodo.clone()]);
            }
        }
        logx::warn_table(&["Gestor", "Último 13F"], &sin_vigencia, &errs::PAN_DATO.msg(format!("{} gestores con 13F no vigente (no cuentan en el consenso)", sin_vigencia.len())));
        detalle.push(format!("{} gestores · {vigentes} con 13F vigente · último trimestre {}", rc.resumen.gestores.len(), rc.resumen.ultimo_periodo));
    } else {
        log::warn!("{}", errs::PAN_DATO.msg(format!("no hay {}: se omite la sección de carteras", o.ruta(cfg, FILE_CARTERAS).display())));
    }
    escribir_json(&tmp.join("meta.json"), &json_de_meta(&filas, &rf, pc, &fechas, hay_carteras))?;
    reemplazar_dir(&web, &tmp)?;
    detalle.push(format!("{} empresas y fichas → {}", filas.len(), web.display()));
    log::info!("Panel: análisis: JSON en {}", web.display());
    Ok(Informe { etapa: "analisis".into(), procesados: filas.len(), detalle, duracion: inicio.elapsed(), ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_compare_inside_the_sector_or_fall_back_to_the_universe() {
        let v = [1.0, 2.0, 3.0, 10.0, 20.0, NAN];
        let s = ["A", "A", "A", "B", "B", "B"];
        let p = percentil(&v, &s, 3);
        // Sector A tiene 3 datos: percentil propio. Sector B solo tiene 2 (< 3): se compara contra todo el universo.
        assert!((p[0] - 100.0 / 6.0).abs() < 1e-9 && (p[2] - 500.0 / 6.0).abs() < 1e-9);
        assert!((p[4] - 90.0).abs() < 1e-9 && (p[3] - 70.0).abs() < 1e-9);
        assert!(p[5].is_nan());
        assert!((percentil(&v, &s, 1)[3] - 25.0).abs() < 1e-9);
    }

    #[test]
    fn drawdown_cagr_and_returns_over_non_empty_points() {
        let ps = sin_nan(&[100.0, NAN, 110.0, 90.0, 120.0]);
        assert_eq!(valores_de(&ps), [100.0, 110.0, 90.0, 120.0]);
        assert!((caida_maxima(&ps) - (90.0 / 110.0 - 1.0)).abs() < 1e-12);
        assert!(caida_maxima(&[]).is_nan());
        assert!((retorno_ventana(&ps, 2) - (120.0 / 110.0 - 1.0)).abs() < 1e-12);
        assert!(retorno_ventana(&ps, 4).is_nan());
        let fechas: Vec<String> = ["2020-01-01", "x", "2021-01-01", "2021-06-01", "2022-01-01"].map(String::from).to_vec();
        let c = cagr(&ps, &fechas);
        assert!((c - (1.2f64.powf(1.0 / (731.0 / 365.25)) - 1.0)).abs() < 1e-12);
        assert!(cagr(&sin_nan(&[1.0]), &fechas).is_nan() && cagr(&sin_nan(&[-1.0, 2.0]), &fechas).is_nan());
    }

    #[test]
    fn beta_needs_thirty_common_sessions_and_a_moving_market() {
        let m: Vec<f64> = (0..40).map(|i| 0.01 * ((i as f64) * 0.7).sin()).collect();
        let r: Vec<f64> = m.iter().map(|x| 2.0 * x).collect();
        let (b, c) = beta(&r, &m);
        assert!((b - 2.0).abs() < 1e-9 && (c - 1.0).abs() < 1e-9);
        assert!(beta(&r[..20], &m[..20]).0.is_nan());
        assert!(beta(&r, &vec![0.0; 40]).0.is_nan());
    }

    #[test]
    fn alerts_flag_extremes_and_stale_prices() {
        let a = Config::default().panel.alerts;
        let mut f = FilaScreening {
            e: Empresa::default(),
            fecha_precio: fecha_opt("2026-12-01"),
            acciones: ACCIONES_SIN_VERIFICAR.into(),
            ultimo_periodo: None,
            n: HashMap::from([("PE".to_string(), 3.0), ("FCFYield".to_string(), -0.1), ("ROE".to_string(), 1.5)]),
            pct: HashMap::new(),
            calidad: NAN,
            valor: NAN,
            puntaje: NAN,
            alertas: vec![],
            rank_global: NAN,
            rank_sector: NAN,
            empresas_sector: NAN,
        };
        let al = alertas_de(&f, fecha_opt("2026-12-04"), &a);
        assert_eq!(al, ["P/E < 5x", "P/E bajo con FCF negativo", "ROE > 100%", "acciones s/verificar", "precio desactualizado"]);
        assert!(datos_dudosos(&al));
        assert!(!datos_dudosos(&["precio desactualizado".to_string(), "acciones s/verificar".to_string()]));
        f.n.clear();
        f.acciones = "ok".into();
        assert!(alertas_de(&f, fecha_opt("2026-12-01"), &a).is_empty());
    }

    #[test]
    fn companies_without_a_fiscal_year_are_listed_without_score() {
        let dia = dateutil_must("2026-12-01");
        let d = Datos {
            empresas: vec![Empresa { simbolo: "NEW".into(), ..Default::default() }],
            val: HashMap::new(),
            ind: HashMap::new(),
            fechas: vec![dia],
            simbolos: vec!["NEW".into()],
            cierre: HashMap::from([("NEW".to_string(), vec![10.0])]),
            ajustado: HashMap::new(),
            refs: HashMap::new(),
            ref_fecha: vec![],
            splits: HashMap::new(),
            carteras: None,
        };
        let filas = calcular_screening(&d, &Config::default().panel);
        assert_eq!((filas.len(), filas[0].acciones.as_str(), filas[0].fecha_precio, filas[0].n("Price")), (1, SIN_FUNDAMENTALES, Some(dia), 10.0));
        assert!(filas[0].puntaje.is_nan() && filas[0].alertas.is_empty());
    }

    #[test]
    fn derived_growth_needs_year_apart_quarters_and_margin_stability_a_full_window() {
        let s = Config::default().panel.screening;
        let mk = |fin: &str, rev_q: f64, ttm: f64| IndRow {
            period_end: dateutil_must(fin),
            fiscal: "Q1".into(),
            n: HashMap::from([("Revenue_Q".to_string(), rev_q), ("OperatingIncome_Q".to_string(), rev_q * 0.2), ("Revenue_TTM".to_string(), ttm)]),
        };
        let mut filas: Vec<IndRow> = (0..8).map(|i| mk(&format!("{}-{:02}-28", 2023 + i / 4, 3 * (i % 4) + 3), 100.0 + i as f64, 400.0 + 10.0 * i as f64)).collect();
        agregar_derivadas(&mut filas, &s);
        assert!(filas[3].n["Crec_Ingresos_TTM"].is_nan());
        assert!((filas[4].n["Crec_Ingresos_TTM"] - (440.0 / 400.0 - 1.0)).abs() < 1e-12);
        assert!(filas[4].n["Estab_MargenOp"].is_nan(), "menos de 6 trimestres de historia");
        assert!(filas[7].n["Estab_MargenOp"].abs() < 1e-12, "margen constante: desvío cero");
    }

    fn dateutil_must(s: &str) -> NaiveDate {
        crate::dateutil::must_parse(s)
    }

    #[test]
    fn sector_summary_and_correlations_use_the_median_and_equal_weight_averages() {
        let est = |s: &str, sec: &str, cagr: f64| EstRiesgo {
            e: Empresa { simbolo: s.into(), sector: sec.into(), ..Default::default() },
            sesiones: 300,
            retorno_1a: NAN,
            retorno_3a: NAN,
            cagr,
            vol: 0.2,
            vol_1a: NAN,
            sharpe: NAN,
            max_dd: -0.1,
            calmar: NAN,
            beta: NAN,
            corr_mercado: NAN,
            mov_extremos: 0,
        };
        let r = calcular_resumen_sector(&[est("A", "Tech", 0.1), est("B", "Tech", 0.3), est("C", "Energy", 0.2), est("D", "", 0.9)]);
        assert_eq!(r.iter().map(|x| (x.sector.as_str(), x.empresas)).collect::<Vec<_>>(), [("Energy", 1), ("Tech", 2)]);
        assert!((r[1].cagr - 0.2).abs() < 1e-12 && (r[1].vol - 0.2).abs() < 1e-12 && r[1].beta.is_nan());
    }
}
