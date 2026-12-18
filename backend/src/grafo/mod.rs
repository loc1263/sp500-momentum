// Grafo de relaciones entre empresas tecnológicas de EE. UU.: extrae de la SEC (10-K, 13F y 8-K), valida cada fuente y regenera el JSON del
// grafo del sitio.
//
// Cada fuente se valida por separado: si una empeora o falla, conserva su versión anterior y las demás se publican. Los archivos de datos
// (ciks.json, enlaces_*.json, metricas_base_*.json y las cachés) viven en una carpeta aparte (`tools/grafo`).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

mod calidad;
mod catalogo;
mod cliente;
mod diez_k;
mod ocho_k;
mod trece_f;
mod union;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Result};
use serde_json::Value;

use catalogo::{FUENTES_SEC, UMBRALIZADAS, UMBRAL_CONFIANZA};
use cliente::{a_json, a_json_linea, leer, preparar, Contexto};

/// Carpeta de los datos del grafo y archivo del JSON que lee el sitio.
#[derive(Debug, Clone)]
pub struct Rutas {
    pub dir: PathBuf,
    pub salida: PathBuf,
    /// Contacto que exige la SEC («Nombre correo@dominio»), ya resuelto desde el entorno o la configuración.
    pub contacto: String,
}

impl Rutas {
    fn enlaces(&self, fuente: &str) -> PathBuf {
        union::archivo_enlaces(&self.dir, fuente)
    }

    fn cache(&self, fuente: &str) -> PathBuf {
        self.dir.join(format!("cache_{fuente}"))
    }

    fn ciks(&self) -> PathBuf {
        self.dir.join(union::ARCHIVO_CIKS)
    }
}

fn unidad(fuente: &str) -> &'static str {
    match fuente {
        "10k" => "enlaces candidatos",
        "13f" => "enlaces",
        _ => "acuerdos candidatos",
    }
}

async fn ejecutar(fuente: &str, destino: &Path, rutas: &Rutas, ctx: &Contexto, completo: bool) -> Result<usize> {
    let cache = rutas.cache(fuente);
    match fuente {
        "10k" => diez_k::ejecutar(destino, &cache, ctx, completo).await,
        "13f" => trece_f::ejecutar(destino, &cache, ctx, completo).await,
        "8k" => ocho_k::ejecutar(destino, &cache, ctx, completo).await,
        otra => bail!("fuente desconocida: {otra} (10k, 13f u 8k)"),
    }
}

/// Enlaces (origen, destino, tipo) de un archivo que superan el umbral de confianza de su fuente.
fn elegidos(ruta: &Path, fuente: &str) -> Result<HashSet<(String, String, String)>> {
    let datos = match leer(ruta, Value::Array(vec![]))? {
        Value::Array(a) => a,
        _ => bail!("{} no es un JSON válido: se esperaba una lista", ruta.display()),
    };
    let s = |e: &Value, k: &str| e.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    Ok(datos
        .iter()
        .filter(|e| !UMBRALIZADAS.contains(&fuente) || e.get("p").and_then(Value::as_i64).unwrap_or(0) >= UMBRAL_CONFIANZA)
        .map(|e| (s(e, "o"), s(e, "d"), s(e, "t")))
        .collect())
}

fn lista(c: &HashSet<(String, String, String)>) -> String {
    let mut v: Vec<&(String, String, String)> = c.iter().collect();
    v.sort();
    v.iter().map(|(o, d, t)| format!("{o}-{d}[{t}]")).collect::<Vec<_>>().join(", ")
}

/// Actualiza una fuente. Devuelve `true` si quedó actualizada.
async fn procesar(fuente: &str, rutas: &Rutas, ctx: &Contexto, aceptar_base: bool) -> Result<bool> {
    let ruta = rutas.enlaces(fuente);
    let nuevo = rutas.dir.join(format!("enlaces_{fuente}.nuevo.json"));
    println!("\n== {fuente} ==");
    if let Err(e) = ejecutar(fuente, &nuevo, rutas, ctx, true).await {
        println!("[{fuente}] falló: {e}. Se conserva la versión anterior.");
        let _ = std::fs::remove_file(&nuevo);
        return Ok(false);
    }
    let candidatos = match leer(&nuevo, Value::Array(vec![]))? {
        Value::Array(a) => a,
        _ => vec![],
    };
    let metricas = calidad::evaluar(&candidatos, fuente);
    let base = calidad::cargar_base(&rutas.dir, fuente)?;
    println!("{}", a_json_linea(&metricas));
    let problemas = calidad::verificar(&metricas, base.as_ref(), fuente != "10k");
    if !problemas.is_empty() {
        for p in problemas {
            println!("[{fuente}] PROBLEMA: {p}");
        }
        println!("[{fuente}] No se publicó: se conserva la versión anterior.");
        std::fs::remove_file(&nuevo)?;
        return Ok(false);
    }
    let (antes, despues) = (elegidos(&ruta, fuente)?, elegidos(&nuevo, fuente)?);
    std::fs::rename(&nuevo, &ruta)?;
    if base.is_none() || aceptar_base {
        calidad::guardar_base(&rutas.dir, &metricas, fuente)?;
        println!("[{fuente}] Referencia de calidad actualizada.");
    }
    for (etiqueta, conjunto) in [("Nuevos", despues.difference(&antes).cloned().collect::<HashSet<_>>()), ("Desaparecidos", antes.difference(&despues).cloned().collect())] {
        if !conjunto.is_empty() {
            println!("[{fuente}] {etiqueta} ({}): {}", conjunto.len(), lista(&conjunto));
        }
    }
    Ok(true)
}

