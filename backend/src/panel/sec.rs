// Etapa SEC: baja los companyfacts de EDGAR de cada empresa y genera la tabla de fundamentales y los hechos de acciones. El contacto del
// solicitante va en cada pedido (la SEC lo exige) y solo se envía a sec.gov.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use chrono::{NaiveDate, Utc};
use rohoo::parallel_map;
use serde::Deserialize;
use serde_json::value::RawValue;

use super::empresas::{empresas, simbolo_yahoo};
use super::sec_http::ClienteSec;
use super::{escribir_csv, miles, Informe, Opciones, FECHA, FILE_ACCIONES, FILE_FUNDAMENTALES};
use crate::config::{self, Config, FundMetric, FundPeriod, Panel};
use crate::{dateutil, errs, jsonnum};

// ---- companyfacts de la SEC -------------------------------------------------------------------------------------------------

/// JSON de la SEC: taxonomía → concepto → unidad → hechos.
#[derive(Debug, Default, Deserialize)]
pub struct CompanyFacts {
    #[serde(default)]
    pub facts: HashMap<String, HashMap<String, Concepto>>,
}

#[derive(Debug, Default, Deserialize)]
pub struct Concepto {
    #[serde(default)]
    pub units: HashMap<String, Vec<Hecho>>,
}

#[derive(Debug, Deserialize)]
pub struct Hecho {
    #[serde(default)]
    pub start: String,
    #[serde(default)]
    pub end: String,
    pub val: Option<Box<RawValue>>,
    #[serde(default)]
    pub accn: String,
    #[serde(default)]
    pub form: String,
    #[serde(default)]
    pub filed: String,
}

impl Hecho {
    /// El valor como texto si el hecho es numérico. Los enteros conservan su texto; los decimales se normalizan a la representación más
    /// corta.
    pub fn numero(&self) -> Option<String> {
        let v = self.val.as_ref()?.get().trim();
        let c = v.as_bytes().first()?;
        if *c != b'-' && !c.is_ascii_digit() {
            return None;
        }
        if v.contains(['.', 'e', 'E']) {
            return v.parse::<f64>().ok().map(jsonnum::fixed);
        }
        Some(v.to_string())
    }
}

/// Por cada (inicio, fin) conserva el hecho presentado más recientemente (reexpresiones), salvo que un año completo del 10-K manda sobre
/// uno de un 10-Q posterior (contexto mal etiquetado); solo numéricos de los formularios pedidos y presentados desde el corte. Salen ordenados por fin e inicio.
pub fn ultimos<'a>(hechos: &'a [Hecho], formularios: &HashSet<String>, corte: &str) -> Vec<&'a Hecho> {
    let mut por: HashMap<(&str, &str), &Hecho> = HashMap::new();
    for h in hechos {
        if !formularios.contains(&h.form) || h.filed.as_str() < corte || h.numero().is_none() {
            continue;
        }
        let k = (h.start.as_str(), h.end.as_str());
        if let Some(p) = por.get(&k) {
            let anual = es_anual(&h.start, &h.end);
            if (anual && p.form == FORM_ANUAL, &p.filed, &p.accn) >= (anual && h.form == FORM_ANUAL, &h.filed, &h.accn) {
                continue;
            }
        }
        por.insert(k, h);
    }
    let mut out: Vec<&Hecho> = por.into_values().collect();
    out.sort_by(|a, b| a.end.cmp(&b.end).then(a.start.cmp(&b.start)));
    out
}

const FORM_ANUAL: &str = "10-K";

fn es_anual(inicio: &str, fin: &str) -> bool {
    let f = |s: &str| NaiveDate::parse_from_str(s, FECHA).ok();
    matches!((f(inicio), f(fin)), (Some(a), Some(b)) if (b - a).num_days() >= 350)
}

// Conceptos de acciones que usa la valoración: la portada del informe (dei), el balance y el promedio ponderado diluido.
pub const CONCEPTO_PORTADA: &str = "EntityCommonStockSharesOutstanding";
pub const CONCEPTO_BALANCE: &str = "CommonStockSharesOutstanding";
pub const CONCEPTO_DILUIDA: &str = "WeightedAverageNumberOfDilutedSharesOutstanding";

