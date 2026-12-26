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
use crate::config::{self, Config, FundPeriod, Panel};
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

/// Por cada (inicio, fin) conserva el hecho presentado más recientemente (reexpresiones); solo numéricos de los formularios pedidos y
/// presentados desde el corte. Salen ordenados por fin e inicio.
pub fn ultimos<'a>(hechos: &'a [Hecho], formularios: &HashSet<String>, corte: &str) -> Vec<&'a Hecho> {
    let mut por: HashMap<(&str, &str), &Hecho> = HashMap::new();
    for h in hechos {
        if !formularios.contains(&h.form) || h.filed.as_str() < corte || h.numero().is_none() {
            continue;
        }
        let k = (h.start.as_str(), h.end.as_str());
        if let Some(p) = por.get(&k) {
            if p.filed > h.filed || (p.filed == h.filed && p.accn >= h.accn) {
                continue;
            }
        }
        por.insert(k, h);
    }
    let mut out: Vec<&Hecho> = por.into_values().collect();
    out.sort_by(|a, b| a.end.cmp(&b.end).then(a.start.cmp(&b.start)));
    out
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

/// Filas (Symbol, CIK, PeriodEnd, PeriodType y una columna por métrica, en el orden de la configuración). Los períodos que terminan antes
/// del corte quedarían incompletos: sus informes originales no se descargan. Un dato ausente queda vacío; nunca se rellena ni se deriva.
pub fn tabla_fundamentales(simbolo: &str, cik: &str, d: &CompanyFacts, cfg: &Panel, formularios: &HashSet<String>, corte: &str) -> Vec<Vec<String>> {
    let f = &cfg.fundamentals;
    let nm = f.metrics.len();
    let mut flujos: BTreeMap<(String, usize), Vec<String>> = BTreeMap::new();
    let mut saldos: HashMap<String, Vec<String>> = HashMap::new();
    for (m, metrica) in f.metrics.iter().enumerate() {
        for concepto in &metrica.concepts {
            let hechos = d.hechos(&metrica.taxonomy, concepto, &metrica.unit);
            if hechos.is_empty() {
                continue;
            }
            for h in ultimos(hechos, formularios, corte) {
                let celdas: &mut Vec<String> = if metrica.kind == config::KIND_FLOW && !h.start.is_empty() {
                    let Some(p) = periodo_de(&f.periods, &h.start, &h.end) else { continue };
                    flujos.entry((h.end.clone(), p)).or_insert_with(|| vec![String::new(); nm])
                } else if metrica.kind == config::KIND_STOCK && h.start.is_empty() {
                    saldos.entry(h.end.clone()).or_insert_with(|| vec![String::new(); nm])
                } else {
                    continue;
                };
                if celdas[m].is_empty() {
                    celdas[m] = h.numero().unwrap_or_default();
                }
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
            let url = cfg_panel.sec.facts_url.replace("{cik}", &format!("{cik:010}"));
            let d: CompanyFacts = cli.json(&url).await?;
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
