// Carteras de gestores (13F-HR de SEC EDGAR). La etapa baja las posiciones de gestores conocidos por trimestre (una foto trimestral con
// hasta 45 días de retraso: solo acciones de EE. UU., sin posiciones cortas, efectivo ni bonos) y el análisis las empareja con el S&P 500
// por nombre, calcula los cambios entre trimestres y el consenso.
//
// Usa el mismo contacto y ritmo que la etapa SEC (el límite es por IP).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use chrono::NaiveDate;
use regex::Regex;
use rohoo::parallel_map;
use serde::{Deserialize, Serialize};

use super::empresas::Empresa;
use super::estadistica::{fp, NAN};
use super::indicadores::Split;
use super::sec_http::ClienteSec;
use super::{escribir_csv, miles, Informe, Opciones, FECHA, FILE_CARTERAS};
use crate::config::{self, Config, Manager, Panel, PanelHoldings, PanelPortfolio};
use crate::{dateutil, errs, logx};

// ---- tabla de posiciones (informationTable) ---------------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Posicion13F {
    pub emisor: String,
    pub clase: String,
    pub cusip: String,
    pub valor: u64,
    pub acciones: u64,
    pub tipo: String,
    pub put_call: String,
}

fn desescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn numero_13f(s: &str) -> u64 {
    s.replace(',', "").parse().unwrap_or(0)
}

/// Nombre de la etiqueta sin barra, atributos ni prefijo de espacio de nombres: `ns1:infoTable` e `infoTable` son lo mismo.
fn nombre_etiqueta(marca: &str) -> &str {
    let marca = marca.trim_start_matches('/');
    let fin = marca.find([' ', '\t', '\n', '\r', '/']).unwrap_or(marca.len());
    let marca = &marca[..fin];
    marca.rsplit_once(':').map_or(marca, |(_, n)| n)
}

/// Extrae las posiciones del XML. La tabla es plana y sencilla, así que se recorre por etiquetas: se ignora el prefijo de espacio de
/// nombres y los atributos.
pub fn leer_tabla_13f(xml: &str) -> Vec<Posicion13F> {
    let mut posiciones = Vec::new();
    let mut actual: Option<Posicion13F> = None;
    let mut resto = xml;
    while let Some(inicio) = resto.find('<') {
        let Some(fin) = resto[inicio..].find('>') else { break };
        let marca = &resto[inicio + 1..inicio + fin];
        resto = &resto[inicio + fin + 1..];
        if marca.starts_with('?') || marca.starts_with('!') {
            continue;
        }
        if marca.starts_with('/') {
            if nombre_etiqueta(marca) == "infoTable" {
                if let Some(a) = actual.take() {
                    posiciones.push(a);
                }
            }
            continue;
        }
        // El texto que sigue a una etiqueta de apertura pertenece a ella.
        let etiqueta = nombre_etiqueta(marca);
        if etiqueta == "infoTable" && !marca.ends_with('/') {
            actual = Some(Posicion13F::default());
        }
        let Some(a) = actual.as_mut() else { continue };
        let texto = resto.split('<').next().unwrap_or("");
        let valor = desescape(texto.trim());
        match etiqueta {
            "nameOfIssuer" => a.emisor = valor,
            "titleOfClass" => a.clase = valor,
            "cusip" => a.cusip = valor.to_uppercase(),
            "value" => a.valor = numero_13f(&valor),
            "sshPrnamt" => a.acciones = numero_13f(&valor),
            "sshPrnamtType" => a.tipo = valor,
            "putCall" => a.put_call = valor,
            _ => {}
        }
    }
    posiciones
}

// ---- descarga de la etapa ---------------------------------------------------------------------------------------------------

/// Respuesta de `submissions` de la SEC: columnas paralelas con las presentaciones recientes.
#[derive(Deserialize, Default)]
struct Envio {
    #[serde(default)]
    filings: EnvioFilings,
}

#[derive(Deserialize, Default)]
struct EnvioFilings {
    #[serde(default)]
    recent: EnvioRecent,
}

#[derive(Deserialize, Default)]
struct EnvioRecent {
    #[serde(default, rename = "accessionNumber")]
    accession: Vec<String>,
    #[serde(default, rename = "filingDate")]
    presentado: Vec<String>,
    #[serde(default, rename = "reportDate")]
    periodo: Vec<String>,
    #[serde(default)]
    form: Vec<String>,
}

#[derive(Clone)]
struct Presentacion {
    periodo: String,
    presentado: String,
    accession: String,
}

/// Últimos `n` trimestres con un 13F-HR original; si hay varios del mismo trimestre, el más reciente.
fn ultimas_presentaciones(e: &Envio, n: usize) -> Vec<Presentacion> {
    let r = &e.filings.recent;
    let mut por: HashMap<&str, Presentacion> = HashMap::new();
    for i in 0..r.form.len() {
        if r.form[i] != "13F-HR" || i >= r.periodo.len() || i >= r.presentado.len() || i >= r.accession.len() {
            continue;
        }
        let nueva = Presentacion { periodo: r.periodo[i].clone(), presentado: r.presentado[i].clone(), accession: r.accession[i].clone() };
        if por.get(r.periodo[i].as_str()).is_none_or(|a| a.presentado < nueva.presentado) {
            por.insert(&r.periodo[i], nueva);
        }
    }
    let mut out: Vec<Presentacion> = por.into_values().collect();
    out.sort_by(|a, b| b.periodo.cmp(&a.periodo));
    out.truncate(n);
    out
}

/// Multiplicador del valor y si hubo corrección. Hasta el 3 de enero de 2023 el valor se informaba en miles de dólares; desde entonces,
/// en dólares. Aun así hay gestores que siguen usando miles: se detecta por el precio mediano implícito (valor / acciones), que en
/// dólares ronda las decenas o cientos y en miles queda por debajo de 1.
fn unidades_valor(periodo: &str, posiciones: &[Posicion13F], precio_minimo: f64) -> (u64, bool) {
    let base: u64 = if periodo < "2023-01-01" { 1000 } else { 1 };
    let mut precios: Vec<f64> = posiciones.iter().filter(|p| p.tipo == "SH" && p.acciones > 0 && p.put_call.is_empty()).map(|p| (p.valor * base) as f64 / p.acciones as f64).collect();
    precios.sort_by(f64::total_cmp);
    if !precios.is_empty() && precios[precios.len() / 2] < precio_minimo {
        return (base * 1000, true);
    }
    (base, false)
}