/// Extrae de la SEC las tres fuentes, valida cada una y regenera el JSON del grafo. Falla si alguna fuente no se pudo actualizar (para que
/// lo note quien lo programó).
pub async fn actualizar(rutas: &Rutas, aceptar_base: bool) -> Result<()> {
    let ctx = preparar(&rutas.ciks(), &rutas.contacto, &[]).await.map_err(|e| anyhow!("No se pudo preparar la descarga: {e}"))?;
    let mut fallidas = vec![];
    for fuente in FUENTES_SEC {
        if !procesar(fuente, rutas, &ctx, aceptar_base).await? {
            fallidas.push(fuente);
        }
    }
    union::generar(&rutas.dir, &rutas.salida)?;
    if !fallidas.is_empty() {
        bail!("Fuentes sin actualizar: {}", fallidas.join(", "));
    }
    Ok(())
}

/// Extrae una sola fuente (sin validarla). Con tickers solo baja esos y no limpia la caché.
pub async fn extraer(rutas: &Rutas, fuente: &str, tickers: &[String]) -> Result<()> {
    let ctx = preparar(&rutas.ciks(), &rutas.contacto, tickers).await?;
    let destino = rutas.enlaces(fuente);
    let n = ejecutar(fuente, &destino, rutas, &ctx, tickers.is_empty()).await?;
    println!("OK: {} ({n} {})", destino.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), unidad(fuente));
    Ok(())
}

/// Evalúa una fuente contra la referencia; con `aceptar` fija las métricas como referencia. Falla si la corrida es peor.
pub fn evaluar(rutas: &Rutas, fuente: &str, aceptar: bool) -> Result<()> {
    if !FUENTES_SEC.contains(&fuente) {
        bail!("fuente desconocida: {fuente} (10k, 13f u 8k)");
    }
    let candidatos = match leer(&rutas.enlaces(fuente), Value::Array(vec![]))? {
        Value::Array(a) => a,
        _ => vec![],
    };
    let metricas = calidad::evaluar(&candidatos, fuente);
    println!("{}", a_json(&metricas, Some(1)));
    let problemas = calidad::verificar(&metricas, calidad::cargar_base(&rutas.dir, fuente)?.as_ref(), fuente != "10k");
    for p in &problemas {
        println!("PROBLEMA: {p}");
    }
    if aceptar {
        calidad::guardar_base(&rutas.dir, &metricas, fuente)?;
        println!("Referencia guardada en {}", calidad::ruta_base(&rutas.dir, fuente).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    }
    if problemas.is_empty() {
        Ok(())
    } else {
        bail!("la calidad de {fuente} empeoró: {} problema(s)", problemas.len())
    }
}

/// Une las fuentes y escribe el JSON del sitio; no necesita internet.
pub fn unir(rutas: &Rutas) -> Result<()> {
    union::generar(&rutas.dir, &rutas.salida)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_links_over_the_threshold_count_for_free_text_sources() {
        let dir = tempfile::tempdir().unwrap();
        let ruta = dir.path().join("e.json");
        cliente::escribir(&ruta, &json!([{"o": "A", "d": "B", "t": "suministra", "p": 4}, {"o": "C", "d": "D", "t": "suministra", "p": 3}]), Some(1)).unwrap();
        assert_eq!(elegidos(&ruta, "10k").unwrap().len(), 1);
        assert_eq!(elegidos(&ruta, "13f").unwrap().len(), 2);
        assert!(elegidos(&dir.path().join("nada.json"), "8k").unwrap().is_empty());
        assert_eq!(lista(&elegidos(&ruta, "13f").unwrap()), "A-B[suministra], C-D[suministra]");
    }

    #[test]
    fn evaluating_an_unknown_source_fails() {
        let r = Rutas { dir: PathBuf::from("."), salida: PathBuf::from("x"), contacto: String::new() };
        assert!(evaluar(&r, "9z", false).unwrap_err().to_string().starts_with("fuente desconocida"));
    }
}
