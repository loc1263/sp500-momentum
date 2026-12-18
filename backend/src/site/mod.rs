// Datos del sitio estático: lee los JSON del backend y deja, para la app Vue (Vite) de frontend/, el JSON de cada página ya formateado
// (tablas, gráficos SVG, números es-AR) y los archivos de datos que lee el navegador. Vue los baja y los pinta (una vista por página).
// Si falta un JSON, esa página muestra qué comando correr en lugar de romper el resto del sitio.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

mod evaluator;
mod etfq;
mod flows;
mod fmt;
mod momentum;
mod panel;
mod pages;
mod quant;
mod shell;
mod table;
mod visor;

use std::path::{Path, PathBuf};

use anyhow::{anyhow, Result};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::report::Report;
use crate::{etfq as etfq_data, gojson, momentum as momentum_data, visor as visor_data};

pub use evaluator::Payload as EvaluatorPayload;
use shell::Meta;

/// Datos de las páginas; `None` significa que ese JSON no existe todavía.
pub struct Inputs {
    pub visor: Option<visor_data::Payload>,
    pub report: Option<Report>,
    pub etfq: Option<etfq_data::Payload>,
    pub evaluator: Option<evaluator::Payload>,
    pub quant: Option<quant::QuantData>,
    pub sector: Option<Value>,
    pub momentum: Option<momentum_data::Payload>,
    pub panel: Option<panel::PanelData>,
    /// Carpeta que dejó `topwx desviacion`; vacía si no existe.
    pub desviacion_dir: String,
}

/// Rutas de los JSON que lee `load_inputs`.
#[derive(Debug, Clone, Default)]
pub struct Paths {
    pub visor: String,
    pub report: String,
    pub evaluator: String,
    pub desviacion: String,
    pub sector: String,
    pub momentum: String,
    pub panel: String,
}

fn read_json<T: DeserializeOwned>(path: &str) -> Result<Option<T>> {
    let Some(raw) = crate::jsonio::read_opt(Path::new(path))? else { return Ok(None) };
    serde_json::from_str(&raw).map(Some).map_err(|e| anyhow!("{path} no es un JSON válido: {e}"))
}

/// Un bloque de report.json (etfq o quant) que puede faltar o ser `null`.
fn block<T: DeserializeOwned>(v: &Value, name: &str, report: &str) -> Result<Option<T>> {
    if v.is_null() {
        return Ok(None);
    }
    serde_json::from_value(v.clone()).map(Some).map_err(|e| anyhow!("el bloque {name} de {report} no es válido: {e}"))
}

/// Lee los JSON; los que no existen quedan en `None` y los que están rotos devuelven error.
pub fn load_inputs(p: &Paths) -> Result<Inputs> {
    let report: Option<Report> = read_json(&p.report)?;
    let etfq = match &report {
        Some(r) => block(&r.etfq, "etfq", &p.report)?,
        None => None,
    };
    let quant = match &report {
        Some(r) => block(&r.quant, "quant", &p.report)?,
        None => None,
    };
    Ok(Inputs {
        visor: read_json(&p.visor)?,
        report,
        etfq,
        evaluator: read_json(&p.evaluator)?,
        quant,
        sector: read_json(&p.sector)?,
        momentum: read_json(&p.momentum)?,
        panel: panel::load(&p.panel)?,
        desviacion_dir: p.desviacion.clone(),
    })
}

/// Escribe el valor como `encoding/json` de Go con el HTML sin escapar: números `1` y no `1.0`, un salto de línea al final.
pub fn go_json(v: &Value) -> String {
    let mut out = String::new();
    write_value(v, &mut out);
    out.push('\n');
    out
}

fn write_value(v: &Value, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => match n.as_f64().filter(|_| n.is_f64()) {
            Some(f) => out.push_str(&gojson::num(f)),
            None => out.push_str(&n.to_string()),
        },
        Value::String(s) => out.push_str(&gojson::string(s).replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")),
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(x, out);
            }
            out.push(']');
        }
        Value::Object(m) => {
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&gojson::string(k));
                out.push(':');
                write_value(x, out);
            }
            out.push('}');
        }
    }
}

pub(crate) struct Builder {
    /// public/data de la app Vue: un JSON por página, que cada vista baja al abrirse.
    data: PathBuf,
    /// public/ de la app Vue: archivos que carga el navegador (empresas/, evaluador.xlsx).
    public: PathBuf,
    meta: Meta,
    fallback: String,
}

