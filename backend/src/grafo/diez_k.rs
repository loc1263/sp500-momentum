// Extrae relaciones proveedor/cliente/competidor desde los 10-K, 20-F y 40-F de la SEC, con puntaje de confianza.
//
// Diseño:
//  - Las empresas se identifican por CIK (ciks.json); el ticker puede cambiar, el CIK no.
//  - Solo cuentan informes de los últimos años de la ventana: un enlace que ningún informe reciente repite caduca solo.
//  - Cada enlace recibe un puntaje (ver `resumir`) según repetición entre años, corroboración de ambas empresas y tipo de frase. La
//    publicación filtra por umbral; aquí se guardan todos los candidatos.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashSet;
use std::path::Path;

use anyhow::Result;
use indexmap::IndexMap;
use regex::Regex;
use serde_json::{json, Map, Value};

use super::cliente::{alias_con_nombres_sec, armar_patrones, escribir, frases, informes, limitar_fallos, limpiar_cache, Contexto, Patrones};

const FORMULARIOS: [&str; 3] = ["10-K", "20-F", "40-F"];
const MAX_INFORMES: usize = 3;
const MAX_FRASE: usize = 450;
const MAX_EVIDENCIAS: usize = 6;

struct Reglas {
    proveedor: Regex,
    cliente: Regex,
    competencia: Regex,
    biografia: Regex,
    fuerte_prov: Regex,
    fuerte_cli: Regex,
    fuerte_comp: Regex,
}

fn reglas() -> Reglas {
    let r = |p: &str| Regex::new(&format!("(?i){p}")).expect("regla");
    Reglas {
        proveedor: r(r"\bsuppl(?:y|ies|ier|iers)\b|manufactur|foundry|fabricat|wafers? |purchase[sd]? (?:from|of)|rel(?:y|ies|iance) (?:on|upon)|depend(?:s|ent|ence)? (?:on|upon)|licens\w+ from|assembl"),
        cliente: r(r"\bcustomers?\b|\bsales? to\b|\bsold to\b|revenue from|accounted for|purchas(?:es|ed|ing) (?:our|by)"),
        competencia: r(r"\bcompet"),
        biografia: r(r"\b(?:director|officer|board of directors|served as|prior to joining|joined)\b"),
        // Frases estructurales: afirman la relación en lugar de mencionarla de pasada.
        fuerte_prov: r(r"\b(?:sole|single|primary|principal|key|critical)[- ](?:source|supplier|foundry)|rel(?:y|ies|iance) (?:on|upon)|depend(?:s|ent|ence)? (?:on|upon)|we (?:use|utilize|purchase|source|outsource)|manufactured by|fabricated by"),
        fuerte_cli: r(r"(?:accounted for|represent\w*|comprised|constitut\w*)[^.]{0,60}?\d+(?:\.\d+)?\s?%|\d+(?:\.\d+)?\s?% of (?:our |total |net |consolidated )*(?:revenue|sales)|(?:largest|significant|major|principal|key|top) customers?"),
        fuerte_comp: r(r"(?:principal|primary|main|key|major|direct)\s+competitors?|competitors? (?:include|are)|compete (?:directly )?with"),
    }
}

/// Origen, destino y tipo de una relación.
pub type Clave = (String, String, String);

/// Una frase de un informe que afirma o menciona la relación.
#[derive(Debug, Clone)]
pub struct Evidencia {
    pub doc: String,
    pub form: String,
    pub fecha: String,
    pub url: String,
    pub frase: String,
    pub fuerte: bool,
}

/// Relaciones con las demás empresas citadas en el documento: `{(origen, destino, tipo): [(frase, es_fuerte)]}`.
pub fn analizar(texto: &str, ticker: &str, patron: &Patrones) -> IndexMap<Clave, Vec<(String, bool)>> {
    let rg = reglas();
    let mut hallazgos: IndexMap<Clave, Vec<(String, bool)>> = IndexMap::new();
    for frase in frases(texto) {
        let largo = frase.chars().count();
        if !(largo > 40 && largo <= MAX_FRASE) || !patron.cualquiera.is_match(frase) || rg.biografia.is_match(frase) {
            continue;
        }
        let citadas: Vec<&String> = patron.por_empresa.iter().filter(|(t, pat)| t.as_str() != ticker && pat.is_match(frase)).map(|(t, _)| t).collect();
        if citadas.is_empty() || citadas.len() > 3 {
            continue;
        }
        let (prov, cli, comp) = (rg.proveedor.is_match(frase), rg.cliente.is_match(frase), rg.competencia.is_match(frase));
        for otra in citadas {
            let (clave, fuerte) = if comp {
                let (a, b) = if ticker <= otra.as_str() { (ticker, otra.as_str()) } else { (otra.as_str(), ticker) };
                ((a.to_string(), b.to_string(), "compite".to_string()), rg.fuerte_comp.is_match(frase))
            } else if prov != cli {
                if prov {
                    ((otra.clone(), ticker.to_string(), "suministra".to_string()), rg.fuerte_prov.is_match(frase))
                } else {
                    ((ticker.to_string(), otra.clone(), "suministra".to_string()), rg.fuerte_cli.is_match(frase))
                }
            } else {
                continue;
            };
            hallazgos.entry(clave).or_default().push((frase.to_string(), fuerte));
        }
    }
    hallazgos
}

