// Genera frontend/public/grafo/grafo.json: datos del grafo de relaciones entre empresas tecnológicas de EE. UU. (la página «Grafo» del
// sitio, frontend/src/views/GrafoView.vue, los dibuja). Une las fuentes (SEC + memoria) y no necesita internet.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashMap;
use std::path::Path;

use anyhow::{bail, Result};
use indexmap::IndexMap;
use serde_json::{json, Map, Value};

use super::catalogo::{clave, CUELLO, ENLACES, FUENTES, FUENTES_SEC, NODOS, UMBRALIZADAS, UMBRAL_CONFIANZA};
use super::cliente::{escribir, leer};

pub const ARCHIVO_CIKS: &str = "ciks.json";

pub fn archivo_enlaces(dir: &Path, fuente: &str) -> std::path::PathBuf {
    dir.join(format!("enlaces_{fuente}.json"))
}

fn lista(ruta: &Path) -> Result<Vec<Value>> {
    match leer(ruta, json!([]))? {
        Value::Array(a) => Ok(a),
        _ => bail!("{} no es un JSON válido: se esperaba una lista", ruta.display()),
    }
}

fn registro(dir: &Path) -> Result<Map<String, Value>> {
    match leer(&dir.join(ARCHIVO_CIKS), json!({}))? {
        Value::Object(m) => Ok(m),
        _ => bail!("{ARCHIVO_CIKS} no es un JSON válido: se esperaba un objeto"),
    }
}

/// Une las fuentes en un enlace por relación: `{o, d, t, src: {fuente: {p, ev}}}`.
pub fn combinar(dir: &Path) -> Result<Vec<Value>> {
    let por_cik: HashMap<i64, String> =
        registro(dir)?.iter().filter(|(k, _)| NODOS.iter().any(|n| n.0 == k.as_str())).filter_map(|(k, v)| Some((v.get("cik")?.as_i64()?, k.clone()))).collect();
    type Fuentes = IndexMap<String, Value>;
    let mut todos: IndexMap<(String, String, String), (String, String, String, Fuentes)> = IndexMap::new();
    let mut agregar = |o: &str, d: &str, t: &str, fuente: &str, p: Value, ev: Value| {
        let e = todos.entry(clave(o, d, t)).or_insert_with(|| (o.to_string(), d.to_string(), t.to_string(), IndexMap::new()));
        e.3.insert(fuente.to_string(), json!({"p": p, "ev": ev}));
    };
    for (o, d, t) in ENLACES {
        agregar(o, d, t, "memoria", Value::Null, json!([]));
    }
    for fuente in FUENTES_SEC {
        for e in lista(&archivo_enlaces(dir, fuente))? {
            let nombre = |k_cik: &str, k: &str| e.get(k_cik).and_then(Value::as_i64).and_then(|c| por_cik.get(&c).cloned()).unwrap_or_else(|| e.get(k).and_then(Value::as_str).unwrap_or("").to_string());
            let (o, d) = (nombre("o_cik", "o"), nombre("d_cik", "d"));
            if NODOS.iter().any(|n| n.0 == o) && NODOS.iter().any(|n| n.0 == d) {
                agregar(&o, &d, e.get("t").and_then(Value::as_str).unwrap_or(""), fuente, e.get("p").cloned().unwrap_or(Value::Null), e.get("ev").cloned().unwrap_or(Value::Null));
            }
        }
    }
    Ok(todos.into_values().map(|(o, d, t, src)| json!({"o": o, "d": d, "t": t, "src": Value::Object(src.into_iter().collect())})).collect())
}

/// Escribe el JSON del grafo en `salida` a partir de los archivos de `dir`.
pub fn generar(dir: &Path, salida: &Path) -> Result<()> {
    let desconocidos: Vec<&str> = ENLACES.iter().flat_map(|(o, d, _)| [*o, *d]).filter(|t| !NODOS.iter().any(|n| n.0 == *t)).collect();
    if !desconocidos.is_empty() {
        bail!("Tickers en ENLACES que no están en NODOS: {desconocidos:?}");
    }
    let ciks = registro(dir)?;
    let enlaces = combinar(dir)?;
    let datos = json!({
        "umbral": UMBRAL_CONFIANZA,
        "umbralizadas": UMBRALIZADAS,
        "cuello": {"dependientes": CUELLO.0, "sin_alternativa": CUELLO.1, "fraccion": CUELLO.2},
        "fuentes": FUENTES.iter().map(|(i, t, c, a)| json!({"id": i, "txt": t, "color": c, "activa": a})).collect::<Vec<_>>(),
        "nodos": NODOS.iter().map(|(t, n, s, us)| {
            let tk = ciks.get(*t).and_then(|c| c.get("ticker_sec")).and_then(Value::as_str).unwrap_or(t);
            json!({"id": t, "tk": tk, "n": n, "s": s, "us": us})
        }).collect::<Vec<_>>(),
        "enlaces": enlaces,
    });
    escribir(salida, &datos, None)?;
    println!("OK: {} ({} empresas, {} enlaces)", salida.display(), NODOS.len(), datos["enlaces"].as_array().map_or(0, Vec::len));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_link_names_its_sources_and_is_unique() {
        let dir = tempfile::tempdir().unwrap();
        let enlaces = combinar(dir.path()).unwrap();
        assert_eq!(enlaces.len(), ENLACES.len() - duplicados());
        assert!(enlaces.iter().all(|e| e["src"]["memoria"]["p"].is_null()));
    }

    fn duplicados() -> usize {
        let mut vistos = std::collections::HashSet::new();
        ENLACES.iter().filter(|(o, d, t)| !vistos.insert(clave(o, d, t))).count()
    }

    #[test]
    fn sources_are_merged_by_cik_and_filtered_to_known_companies() {
        let dir = tempfile::tempdir().unwrap();
        escribir(&dir.path().join(ARCHIVO_CIKS), &json!({"NVDA": {"cik": 1, "ticker_sec": "NVDA"}, "TSM": {"cik": 2, "ticker_sec": "TSM"}}), Some(1)).unwrap();
        escribir(
            &archivo_enlaces(dir.path(), "10k"),
            &json!([{"o": "X", "d": "Y", "t": "suministra", "o_cik": 2, "d_cik": 1, "p": 7, "ev": [{"frase": "f"}]}, {"o": "ZZ", "d": "NVDA", "t": "suministra", "p": 1, "ev": []}]),
            Some(1),
        )
        .unwrap();
        let enlaces = combinar(dir.path()).unwrap();
        let e = enlaces.iter().find(|e| e["o"] == "TSM" && e["d"] == "NVDA" && e["t"] == "suministra").unwrap();
        assert_eq!(e["src"]["10k"]["p"], 7);
        assert!(e["src"].get("memoria").is_some());
        assert!(!enlaces.iter().any(|e| e["o"] == "ZZ"));
        assert_eq!(e["src"].as_object().unwrap().keys().collect::<Vec<_>>(), ["memoria", "10k"]);
    }

    #[test]
    fn the_graph_file_is_compact_and_ends_with_a_newline() {
        let dir = tempfile::tempdir().unwrap();
        let salida = dir.path().join("sub").join("grafo.json");
        generar(dir.path(), &salida).unwrap();
        let t = std::fs::read_to_string(&salida).unwrap();
        assert!(t.starts_with("{\"umbral\":4,\"umbralizadas\":[\"10k\",\"8k\"],\"cuello\":{\"dependientes\":3,\"sin_alternativa\":2,\"fraccion\":0.5},\"fuentes\":[{\"id\":\"10k\""));
        assert!(t.ends_with('\n') && !t.contains(": "));
    }
}