/// Suma las posiciones repetidas de un mismo título (CUSIP y opción): un gestor reparte sus posiciones entre sub-gestores y cuentas.
fn agregar(posiciones: Vec<Posicion13F>) -> Vec<Posicion13F> {
    let mut idx: HashMap<(String, String), usize> = HashMap::new();
    let mut out: Vec<Posicion13F> = Vec::new();
    for p in posiciones {
        let k = (p.cusip.clone(), p.put_call.clone());
        match idx.get(&k) {
            Some(&i) => {
                out[i].valor += p.valor;
                out[i].acciones += p.acciones;
            }
            None => {
                idx.insert(k, out.len());
                out.push(p);
            }
        }
    }
    out
}

/// Posición agregada de un gestor en un trimestre.
struct Fila13F {
    gestor: String,
    cik: i64,
    periodo: String,
    presentado: String,
    accession: String,
    p: Posicion13F,
}

#[derive(Deserialize, Default)]
struct IndiceDir {
    #[serde(default)]
    directory: IndiceItems,
}

#[derive(Deserialize, Default)]
struct IndiceItems {
    #[serde(default)]
    item: Vec<IndiceItem>,
}

#[derive(Deserialize)]
struct IndiceItem {
    name: String,
}

async fn leer_presentacion(cli: &ClienteSec, pc: &PanelPortfolio, g: &Manager, accession: &str) -> Result<Vec<Posicion13F>> {
    let cik = g.cik.to_string();
    let idx: IndiceDir = cli.json(&pc.index_url.replace("{cik}", &cik).replace("{accession}", accession)).await?;
    // La tabla de posiciones es el XML que no es el documento principal.
    for a in &idx.directory.item {
        if !a.name.ends_with(".xml") || a.name == "primary_doc.xml" {
            continue;
        }
        let url = pc.file_url.replace("{cik}", &cik).replace("{accession}", accession).replace("{archivo}", &a.name);
        let ps = leer_tabla_13f(&cli.texto(&url).await?);
        if !ps.is_empty() {
            return Ok(ps);
        }
    }
    bail!("no se encontró la tabla de posiciones")
}

async fn descargar_gestor(cli: &ClienteSec, pc: &PanelPortfolio, g: &Manager) -> Result<(Vec<Fila13F>, usize)> {
    let e: Envio = cli.json(&pc.submissions_url.replace("{cik}", &format!("{:010}", g.cik))).await?;
    let pres = ultimas_presentaciones(&e, pc.quarters as usize);
    if pres.is_empty() {
        bail!("sin 13F-HR en las presentaciones recientes");
    }
    let (mut filas, mut en_miles) = (Vec::new(), 0);
    for pr in &pres {
        let posiciones = match leer_presentacion(cli, pc, g, &pr.accession.replace('-', "")).await {
            Ok(p) => p,
            Err(e) => {
                log::warn!("{}", errs::PAN_CARTERA.msg(format!("{} {}: {e}", g.name, pr.periodo)));
                continue;
            }
        };
        let (k, corregido) = unidades_valor(&pr.periodo, &posiciones, pc.min_median_price);
        if corregido && pr.periodo.as_str() >= "2023-01-01" {
            en_miles += 1;
        }
        for mut p in agregar(posiciones) {
            p.valor *= k;
            filas.push(Fila13F { gestor: g.name.clone(), cik: g.cik, periodo: pr.periodo.clone(), presentado: pr.presentado.clone(), accession: pr.accession.clone(), p });
        }
    }
    if filas.is_empty() {
        bail!("ningún 13F-HR se pudo leer");
    }
    Ok((filas, en_miles))
}

/// Corre la etapa y escribe carteras.csv: una fila por gestor, trimestre y título.
pub async fn carteras(cfg: &Config, o: &Opciones) -> Result<Informe> {
    let inicio = Instant::now();
    let (sc, pc) = (&cfg.panel.sec, &cfg.panel.portfolios);
    let contacto = sc.contact();
    if contacto.is_empty() {
        return Err(errs::PAN_SIN_CONTACTO.error(format!("define {} o [panel.sec] user_agent", config::SEC_USER_AGENT_ENV)));
    }
    let cli = ClienteSec::new(&contacto, Duration::from_secs(sc.timeout_s as u64), Duration::from_millis(sc.interval_ms as u64), sc.retries, Duration::from_millis(sc.retry_wait_ms as u64))?;
    let mut gestores = pc.managers.clone();
    if o.limite > 0 {
        gestores.truncate(o.limite);
    }
    log::info!("Panel: carteras: {} gestores, {} trimestres cada uno, {} tareas", gestores.len(), pc.quarters, pc.workers);
    let res = parallel_map(gestores.clone(), pc.workers as usize, |g| {
        let cli = &cli;
        async move { descargar_gestor(cli, pc, &g).await }
    })
    .await;

    let (mut fallidos, mut en_miles): (Vec<String>, Vec<Vec<String>>) = (vec![], vec![]);
    let mut ultimos: Vec<(String, String)> = Vec::new();
    let mut n_filas = 0;
    let ruta = o.ruta(cfg, FILE_CARTERAS);
    escribir_csv(&ruta, |w| {
        w.write_record(["Manager", "CIK", "Period", "Filed", "Accession", "Issuer", "Class", "CUSIP", "Value", "Shares", "ShareType", "PutCall"])?;
        for (g, r) in gestores.iter().zip(res) {
            let (mut filas, miles_n) = match r {
                Ok(x) => x,
                Err(e) => {
                    let m = format!("{}: {e}", g.name);
                    log::warn!("{}", errs::PAN_CARTERA.msg(&m));
                    fallidos.push(m);
                    continue;
                }
            };
            if miles_n > 0 {
                en_miles.push(vec![g.name.clone(), miles_n.to_string()]);
            }
            filas.sort_by(|a, b| a.periodo.cmp(&b.periodo).then(b.p.valor.cmp(&a.p.valor)));
            ultimos.push((g.name.clone(), filas[filas.len() - 1].periodo.clone()));
            for f in &filas {
                w.write_record([
                    f.gestor.as_str(),
                    &f.cik.to_string(),
                    &f.periodo,
                    &f.presentado,
                    &f.accession,
                    &f.p.emisor,
                    &f.p.clase,
                    &f.p.cusip,
                    &f.p.valor.to_string(),
                    &f.p.acciones.to_string(),
                    &f.p.tipo,
                    &f.p.put_call,
                ])?;
            }
            n_filas += filas.len();
        }
        Ok(())
    })?;
    // Un gestor cuyo último 13F es anterior al del resto (dejó de presentar o se atrasó) se avisa.
    let reciente = ultimos.iter().map(|(_, p)| p.as_str()).max().unwrap_or("").to_string();
    logx::warn_table(&["Gestor", "Trimestres corregidos"], &en_miles, &errs::PAN_DATO.msg(format!("{} gestores informaron valores en miles de dólares (corregidos)", en_miles.len())));
    let atrasados: Vec<Vec<String>> = ultimos.iter().filter(|(_, p)| *p < reciente).map(|(n, p)| vec![n.clone(), p.clone(), reciente.clone()]).collect();
    logx::warn_table(&["Gestor", "Último 13F", "El resto llega al"], &atrasados, &errs::PAN_DATO.msg(format!("{} gestores con el último 13F anterior al del resto", atrasados.len())));
    log::info!("Panel: carteras: {} posiciones de {} gestores en {}, {} fallidos", miles(n_filas), ultimos.len(), ruta.display(), fallidos.len());
    Ok(Informe {
        etapa: "carteras".into(),
        procesados: gestores.len() - fallidos.len(),
        duracion: inicio.elapsed(),
        detalle: vec![format!("{} posiciones de {} gestores → {}", miles(n_filas), ultimos.len(), ruta.display())],
        fallidos,
    })
}

