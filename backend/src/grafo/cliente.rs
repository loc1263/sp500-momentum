// Utilidades comunes de los extractores de la SEC: cliente HTTP con límite de velocidad, CIK, alias de empresas, texto de los informes y
// lectura y escritura de los JSON del grafo.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::path::Path;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use chrono::{Duration as Dias, Local};
use indexmap::IndexMap;
use regex::Regex;
use serde_json::{json, Map, Value};

use super::catalogo::{ALIAS, NODOS};
use crate::panel::ClienteSec;

const VENTANA_ANIOS: i64 = 3;
/// Fracción de empresas con error de descarga tolerada antes de abortar.
const MAX_FALLOS: f64 = 0.25;
/// Intentos por descarga ante cortes o límites de la SEC (429, 5xx), con espera creciente.
const REINTENTOS: i64 = 4;
/// La SEC permite 10 pedidos por segundo.
const ESPERA_ENTRE_PEDIDOS: Duration = Duration::from_millis(150);

pub const USER_AGENT_ENV: &str = "SEC_USER_AGENT";

// ---- JSON

/// Escribe `v` como `json.dumps(ensure_ascii=False)` de Python: con `indent` espacios por nivel, o compacto (`,` y `:`) sin sangría.
pub fn a_json(v: &Value, indent: Option<usize>) -> String {
    dumps(v, indent, ",", if indent.is_some() { ": " } else { ":" })
}

/// Como `json.dumps(v)` de Python con los separadores por defecto: una línea con «, » y «: ».
pub fn a_json_linea(v: &Value) -> String {
    dumps(v, None, ", ", ": ")
}

fn dumps(v: &Value, indent: Option<usize>, sep_item: &str, sep_clave: &str) -> String {
    fn nivel(v: &Value, indent: Option<usize>, sep: (&str, &str), prof: usize, out: &mut String) {
        let salto = |out: &mut String, p: usize| {
            if let Some(n) = indent {
                out.push('\n');
                out.push_str(&" ".repeat(n * p));
            }
        };
        match v {
            Value::Array(a) if !a.is_empty() => {
                out.push('[');
                for (i, x) in a.iter().enumerate() {
                    if i > 0 {
                        out.push_str(sep.0);
                    }
                    salto(out, prof + 1);
                    nivel(x, indent, sep, prof + 1, out);
                }
                salto(out, prof);
                out.push(']');
            }
            Value::Object(m) if !m.is_empty() => {
                out.push('{');
                for (i, (k, x)) in m.iter().enumerate() {
                    if i > 0 {
                        out.push_str(sep.0);
                    }
                    salto(out, prof + 1);
                    out.push_str(&serde_json::to_string(k).expect("clave"));
                    out.push_str(sep.1);
                    nivel(x, indent, sep, prof + 1, out);
                }
                salto(out, prof);
                out.push('}');
            }
            otro => out.push_str(&serde_json::to_string(otro).expect("valor")),
        }
    }
    let mut out = String::new();
    nivel(v, indent, (sep_item, sep_clave), 0, &mut out);
    out
}

/// JSON de `ruta`; `defecto` si el archivo no existe.
pub fn leer(ruta: &Path, defecto: Value) -> Result<Value> {
    match std::fs::read_to_string(ruta) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| anyhow!("{} no es un JSON válido: {e}", ruta.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(defecto),
        Err(e) => Err(e.into()),
    }
}

/// Escribe `datos` como JSON con LF y una línea final; crea las carpetas que falten. Así una corrida en Windows y otra en GitHub Actions
/// producen los mismos bytes y git no ve cambios donde no los hay.
pub fn escribir(ruta: &Path, datos: &Value, indent: Option<usize>) -> Result<()> {
    if let Some(dir) = ruta.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(ruta, a_json(datos, indent) + "\n")?;
    Ok(())
}

// ---- Alias

/// `{ticker: patrón del alias}`; `cualquiera` detecta de una vez si una frase nombra a alguna empresa.
pub struct Patrones {
    pub por_empresa: IndexMap<String, Regex>,
    pub cualquiera: Regex,
}

