// Mide la calidad de cada extractor contra los enlaces curados y detecta degradaciones.
//
// Los enlaces curados son la verdad conocida. Sobre los enlaces de la fuente que superan el umbral se mide:
//  - exactitud: de los que tocan un par ya curado, cuántos coinciden (tipo y sentido; en 8-K basta el par);
//  - cobertura: qué parte de lo curado aplicable a esa fuente vuelve a aparecer;
//  - contradicciones: suministros deducidos en sentido contrario al curado.
// Una corrida que empeora respecto de la referencia no se publica (ver `actualizar`).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde_json::{json, Value};

use super::catalogo::{ENLACES, UMBRALIZADAS, UMBRAL_CONFIANZA};
use super::cliente::{escribir, leer};

/// Por debajo de este tamaño de muestra, la exactitud no es concluyente.
const MIN_RELEVANTES: i64 = 5;
const CAIDA_EXACTITUD: f64 = 0.10;
const CAIDA_COBERTURA: f64 = 0.10;
const CAIDA_TAMANO: f64 = 0.40;
const EXACTITUD_MINIMA: f64 = 0.70;
const EXTRA_CONTRADICCIONES: i64 = 3;

pub fn ruta_base(dir: &Path, fuente: &str) -> PathBuf {
    dir.join(format!("metricas_base_{fuente}.json"))
}

fn clave(t: &str, o: &str, d: &str) -> String {
    format!("{t}\0{o}\0{d}")
}

/// Clave de un vínculo según su tipo: los de `compite` y `acuerdo` no tienen dirección.
fn clave_enlace(o: &str, d: &str, t: &str) -> String {
    if matches!(t, "compite" | "acuerdo") && o > d {
        clave(t, d, o)
    } else {
        clave(t, o, d)
    }
}

fn par(o: &str, d: &str) -> String {
    if o <= d {
        format!("{o}\0{d}")
    } else {
        format!("{d}\0{o}")
    }
}

fn redondear(x: f64) -> f64 {
    format!("{x:.3}").parse().unwrap_or(x)
}

fn s<'a>(e: &'a Value, k: &str) -> &'a str {
    e.get(k).and_then(Value::as_str).unwrap_or("")
}

/// Métricas de una fuente: `{umbral, seleccionados, relevantes, exactitud, cobertura, contradicciones}`.
pub fn evaluar(candidatos: &[Value], fuente: &str) -> Value {
    let curados: HashSet<String> = ENLACES.iter().map(|(o, d, t)| clave_enlace(o, d, t)).collect();
    let pares_de = |filtro: &dyn Fn(&str) -> bool| -> HashSet<String> { ENLACES.iter().filter(|(_, _, t)| filtro(t)).map(|(o, d, _)| par(o, d)).collect() };
    let pares_vinculo = pares_de(&|t| t != "compite");
    // Un enlace solo se compara con lo curado de su misma familia: una inversión no contradice un suministro.
    let familia = |t: &str| match t {
        "suministra" | "invierte" | "compite" => pares_de(&|x| x == t),
        _ => pares_vinculo.clone(),
    };
    let elegidos: Vec<&Value> = candidatos.iter().filter(|e| !UMBRALIZADAS.contains(&fuente) || e.get("p").and_then(Value::as_i64).unwrap_or(0) >= UMBRAL_CONFIANZA).collect();
    let claves: HashSet<String> = elegidos.iter().map(|e| clave_enlace(s(e, "o"), s(e, "d"), s(e, "t"))).collect();

    let coincide = |e: &Value| {
        if s(e, "t") == "acuerdo" {
            pares_vinculo.contains(&par(s(e, "o"), s(e, "d")))
        } else {
            curados.contains(&clave_enlace(s(e, "o"), s(e, "d"), s(e, "t")))
        }
    };
    let relevantes: Vec<&&Value> = elegidos.iter().filter(|e| familia(s(e, "t")).contains(&par(s(e, "o"), s(e, "d")))).collect();
    let exactos = relevantes.iter().filter(|e| coincide(e)).count();
    let (objetivo, hallados): (HashSet<String>, HashSet<String>) = match fuente {
        "8k" => (pares_vinculo.clone(), elegidos.iter().map(|e| par(s(e, "o"), s(e, "d"))).collect()),
        "13f" => (curados.iter().filter(|k| k.starts_with("invierte\0")).cloned().collect(), claves),
        _ => (curados.clone(), claves),
    };
    let contradicen = elegidos.iter().filter(|e| s(e, "t") == "suministra" && curados.contains(&clave("suministra", s(e, "d"), s(e, "o")))).count();
    json!({
        "umbral": UMBRAL_CONFIANZA,
        "seleccionados": elegidos.len(),
        "relevantes": relevantes.len(),
        "exactitud": if relevantes.is_empty() { Value::Null } else { json!(redondear(exactos as f64 / relevantes.len() as f64)) },
        "cobertura": if objetivo.is_empty() { Value::Null } else { json!(redondear(objetivo.intersection(&hallados).count() as f64 / objetivo.len() as f64)) },
        "contradicciones": contradicen,
    })
}