// ---- emparejamiento de emisores con el S&P 500 ------------------------------------------------------------------------------

const SIGLAS: [&str; 14] = ["LLC", "LP", "NV", "SA", "AG", "PLC", "ETF", "USA", "US", "ADR", "REIT", "SE", "KK", "UK"];

/// Une los nombres normalizados de las empresas del S&P 500 con su símbolo.
pub struct Emparejador {
    cfg: PanelHoldings,
    suf: HashSet<String>,
    mapa: HashMap<String, String>,
}

fn re(pat: &'static str, cell: &'static std::sync::OnceLock<Regex>) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).expect("regex"))
}

impl Emparejador {
    /// Clave comparable de un nombre de emisor: sin puntuación, abreviaturas expandidas y sin sufijos societarios.
    pub fn normalizar(&self, nombre: &str) -> String {
        static PAREN: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        static SEP: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        static SIMB: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        let t = re(r"\(.*?\)", &PAREN).replace_all(&nombre.to_uppercase(), " ").into_owned(); // «(Class A)» y similares
        let t = re(r"[-/]", &SEP).replace_all(&t, " ").into_owned();
        let t = re(r"[^A-Z0-9 ]", &SIMB).replace_all(&t, "").into_owned();
        let mut fichas: Vec<String> = t.split_whitespace().map(|f| self.cfg.abbreviations.get(f).cloned().unwrap_or_else(|| f.to_string())).collect();
        if let Some(i) = fichas.iter().position(|f| f == "FORMERLY") {
            fichas.truncate(i); // «ELEVANCE HEALTH INC FORMERLY ANTHEM»: se queda con el nombre actual
        }
        while fichas.last().is_some_and(|f| self.suf.contains(f)) {
            fichas.pop();
        }
        while fichas.first().is_some_and(|f| f == "THE") {
            fichas.remove(0);
        }
        fichas.join(" ")
    }

    /// Mapa nombre normalizado → símbolo. Con varias clases (Alphabet A y C) queda la primera de la lista y las equivalencias manuales
    /// tienen prioridad.
    pub fn new(empresas: &[Empresa], cfg: &PanelHoldings) -> Self {
        let mut e = Emparejador { cfg: cfg.clone(), suf: cfg.suffixes.iter().cloned().collect(), mapa: HashMap::new() };
        for em in empresas {
            let k = e.normalizar(&em.nombre);
            e.mapa.entry(k).or_insert_with(|| em.simbolo.clone());
        }
        for (clave, simbolo) in &cfg.alias {
            let k = e.normalizar(clave);
            e.mapa.insert(k, simbolo.clone());
        }
        e
    }

    /// Símbolo del S&P 500 para el nombre de un 13F, o "". Si no hay coincidencia exacta y el nombre llega al límite de ancho del
    /// formulario (cortado a ~30 caracteres), se acepta el único nombre del S&P que lo continúa.
    pub fn emparejar(&self, bruto: &str) -> String {
        let clave = self.normalizar(bruto);
        if let Some(t) = self.mapa.get(&clave) {
            return t.clone();
        }
        if bruto.chars().count() as i64 >= self.cfg.name_width_13f - 2 {
            let cands: BTreeSet<&String> = self.mapa.iter().filter(|(k, _)| k.starts_with(&clave)).map(|(_, t)| t).collect();
            if cands.len() == 1 {
                return (*cands.iter().next().expect("uno")).clone();
            }
            // El nombre cortado puede arrastrar un fragmento del sufijo («... ENTERTAINMENT IN»).
            let recortes: BTreeSet<&String> = self.mapa.iter().filter(|(k, _)| clave.starts_with(&format!("{k} ")) && clave.len() - k.len() <= 4).map(|(_, t)| t).collect();
            if recortes.len() == 1 {
                return (*recortes.iter().next().expect("uno")).clone();
            }
        }
        String::new()
    }
}

/// Identificador para la dirección de la página: «Warren Buffett» → «warren-buffett».
pub fn slug_de(texto: &str) -> String {
    static NO_SLUG: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    re(r"[^a-z0-9]+", &NO_SLUG).replace_all(&texto.to_lowercase(), "-").trim_matches('-').to_string()
}

fn capitalizar(p: &str) -> String {
    let mut cs = p.to_lowercase().chars().collect::<Vec<_>>();
    if let Some(c) = cs.first_mut() {
        *c = c.to_uppercase().next().unwrap_or(*c);
    }
    cs.into_iter().collect()
}