fn alternativa(alias: &[String]) -> String {
    alias.iter().map(|a| regex::escape(a)).collect::<Vec<_>>().join("|")
}

pub fn armar_patrones(alias: &IndexMap<String, Vec<String>>) -> Patrones {
    let por_empresa = alias.iter().map(|(t, al)| (t.clone(), Regex::new(&format!(r"\b(?:{})\b", alternativa(al))).expect("alias"))).collect();
    let mut todos: Vec<String> = alias.values().flatten().cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    todos.sort_by_key(|a| std::cmp::Reverse(a.chars().count()));
    Patrones { por_empresa, cualquiera: Regex::new(&format!(r"\b(?:{})\b", alternativa(&todos))).expect("alias") }
}

fn alias_base() -> IndexMap<String, Vec<String>> {
    ALIAS.iter().map(|(t, al)| (t.to_string(), al.iter().map(|a| a.to_string()).collect())).collect()
}

#[cfg(test)]
pub fn patrones_base() -> Patrones {
    armar_patrones(&alias_base())
}

/// Nombre comercial sin sufijos legales; `None` si queda demasiado corto o ambiguo.
pub fn nombre_corto(nombre: &str) -> Option<String> {
    let sufijos = Regex::new(r"(?i)[,.]?\s+(?:inc|corp|corporation|co|company|ltd|limited|plc|n\.v|holdings?|group|s\.a)\.?$").expect("sufijos");
    let mut nombre = nombre.to_string();
    loop {
        let nuevo = sufijos.replace_all(&nombre, "").trim_matches(|c| matches!(c, ' ' | ',' | '.')).to_string();
        if nuevo == nombre {
            break;
        }
        nombre = nuevo;
    }
    (nombre.chars().count() >= 5).then_some(nombre)
}

/// `str.title()` de Python: cada palabra con la inicial en mayúscula y el resto en minúscula.
pub fn titulo(s: &str) -> String {
    let mut previo_letra = false;
    s.chars()
        .map(|c| {
            let r: String = if previo_letra { c.to_lowercase().collect() } else { c.to_uppercase().collect() };
            previo_letra = c.is_alphabetic();
            r
        })
        .collect()
}

fn es_mayuscula(s: &str) -> bool {
    s.chars().any(char::is_alphabetic) && !s.chars().any(char::is_lowercase)
}

/// Suma el nombre vigente según la SEC, para que un cambio de nombre no deje de detectarse.
pub fn alias_con_nombres_sec(registro: &Map<String, Value>) -> IndexMap<String, Vec<String>> {
    let mut alias = alias_base();
    for (clave, datos) in registro {
        let Some(corto) = nombre_corto(datos.get("nombre").and_then(Value::as_str).unwrap_or("")) else { continue };
        let Some(lista) = alias.get_mut(clave) else { continue };
        let variantes = if es_mayuscula(&corto) { vec![corto.clone(), titulo(&corto)] } else { vec![corto] };
        for v in variantes {
            if !lista.contains(&v) {
                lista.push(v);
            }
        }
    }
    alias
}

// ---- Texto

