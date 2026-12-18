// Panel SP500: precios de Yahoo, fundamentales de la SEC (10-K y 10-Q), indicadores, valoración, screening, riesgo y carteras de gestores
// (13F). Cada etapa lee y escribe archivos intermedios (CSV) en `[panel] output_dir`, así que se puede correr una sola mientras sus
// entradas existan. Precios y SEC no dependen entre sí y corren en paralelo (son servidores distintos); indicadores necesita a ambas,
// carteras corre después de la SEC para no sumar solicitudes a la misma IP y el análisis cierra.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

mod analisis;
mod carteras;
mod empresas;
mod estadistica;
mod indicadores;
mod precios;
mod sec;
mod sec_http;

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Result};
use rohoo::Client;

pub use analisis::{datos_dudosos, DIR_WEB, VERSION_CONTRATO};
pub use empresas::{empresas, simbolo_valido, simbolo_yahoo, Empresa};
pub use sec_http::ClienteSec;

use crate::config::{self, Config};
use crate::errs;

// Archivos intermedios de cada etapa, dentro de `[panel] output_dir`.
pub const FILE_EMPRESAS: &str = "sp500_empresas.csv";
pub const FILE_PRECIOS: &str = "sp500_precios.csv";
pub const FILE_SPLITS: &str = "sp500_splits.csv";
pub const FILE_REFERENCIAS: &str = "referencias.csv";
pub const FILE_FUNDAMENTALES: &str = "sec_fundamentales.csv";
pub const FILE_ACCIONES: &str = "sec_acciones.csv";
pub const FILE_INDICADORES: &str = "sp500_indicadores.csv";
pub const FILE_VALORACION: &str = "sp500_valoracion.csv";
pub const FILE_CARTERAS: &str = "carteras.csv";

/// Etapas de datos, en el orden de ejecución.
pub const ETAPAS: [&str; 5] = ["precios", "sec", "indicadores", "carteras", "analisis"];

/// Opciones que sobrescriben la configuración en todas las etapas. Con `simbolos` o `limite` la corrida es parcial: sus archivos llevan el
/// sufijo `_parcial` y los completos no se tocan (solo para pruebas).
#[derive(Debug, Clone, Default)]
pub struct Opciones {
    pub simbolos: Vec<String>,
    pub limite: usize,
    pub anios: i64,
}

impl Opciones {
    pub fn parcial(&self) -> bool {
        !self.simbolos.is_empty() || self.limite > 0
    }

    /// Ruta de un archivo intermedio; en modo parcial lleva `_parcial` antes de la extensión.
    pub fn ruta(&self, cfg: &Config, nombre: &str) -> PathBuf {
        let nombre = if self.parcial() {
            match nombre.rsplit_once('.') {
                Some((base, ext)) => format!("{base}_parcial.{ext}"),
                None => format!("{nombre}_parcial"),
            }
        } else {
            nombre.to_string()
        };
        Path::new(&cfg.panel.output_dir).join(nombre)
    }

    /// Nombre de un archivo o carpeta de salida; en modo parcial lleva `_parcial` al final.
    pub fn nombre(&self, base: &str) -> String {
        if self.parcial() {
            format!("{base}_parcial")
        } else {
            base.to_string()
        }
    }
}

/// Resumen de una etapa para el resumen final de la corrida.
#[derive(Debug, Default, Clone)]
pub struct Informe {
    pub etapa: String,
    pub procesados: usize,
    pub fallidos: Vec<String>,
    pub detalle: Vec<String>,
    pub duracion: Duration,
}

/// Formato de todas las fechas de los archivos.
pub const FECHA: &str = "%Y-%m-%d";

/// Escribe un CSV en un archivo parcial y lo renombra al terminar: una corrida interrumpida no deja datos truncados ni mezclados con los
/// de la anterior.
pub fn escribir_csv(ruta: &Path, f: impl FnOnce(&mut csv::Writer<std::fs::File>) -> Result<()>) -> Result<()> {
    if let Some(dir) = ruta.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = ruta.as_os_str().to_os_string();
    tmp.push(".part");
    let tmp = PathBuf::from(tmp);
    let archivo = std::fs::File::create(&tmp).map_err(|e| anyhow::anyhow!("no se pudo crear {}: {e}", tmp.display()))?;
    let mut w = csv::WriterBuilder::new().flexible(true).from_writer(archivo);
    let res = f(&mut w).and_then(|()| Ok(w.flush()?));
    drop(w);
    match res {
        Ok(()) => Ok(std::fs::rename(&tmp, ruta)?),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            bail!("no se pudo escribir {}: {e}", ruta.display())
        }
    }
}

/// Lee un CSV completo (con cabecera) como filas de texto; si no existe avisa qué etapa lo genera.
pub fn leer_csv(ruta: &Path, etapa: &str) -> Result<Vec<csv::StringRecord>> {
    let archivo = std::fs::File::open(ruta).map_err(|e| anyhow::anyhow!("no se pudo leer {} (corre antes la etapa {etapa}): {e}", ruta.display()))?;
    let mut rd = csv::ReaderBuilder::new().has_headers(false).flexible(true).from_reader(archivo);
    rd.records().map(|r| r.map_err(|e| anyhow::anyhow!("{}: {e}", ruta.display()))).collect()
}

/// Entero con separador de miles (punto).
pub fn miles(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Elige las etapas pedidas (sin ninguna, todas), en el orden de ejecución.
pub fn elegir_etapas(pedidas: &[String]) -> Result<Vec<&'static str>> {
    if pedidas.is_empty() {
        return Ok(ETAPAS.to_vec());
    }
    for e in pedidas {
        if !ETAPAS.contains(&e.as_str()) {
            bail!("etapa desconocida {e:?} (las etapas son: {})", ETAPAS.join(", "));
        }
    }
    Ok(ETAPAS.iter().copied().filter(|e| pedidas.iter().any(|p| p == e)).collect())
}

