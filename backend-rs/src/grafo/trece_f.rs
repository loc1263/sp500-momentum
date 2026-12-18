// Extrae participaciones accionarias entre empresas del grafo desde los formularios 13F de la SEC.
//
// Un 13F lista las acciones que una empresa declara tener en otras: es un dato estructurado, no texto libre, por lo que todos los enlaces
// llevan el puntaje máximo. Solo cubre a las empresas del grafo que presentan 13F.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashSet;
use std::path::Path;

use anyhow::{anyhow, Result};
use indexmap::IndexMap;
use regex::Regex;
use serde_json::{json, Value};

use super::cliente::{alias_con_nombres_sec, escribir, informes, limpiar_cache, titulo, Contexto};

const PUNTAJE: i64 = 10;
/// Alias más cortos darían coincidencias espurias con nombres de emisores.
const MIN_ALIAS: usize = 4;
/// Antes de esta fecha el valor se reportaba en miles de dólares.
const CAMBIO_UNIDADES: &str = "2023-01-01";

/// Emisor, valor reportado y acciones de cada posición de una tabla de información 13F; excluye opciones.
pub fn leer_posiciones(contenido: &str) -> Result<Vec<(String, f64, i64)>> {
    let doc = roxmltree::Document::parse(contenido).map_err(|e| anyhow!("XML inválido: {e}"))?;
    let mut posiciones = vec![];
    for fila in doc.descendants().filter(|n| n.is_element() && n.tag_name().name() == "infoTable") {
        let campo = |nombre: &str| fila.children().find(|c| c.is_element() && c.tag_name().name() == nombre);
        let Some(emisor) = campo("nameOfIssuer") else { continue };
        if campo("putCall").is_some() {
            continue;
        }
        let texto = |n: Option<roxmltree::Node>| n.and_then(|n| n.text()).unwrap_or("0").trim().to_string();
        let valor = campo("value").ok_or_else(|| anyhow!("posición sin value"))?;
        let acciones = campo("shrsOrPrnAmt")
            .and_then(|c| c.children().find(|x| x.is_element() && x.tag_name().name() == "sshPrnamt"))
            .map_or("0".to_string(), |n| texto(Some(n)));
        posiciones.push((
            emisor.text().unwrap_or("").to_string(),
            texto(Some(valor)).parse::<f64>().map_err(|e| anyhow!("value inválido: {e}"))?,
            acciones.parse::<f64>().map_err(|e| anyhow!("sshPrnamt inválido: {e}"))? as i64,
        ));
    }
    Ok(posiciones)
}

fn patrones_emisor(registro: &serde_json::Map<String, Value>) -> IndexMap<String, Regex> {
    alias_con_nombres_sec(registro)
        .into_iter()
        .filter(|(k, _)| registro.contains_key(k))
        .filter_map(|(k, al)| {
            let largos: Vec<String> = al.iter().filter(|a| a.chars().count() >= MIN_ALIAS).map(|a| regex::escape(&a.to_uppercase())).collect();
            (!largos.is_empty()).then(|| (k, Regex::new(&format!(r"^(?:{})\b", largos.join("|"))).expect("emisor")))
        })
        .collect()
}