/// Hecho de acciones tal como lo presentó la empresa (sin deduplicar: la valoración elige por presentación).
#[derive(Debug, Clone, PartialEq)]
pub struct FilaAccion {
    pub concepto: String,
    pub inicio: String,
    pub fin: String,
    pub valor: String,
    pub presentado: String,
    pub accession: String,
}

impl CompanyFacts {
    /// Hechos de acciones (unidad `shares`) de los formularios pedidos y presentados desde el corte.
    pub fn acciones(&self, formularios: &HashSet<String>, corte: &str) -> Vec<FilaAccion> {
        let mut out = Vec::new();
        let taxonomias: BTreeSet<&String> = self.facts.keys().collect();
        for t in taxonomias {
            for concepto in [CONCEPTO_BALANCE, CONCEPTO_DILUIDA, CONCEPTO_PORTADA] {
                let Some(c) = self.facts[t].get(concepto) else { continue };
                for h in c.units.get("shares").into_iter().flatten() {
                    if !formularios.contains(&h.form) || h.filed.as_str() < corte {
                        continue;
                    }
                    let Some(v) = h.numero() else { continue };
                    out.push(FilaAccion { concepto: concepto.into(), inicio: h.start.clone(), fin: h.end.clone(), valor: v, presentado: h.filed.clone(), accession: h.accn.clone() });
                }
            }
        }
        out
    }

    /// Suma los hechos de un CIK anterior de la misma empresa.
    pub fn unir(&mut self, otro: CompanyFacts) {
        for (taxonomia, conceptos) in otro.facts {
            let t = self.facts.entry(taxonomia).or_default();
            for (nombre, c) in conceptos {
                let destino = t.entry(nombre).or_default();
                for (unidad, hechos) in c.units {
                    destino.units.entry(unidad).or_default().extend(hechos);
                }
            }
        }
    }

    fn hechos(&self, taxonomia: &str, concepto: &str, unidad: &str) -> &[Hecho] {
        self.facts.get(taxonomia).and_then(|t| t.get(concepto)).and_then(|c| c.units.get(unidad)).map_or(&[], Vec::as_slice)
    }
}

// ---- tabla de fundamentales -------------------------------------------------------------------------------------------------

/// Clasifica un hecho de flujo por su duración en días; `None` si no corresponde a ningún período configurado.
fn periodo_de(periodos: &[FundPeriod], inicio: &str, fin: &str) -> Option<usize> {
    let a = NaiveDate::parse_from_str(inicio, FECHA).ok()?;
    let b = NaiveDate::parse_from_str(fin, FECHA).ok()?;
    let dias = (b - a).num_days();
    periodos.iter().position(|p| dias >= p.min_days && dias <= p.max_days)
}

/// Clave de un hecho dentro de una métrica: (fin, período) en los flujos; (fin, 0) en los saldos.
type Clave = (String, usize);
type Serie = BTreeMap<Clave, String>;

/// Un candidato menor que esta fracción del mayor es un ingreso parcial, no el total.
const PARTE_MINIMA: f64 = 0.75;
/// Cobertura de períodos recientes, respecto del candidato más completo, para que uno preferido sirva de base.
const COBERTURA_MINIMA: f64 = 0.8;
/// Ventana de «recientes»: un concepto abandonado no debe ganar por su historia.
const DIAS_RECIENTES: i64 = 730;
/// Diferencia con la base que admite otro candidato para completar sus huecos.
const MISMA_BASE: f64 = 0.05;
/// Redondeos aceptados al comparar un año con sus acumulados.
const TOLERANCIA: f64 = 0.03;

