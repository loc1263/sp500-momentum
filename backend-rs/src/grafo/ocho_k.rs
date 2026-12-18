// Extrae acuerdos entre empresas del grafo desde los formularios 8-K (ítems 1.01, 7.01 y 8.01) de la SEC.
//
// Un 8-K informa hechos puntuales; el ítem 1.01 es la firma de un acuerdo material. Se lee el cuerpo del 8-K y su comunicado de prensa
// (anexo 99). El sentido (quién suministra a quién) no es fiable en estos textos, así que el enlace es de tipo «acuerdo», sin dirección.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashSet;
use std::path::Path;

use anyhow::Result;
use indexmap::IndexMap;
use regex::Regex;
use serde_json::{json, Map, Value};

use super::cliente::{alias_con_nombres_sec, armar_patrones, escribir, frases, informes, limitar_fallos, limpiar_cache, Contexto, Informe, Patrones, Sec};

const ITEMS: [&str; 3] = ["1.01", "7.01", "8.01"];
const MAX_INFORMES: usize = 15;
const MAX_ANEXOS: usize = 2;
const MAX_FRASE: usize = 1200;
const MAX_EVIDENCIAS: usize = 6;

fn acuerdo() -> Regex {
    Regex::new(concat!(
        r"(?i)\b(?:entered|enter|entering) into\b[^.]{0,150}?\b(?:agreements?|contracts?|memorand(?:um|a)|letters? of intent|term sheets?)\b|",
        r"\b(?:power purchase agreements?|PPAs?|supply agreements?|purchase agreements?|master (?:services|supply) agreements?|",
        r"collaboration agreements?|strategic (?:partnership|collaboration)|lease agreements?|definitive agreements?)\b"
    ))
    .expect("acuerdo")
}

/// Una frase de un 8-K que menciona un acuerdo.
#[derive(Debug, Clone)]
pub struct Evidencia {
    pub doc: String,
    pub fecha: String,
    pub acc: String,
    pub url: String,
    pub frase: String,
}

/// `{(a, b, "acuerdo"): [frases]}` para las demás empresas nombradas en frases que mencionan un acuerdo.
pub fn analizar(texto: &str, doc: &str, patron: &Patrones) -> IndexMap<(String, String, String), Vec<String>> {
    let (acuerdo, biografia) = (acuerdo(), Regex::new(r"(?i)\b(?:director|officer|board of directors|served as|prior to joining)\b").expect("biografía"));
    let mut hallazgos: IndexMap<(String, String, String), Vec<String>> = IndexMap::new();
    for frase in frases(texto) {
        let largo = frase.chars().count();
        if !(largo > 40 && largo <= MAX_FRASE) || !patron.cualquiera.is_match(frase) || biografia.is_match(frase) || !acuerdo.is_match(frase) {
            continue;
        }
        let citadas: Vec<&String> = patron.por_empresa.iter().filter(|(t, pat)| t.as_str() != doc && pat.is_match(frase)).map(|(t, _)| t).collect();
        if !citadas.is_empty() && citadas.len() <= 3 {
            for otra in citadas {
                let (a, b) = if doc <= otra.as_str() { (doc, otra.as_str()) } else { (otra.as_str(), doc) };
                hallazgos.entry((a.to_string(), b.to_string(), "acuerdo".to_string())).or_default().push(frase.to_string());
            }
        }
    }
    hallazgos
}

/// Puntaje = 3 (la frase afirma un acuerdo) + presentaciones distintas (máx. 2) + 2 si ambas empresas lo informan.
pub fn resumir(acumulado: &IndexMap<(String, String, String), Vec<Evidencia>>, registro: &Map<String, Value>) -> Vec<Value> {
    let cik = |t: &str| registro.get(t).and_then(|r| r.get("cik")).cloned().unwrap_or(Value::Null);
    let mut filas: Vec<(&(String, String, String), Value)> = acumulado
        .iter()
        .map(|(clave, evs)| {
            let (a, b, t) = clave;
            let presentaciones: HashSet<(&str, &str)> = evs.iter().map(|e| (e.doc.as_str(), e.acc.as_str())).collect();
            let bilateral = evs.iter().any(|e| e.doc == *a) && evs.iter().any(|e| e.doc == *b);
            let mut ev = evs.clone();
            ev.sort_by(|x, y| y.fecha.cmp(&x.fecha));
            ev.truncate(MAX_EVIDENCIAS);
            let fila = json!({
                "o": a, "d": b, "t": t, "o_cik": cik(a), "d_cik": cik(b), "p": 3 + presentaciones.len().min(2) as i64 + if bilateral { 2 } else { 0 },
                "informes": presentaciones.len(), "bilateral": bilateral, "fuertes": presentaciones.len(),
                "ultima": evs.iter().map(|e| e.fecha.as_str()).max().unwrap_or(""),
                "ev": ev.iter().map(|e| json!({"doc": e.doc, "form": "8-K", "fecha": e.fecha, "acc": e.acc, "url": e.url, "frase": e.frase, "fuerte": true})).collect::<Vec<_>>(),
            });
            (clave, fila)
        })
        .collect();
    filas.sort_by(|x, y| (&x.0 .0, &x.0 .1).cmp(&(&y.0 .0, &y.0 .1)));
    filas.into_iter().map(|(_, f)| f).collect()
}