/// Texto visible de un documento HTML: sin scripts, estilos ni el encabezado XBRL, con un espacio en cada corte de bloque.
pub fn html_a_texto(contenido: &str) -> String {
    const OMITIR: [&str; 3] = ["script", "style", "ix:header"];
    const BLOQUES: [&str; 10] = ["p", "div", "br", "tr", "li", "table", "h1", "h2", "h3", "h4"];
    let mut partes = String::new();
    let mut omitir = 0usize;
    let mut resto = contenido;
    while !resto.is_empty() {
        let Some(i) = resto.find('<') else {
            if omitir == 0 {
                partes.push_str(&html_escape::decode_html_entities(resto));
            }
            break;
        };
        if omitir == 0 {
            partes.push_str(&html_escape::decode_html_entities(&resto[..i]));
        }
        resto = &resto[i..];
        let cola = &resto[1..];
        if let Some(c) = cola.strip_prefix("!--") {
            resto = c.find("-->").map_or("", |j| &c[j + 3..]);
        } else if cola.starts_with('!') || cola.starts_with('?') {
            resto = cola.find('>').map_or("", |j| &cola[j + 1..]);
        } else if let Some(fin) = cola.strip_prefix('/') {
            let nombre: String = fin.chars().take_while(|c| !c.is_whitespace() && *c != '>').collect::<String>().to_lowercase();
            if OMITIR.contains(&nombre.as_str()) {
                omitir = omitir.saturating_sub(1);
            }
            resto = fin.find('>').map_or("", |j| &fin[j + 1..]);
        } else if cola.starts_with(|c: char| c.is_ascii_alphabetic()) {
            let nombre: String = cola.chars().take_while(|c| !c.is_whitespace() && !matches!(c, '/' | '>')).collect::<String>().to_lowercase();
            let (fin, autocierre) = fin_de_etiqueta(cola);
            resto = &cola[fin..];
            if OMITIR.contains(&nombre.as_str()) {
                omitir += 1;
                if autocierre {
                    omitir -= 1;
                } else if nombre != "ix:header" {
                    // script y style: su contenido es texto literal hasta el cierre
                    let cierre = format!("</{nombre}");
                    resto = resto.to_lowercase().find(&cierre).map_or("", |j| &resto[j..]);
                }
            } else if BLOQUES.contains(&nombre.as_str()) {
                partes.push(' ');
            }
        } else {
            if omitir == 0 {
                partes.push('<');
            }
            resto = cola;
        }
    }
    let unido = html_escape::decode_html_entities(&partes).into_owned();
    Regex::new(r"\s+").expect("espacios").replace_all(&unido, " ").trim().to_string()
}

/// Posición siguiente al `>` de una etiqueta de apertura (sin el `<`) y si se cierra a sí misma (`<br/>`); respeta las comillas.
fn fin_de_etiqueta(cola: &str) -> (usize, bool) {
    let mut comilla = None;
    let mut previo = ' ';
    for (i, c) in cola.char_indices() {
        match (comilla, c) {
            (Some(q), c) if c == q => comilla = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => comilla = Some(c),
            (None, '>') => return (i + 1, previo == '/'),
            _ => {}
        }
        previo = c;
    }
    (cola.len(), false)
}

// ---- Descargas

pub struct Sec {
    http: ClienteSec,
}

impl Sec {
    pub fn new(user_agent: &str) -> Result<Sec> {
        let http = ClienteSec::new(user_agent, Duration::from_secs(60), ESPERA_ENTRE_PEDIDOS, REINTENTOS, Duration::from_secs(2))?.solo_transitorios();
        Ok(Sec { http })
    }

    pub async fn get(&self, url: &str) -> Result<Vec<u8>> {
        self.http.bytes(url).await
    }

    async fn json(&self, url: &str) -> Result<Value> {
        self.http.json(url).await
    }

    /// Ticker → CIK de todas las empresas de la SEC.
    pub async fn tickers(&self) -> Result<IndexMap<String, i64>> {
        let datos = self.json("https://www.sec.gov/files/company_tickers.json").await?;
        Ok(datos.as_object().into_iter().flatten().filter_map(|(_, v)| Some((v.get("ticker")?.as_str()?.to_string(), v.get("cik_str")?.as_i64()?))).collect())
    }

    pub async fn empresa(&self, cik: i64) -> Result<Value> {
        self.json(&format!("https://data.sec.gov/submissions/CIK{cik:010}.json")).await
    }

    /// Nombre y tamaño de los archivos de una presentación.
    pub async fn archivos(&self, base: &str) -> Result<Vec<(String, i64)>> {
        let datos = self.json(&format!("{base}/index.json")).await?;
        let items = datos.pointer("/directory/item").and_then(Value::as_array).ok_or_else(|| anyhow!("{base}/index.json sin lista de archivos"))?;
        Ok(items
            .iter()
            .map(|f| {
                let tam = match f.get("size") {
                    Some(Value::String(s)) => s.parse().unwrap_or(0),
                    Some(v) => v.as_i64().unwrap_or(0),
                    None => 0,
                };
                (f.get("name").and_then(Value::as_str).unwrap_or("").to_string(), tam)
            })
            .collect())
    }