/// Valor de cada período según un concepto; si hay dos inicios para el mismo cierre gana el primero.
fn serie(d: &CompanyFacts, metrica: &FundMetric, concepto: &str, cfg: &Panel, formularios: &HashSet<String>, corte: &str) -> Serie {
    let mut out = Serie::new();
    for h in ultimos(d.hechos(&metrica.taxonomy, concepto, &metrica.unit), formularios, corte) {
        let clave = if metrica.kind == config::KIND_FLOW && !h.start.is_empty() {
            let Some(p) = periodo_de(&cfg.fundamentals.periods, &h.start, &h.end) else { continue };
            (h.end.clone(), p)
        } else if metrica.kind == config::KIND_STOCK && h.start.is_empty() {
            (h.end.clone(), 0)
        } else {
            continue;
        };
        out.entry(clave).or_insert_with(|| h.numero().unwrap_or_default());
    }
    out
}

fn como_numero(s: &str) -> f64 {
    s.parse().unwrap_or(f64::NAN)
}

/// Suma período a período, solo donde están todos los conceptos.
fn suma(partes: &[Serie], primero_domina: bool) -> Serie {
    let Some((primera, resto)) = partes.split_first() else { return Serie::new() };
    primera
        .iter()
        .filter_map(|(k, v)| {
            let a = como_numero(v);
            let b: f64 = resto.iter().map(|s| s.get(k).map(|x| como_numero(x))).sum::<Option<f64>>()?;
            (!primero_domina || a > b).then(|| (k.clone(), format!("{:.0}", a + b)))
        })
        .collect()
}

fn mediana_razon(a: &Serie, b: impl Fn(&Clave) -> Option<f64>) -> Option<f64> {
    let mut r: Vec<f64> = a.iter().filter_map(|(k, v)| b(k).map(|x| como_numero(v) / x)).filter(|r| r.is_finite()).collect();
    r.sort_by(f64::total_cmp);
    r.get(r.len() / 2).copied()
}

/// La base de la empresa es el primer candidato (en orden de preferencia) que no sea un total parcial y cubra casi tantos períodos
/// recientes como el más completo. Los demás solo completan huecos si coinciden con la base donde ambos tienen dato, o si nunca se solapan (cambio de
/// concepto): mezclar bases distintas entre trimestres y años daría TTM y crecimientos falsos.
fn base_unica(mut candidatos: Vec<Serie>, respaldo: Vec<Serie>) -> Serie {
    candidatos.retain(|c| !c.is_empty());
    let mut maximos: BTreeMap<Clave, f64> = BTreeMap::new();
    for (k, v) in candidatos.iter().flatten() {
        let m = maximos.entry(k.clone()).or_insert(f64::MIN);
        *m = m.max(como_numero(v));
    }
    let completos: Vec<bool> = candidatos.iter().map(|c| mediana_razon(c, |k| maximos.get(k).copied()).is_none_or(|r| r >= PARTE_MINIMA)).collect();
    let fecha = |s: &str| NaiveDate::parse_from_str(s, FECHA).ok();
    let corte = maximos.keys().filter_map(|(fin, _)| fecha(fin)).max().map(|f| f - chrono::Duration::days(DIAS_RECIENTES));
    let recientes: Vec<usize> = candidatos.iter().map(|c| c.keys().filter(|(fin, _)| fecha(fin) >= corte).count()).collect();
    let cobertura = recientes.iter().zip(&completos).filter(|(_, ok)| **ok).map(|(n, _)| *n).max().unwrap_or(0);
    let elegido = (0..candidatos.len()).find(|&i| completos[i] && recientes[i] as f64 >= COBERTURA_MINIMA * cobertura as f64);
    let mut salida = match elegido {
        Some(i) => candidatos.remove(i),
        None => Serie::new(),
    };
    let base = salida.clone();
    for otro in candidatos.into_iter().chain(respaldo) {
        if mediana_razon(&otro, |k| base.get(k).map(|b| como_numero(b))).is_none_or(|r| (r - 1.0).abs() <= MISMA_BASE) {
            for (k, v) in otro {
                salida.entry(k).or_insert(v);
            }
        }
    }
    salida
}