fn cik_de(registro: &Map<String, Value>, t: &str) -> Value {
    registro.get(t).and_then(|r| r.get("cik")).cloned().unwrap_or(Value::Null)
}

fn ev_json(e: &Evidencia) -> Value {
    json!({"doc": e.doc, "form": e.form, "fecha": e.fecha, "url": e.url, "frase": e.frase, "fuerte": e.fuerte})
}

/// Convierte las evidencias en enlaces con puntaje.
///
/// puntaje = informes distintos (máx. 4) + 3 si ambas empresas lo mencionan + frases fuertes (máx. 2); en suministros se resta el
/// puntaje del sentido contrario, para no publicar la dirección dudosa.
pub fn resumir(acumulado: &IndexMap<Clave, Vec<Evidencia>>, registro: &Map<String, Value>) -> Vec<Value> {
    struct Fila {
        o: String,
        d: String,
        t: String,
        p: i64,
        informes: usize,
        bilateral: bool,
        fuertes: usize,
        ultima: String,
        ev: Vec<Evidencia>,
    }
    let mut filas: IndexMap<Clave, Fila> = IndexMap::new();
    for ((o, d, t), evs) in acumulado {
        let docs: HashSet<(&str, &str)> = evs.iter().map(|e| (e.doc.as_str(), e.fecha.as_str())).collect();
        let fuertes: HashSet<(&str, &str)> = evs.iter().filter(|e| e.fuerte).map(|e| (e.doc.as_str(), e.fecha.as_str())).collect();
        let bilateral = evs.iter().any(|e| e.doc == *o) && evs.iter().any(|e| e.doc == *d);
        let mut ev = evs.clone();
        ev.sort_by(|a, b| (b.fuerte, &b.fecha).cmp(&(a.fuerte, &a.fecha)));
        ev.truncate(MAX_EVIDENCIAS);
        filas.insert(
            (o.clone(), d.clone(), t.clone()),
            Fila {
                o: o.clone(),
                d: d.clone(),
                t: t.clone(),
                p: docs.len().min(4) as i64 + if bilateral { 3 } else { 0 } + fuertes.len().min(2) as i64,
                informes: docs.len(),
                bilateral,
                fuertes: fuertes.len(),
                ultima: evs.iter().map(|e| e.fecha.clone()).max().unwrap_or_default(),
                ev,
            },
        );
    }
    // Puntajes antes de restar, para que el orden no importe.
    let brutos: IndexMap<Clave, i64> = filas.iter().map(|(k, f)| (k.clone(), f.p)).collect();
    for (k, fila) in filas.iter_mut() {
        if k.2 == "suministra" {
            fila.p -= brutos.get(&(k.1.clone(), k.0.clone(), k.2.clone())).copied().unwrap_or(0);
        }
    }
    let mut v: Vec<&Fila> = filas.values().collect();
    v.sort_by(|a, b| (&a.o, &a.d, &a.t).cmp(&(&b.o, &b.d, &b.t)));
    v.iter()
        .map(|f| {
            json!({"o": f.o, "d": f.d, "t": f.t, "o_cik": cik_de(registro, &f.o), "d_cik": cik_de(registro, &f.d), "p": f.p, "informes": f.informes,
                "bilateral": f.bilateral, "fuertes": f.fuertes, "ultima": f.ultima, "ev": f.ev.iter().map(ev_json).collect::<Vec<_>>()})
        })
        .collect()
}