/// Los 13F traen los nombres en mayúsculas; se pasan a formato de título salvo siglas conocidas.
pub fn nombre_visible(bruto: &str) -> String {
    if bruto != bruto.to_uppercase() {
        return bruto.to_string();
    }
    bruto.split_whitespace().map(|p| if SIGLAS.contains(&p) { p.to_string() } else { capitalizar(p) }).collect::<Vec<_>>().join(" ")
}

// ---- cambios y consenso -----------------------------------------------------------------------------------------------------

/// Emisor de un gestor en un trimestre, con las clases de acciones unidas.
#[derive(Debug, Clone)]
struct PosicionEmisor {
    id: String,
    ticker: String,
    emisor: String,
    clases: String,
    valor: f64,
    acciones: f64,
}

#[derive(Debug, Clone, Default)]
struct FilaCartera {
    manager: String,
    period: String,
    filed: String,
    issuer: String,
    class: String,
    put_call: String,
    value: f64,
    shares: f64,
}

/// Una fila por emisor (se unen las clases de acciones y se omiten las opciones), de mayor a menor valor.
fn agregar_emisores(filas: &[&FilaCartera], em: &Emparejador, nombres: &HashMap<String, String>) -> Vec<PosicionEmisor> {
    let mut cache: HashMap<&str, String> = HashMap::new();
    let mut orden: Vec<String> = Vec::new();
    let mut grupos: HashMap<String, (String, Vec<&FilaCartera>)> = HashMap::new();
    for f in filas {
        if !f.put_call.is_empty() {
            continue;
        }
        let t = cache.entry(&f.issuer).or_insert_with(|| em.emparejar(&f.issuer)).clone();
        let id = if t.is_empty() { em.normalizar(&f.issuer) } else { t.clone() }; // sin ticker, el emisor se identifica por su nombre normalizado
        grupos
            .entry(id.clone())
            .or_insert_with(|| {
                orden.push(id.clone());
                (t, vec![])
            })
            .1
            .push(f);
    }
    let mut out: Vec<PosicionEmisor> = orden
        .iter()
        .map(|id| {
            let (tick, fs) = &grupos[id];
            let mut mayor = fs[0];
            let (mut clases, mut valor, mut acciones) = (BTreeSet::new(), 0.0, 0.0);
            for f in fs {
                if f.value > mayor.value {
                    mayor = f;
                }
                if !f.class.is_empty() {
                    clases.insert(f.class.as_str());
                }
                valor += f.value;
                acciones += f.shares;
            }
            let texto: String = clases.into_iter().collect::<Vec<_>>().join(", ").chars().take(60).collect();
            let emisor = if tick.is_empty() { nombre_visible(&mayor.issuer) } else { nombres.get(tick).cloned().unwrap_or_default() };
            PosicionEmisor { id: id.clone(), ticker: tick.clone(), emisor, clases: texto, valor, acciones }
        })
        .collect();
    out.sort_by(|a, b| b.valor.total_cmp(&a.valor));
    out
}

/// Factor acumulado de los splits de un símbolo posteriores a `desde` y hasta `hasta` (incluido).
fn factor_splits_entre(splits: &HashMap<String, Vec<Split>>, ticker: &str, desde: NaiveDate, hasta: NaiveDate) -> f64 {
    if ticker.is_empty() {
        return 1.0;
    }
    splits.get(ticker).into_iter().flatten().filter(|s| s.fecha > desde && s.fecha <= hasta).map(|s| s.ratio).product()
}

// Estados de una posición frente al trimestre anterior.
const ESTADO_NUEVA: &str = "nueva";
const ESTADO_AUMENTADA: &str = "aumentada";
const ESTADO_REDUCIDA: &str = "reducida";
const ESTADO_IGUAL: &str = "igual";