pub fn cargar_base(dir: &Path, fuente: &str) -> Result<Option<Value>> {
    Ok(Some(leer(&ruta_base(dir, fuente), Value::Null)?).filter(|v| !v.is_null()))
}

pub fn guardar_base(dir: &Path, metricas: &Value, fuente: &str) -> Result<()> {
    escribir(&ruta_base(dir, fuente), metricas, Some(1))
}

fn pct(x: f64) -> String {
    format!("{:.0}%", x * 100.0)
}

fn n(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0)
}

fn f(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(Value::as_f64)
}

/// Los problemas de la corrida; vacío si es aceptable.
pub fn verificar(m: &Value, base: Option<&Value>, permitir_vacio: bool) -> Vec<String> {
    let mut problemas = vec![];
    let (sel, rel) = (n(m, "seleccionados"), n(m, "relevantes"));
    if sel == 0 && !permitir_vacio {
        problemas.push("ningún enlace supera el umbral de confianza (¿falló la extracción?)".to_string());
    }
    let exactitud = f(m, "exactitud");
    if let (true, Some(x)) = (rel >= MIN_RELEVANTES, exactitud) {
        if x < EXACTITUD_MINIMA {
            problemas.push(format!("exactitud {} bajo el mínimo absoluto {}", pct(x), pct(EXACTITUD_MINIMA)));
        }
    }
    if let Some(base) = base {
        let base_sel = n(base, "seleccionados");
        if (sel as f64) < base_sel as f64 * (1.0 - CAIDA_TAMANO) {
            problemas.push(format!("enlaces seleccionados {sel} vs {base_sel} de referencia"));
        }
        if let (true, Some(x), Some(b)) = (rel >= MIN_RELEVANTES, exactitud, f(base, "exactitud")) {
            if x < b - CAIDA_EXACTITUD {
                problemas.push(format!("exactitud {} vs {} de referencia", pct(x), pct(b)));
            }
        }
        if let (Some(x), Some(b)) = (f(m, "cobertura"), f(base, "cobertura")) {
            if x < b - CAIDA_COBERTURA {
                problemas.push(format!("cobertura {} vs {} de referencia", pct(x), pct(b)));
            }
        }
        if n(m, "contradicciones") > n(base, "contradicciones") + EXTRA_CONTRADICCIONES {
            problemas.push(format!("contradicciones {} vs {} de referencia", n(m, "contradicciones"), n(base, "contradicciones")));
        }
    }
    problemas
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Value {
        json!({"seleccionados": 100, "relevantes": 40, "exactitud": 0.95, "cobertura": 0.30, "contradicciones": 1})
    }

    #[test]
    fn a_run_equal_to_the_reference_is_acceptable() {
        assert!(verificar(&base(), Some(&base()), false).is_empty());
    }

    #[test]
    fn degradations_are_detected() {
        let peor = json!({"seleccionados": 30, "relevantes": 40, "exactitud": 0.60, "cobertura": 0.10, "contradicciones": 9});
        let p = verificar(&peor, Some(&base()), false);
        assert_eq!(p.len(), 5);
        assert_eq!(p[0], "exactitud 60% bajo el mínimo absoluto 70%");
        assert_eq!(p[1], "enlaces seleccionados 30 vs 100 de referencia");
        assert_eq!(p[3], "cobertura 10% vs 30% de referencia");
    }

    #[test]
    fn an_empty_source_is_tolerated_only_when_allowed() {
        let vacia = json!({"seleccionados": 0, "relevantes": 0, "exactitud": null, "cobertura": 0.0, "contradicciones": 0});
        assert!(!verificar(&vacia, None, false).is_empty());
        assert!(verificar(&vacia, None, true).is_empty());
    }

    #[test]
    fn metrics_compare_against_the_curated_links() {
        let e = |o: &str, d: &str, t: &str, p: i64| json!({"o": o, "d": d, "t": t, "p": p});
        let candidatos = vec![
            e("TSM", "NVDA", "suministra", 7), // curado
            e("NVDA", "TSM", "suministra", 5), // contradice: el curado va al revés
            e("AMD", "NVDA", "compite", 9),    // curado (sin dirección)
            e("TSM", "AMD", "suministra", 2),  // bajo el umbral
        ];
        let m = evaluar(&candidatos, "10k");
        assert_eq!((m["seleccionados"].as_i64(), m["relevantes"].as_i64(), m["contradicciones"].as_i64()), (Some(3), Some(3), Some(1)));
        assert_eq!(m["exactitud"], json!(0.667));
        let ocho = evaluar(&[e("NVDA", "TSM", "acuerdo", 5)], "8k");
        assert_eq!((ocho["seleccionados"].as_i64(), ocho["exactitud"].as_f64()), (Some(1), Some(1.0)));
        let trece = evaluar(&[e("NVDA", "INTC", "invierte", 10)], "13f");
        assert_eq!(trece["cobertura"], json!(0.5));
    }

    #[test]
    fn the_reference_round_trips_through_a_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(cargar_base(dir.path(), "10k").unwrap().is_none());
        guardar_base(dir.path(), &base(), "10k").unwrap();
        assert_eq!(cargar_base(dir.path(), "10k").unwrap(), Some(base()));
    }
}