    pub async fn texto(&self, url: &str) -> Result<String> {
        Ok(html_a_texto(&String::from_utf8_lossy(&self.get(url).await?)))
    }
}

/// Un informe reciente de una empresa.
#[derive(Debug, Clone)]
pub struct Informe {
    pub forma: String,
    pub fecha: String,
    pub acc: String,
    pub base: String,
    pub url: String,
    pub periodo: String,
}

/// Informes recientes de una empresa. `items`: si se indica, solo 8-K que traten alguno de esos ítems.
pub fn informes(datos: &Value, cik: i64, formas: &[&str], items: &[&str], maximo: usize) -> Vec<Informe> {
    let corte = (Local::now().date_naive() - Dias::days(365 * VENTANA_ANIOS)).format("%Y-%m-%d").to_string();
    let Some(rec) = datos.pointer("/filings/recent") else { return vec![] };
    let col = |k: &str, i: usize| rec.get(k).and_then(|a| a.get(i)).and_then(Value::as_str).unwrap_or("").to_string();
    let n = rec.get("form").and_then(Value::as_array).map_or(0, Vec::len);
    let mut salida = vec![];
    for i in 0..n {
        let (forma, fecha) = (col("form", i), col("filingDate", i));
        if !formas.contains(&forma.as_str()) || fecha < corte {
            continue;
        }
        if !items.is_empty() && !col("items", i).split(',').any(|it| items.contains(&it)) {
            continue;
        }
        let acc = col("accessionNumber", i).replace('-', "");
        let base = format!("https://www.sec.gov/Archives/edgar/data/{cik}/{acc}");
        salida.push(Informe { forma, fecha, url: format!("{base}/{}", col("primaryDocument", i)), periodo: col("reportDate", i), acc, base });
    }
    salida.truncate(maximo);
    salida
}

/// Empresa resuelta: su CIK y lo que informa la SEC.
pub struct Empresa {
    pub cik: i64,
    pub datos: Value,
}

/// Todo lo que necesita un extractor: el cliente, las empresas descargadas (en el orden del catálogo) y el registro de CIK.
pub struct Contexto {
    pub sec: Sec,
    pub empresas: IndexMap<String, Empresa>,
    pub registro: Map<String, Value>,
}

/// Aborta si fallaron demasiadas descargas: mejor conservar lo anterior que publicar datos a medias.
pub fn limitar_fallos(fallos: usize, total: usize) -> Result<()> {
    if fallos as f64 > MAX_FALLOS * total.max(1) as f64 {
        bail!("Demasiados errores de descarga ({fallos}/{total}); se aborta sin escribir resultados.");
    }
    Ok(())
}

/// Resuelve CIK y datos de cada empresa. Con `claves` vacías toma todas las del catálogo que tienen alias.
pub async fn preparar(ciks: &Path, claves: &[String]) -> Result<Contexto> {
    let ua = std::env::var(USER_AGENT_ENV).unwrap_or_default();
    if ua.is_empty() {
        bail!("Falta {USER_AGENT_ENV} (p. ej. \"Nombre correo@dominio\"): la SEC lo exige.");
    }
    let claves: Vec<String> = if claves.is_empty() {
        NODOS.iter().map(|n| n.0.to_string()).filter(|t| ALIAS.iter().any(|a| a.0 == t)).collect()
    } else {
        claves.iter().map(|c| c.to_uppercase()).collect()
    };
    let sec = Sec::new(&ua)?;
    let por_ticker = sec.tickers().await?;
    let mut registro = match leer(ciks, json!({}))? {
        Value::Object(m) => m,
        _ => bail!("{} no es un JSON válido: se esperaba un objeto", ciks.display()),
    };
    let (mut empresas, mut fallos) = (IndexMap::new(), 0);
    for k in &claves {
        let resuelta: Result<Option<(i64, Value)>> = async {
            let cik = registro.get(k).and_then(|r| r.get("cik")).and_then(Value::as_i64).filter(|c| *c != 0).or_else(|| por_ticker.get(k).copied());
            let Some(cik) = cik else { return Ok(None) };
            Ok(Some((cik, sec.empresa(cik).await?)))
        }
        .await;
        match resuelta {
            Ok(None) => {
                println!("{k}: sin CIK en la SEC, se omite");
                fallos += 1;
            }
            Ok(Some((cik, datos))) => {
                let actual = datos.get("tickers").and_then(Value::as_array).and_then(|t| t.first()).and_then(Value::as_str).unwrap_or(k).to_string();
                if &actual != k {
                    println!("AVISO {k}: el CIK {cik} cotiza ahora como {actual}; actualizar NODOS");
                }
                registro.insert(k.clone(), json!({"cik": cik, "ticker_sec": actual, "nombre": datos.get("name").and_then(Value::as_str).unwrap_or("")}));
                empresas.insert(k.clone(), Empresa { cik, datos });
            }
            Err(e) => {
                println!("{k}: error ({e})");
                fallos += 1;
            }
        }
    }
    limitar_fallos(fallos, claves.len())?;
    escribir(ciks, &Value::Object(registro.clone()), Some(1))?;
    Ok(Contexto { sec, empresas, registro })
}