/// Registra el error de una etapa y devuelve su informe si salió bien.
fn corre(nombre: &str, r: Result<Informe>, errores: &mut Vec<String>) -> Option<Informe> {
    match r {
        Ok(i) => Some(i),
        Err(e) => {
            log::error!("Panel: etapa {nombre}: {e}");
            errores.push(format!("{nombre}: {e}"));
            None
        }
    }
}

/// Corre las etapas elegidas y devuelve el informe de cada una. Si una falla, no corren las que dependen de ella; el error incluye todas
/// las fallas. Las etapas independientes de la fallida sí terminan.
pub async fn datos(cfg: &Config, y: Client, o: &Opciones, etapas: &[&str]) -> (Vec<Informe>, Result<()>) {
    let tiene = |e: &str| etapas.contains(&e);
    if (tiene("sec") || tiene("carteras")) && cfg.panel.sec.contact().is_empty() {
        return (vec![], Err(errs::PAN_SIN_CONTACTO.error(format!("define {} o [panel.sec] user_agent en config.local.toml", config::SEC_USER_AGENT_ENV))));
    }
    let mut informes = Vec::new();
    let mut errores: Vec<String> = Vec::new();

    // Precios y SEC no dependen entre sí: corren juntas.
    let (r_precios, r_sec) = {
        let precios = async { if tiene("precios") { Some(precios::precios(cfg, y.clone(), o).await) } else { None } };
        let sec = async { if tiene("sec") { Some(sec::sec(cfg, o).await) } else { None } };
        futures_util::future::join(precios, sec).await
    };
    let (mut ok_precios, mut ok_sec) = (true, true);
    if let Some(r) = r_precios {
        match corre("precios", r, &mut errores) {
            Some(i) => informes.push(i),
            None => ok_precios = false,
        }
    }
    if let Some(r) = r_sec {
        match corre("sec", r, &mut errores) {
            Some(i) => informes.push(i),
            None => ok_sec = false,
        }
    }

    let mut ok_ind = true;
    if tiene("indicadores") {
        if !ok_precios || !ok_sec {
            ok_ind = false;
            errores.push("indicadores: omitida porque una etapa de la que depende falló".into());
        } else {
            log::info!("Panel: etapa indicadores");
            match corre("indicadores", indicadores::indicadores(cfg, o), &mut errores) {
                Some(i) => informes.push(i),
                None => ok_ind = false,
            }
        }
    }
    if tiene("carteras") {
        if !ok_sec {
            errores.push("carteras: omitida porque la etapa sec falló".into());
        } else {
            log::info!("Panel: etapa carteras");
            if let Some(i) = corre("carteras", carteras::carteras(cfg, o).await, &mut errores) {
                informes.push(i);
            }
        }
    }
    // El análisis usa los archivos de precios e indicadores; las carteras son opcionales (sin ellas la sección se omite).
    if tiene("analisis") {
        if !ok_precios || !ok_ind {
            errores.push("analisis: omitida porque una etapa de la que depende falló".into());
        } else {
            log::info!("Panel: etapa analisis");
            if let Some(i) = corre("analisis", analisis::analisis(cfg, o), &mut errores) {
                informes.push(i);
            }
        }
    }
    let res = if errores.is_empty() { Ok(()) } else { Err(anyhow::anyhow!("{}", errores.join("; "))) };
    (informes, res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_runs_use_suffixed_files() {
        let cfg = Config::default();
        let completo = Opciones::default();
        assert_eq!(completo.ruta(&cfg, FILE_PRECIOS), Path::new("output/panel").join("sp500_precios.csv"));
        assert_eq!(completo.nombre("web"), "web");
        let parcial = Opciones { simbolos: vec!["AAPL".into()], ..Default::default() };
        assert!(parcial.parcial());
        assert_eq!(parcial.ruta(&cfg, FILE_PRECIOS), Path::new("output/panel").join("sp500_precios_parcial.csv"));
        assert_eq!(parcial.nombre("web"), "web_parcial");
        assert!(Opciones { limite: 3, ..Default::default() }.parcial());
    }

    #[test]
    fn stage_selection_keeps_execution_order() {
        assert_eq!(elegir_etapas(&[]).unwrap().len(), 5);
        let e = elegir_etapas(&["analisis".to_string(), "precios".to_string()]).unwrap();
        assert_eq!(e, ["precios", "analisis"]);
        assert!(elegir_etapas(&["nada".to_string()]).unwrap_err().to_string().contains("etapa desconocida"));
    }

    #[test]
    fn thousands_separator_uses_dots() {
        assert_eq!((miles(0).as_str(), miles(999).as_str(), miles(1000).as_str(), miles(1234567).as_str()), ("0", "999", "1.000", "1.234.567"));
    }

    #[test]
    fn csv_is_written_atomically_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a/b.csv");
        escribir_csv(&p, |w| {
            w.write_record(["x", "y"])?;
            w.write_record(["1,5", "\"q\""])?;
            Ok(())
        })
        .unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "x,y\n\"1,5\",\"\"\"q\"\"\"\n");
        let filas = leer_csv(&p, "x").unwrap();
        assert_eq!(filas[1].get(0), Some("1,5"));
        assert!(!dir.path().join("a/b.csv.part").exists());
        assert!(escribir_csv(&p, |_| bail!("falla")).is_err());
        assert!(std::fs::read_to_string(&p).unwrap().starts_with("x,y"));
        assert!(leer_csv(&dir.path().join("nada.csv"), "sec").unwrap_err().to_string().contains("corre antes la etapa sec"));
    }
}