/// Un candidato de `concepts`: un concepto o una suma «A + B» («A > + B»: solo si A supera a B).
fn candidato(texto: &str, leer: &dyn Fn(&str) -> Serie) -> Serie {
    let partes: Vec<Serie> = texto.split('+').map(|c| leer(c.trim().trim_end_matches('>').trim())).collect();
    match partes.len() {
        1 => partes.into_iter().next().unwrap_or_default(),
        _ => suma(&partes, texto.contains('>')),
    }
}

/// Corrige o descarta los acumulados imposibles: un año menor que sus 9 o 6 meses y, en los pagos, un signo negativo. Los períodos van en
/// orden de duración creciente.
fn depurar(serie: &mut Serie, metrica: &FundMetric, periodos: &[FundPeriod]) {
    let Some(anual) = periodos.len().checked_sub(1) else { return };
    let fecha = |s: &str| NaiveDate::parse_from_str(s, FECHA).ok();
    let claves: Vec<Clave> = serie.keys().cloned().collect();
    // Los acumulados del mismo año fiscal que un cierre: terminan (duración del año − duración del acumulado) antes.
    let previo = |s: &Serie, (fin, p): &Clave| -> Option<f64> {
        let f = fecha(fin)?;
        s.iter()
            .filter(|((e, q), _)| {
                let Some(e) = fecha(e) else { return false };
                let dif = (f - e).num_days();
                // El período 0 (un trimestre) no es un acumulado del año.
                *q > 0 && *q < *p && dif >= periodos[*p].min_days - periodos[*q].max_days && dif <= periodos[*p].max_days - periodos[*q].min_days
            })
            .map(|(_, v)| como_numero(v).abs())
            .reduce(f64::max)
    };
    if metrica.outflow {
        for k in &claves {
            let x = como_numero(&serie[k]);
            if x < 0.0 {
                if previo(serie, k).is_some_and(|m| -x >= m * (1.0 - TOLERANCIA)) {
                    let v = serie[k].trim_start_matches('-').to_string();
                    serie.insert(k.clone(), v);
                } else {
                    serie.remove(k);
                }
            }
        }
    }
    if metrica.cumulative {
        for k in claves.iter().filter(|k| k.1 == anual) {
            if serie.get(k).is_some_and(|v| previo(serie, k).is_some_and(|m| como_numero(v) < m * (1.0 - TOLERANCIA))) {
                serie.remove(k);
            }
        }
    }
}

/// Filas (Symbol, CIK, PeriodEnd, PeriodType y una columna por métrica, en el orden de la configuración). Los períodos que terminan antes
/// del corte quedarían incompletos: sus informes originales no se descargan. Un dato ausente queda vacío; solo se derivan las sumas
/// configuradas.
pub fn tabla_fundamentales(simbolo: &str, cik: &str, d: &CompanyFacts, cfg: &Panel, formularios: &HashSet<String>, corte: &str) -> Vec<Vec<String>> {
    let f = &cfg.fundamentals;
    let nm = f.metrics.len();
    let mut flujos: BTreeMap<Clave, Vec<String>> = BTreeMap::new();
    let mut saldos: HashMap<String, Vec<String>> = HashMap::new();
    for (m, metrica) in f.metrics.iter().enumerate() {
        let leer = |c: &str| serie(d, metrica, c, cfg, formularios, corte);
        let mut valores = if metrica.total {
            let candidatos = metrica.concepts.iter().map(|c| candidato(c, &leer)).collect();
            base_unica(candidatos, metrica.fallback.iter().map(|c| leer(c)).collect())
        } else {
            let mut todos = Serie::new();
            for c in &metrica.concepts {
                for (k, v) in leer(c) {
                    todos.entry(k).or_insert(v);
                }
            }
            todos
        };
        if metrica.kind == config::KIND_FLOW {
            depurar(&mut valores, metrica, &f.periods);
            for (k, v) in valores {
                flujos.entry(k).or_insert_with(|| vec![String::new(); nm])[m] = v;
            }
        } else {
            for ((fin, _), v) in valores {
                saldos.entry(fin).or_insert_with(|| vec![String::new(); nm])[m] = v;
            }
        }
    }
    flujos
        .iter()
        .filter(|((fin, _), _)| fin.as_str() >= corte)
        .map(|((fin, p), celdas)| {
            let mut fila = vec![simbolo.to_string(), cik.to_string(), fin.clone(), f.periods[*p].name.clone()];
            for (m, metrica) in f.metrics.iter().enumerate() {
                fila.push(if metrica.kind == config::KIND_FLOW { celdas[m].clone() } else { saldos.get(fin).map(|s| s[m].clone()).unwrap_or_default() });
            }
            fila
        })
        .collect()
}