#[derive(Clone)]
struct CambioPos {
    /// Vacío en el primer trimestre.
    estado: &'static str,
    variacion: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Vendida {
    pub ticker: Option<String>,
    pub emisor: String,
    pub valor_anterior: Option<f64>,
}

fn ptr_texto(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}

/// Compara las posiciones actuales con las del trimestre anterior (en acciones, ajustadas por los splits ocurridos desde entonces) y
/// lista las vendidas por completo.
fn cambios_cartera(anterior: &[PosicionEmisor], actual: &[PosicionEmisor], splits: &HashMap<String, Vec<Split>>, f_ant: NaiveDate, f_act: NaiveDate, tol: f64) -> (HashMap<String, CambioPos>, Vec<Vendida>) {
    let previas: HashMap<&str, f64> = anterior.iter().map(|p| (p.id.as_str(), p.acciones)).collect();
    let mut estados = HashMap::new();
    for f in actual {
        let Some(prev) = previas.get(f.id.as_str()) else {
            estados.insert(f.id.clone(), CambioPos { estado: ESTADO_NUEVA, variacion: NAN });
            continue;
        };
        let antes = prev * factor_splits_entre(splits, &f.ticker, f_ant, f_act);
        let v = if antes > 0.0 { f.acciones / antes - 1.0 } else { NAN };
        let estado = if v.is_nan() || v.abs() <= tol {
            ESTADO_IGUAL
        } else if v > 0.0 {
            ESTADO_AUMENTADA
        } else {
            ESTADO_REDUCIDA
        };
        estados.insert(f.id.clone(), CambioPos { estado, variacion: v });
    }
    let actuales: HashSet<&str> = actual.iter().map(|f| f.id.as_str()).collect();
    let vendidas = anterior.iter().filter(|f| !actuales.contains(f.id.as_str())).map(|f| Vendida { ticker: ptr_texto(&f.ticker), emisor: f.emisor.clone(), valor_anterior: fp(f.valor, 0) }).collect();
    (estados, vendidas)
}

fn parse_num(s: &str) -> f64 {
    s.parse().unwrap_or(NAN)
}

// ---- JSON de las carteras ---------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct PosicionJson {
    pub ticker: Option<String>,
    pub emisor: String,
    pub clases: String,
    pub valor: Option<f64>,
    pub acciones: Option<f64>,
    pub peso: Option<f64>,
    pub estado: Option<String>,
    pub variacion: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PeriodoCarteraJson {
    pub periodo: String,
    pub presentado: String,
    pub valor_total: Option<f64>,
    pub n_posiciones: usize,
    pub n_opciones: usize,
    pub valor_sp500: Option<f64>,
    pub posiciones: Vec<PosicionJson>,
    pub vendidas: Vec<Vendida>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GestorArchivoJson {
    pub id: String,
    pub slug: String,
    pub nombre: String,
    pub persona: String,
    pub vigente: bool,
    pub periodos: Vec<PeriodoCarteraJson>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TopJson {
    pub ticker: Option<String>,
    pub emisor: String,
    pub peso: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GestorResumenJson {
    pub id: String,
    pub slug: String,
    pub nombre: String,
    pub persona: String,
    pub cik: i64,
    pub ultimo_periodo: String,
    pub presentado: String,
    pub vigente: bool,
    pub valor_total: Option<f64>,
    pub n_posiciones: usize,
    pub concentracion_top10: Option<f64>,
    pub pct_sp500: Option<f64>,
    pub top: Vec<TopJson>,
    pub n_nuevas: usize,
    pub n_vendidas: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct GestorEnEmisorJson {
    pub slug: String,
    pub nombre: String,
    pub peso: Option<f64>,
    pub estado: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RepetidaJson {
    pub ticker: Option<String>,
    pub emisor: String,
    pub valor: Option<f64>,
    pub gestores: Vec<GestorEnEmisorJson>,
    pub n_gestores: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct MovimientoJson {
    pub ticker: Option<String>,
    pub emisor: String,
    pub nuevas: i64,
    pub aumentadas: i64,
    pub reducidas: i64,
    pub vendidas: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct GestorEnTickerJson {
    pub slug: String,
    pub nombre: String,
    pub persona: String,
    pub peso: Option<f64>,
    pub estado: Option<String>,
    /// Cambio de acciones frente al trimestre anterior.
    pub variacion: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CarterasJson {
    pub gestores: Vec<GestorResumenJson>,
    pub ultimo_periodo: String,
    pub repetidas: Vec<RepetidaJson>,
    pub compras: Vec<MovimientoJson>,
    pub ventas: Vec<MovimientoJson>,
    pub por_ticker: BTreeMap<String, Vec<GestorEnTickerJson>>,
}

/// Archivos del contrato de carteras: el resumen y un archivo por gestor (clave: CIK).
pub struct ResultadoCarteras {
    pub resumen: CarterasJson,
    pub gestor: BTreeMap<String, GestorArchivoJson>,
}

/// Movimientos de un emisor entre los gestores vigentes; lo crea (y registra su orden) la primera vez.
fn movimiento<'a>(movs: &'a mut HashMap<String, MovimientoJson>, orden: &mut Vec<String>, clave: &str, ticker: &str, emisor: &str) -> &'a mut MovimientoJson {
    movs.entry(clave.to_string()).or_insert_with(|| {
        orden.push(clave.to_string());
        MovimientoJson { ticker: ptr_texto(ticker), emisor: emisor.to_string(), nuevas: 0, aumentadas: 0, reducidas: 0, vendidas: 0 }
    })
}

struct RegConsenso {
    ticker: String,
    emisor: String,
    valor: f64,
    gestores: Vec<GestorEnEmisorJson>,
}

/// Arma el contrato de carteras con los 13F (filas de `carteras.csv` con su cabecera), las empresas del S&P 500 y los splits.
pub fn construir_carteras(filas_csv: &[csv::StringRecord], empresas: &[Empresa], splits: &HashMap<String, Vec<Split>>, cfg: &Panel) -> ResultadoCarteras {
    let h = &cfg.holdings;
    let em = Emparejador::new(empresas, h);
    let nombres: HashMap<String, String> = empresas.iter().map(|e| (e.simbolo.clone(), e.nombre.clone())).collect();
    let info: HashMap<String, &Manager> = cfg.portfolios.managers.iter().map(|g| (g.cik.to_string(), g)).collect();
    let col: HashMap<&str, usize> = filas_csv.first().map(|c| c.iter().enumerate().map(|(i, n)| (n, i)).collect()).unwrap_or_default();
    let texto = |f: &csv::StringRecord, c: &str| col.get(c).and_then(|i| f.get(*i)).unwrap_or("").to_string();

    // Filas agrupadas por gestor (CIK) en orden de aparición.
    let (mut ciks, mut por_cik): (Vec<String>, HashMap<String, Vec<FilaCartera>>) = (vec![], HashMap::new());
    let mut ultimo_global = String::new();
    for f in filas_csv.iter().skip(1) {
        let cik = texto(f, "CIK");
        if !por_cik.contains_key(&cik) {
            ciks.push(cik.clone());
        }
        let fc = FilaCartera {
            manager: texto(f, "Manager"),
            period: texto(f, "Period"),
            filed: texto(f, "Filed"),
            issuer: texto(f, "Issuer"),
            class: texto(f, "Class"),
            put_call: texto(f, "PutCall"),
            value: parse_num(&texto(f, "Value")),
            shares: parse_num(&texto(f, "Shares")),
        };
        if fc.period > ultimo_global {
            ultimo_global = fc.period.clone();
        }
        por_cik.entry(cik).or_default().push(fc);
    }
    let t_ult = NaiveDate::parse_from_str(&ultimo_global, FECHA).unwrap_or_default();
    let limite = dateutil::day(t_ult - chrono::Duration::days(h.max_age_days));

    let mut res = ResultadoCarteras {
        resumen: CarterasJson { gestores: vec![], ultimo_periodo: String::new(), repetidas: vec![], compras: vec![], ventas: vec![], por_ticker: BTreeMap::new() },
        gestor: BTreeMap::new(),
    };
    let (mut orden_consenso, mut orden_mov): (Vec<String>, Vec<String>) = (vec![], vec![]);
    let (mut consenso, mut movs): (HashMap<String, RegConsenso>, HashMap<String, MovimientoJson>) = (HashMap::new(), HashMap::new());
    for cik in &ciks {
        let filas = &por_cik[cik];
        let cfg_g = info.get(cik);
        let ps: BTreeSet<&str> = filas.iter().map(|f| f.period.as_str()).collect();

        let mut historial: Vec<PeriodoCarteraJson> = Vec::new();
        let mut previo: Vec<PosicionEmisor> = Vec::new();
        let mut f_prev = NaiveDate::default();
        let mut ultima_pos: Vec<PosicionJson> = Vec::new();
        for (i, p) in ps.iter().enumerate() {
            let del_periodo: Vec<&FilaCartera> = filas.iter().filter(|f| f.period == *p).collect();
            let act = agregar_emisores(&del_periodo, &em, &nombres);
            let f_act = NaiveDate::parse_from_str(p, FECHA).unwrap_or_default();
            let total: f64 = act.iter().map(|a| a.valor).sum();
            let (estados, vendidas) = if i > 0 { cambios_cartera(&previo, &act, splits, f_prev, f_act, h.change_tolerance) } else { (HashMap::new(), vec![]) };
            let mut valor_sp500 = 0.0;
            let posiciones: Vec<PosicionJson> = act
                .iter()
                .map(|a| {
                    let e = estados.get(&a.id).cloned().unwrap_or(CambioPos { estado: "", variacion: NAN });
                    if !a.ticker.is_empty() {
                        valor_sp500 += a.valor;
                    }
                    PosicionJson {
                        ticker: ptr_texto(&a.ticker),
                        emisor: a.emisor.clone(),
                        clases: a.clases.clone(),
                        valor: fp(a.valor, 0),
                        acciones: fp(a.acciones, 0),
                        peso: if total != 0.0 { fp(a.valor / total, 6) } else { None },
                        estado: ptr_texto(e.estado),
                        variacion: fp(e.variacion, 4),
                    }
                })
                .collect();
            let opciones = del_periodo.iter().filter(|f| !f.put_call.is_empty()).count();
            historial.push(PeriodoCarteraJson {
                periodo: p.to_string(),
                presentado: del_periodo[0].filed.clone(),
                valor_total: fp(total, 0),
                n_posiciones: act.len(),
                n_opciones: opciones,
                valor_sp500: fp(valor_sp500, 0),
                posiciones: posiciones.clone(),
                vendidas,
            });
            ultima_pos = posiciones;
            previo = act;
            f_prev = f_act;
        }

        let ultimo = historial.last().expect("al menos un período").clone();
        let vigente = ultimo.periodo >= limite;
        let persona = cfg_g.map(|g| g.person.clone()).unwrap_or_default();
        let nombre = cfg_g.filter(|g| !g.name.is_empty()).map(|g| g.name.clone()).unwrap_or_else(|| filas[0].manager.clone());
        let slug = if persona.is_empty() { slug_de(&filas[0].manager) } else { slug_de(&persona) };
        let cik_n: i64 = cik.parse().unwrap_or(0);
        let conc: f64 = ultima_pos.iter().take(10).filter_map(|p| p.peso).sum();
        let pct = ultimo.valor_total.filter(|t| *t != 0.0).and_then(|t| fp(ultimo.valor_sp500.unwrap_or(0.0) / t, 4));
        let n_nuevas = ultima_pos.iter().filter(|p| p.estado.as_deref() == Some(ESTADO_NUEVA)).count();
        let top: Vec<TopJson> = ultima_pos.iter().take(5).map(|p| TopJson { ticker: p.ticker.clone(), emisor: p.emisor.clone(), peso: p.peso }).collect();
        res.resumen.gestores.push(GestorResumenJson {
            id: cik.clone(),
            slug: slug.clone(),
            nombre: nombre.clone(),
            persona: persona.clone(),
            cik: cik_n,
            ultimo_periodo: ultimo.periodo.clone(),
            presentado: ultimo.presentado.clone(),
            vigente,
            valor_total: ultimo.valor_total,
            n_posiciones: ultimo.n_posiciones,
            concentracion_top10: fp(conc, 4),
            pct_sp500: pct,
            top,
            n_nuevas,
            n_vendidas: ultimo.vendidas.len(),
        });
        res.gestor.insert(cik.clone(), GestorArchivoJson { id: cik.clone(), slug: slug.clone(), nombre: nombre.clone(), persona: persona.clone(), vigente, periodos: historial });

        // Índices para las páginas de consenso y para la ficha de cada empresa (solo gestores vigentes).
        if !vigente {
            continue;
        }
        for p in &ultima_pos {
            let ticker = p.ticker.clone().unwrap_or_default();
            let clave = if ticker.is_empty() { p.emisor.clone() } else { ticker.clone() };
            let reg = consenso.entry(clave.clone()).or_insert_with(|| {
                orden_consenso.push(clave.clone());
                RegConsenso { ticker: ticker.clone(), emisor: p.emisor.clone(), valor: 0.0, gestores: vec![] }
            });
            reg.valor += p.valor.unwrap_or(0.0);
            reg.gestores.push(GestorEnEmisorJson { slug: slug.clone(), nombre: nombre.clone(), peso: p.peso, estado: p.estado.clone() });
            if !ticker.is_empty() {
                res.resumen.por_ticker.entry(ticker.clone()).or_default().push(GestorEnTickerJson {
                    slug: slug.clone(),
                    nombre: nombre.clone(),
                    persona: persona.clone(),
                    peso: p.peso,
                    estado: p.estado.clone(),
                    variacion: p.variacion,
                });
            }
            let m = movimiento(&mut movs, &mut orden_mov, &clave, &ticker, &p.emisor);
            match p.estado.as_deref() {
                Some(ESTADO_NUEVA) => m.nuevas += 1,
                Some(ESTADO_AUMENTADA) => m.aumentadas += 1,
                Some(ESTADO_REDUCIDA) => m.reducidas += 1,
                _ => {}
            }
        }
        for v in &ultimo.vendidas {
            let ticker = v.ticker.clone().unwrap_or_default();
            let clave = if ticker.is_empty() { v.emisor.clone() } else { ticker.clone() };
            movimiento(&mut movs, &mut orden_mov, &clave, &ticker, &v.emisor).vendidas += 1;
        }
    }

    let mut repetidas: Vec<&RegConsenso> = orden_consenso.iter().map(|c| &consenso[c]).filter(|r| r.gestores.len() >= 2).collect();
    repetidas.sort_by(|a, b| b.gestores.len().cmp(&a.gestores.len()).then(b.valor.total_cmp(&a.valor)));
    let puntaje = |m: &MovimientoJson| m.nuevas + m.aumentadas - m.reducidas - m.vendidas;
    let (mut compras, mut ventas): (Vec<&MovimientoJson>, Vec<&MovimientoJson>) = (vec![], vec![]);
    for c in &orden_mov {
        let m = &movs[c];
        if m.nuevas + m.aumentadas > 0 {
            compras.push(m);
        }
        if m.reducidas + m.vendidas > 0 {
            ventas.push(m);
        }
    }
    compras.sort_by_key(|m| std::cmp::Reverse(puntaje(m)));
    ventas.sort_by_key(|m| puntaje(m));
    let n = h.consensus_top as usize;
    res.resumen.ultimo_periodo = ultimo_global;
    res.resumen.repetidas = repetidas
        .iter()
        .take(n)
        .map(|r| RepetidaJson { ticker: ptr_texto(&r.ticker), emisor: r.emisor.clone(), valor: fp(r.valor, 0), gestores: r.gestores.clone(), n_gestores: r.gestores.len() })
        .collect();
    res.resumen.compras = compras.iter().take(n).map(|m| (*m).clone()).collect();
    res.resumen.ventas = ventas.iter().take(n).map(|m| (*m).clone()).collect();
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<?xml version="1.0"?>
<ns1:informationTable xmlns:ns1="http://www.sec.gov/edgar/document/thirteenf/informationtable">
 <ns1:infoTable>
  <ns1:nameOfIssuer>APPLE INC</ns1:nameOfIssuer><ns1:titleOfClass>COM</ns1:titleOfClass><ns1:cusip>037833100</ns1:cusip>
  <ns1:value>75,126,000</ns1:value>
  <ns1:shrsOrPrnAmt><ns1:sshPrnamt>300000</ns1:sshPrnamt><ns1:sshPrnamtType>SH</ns1:sshPrnamtType></ns1:shrsOrPrnAmt>
 </ns1:infoTable>
 <ns1:infoTable>
  <ns1:nameOfIssuer>AT&amp;T INC</ns1:nameOfIssuer><ns1:titleOfClass>COM</ns1:titleOfClass><ns1:cusip>00206r102</ns1:cusip><ns1:value>500</ns1:value>
  <ns1:shrsOrPrnAmt><ns1:sshPrnamt>10</ns1:sshPrnamt><ns1:sshPrnamtType>SH</ns1:sshPrnamtType></ns1:shrsOrPrnAmt><ns1:putCall>Call</ns1:putCall>
 </ns1:infoTable>
</ns1:informationTable>"#;

    fn empresas() -> Vec<Empresa> {
        let e = |s: &str, n: &str| Empresa { simbolo: s.into(), nombre: n.into(), ..Default::default() };
        vec![e("AAPL", "Apple Inc."), e("T", "AT&T Inc."), e("GOOGL", "Alphabet Inc. (Class A)"), e("GOOG", "Alphabet Inc. (Class C)"), e("ELV", "Elevance Health")]
    }

    fn holdings() -> PanelHoldings {
        Config::default().panel.holdings
    }

    #[test]
    fn information_table_is_read_ignoring_namespaces_and_entities() {
        let ps = leer_tabla_13f(XML);
        assert_eq!(ps.len(), 2);
        assert_eq!(ps[0], Posicion13F { emisor: "APPLE INC".into(), clase: "COM".into(), cusip: "037833100".into(), valor: 75_126_000, acciones: 300_000, tipo: "SH".into(), put_call: String::new() });
        assert_eq!((ps[1].emisor.as_str(), ps[1].cusip.as_str(), ps[1].put_call.as_str()), ("AT&T INC", "00206R102", "Call"));
        assert!(leer_tabla_13f("<html></html>").is_empty());
    }

    #[test]
    fn values_in_thousands_are_detected_by_the_implicit_price() {
        let p = |valor, acciones| Posicion13F { valor, acciones, tipo: "SH".into(), ..Default::default() };
        assert_eq!(unidades_valor("2024-12-31", &[p(10_000, 100)], 2.0), (1, false));
        assert_eq!(unidades_valor("2024-12-31", &[p(50, 100)], 2.0), (1000, true));
        assert_eq!(unidades_valor("2022-12-31", &[p(50, 100_000)], 2.0), (1_000_000, true));
        assert_eq!(unidades_valor("2022-12-31", &[p(10_000, 100)], 2.0), (1000, false));
        assert_eq!(unidades_valor("2024-12-31", &[], 2.0), (1, false));
    }

    #[test]
    fn repeated_cusips_are_summed() {
        let p = |c: &str, v, a| Posicion13F { cusip: c.into(), valor: v, acciones: a, ..Default::default() };
        let a = agregar(vec![p("X", 10, 1), p("Y", 5, 2), p("X", 20, 3)]);
        assert_eq!(a.len(), 2);
        assert_eq!((a[0].valor, a[0].acciones), (30, 4));
    }

    #[test]
    fn latest_filing_per_quarter_wins() {
        let e = Envio {
            filings: EnvioFilings {
                recent: EnvioRecent {
                    accession: vec!["a1".into(), "a2".into(), "a3".into(), "a4".into()],
                    presentado: vec!["2025-02-01".into(), "2025-03-01".into(), "2025-05-01".into(), "2025-06-01".into()],
                    periodo: vec!["2024-12-31".into(), "2024-12-31".into(), "2025-03-31".into(), "2025-03-31".into()],
                    form: vec!["13F-HR".into(), "13F-HR".into(), "13F-HR".into(), "10-K".into()],
                },
            },
        };
        let u = ultimas_presentaciones(&e, 8);
        assert_eq!(u.iter().map(|p| p.accession.as_str()).collect::<Vec<_>>(), ["a3", "a2"]);
        assert_eq!(ultimas_presentaciones(&e, 1).len(), 1);
    }

    #[test]
    fn issuer_names_match_the_index_by_normalized_name() {
        let em = Emparejador::new(&empresas(), &holdings());
        assert_eq!(em.emparejar("APPLE INC"), "AAPL");
        assert_eq!(em.emparejar("AT&T INC"), "T");
        assert_eq!(em.emparejar("ALPHABET INC CL A"), "GOOGL");
        assert_eq!(em.emparejar("ELEVANCE HEALTH INC FORMERLY ANTHEM"), "ELV");
        assert_eq!(em.emparejar("THE APPLE CORP"), "AAPL");
        assert_eq!(em.emparejar("EMPRESA DESCONOCIDA"), "");
        assert_eq!(em.normalizar("Apple Inc. (Class A)"), "APPLE");
    }

    #[test]
    fn truncated_13f_names_match_when_unique() {
        let es = vec![
            Empresa { simbolo: "ARE".into(), nombre: "Alexandria Real Estate Equities".into(), ..Default::default() },
            Empresa { simbolo: "AMT".into(), nombre: "American Tower".into(), ..Default::default() },
        ];
        let em = Emparejador::new(&es, &holdings());
        // El formulario corta los nombres a 30 caracteres.
        assert_eq!(em.emparejar("ALEXANDRIA REAL ESTATE EQUITIE"), "ARE");
        assert_eq!(em.emparejar("ALEXANDRIA"), "");
        assert_eq!(em.emparejar("AMERICAN TOWER CORP NEW"), "AMT");
    }

    #[test]
    fn names_slugs_and_display() {
        assert_eq!(slug_de("Warren Buffett"), "warren-buffett");
        assert_eq!(slug_de("  Li  Lu! "), "li-lu");
        assert_eq!(nombre_visible("BERKSHIRE HATHAWAY LLC"), "Berkshire Hathaway LLC");
        assert_eq!(nombre_visible("Already Mixed"), "Already Mixed");
    }

    fn csv_fila(m: &str, cik: &str, per: &str, filed: &str, issuer: &str, clase: &str, valor: &str, acciones: &str) -> csv::StringRecord {
        csv::StringRecord::from(vec![m, cik, per, filed, "0001-23-45", issuer, clase, "X", valor, acciones, "SH", ""])
    }

    fn cabecera() -> csv::StringRecord {
        csv::StringRecord::from(vec!["Manager", "CIK", "Period", "Filed", "Accession", "Issuer", "Class", "CUSIP", "Value", "Shares", "ShareType", "PutCall"])
    }

    #[test]
    fn portfolio_history_states_and_consensus() {
        let mut cfg = Config::default().panel;
        cfg.portfolios.managers = vec![Manager { name: "Fondo Uno".into(), person: "Ana Uno".into(), cik: 1 }, Manager { name: "Fondo Dos".into(), person: "Beto Dos".into(), cik: 2 }];
        let filas = vec![
            cabecera(),
            csv_fila("F1", "1", "2024-09-30", "2024-11-14", "APPLE INC", "COM", "1000", "100"),
            csv_fila("F1", "1", "2024-09-30", "2024-11-14", "AT&T INC", "COM", "500", "50"),
            csv_fila("F1", "1", "2024-12-31", "2025-02-14", "APPLE INC", "COM", "1600", "200"),
            csv_fila("F1", "1", "2024-12-31", "2025-02-14", "EMPRESA RARA SA", "COM", "400", "10"),
            csv_fila("F2", "2", "2024-12-31", "2025-02-14", "APPLE INC", "COM", "3000", "300"),
        ];
        let r = construir_carteras(&filas, &empresas(), &HashMap::new(), &cfg);
        assert_eq!(r.resumen.ultimo_periodo, "2024-12-31");
        assert_eq!(r.resumen.gestores.iter().map(|g| g.slug.as_str()).collect::<Vec<_>>(), ["ana-uno", "beto-dos"]);
        let g1 = &r.gestor["1"];
        assert_eq!(g1.periodos.len(), 2);
        let ultimo = &g1.periodos[1];
        assert_eq!(ultimo.posiciones[0].ticker.as_deref(), Some("AAPL"));
        assert_eq!(ultimo.posiciones[0].estado.as_deref(), Some("aumentada"));
        assert_eq!(ultimo.posiciones[0].variacion, Some(1.0));
        assert_eq!(ultimo.posiciones[1].estado.as_deref(), Some("nueva"));
        assert_eq!(ultimo.posiciones[1].emisor, "Empresa Rara SA");
        assert_eq!(ultimo.vendidas.len(), 1);
        assert_eq!(ultimo.vendidas[0].ticker.as_deref(), Some("T"));
        assert_eq!(ultimo.valor_sp500, Some(1600.0));
        assert_eq!(r.resumen.gestores[0].n_nuevas, 1);
        assert_eq!(r.resumen.gestores[0].pct_sp500, Some(0.8));
        // Consenso: Apple la tienen los dos gestores.
        assert_eq!(r.resumen.repetidas.len(), 1);
        assert_eq!((r.resumen.repetidas[0].ticker.as_deref(), r.resumen.repetidas[0].n_gestores, r.resumen.repetidas[0].valor), (Some("AAPL"), 2, Some(4600.0)));
        assert_eq!(r.resumen.compras[0].ticker.as_deref(), Some("AAPL"));
        assert_eq!(r.resumen.ventas[0].ticker.as_deref(), Some("T"));
        assert_eq!(r.resumen.por_ticker["AAPL"].len(), 2);
    }

    #[test]
    fn stale_managers_do_not_count_in_the_consensus() {
        let cfg = Config::default().panel;
        let filas = vec![
            cabecera(),
            csv_fila("Viejo", "9", "2023-12-31", "2024-02-14", "APPLE INC", "COM", "1000", "100"),
            csv_fila("Nuevo", "8", "2024-12-31", "2025-02-14", "APPLE INC", "COM", "1000", "100"),
        ];
        let r = construir_carteras(&filas, &empresas(), &HashMap::new(), &cfg);
        assert!(!r.resumen.gestores[0].vigente && r.resumen.gestores[1].vigente);
        assert_eq!(r.resumen.por_ticker["AAPL"].len(), 1);
        assert!(r.resumen.repetidas.is_empty());
    }

    #[test]
    fn splits_between_quarters_adjust_the_previous_share_count() {
        let mk = |id: &str, tick: &str, acc: f64| PosicionEmisor { id: id.into(), ticker: tick.into(), emisor: id.into(), clases: String::new(), valor: 1.0, acciones: acc };
        let splits = HashMap::from([("AAPL".to_string(), vec![Split { fecha: dateutil::must_parse("2024-11-01"), ratio: 4.0 }])]);
        let (e, v) = cambios_cartera(&[mk("AAPL", "AAPL", 100.0), mk("X", "", 5.0)], &[mk("AAPL", "AAPL", 400.0)], &splits, dateutil::must_parse("2024-09-30"), dateutil::must_parse("2024-12-31"), 0.01);
        assert_eq!(e["AAPL"].estado, ESTADO_IGUAL);
        assert_eq!((v.len(), v[0].emisor.as_str(), v[0].ticker.clone()), (1, "X", None));
    }
}