/// Cuerpo del 8-K más sus primeros anexos 99 (comunicados de prensa).
async fn texto_presentacion(sec: &Sec, inf: &Informe) -> Result<String> {
    let anexo = Regex::new(r"(?i)ex-?99").expect("anexo");
    let mut partes = vec![sec.texto(&inf.url).await?];
    let anexos: Vec<String> = sec
        .archivos(&inf.base)
        .await?
        .into_iter()
        .map(|a| a.0)
        .filter(|n| anexo.is_match(n) && [".htm", ".html", ".txt"].iter().any(|e| n.to_lowercase().ends_with(e)))
        .collect();
    for n in anexos.iter().take(MAX_ANEXOS) {
        partes.push(sec.texto(&format!("{}/{n}", inf.base)).await?);
    }
    Ok(partes.join("\n"))
}

/// Descarga y analiza los 8-K recientes; escribe los acuerdos candidatos en `destino`. Devuelve su cantidad.
pub async fn ejecutar(destino: &Path, cache: &Path, ctx: &Contexto, completo: bool) -> Result<usize> {
    std::fs::create_dir_all(cache)?;
    let patron = armar_patrones(&alias_con_nombres_sec(&ctx.registro));
    let mut acumulado: IndexMap<(String, String, String), Vec<Evidencia>> = IndexMap::new();
    let (mut vigentes, mut fallos): (HashSet<String>, usize) = (HashSet::new(), 0);
    for (k, emp) in &ctx.empresas {
        let lista = informes(&emp.datos, emp.cik, &["8-K"], &ITEMS, MAX_INFORMES);
        let mut n = 0;
        for inf in &lista {
            let archivo = cache.join(format!("{}_{}.txt", emp.cik, inf.acc));
            vigentes.insert(archivo.file_name().expect("nombre").to_string_lossy().into_owned());
            if !archivo.exists() {
                match texto_presentacion(&ctx.sec, inf).await {
                    Ok(t) => std::fs::write(&archivo, t)?,
                    Err(e) => {
                        println!("{k} {}: error ({e})", inf.fecha);
                        fallos += 1;
                        continue;
                    }
                }
            }
            for (clave, frases) in analizar(&std::fs::read_to_string(&archivo)?, k, &patron) {
                if ctx.registro.contains_key(&clave.0) && ctx.registro.contains_key(&clave.1) {
                    n += 1;
                    acumulado.entry(clave).or_default().extend(frases.into_iter().take(2).map(|f| Evidencia {
                        doc: k.clone(),
                        fecha: inf.fecha.clone(),
                        acc: inf.acc.clone(),
                        url: inf.url.clone(),
                        frase: f.chars().take(600).collect(),
                    }));
                }
            }
        }
        println!("{k}: {} 8-K, {n} acuerdo(s) detectado(s)", lista.len());
    }
    limitar_fallos(fallos, ctx.empresas.len())?;
    if completo {
        limpiar_cache(cache, ".txt", &vigentes)?;
    }
    let salida = resumir(&acumulado, &ctx.registro);
    escribir(destino, &Value::Array(salida.clone()), Some(1))?;
    Ok(salida.len())
}

#[cfg(test)]
mod tests {
    use super::super::cliente::alias_con_nombres_sec;
    use super::*;

    fn patron() -> Patrones {
        let registro = json!({"NVDA": {"cik": 1, "nombre": "NVIDIA CORP"}, "TSM": {"cik": 2, "nombre": "TAIWAN SEMICONDUCTOR MANUFACTURING CO LTD"}}).as_object().cloned().unwrap();
        armar_patrones(&alias_con_nombres_sec(&registro))
    }

    #[test]
    fn an_agreement_between_two_companies() {
        let h = analizar("NVIDIA entered into a supply agreement with TSMC to secure advanced packaging capacity through 2028.", "NVDA", &patron());
        assert_eq!(h.keys().cloned().collect::<Vec<_>>(), [("NVDA".to_string(), "TSM".to_string(), "acuerdo".to_string())]);
    }

    #[test]
    fn without_an_agreement_there_is_no_link() {
        assert!(analizar("TSMC reported record quarterly revenue and strong demand for its services.", "NVDA", &patron()).is_empty());
    }

    #[test]
    fn score_counts_filings_and_both_sides() {
        let ev = |doc: &str, acc: &str, fecha: &str| Evidencia { doc: doc.into(), fecha: fecha.into(), acc: acc.into(), url: "u".into(), frase: "f".into() };
        let mut acumulado = IndexMap::new();
        acumulado.insert(("NVDA".to_string(), "TSM".to_string(), "acuerdo".to_string()), vec![ev("NVDA", "1", "2026-01-01"), ev("TSM", "2", "2026-03-01"), ev("NVDA", "3", "2025-01-01")]);
        let registro = json!({"NVDA": {"cik": 1}, "TSM": {"cik": 2}}).as_object().cloned().unwrap();
        let filas = resumir(&acumulado, &registro);
        assert_eq!((filas[0]["p"].as_i64(), filas[0]["informes"].as_i64(), filas[0]["bilateral"].as_bool()), (Some(3 + 2 + 2), Some(3), Some(true)));
        assert_eq!((filas[0]["ultima"].as_str(), filas[0]["ev"][0]["fecha"].as_str(), filas[0]["d_cik"].as_i64()), (Some("2026-03-01"), Some("2026-03-01"), Some(2)));
    }
}