/// Escribe los datos de todas las páginas en la app Vue de `site_dir` y devuelve la carpeta de los JSON de página.
pub fn build(inp: &Inputs, site_dir: &Path) -> Result<PathBuf> {
    let b = Builder {
        data: site_dir.join("public").join("data"),
        public: site_dir.join("public"),
        meta: shell::meta_of(inp.report.as_ref()),
        fallback: inp.visor.as_ref().map(|v| v.generated_at.replacen('T', " ", 1)).unwrap_or_default(),
    };
    // Los JSON de página de una corrida anterior no deben quedar si la página ya no existe.
    remove_dir(&b.data)?;
    for dir in [&b.data, &b.public] {
        std::fs::create_dir_all(dir)?;
    }
    remove_dir(&b.public.join(pages::TABLAS_DIR))?;
    b.visor(inp.visor.as_ref())?;
    b.momentum(inp.momentum.as_ref())?;
    b.etfq(inp.etfq.as_ref())?;
    b.evaluator(inp.evaluator.as_ref())?;
    b.quant(inp.quant.as_ref())?;
    b.sector(inp.sector.as_ref())?;
    b.panel(inp.panel.as_ref())?;
    b.desviacion(&inp.desviacion_dir)?;
    b.write("grafo.html", "grafo", "grafo", Value::Null)?;
    b.about(inp.report.as_ref())?;
    Ok(b.data)
}

fn remove_dir(path: &Path) -> Result<()> {
    match std::fs::remove_dir_all(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

impl Builder {
    pub(crate) fn missing(&self, file: &str, tab_id: &str, msg: &str) -> Result<()> {
        self.write(file, "missing", tab_id, Value::String(msg.into()))
    }

    /// Arma los datos de `file` (el nombre de la página, relativo a la raíz del sitio) con la cáscara; `name` es la vista de Vue que
    /// pinta el contenido y `tab_id` elige la pestaña activa.
    pub(crate) fn write(&self, file: &str, name: &str, tab_id: &str, body: Value) -> Result<()> {
        let page = shell::shell(name, tab_id, &self.meta, &self.fallback, body);
        let path = self.data.join(format!("{}.json", file.strip_suffix(".html").unwrap_or(file)));
        write_file(&path, go_json(&page).as_bytes())
    }

    /// Escribe public/<rel> como JSON: los archivos que el navegador pide por fetch cuando hacen falta, en lugar de bajar todo junto.
    pub(crate) fn write_public(&self, rel: &str, v: &Value) -> Result<()> {
        write_file(&self.public.join(rel), go_json(v).as_bytes())
    }

    pub(crate) fn table_rows(&self, name: &str, rows: &[table::Row]) -> Result<()> {
        self.write_public(&format!("{}/{name}.json", pages::TABLAS_DIR), &table::lazy_rows(rows))
    }

    fn reset_public(&self, dir: &str) -> Result<()> {
        remove_dir(&self.public.join(dir))
    }
}

pub(crate) fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    Ok(std::fs::write(path, bytes)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn go_style_json() {
        let v = json!({"a": 1.0, "b": [1, 2.5, null], "c": "x<y>&\u{2028}", "d": 1e-7});
        assert_eq!(go_json(&v), "{\"a\":1,\"b\":[1,2.5,null],\"c\":\"x<y>&\\u2028\",\"d\":1e-7}\n");
    }

    #[test]
    fn build_writes_pages_for_missing_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let inp = Inputs { visor: None, report: None, etfq: None, evaluator: None, quant: None, sector: None, momentum: None, panel: None, desviacion_dir: String::new() };
        let data = build(&inp, dir.path()).unwrap();
        let about = std::fs::read_to_string(data.join("about.json")).unwrap();
        assert!(about.starts_with("{\"Page\":\"missing\",\"SiteName\":\"Momentum y Scores\""), "{about}");
        assert!(about.contains("Ejecute topwx export"));
        let grafo: Value = serde_json::from_str(&std::fs::read_to_string(data.join("grafo.json")).unwrap()).unwrap();
        assert_eq!((grafo["Page"].as_str(), grafo["Body"].is_null()), (Some("grafo"), true));
        for f in ["index", "etfq", "quant", "evaluador", "visor", "sector", "desviacion", "panel", "panel-ficha", "panel-cartera"] {
            assert!(data.join(format!("{f}.json")).exists(), "{f}");
        }
    }
}