/// Con miles de millones de dólares los valores caben de sobra en f64; el texto sigue el formato `{:,}` de Python.
fn con_miles(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

/// Lee el último 13F de cada empresa que lo presente. Devuelve la cantidad de enlaces escritos.
pub async fn ejecutar(destino: &Path, cache: &Path, ctx: &Contexto, completo: bool) -> Result<usize> {
    std::fs::create_dir_all(cache)?;
    let patrones = patrones_emisor(&ctx.registro);
    let (mut salida, mut vigentes): (Vec<Value>, HashSet<String>) = (vec![], HashSet::new());
    let quita = Regex::new(r"[.,]").expect("puntuación");
    for (k, emp) in &ctx.empresas {
        let r: Result<()> = async {
            let recientes = informes(&emp.datos, emp.cik, &["13F-HR"], &[], 1);
            let Some(inf) = recientes.first() else { return Ok(()) };
            let tabla = ctx.sec.archivos(&inf.base).await?.into_iter().filter(|a| a.0.to_lowercase().ends_with(".xml") && a.0 != "primary_doc.xml").max_by_key(|a| a.1);
            let Some(tabla) = tabla else { return Ok(()) };
            let archivo = cache.join(format!("{}_{}.xml", emp.cik, inf.acc));
            vigentes.insert(archivo.file_name().expect("nombre").to_string_lossy().into_owned());
            if !archivo.exists() {
                std::fs::write(&archivo, ctx.sec.get(&format!("{}/{}", inf.base, tabla.0)).await?)?;
            }
            let miles = inf.fecha.as_str() < CAMBIO_UNIDADES;
            let mut tenencias: IndexMap<String, (String, f64, i64)> = IndexMap::new();
            for (emisor, valor, acciones) in leer_posiciones(&String::from_utf8_lossy(&std::fs::read(&archivo)?))? {
                let nombre = quita.replace_all(&emisor.to_uppercase(), "").into_owned();
                for (destino_k, pat) in &patrones {
                    if destino_k != k && pat.is_match(&nombre) {
                        let previo = tenencias.get(destino_k).cloned().unwrap_or((emisor.clone(), 0.0, 0));
                        tenencias.insert(destino_k.clone(), (emisor.clone(), previo.1 + valor * if miles { 1000.0 } else { 1.0 }, previo.2 + acciones));
                    }
                }
            }
            for (d, (emisor, valor, acciones)) in &tenencias {
                let frase = format!(
                    "{k} declara en su 13F al {} una posición en {}: {} acciones, valor US$ {}.",
                    inf.periodo,
                    titulo(emisor),
                    con_miles(*acciones),
                    con_miles(valor.round() as i64)
                );
                salida.push(json!({
                    "o": k, "d": d, "t": "invierte", "o_cik": ctx.registro[k]["cik"], "d_cik": ctx.registro[d]["cik"], "p": PUNTAJE, "informes": 1,
                    "bilateral": false, "fuertes": 1, "ultima": inf.periodo,
                    "ev": [{"doc": k, "form": "13F-HR", "fecha": inf.fecha, "url": inf.base, "frase": frase, "fuerte": true}]}));
            }
            println!("{k}: 13F {}, {} participación(es)", inf.fecha, tenencias.len());
            Ok(())
        }
        .await;
        if let Err(e) = r {
            println!("{k}: error ({e})");
        }
    }
    if completo {
        limpiar_cache(cache, ".xml", &vigentes)?;
    }
    salida.sort_by(|a, b| (a["o"].as_str(), a["d"].as_str()).cmp(&(b["o"].as_str(), b["d"].as_str())));
    escribir(destino, &Value::Array(salida.clone()), Some(1))?;
    Ok(salida.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<informationTable xmlns="http://www.sec.gov/edgar/document/thirteenf/informationtable">
      <infoTable><nameOfIssuer>INTEL CORP</nameOfIssuer><value>5000</value><shrsOrPrnAmt><sshPrnamt>100</sshPrnamt></shrsOrPrnAmt></infoTable>
      <infoTable><nameOfIssuer>APPLE INC</nameOfIssuer><value>9</value><shrsOrPrnAmt><sshPrnamt>1</sshPrnamt></shrsOrPrnAmt><putCall>Put</putCall></infoTable>
    </informationTable>"#;

    #[test]
    fn reads_positions_and_excludes_options() {
        assert_eq!(leer_posiciones(XML).unwrap(), vec![("INTEL CORP".to_string(), 5000.0, 100)]);
        assert!(leer_posiciones("<a>").is_err());
    }

    #[test]
    fn issuer_patterns_match_the_start_of_the_name() {
        let registro = json!({"INTC": {"cik": 1, "nombre": "INTEL CORP"}, "MU": {"cik": 2, "nombre": "MICRON TECHNOLOGY INC"}}).as_object().cloned().unwrap();
        let p = patrones_emisor(&registro);
        assert!(p["INTC"].is_match("INTEL CORP NEW") && !p["INTC"].is_match("XINTEL"));
        assert!(p["MU"].is_match("MICRON TECHNOLOGY INC"));
        assert!(!p.contains_key("AAPL"));
    }

    #[test]
    fn numbers_use_commas_like_python() {
        assert_eq!((con_miles(1234567), con_miles(12), con_miles(-1000), con_miles(0)), ("1,234,567".into(), "12".into(), "-1,000".into(), "0".into()));
        assert_eq!(titulo("INTEL CORP"), "Intel Corp");
    }
}