/// Borra de la caché los archivos con la extensión `ext` que ya no usa ningún informe de la ventana de años.
pub fn limpiar_cache(carpeta: &Path, ext: &str, vigentes: &std::collections::HashSet<String>) -> Result<()> {
    for e in std::fs::read_dir(carpeta)? {
        let e = e?;
        let nombre = e.file_name().to_string_lossy().into_owned();
        if nombre.ends_with(ext) && !vigentes.contains(&nombre) {
            std::fs::remove_file(e.path())?;
        }
    }
    Ok(())
}

/// Parte un texto en frases: tras un punto o punto y coma, antes de una mayúscula (`(?<=[.;])\s+(?=[A-Z])`).
pub fn frases(texto: &str) -> Vec<&str> {
    let mut salida = vec![];
    let (mut inicio, mut previo) = (0, ' ');
    let mut it = texto.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if c.is_whitespace() && matches!(previo, '.' | ';') {
            let mut fin = i + c.len_utf8();
            while let Some(&(j, d)) = it.peek() {
                if !d.is_whitespace() {
                    break;
                }
                fin = j + d.len_utf8();
                it.next();
            }
            if texto[fin..].starts_with(|m: char| m.is_ascii_uppercase()) {
                salida.push(&texto[inicio..i]);
                inicio = fin;
                previo = ' ';
                continue;
            }
        }
        previo = c;
    }
    salida.push(&texto[inicio..]);
    salida
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_matches_pythons_dumps() {
        let v = json!({"a": [1, 2.5, "ñ\"x"], "b": {}, "c": [], "d": {"e": null, "f": true}});
        assert_eq!(a_json(&v, Some(1)), "{\n \"a\": [\n  1,\n  2.5,\n  \"ñ\\\"x\"\n ],\n \"b\": {},\n \"c\": [],\n \"d\": {\n  \"e\": null,\n  \"f\": true\n }\n}");
        assert_eq!(a_json(&v, None), r#"{"a":[1,2.5,"ñ\"x"],"b":{},"c":[],"d":{"e":null,"f":true}}"#);
        assert_eq!(a_json_linea(&v), r#"{"a": [1, 2.5, "ñ\"x"], "b": {}, "c": [], "d": {"e": null, "f": true}}"#);
    }

    #[test]
    fn writes_lf_and_keeps_accents() {
        let dir = tempfile::tempdir().unwrap();
        let ruta = dir.path().join("sub").join("x.json");
        escribir(&ruta, &json!({"a": "ñandú", "b": [1, 2]}), Some(1)).unwrap();
        let crudo = std::fs::read(&ruta).unwrap();
        assert!(!crudo.contains(&b'\r') && crudo.ends_with(b"\n"));
        assert!(String::from_utf8(crudo).unwrap().contains("ñandú"));
        assert_eq!(leer(&dir.path().join("no.json"), json!([])).unwrap(), json!([]));
    }

    #[test]
    fn short_names_drop_legal_suffixes() {
        assert_eq!(nombre_corto("NVIDIA CORP").as_deref(), Some("NVIDIA"));
        assert_eq!(nombre_corto("Apple Inc.").as_deref(), Some("Apple"));
        assert_eq!(nombre_corto("Marvell Technology, Inc.").as_deref(), Some("Marvell Technology"));
        assert_eq!(nombre_corto("ARM Holdings Group"), None);
        assert_eq!(nombre_corto("Arm Co"), None);
        assert_eq!(titulo("TAIWAN SEMICONDUCTOR"), "Taiwan Semiconductor");
    }

    #[test]
    fn registry_names_extend_the_aliases() {
        let registro = json!({"NVDA": {"nombre": "NVIDIA CORP"}, "AAPL": {"nombre": "Apple Inc."}, "ZZZZ": {"nombre": "Nadie Inc"}}).as_object().cloned().unwrap();
        let alias = alias_con_nombres_sec(&registro);
        assert!(alias["NVDA"].contains(&"NVIDIA".to_string()) && alias["NVDA"].contains(&"Nvidia".to_string()));
        assert_eq!(alias["AAPL"], ["Apple"]);
        assert!(!alias.contains_key("ZZZZ"));
    }

    #[test]
    fn patterns_detect_whole_words() {
        let p = patrones_base();
        assert!(p.por_empresa["TSM"].is_match("we rely on TSMC for wafers"));
        assert!(!p.por_empresa["INTC"].is_match("Intelligence"));
        assert!(p.cualquiera.is_match("Cadence Design announced"));
        assert!(!p.cualquiera.is_match("no companies here"));
    }

    #[test]
    fn html_becomes_plain_text() {
        let html = "<html><head><style>p{color:red}</style><script>var x = '<b>';</script></head><body><ix:header><ix:hidden>XBRL</ix:hidden></ix:header>\
<p>Apple &amp; Intel</p><div>second<br/>line</div><!-- nota --><p a=\"x>y\">tail &lt;ok&gt;</p>2 < 3</body></html>";
        assert_eq!(html_a_texto(html), "Apple & Intel second line tail <ok>2 < 3");
    }

    #[test]
    fn sentences_split_after_a_period_before_a_capital() {
        assert_eq!(frases("Uno es así. Dos sigue; Tres no. cuatro minúscula.  Cinco"), ["Uno es así.", "Dos sigue;", "Tres no. cuatro minúscula.", "Cinco"]);
        assert_eq!(frases("sin cortes"), vec!["sin cortes"]);
    }

    #[test]
    fn failure_limit_is_a_quarter_of_the_companies() {
        assert!(limitar_fallos(2, 10).is_ok());
        assert!(limitar_fallos(3, 10).is_err());
    }

    #[test]
    fn recent_filings_respect_forms_items_and_window() {
        let hoy = Local::now().date_naive();
        let f = |d: i64| (hoy - Dias::days(d)).format("%Y-%m-%d").to_string();
        let datos = json!({"filings": {"recent": {
            "form": ["8-K", "10-K", "8-K", "8-K"], "filingDate": [f(10), f(20), f(30), f(2000)],
            "items": ["1.01,9.01", "", "5.02", "1.01"], "accessionNumber": ["0001-26-1", "0001-26-2", "0001-26-3", "0001-20-4"],
            "primaryDocument": ["a.htm", "b.htm", "c.htm", "d.htm"], "reportDate": ["", "2025-12-31", "", ""]}}});
        let r = informes(&datos, 7, &["8-K"], &["1.01", "8.01"], 5);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].acc.as_str(), r[0].url.as_str()), ("0001261", "https://www.sec.gov/Archives/edgar/data/7/0001261/a.htm"));
        let todos = informes(&datos, 7, &["8-K", "10-K"], &[], 2);
        assert_eq!(todos.iter().map(|i| i.forma.as_str()).collect::<Vec<_>>(), ["8-K", "10-K"]);
        assert_eq!(todos[1].periodo, "2025-12-31");
    }
}