/// Descarga y analiza los informes; escribe los enlaces candidatos en `destino`. Devuelve su cantidad.
pub async fn ejecutar(destino: &Path, cache: &Path, ctx: &Contexto, completo: bool) -> Result<usize> {
    std::fs::create_dir_all(cache)?;
    let mut lista: IndexMap<String, Vec<(String, String, String, std::path::PathBuf)>> = IndexMap::new();
    let mut fallos = 0;
    for (k, emp) in &ctx.empresas {
        let r: Result<Vec<_>> = async {
            let mut ls = vec![];
            for inf in informes(&emp.datos, emp.cik, &FORMULARIOS, &[], MAX_INFORMES) {
                let archivo = cache.join(format!("{}_{}_{}.txt", emp.cik, inf.forma, inf.fecha));
                if !archivo.exists() {
                    std::fs::write(&archivo, ctx.sec.texto(&inf.url).await?)?;
                }
                ls.push((inf.forma, inf.fecha, inf.url, archivo));
            }
            Ok(ls)
        }
        .await;
        match r {
            Ok(ls) => {
                println!("{k}: {} informe(s)", ls.len());
                lista.insert(k.clone(), ls);
            }
            Err(e) => {
                println!("{k}: error ({e})");
                lista.insert(k.clone(), vec![]);
                fallos += 1;
            }
        }
    }
    limitar_fallos(fallos, ctx.empresas.len())?;
    if completo {
        let vigentes: HashSet<String> = lista.values().flatten().filter_map(|(.., a)| a.file_name().map(|n| n.to_string_lossy().into_owned())).collect();
        limpiar_cache(cache, ".txt", &vigentes)?;
    }

    let patron = armar_patrones(&alias_con_nombres_sec(&ctx.registro));
    let mut acumulado: IndexMap<Clave, Vec<Evidencia>> = IndexMap::new();
    for (k, ls) in &lista {
        for (forma, fecha, url, archivo) in ls {
            for (clave, frases) in analizar(&std::fs::read_to_string(archivo)?, k, &patron) {
                if ctx.registro.contains_key(&clave.0) && ctx.registro.contains_key(&clave.1) {
                    acumulado.entry(clave).or_default().extend(
                        frases.into_iter().take(3).map(|(f, fuerte)| Evidencia { doc: k.clone(), form: forma.clone(), fecha: fecha.clone(), url: url.clone(), frase: f, fuerte }),
                    );
                }
            }
        }
    }
    let salida = resumir(&acumulado, &ctx.registro);
    escribir(destino, &Value::Array(salida.clone()), Some(1))?;
    Ok(salida.len())
}

#[cfg(test)]
mod tests {
    use super::super::cliente::alias_con_nombres_sec;
    use super::*;

    pub fn registro() -> Map<String, Value> {
        let mut m = Map::new();
        for (i, (t, n)) in [("NVDA", "NVIDIA CORP"), ("TSM", "TAIWAN SEMICONDUCTOR MANUFACTURING CO LTD"), ("AAPL", "Apple Inc.")].iter().enumerate() {
            m.insert(t.to_string(), json!({"cik": i + 1, "ticker_sec": t, "nombre": n}));
        }
        m
    }

    pub fn patron() -> Patrones {
        armar_patrones(&alias_con_nombres_sec(&registro()))
    }

    fn ev(doc: &str, fecha: &str, fuerte: bool) -> Evidencia {
        Evidencia { doc: doc.into(), form: "10-K".into(), fecha: fecha.into(), url: "u".into(), frase: "f".into(), fuerte }
    }

    #[test]
    fn supplier_with_a_strong_phrase() {
        let h = analizar("We rely on TSMC as our sole foundry to manufacture our GPUs and networking chips for data centers.", "NVDA", &patron());
        assert_eq!(h.keys().cloned().collect::<Vec<_>>(), [("TSM".to_string(), "NVDA".to_string(), "suministra".to_string())]);
        assert!(h.values().next().unwrap()[0].1);
    }

    #[test]
    fn a_customer_reverses_the_direction() {
        let h = analizar("Apple accounted for 15% of our total revenue in fiscal year 2026 and is our largest customer.", "NVDA", &patron());
        assert!(h.contains_key(&("NVDA".to_string(), "AAPL".to_string(), "suministra".to_string())));
    }

    #[test]
    fn competitors_have_no_direction() {
        let h = analizar("Our principal competitors include Apple and other large technology companies worldwide.", "NVDA", &patron());
        assert!(h.contains_key(&("AAPL".to_string(), "NVDA".to_string(), "compite".to_string())));
    }

    #[test]
    fn biographies_and_phrases_without_another_company_are_ignored() {
        assert!(analizar("Mr. Smith served as a director of Apple before joining the company.", "NVDA", &patron()).is_empty());
        assert!(analizar("We rely on a single supplier to manufacture our products worldwide.", "NVDA", &patron()).is_empty());
    }

    #[test]
    fn the_opposite_direction_is_subtracted_from_the_score() {
        let mut acumulado: IndexMap<Clave, Vec<Evidencia>> = IndexMap::new();
        acumulado.insert(("TSM".into(), "NVDA".into(), "suministra".into()), vec![ev("NVDA", "2025-01-01", true), ev("TSM", "2025-02-01", true), ev("NVDA", "2026-01-01", true)]);
        acumulado.insert(("NVDA".into(), "TSM".into(), "suministra".into()), vec![ev("NVDA", "2025-01-01", false)]);
        let filas = resumir(&acumulado, &registro());
        let p = |o: &str, d: &str| filas.iter().find(|f| f["o"] == o && f["d"] == d).unwrap()["p"].as_i64().unwrap();
        assert_eq!(p("TSM", "NVDA"), 3 + 3 + 2 - 1);
        assert_eq!(p("NVDA", "TSM"), 1 - 8);
        assert_eq!(filas[0]["o"], "NVDA");
        assert_eq!((filas[1]["o_cik"].as_i64(), filas[1]["ultima"].as_str()), (Some(2), Some("2026-01-01")));
    }
}