// ---- etapa ------------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct EntradaTicker {
    cik_str: i64,
    ticker: String,
}

struct ResultadoSec {
    fund: Vec<Vec<String>>,
    acc: Vec<FilaAccion>,
}

/// Corre la etapa y escribe `sec_fundamentales.csv` y `sec_acciones.csv`.
pub async fn sec(cfg: &Config, o: &Opciones) -> Result<Informe> {
    let inicio = Instant::now();
    let sc = &cfg.panel.sec;
    let contacto = sc.contact();
    if contacto.is_empty() {
        return Err(errs::PAN_SIN_CONTACTO.error(format!("define {} o [panel.sec] user_agent", config::SEC_USER_AGENT_ENV)));
    }
    let anios = if o.anios > 0 { o.anios } else { sc.years };
    let cli = ClienteSec::new(&contacto, Duration::from_secs(sc.timeout_s as u64), Duration::from_millis(sc.interval_ms as u64), sc.retries, Duration::from_millis(sc.retry_wait_ms as u64))?;

    let es = empresas(cfg, o).await.map_err(|e| anyhow!("lista de empresas: {e}"))?;
    let tickers: HashMap<String, EntradaTicker> = cli.json(&sc.tickers_url).await.map_err(|e| anyhow!("tickers de la SEC: {e}"))?;
    let ciks: HashMap<String, i64> = tickers.values().map(|t| (t.ticker.to_uppercase(), t.cik_str)).collect();
    let corte = dateutil::day(dateutil::add_months_overflow(Utc::now().date_naive(), -12 * anios as i32));
    let formularios: HashSet<String> = sc.forms.iter().cloned().collect();

    let mut tareas: Vec<(String, i64)> = Vec::new();
    let mut fallidos: Vec<String> = Vec::new();
    for e in &es {
        match ciks.get(&simbolo_yahoo(&e.simbolo)) {
            Some(cik) => tareas.push((e.simbolo.clone(), *cik)),
            None => {
                log::debug!("Panel: sec: {}: sin CIK en la SEC", e.simbolo);
                fallidos.push(format!("{}: sin CIK", e.simbolo));
            }
        }
    }
    log::info!("Panel: sec: {} símbolos, formularios {} desde {corte}, {} tareas", tareas.len(), sc.forms.join(" y "), sc.workers);

    let res = parallel_map(tareas.clone(), sc.workers as usize, |(simbolo, cik)| {
        let (cli, cfg_panel, formularios, corte) = (&cli, &cfg.panel, &formularios, corte.as_str());
        async move {
            let url = |cik: i64| cfg_panel.sec.facts_url.replace("{cik}", &format!("{cik:010}"));
            let mut d: CompanyFacts = cli.json(&url(cik)).await?;
            for anterior in cfg_panel.sec.predecessors.get(&simbolo).into_iter().flatten() {
                d.unir(cli.json(&url(*anterior)).await?);
            }
            Ok::<_, anyhow::Error>(ResultadoSec { fund: tabla_fundamentales(&simbolo, &cik.to_string(), &d, cfg_panel, formularios, corte), acc: d.acciones(formularios, corte) })
        }
    })
    .await;

    let (ruta_fund, ruta_acc) = (o.ruta(cfg, FILE_FUNDAMENTALES), o.ruta(cfg, FILE_ACCIONES));
    let mut cab: Vec<String> = ["Symbol", "CIK", "PeriodEnd", "PeriodType"].map(String::from).to_vec();
    cab.extend(cfg.panel.fundamentals.metrics.iter().map(|m| m.name.clone()));
    let (mut n_fund, mut n_acc, mut procesados) = (0, 0, 0);
    let mut ok: Vec<(&String, ResultadoSec)> = Vec::new();
    for ((simbolo, _), r) in tareas.iter().zip(res) {
        match r {
            Err(e) => {
                let m = format!("{simbolo}: {e}");
                log::debug!("Panel: sec: {m}");
                fallidos.push(m);
            }
            Ok(r) => {
                log::debug!("Panel: sec: {simbolo}: {} períodos, {} hechos de acciones", r.fund.len(), r.acc.len());
                procesados += 1;
                ok.push((simbolo, r));
            }
        }
    }
    // Con demasiados símbolos fallidos no se reemplaza el resultado anterior por uno incompleto.
    if fallidos.len() as i64 > cfg.panel.max_failed {
        return Err(errs::PAN_POCOS.error(format!("sec: {} símbolos fallidos (máximo {}), p. ej. {}", fallidos.len(), cfg.panel.max_failed, fallidos[0])));
    }
    escribir_csv(&ruta_fund, |wf| {
        wf.write_record(&cab)?;
        for (_, r) in &ok {
            for fila in &r.fund {
                wf.write_record(fila)?;
            }
            n_fund += r.fund.len();
        }
        Ok(())
    })?;
    escribir_csv(&ruta_acc, |wa| {
        wa.write_record(["Symbol", "Concept", "Start", "End", "Value", "Filed", "Accession"])?;
        for (s, r) in &ok {
            for a in &r.acc {
                wa.write_record([s.as_str(), &a.concepto, &a.inicio, &a.fin, &a.valor, &a.presentado, &a.accession])?;
            }
            n_acc += r.acc.len();
        }
        Ok(())
    })?;
    if !fallidos.is_empty() {
        log::warn!("{}", errs::PAN_SIN_DATOS.msg(format!("sec: {} símbolos sin datos: {fallidos:?}", fallidos.len())));
    }
    log::info!("Panel: sec: {} períodos en {}, {} hechos de acciones en {}, {} fallidos", miles(n_fund), ruta_fund.display(), miles(n_acc), ruta_acc.display(), fallidos.len());
    Ok(Informe {
        etapa: "sec".into(),
        procesados,
        fallidos,
        duracion: inicio.elapsed(),
        detalle: vec![format!("{} períodos → {}", miles(n_fund), ruta_fund.display()), format!("{} hechos de acciones → {}", miles(n_acc), ruta_acc.display())],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(json: &str) -> CompanyFacts {
        serde_json::from_str(json).unwrap()
    }

    fn formularios() -> HashSet<String> {
        ["10-K", "10-Q"].iter().map(|s| s.to_string()).collect()
    }

    const SAMPLE: &str = r#"{"facts": {
      "us-gaap": {
        "Revenues": {"units": {"USD": [
          {"start": "2024-01-01", "end": "2024-03-31", "val": 100, "accn": "A1", "form": "10-Q", "filed": "2024-05-01"},
          {"start": "2024-01-01", "end": "2024-03-31", "val": 110, "accn": "A2", "form": "10-Q", "filed": "2024-08-01"},
          {"start": "2024-01-01", "end": "2024-06-30", "val": 250.5, "accn": "A2", "form": "10-Q", "filed": "2024-08-01"},
          {"start": "2024-01-01", "end": "2024-12-31", "val": 1000, "accn": "A3", "form": "10-K", "filed": "2025-02-01"},
          {"start": "2024-01-01", "end": "2024-09-30", "val": 400, "accn": "A4", "form": "8-K", "filed": "2024-11-01"},
          {"start": "2020-01-01", "end": "2020-03-31", "val": 5, "accn": "A0", "form": "10-Q", "filed": "2020-05-01"}
        ]}},
        "Assets": {"units": {"USD": [{"end": "2024-12-31", "val": 5000, "accn": "A3", "form": "10-K", "filed": "2025-02-01"}]}}
      },
      "dei": {"EntityCommonStockSharesOutstanding": {"units": {"shares": [{"end": "2025-01-20", "val": 1.5e9, "accn": "A3", "form": "10-K", "filed": "2025-02-01"}]}}}
    }}"#;

    fn config_panel() -> Panel {
        let mut p = Config::default().panel;
        p.fundamentals.metrics.retain(|m| m.name == "Revenue" || m.name == "TotalAssets");
        p
    }

    #[test]
    fn numeric_values_keep_integer_text_and_shorten_decimals() {
        let d = facts(SAMPLE);
        let h = d.hechos("us-gaap", "Revenues", "USD");
        assert_eq!(h[2].numero().as_deref(), Some("250.5"));
        assert_eq!(h[0].numero().as_deref(), Some("100"));
        let e = facts(r#"{"facts":{"dei":{"X":{"units":{"shares":[{"val":1.5e9},{"val":"texto"},{"val":null}]}}}}}"#);
        let hs = e.hechos("dei", "X", "shares");
        assert_eq!(hs[0].numero().as_deref(), Some("1500000000"));
        assert!(hs[1].numero().is_none() && hs[2].numero().is_none());
    }

    #[test]
    fn latest_restatement_wins_and_old_or_foreign_forms_are_dropped() {
        let d = facts(SAMPLE);
        let u = ultimos(d.hechos("us-gaap", "Revenues", "USD"), &formularios(), "2022-01-01");
        let vals: Vec<(&str, String)> = u.iter().map(|h| (h.end.as_str(), h.numero().unwrap())).collect();
        assert_eq!(vals, [("2024-03-31", "110".to_string()), ("2024-06-30", "250.5".to_string()), ("2024-12-31", "1000".to_string())]);
    }

    #[test]
    fn wide_table_places_flows_by_duration_and_stocks_by_date() {
        let d = facts(SAMPLE);
        let filas = tabla_fundamentales("ABC", "123", &d, &config_panel(), &formularios(), "2022-01-01");
        let fila = |fin: &str, p: &str| filas.iter().find(|f| f[2] == fin && f[3] == p).unwrap().clone();
        assert_eq!(filas[0][..4], ["ABC", "123", "2024-03-31", "Q"]);
        assert_eq!(fila("2024-03-31", "Q")[4], "110");
        assert_eq!(fila("2024-06-30", "6M")[4], "250.5");
        let anual = fila("2024-12-31", "FY");
        assert_eq!((anual[4].as_str(), anual[5].as_str()), ("1000", "5000"));
        assert!(fila("2024-03-31", "Q")[5].is_empty());
        assert!(filas.iter().all(|f| f[2].as_str() >= "2022-01-01"));
    }

    /// Serie de períodos con cierre `(fin, índice de período, valor)`.
    fn s(puntos: &[(&str, usize, f64)]) -> Serie {
        puntos.iter().map(|(f, p, v)| ((f.to_string(), *p), v.to_string())).collect()
    }

    #[test]
    fn partial_revenue_never_becomes_the_base_and_bases_are_not_mixed() {
        let total = s(&[("2025-03-31", 0, 100.0), ("2025-12-31", 3, 400.0)]);
        let parcial = s(&[("2025-03-31", 0, 10.0), ("2025-06-30", 0, 11.0), ("2025-12-31", 3, 40.0)]);
        assert_eq!(base_unica(vec![parcial.clone(), total.clone()], vec![]), total);
        // Otro candidato completa un hueco solo si coincide con la base.
        let casi = s(&[("2025-03-31", 0, 101.0), ("2025-06-30", 0, 102.0), ("2025-12-31", 3, 402.0)]);
        let b = base_unica(vec![total.clone()], vec![casi]);
        assert_eq!(b[&("2025-06-30".to_string(), 0)], "102");
        assert_eq!(base_unica(vec![total.clone()], vec![parcial]), total);
        // Un concepto abandonado hace años no desplaza al vigente.
        let viejo = s(&[("2021-12-31", 3, 500.0), ("2021-09-30", 2, 370.0), ("2021-06-30", 1, 250.0), ("2021-03-31", 0, 120.0)]);
        let vigente = s(&[("2025-03-31", 0, 100.0), ("2025-06-30", 1, 210.0)]);
        assert_eq!(base_unica(vec![viejo, vigente], vec![])[&("2025-03-31".to_string(), 0)], "100");
    }

    #[test]
    fn sums_need_every_part_and_leases_only_count_when_dominant() {
        let leer = |c: &str| match c {
            "A" => s(&[("2025-03-31", 0, 90.0), ("2025-06-30", 0, 5.0)]),
            "B" => s(&[("2025-03-31", 0, 10.0), ("2025-06-30", 0, 50.0), ("2025-09-30", 0, 1.0)]),
            _ => Serie::new(),
        };
        assert_eq!(candidato("A + B", &leer), s(&[("2025-03-31", 0, 100.0), ("2025-06-30", 0, 55.0)]));
        assert_eq!(candidato("A > + B", &leer), s(&[("2025-03-31", 0, 100.0)]));
        assert_eq!(candidato("A", &leer), leer("A"));
    }

    #[test]
    fn impossible_years_are_blanked_and_payment_signs_need_support() {
        let cfg = Config::default().panel.fundamentals;
        let metrica = |n: &str| cfg.metrics.iter().find(|m| m.name == n).unwrap();
        let mut ing = s(&[("2025-09-30", 2, 600.0), ("2025-12-31", 3, 180.0), ("2024-09-30", 2, 500.0), ("2024-12-31", 3, 700.0)]);
        depurar(&mut ing, metrica("Revenue"), &cfg.periods);
        assert_eq!(ing.keys().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["2024-09-30", "2024-12-31", "2025-09-30"]);
        let mut div = s(&[("2025-09-30", 2, 160.0), ("2025-12-31", 3, -208.0), ("2023-12-31", 3, -5.0)]);
        depurar(&mut div, metrica("DividendsPaid"), &cfg.periods);
        assert_eq!(div, s(&[("2025-09-30", 2, 160.0), ("2025-12-31", 3, 208.0)]));
    }

    #[test]
    fn a_full_year_from_the_10k_beats_a_later_10q_and_predecessors_are_joined() {
        let mut d = facts(r#"{"facts":{"us-gaap":{"Revenues":{"units":{"USD":[
            {"start":"2025-01-01","end":"2025-12-31","val":900,"accn":"A","form":"10-K","filed":"2026-02-01"},
            {"start":"2025-01-01","end":"2025-12-31","val":180,"accn":"B","form":"10-Q","filed":"2026-04-01"}]}}}}}"#);
        d.unir(facts(r#"{"facts":{"us-gaap":{"Revenues":{"units":{"USD":[{"start":"2024-01-01","end":"2024-12-31","val":800,"accn":"C","form":"10-K","filed":"2025-02-01"}]}}}}}"#));
        let u = ultimos(d.hechos("us-gaap", "Revenues", "USD"), &formularios(), "2022-01-01");
        assert_eq!(u.iter().map(|h| h.numero().unwrap()).collect::<Vec<_>>(), ["800", "900"]);
    }

    #[test]
    fn share_facts_come_from_the_cover_balance_and_diluted_average() {
        let acc = facts(SAMPLE).acciones(&formularios(), "2022-01-01");
        assert_eq!(acc.len(), 1);
        assert_eq!((acc[0].concepto.as_str(), acc[0].valor.as_str(), acc[0].accession.as_str()), (CONCEPTO_PORTADA, "1500000000", "A3"));
        assert!(facts(SAMPLE).acciones(&formularios(), "2026-01-01").is_empty());
    }

    #[test]
    fn duration_classifies_periods() {
        let ps = config_panel().fundamentals.periods;
        assert_eq!(periodo_de(&ps, "2024-01-01", "2024-03-31").map(|i| ps[i].name.as_str()), Some("Q"));
        assert_eq!(periodo_de(&ps, "2024-01-01", "2024-12-31").map(|i| ps[i].name.as_str()), Some("FY"));
        assert!(periodo_de(&ps, "2024-01-01", "2024-02-15").is_none() && periodo_de(&ps, "x", "y").is_none());
    }
}
