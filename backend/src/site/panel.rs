// Páginas del Panel SP500: lee los JSON que dejó topwx panel (empresas, mercado, fichas y carteras) y arma lo que pintan las vistas del sitio:
// el cuerpo de cada página (tablas ya recortadas, puntos de los gráficos y parámetros), la ficha de cada empresa con las medianas de su
// sector, sus comparables y los gestores que la tienen, y la cartera de cada gestor.
//
// Los JSON se tratan como `Value`: el sitio solo recorta columnas y reordena, y así conserva tal cual lo que escribió el análisis.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Map, Value};

use super::evaluator::company_key;
use super::Builder;
use crate::jsonio;
use crate::panel::{datos_dudosos, VERSION_CONTRATO};

const PANEL_DIR: &str = "panel";
const SIN_DATOS: &str = "Sin datos del Panel SP500. Ejecute topwx panel (o el pipeline) en backend/ y vuelva a generar el sitio.";
const SIN_CARTERAS: &str = "Sin carteras de gestores. Ejecute topwx panel carteras analisis (o el pipeline) en backend/ y vuelva a generar el sitio.";

type Obj = Map<String, Value>;

/// JSON del análisis, leídos de `[panel] output_dir/web`. Las fichas y las carteras de gestor se leen una por una al armar el sitio, para
/// no tener los cientos de series de precios en memoria a la vez.
pub struct PanelData {
    dir: PathBuf,
    meta: Obj,
    empresas: Vec<Obj>,
    mercado: Obj,
    /// `None` si no hay carteras.
    carteras: Option<Obj>,
}

fn read_obj(path: &Path) -> Result<Option<Value>> {
    let Some(raw) = jsonio::read_opt(path)? else { return Ok(None) };
    serde_json::from_str(&raw).map(Some).map_err(|e| anyhow!("{} no es un JSON válido: {e}", path.display()))
}

fn must(path: &Path) -> Result<Value> {
    read_obj(path)?.ok_or_else(|| anyhow!("no existe {}", path.display()))
}

fn obj(v: Value, path: &Path) -> Result<Obj> {
    match v {
        Value::Object(o) => Ok(o),
        _ => bail!("{} no es un JSON válido: se esperaba un objeto", path.display()),
    }
}

/// Lee el análisis; `None` si todavía no existe (esas páginas avisan qué comando correr) y error si está roto o es de otra versión.
pub fn load(dir: &str) -> Result<Option<PanelData>> {
    if dir.is_empty() {
        return Ok(None);
    }
    let dir = PathBuf::from(dir);
    let meta_path = dir.join("meta.json");
    let Some(meta) = read_obj(&meta_path)? else { return Ok(None) };
    let meta = obj(meta, &meta_path)?;
    let version = meta.get("version").and_then(Value::as_i64).unwrap_or(0);
    if version != VERSION_CONTRATO {
        bail!("el contrato del Panel SP500 es de la versión {version} y el sitio espera la {VERSION_CONTRATO}: vuelva a correr topwx panel");
    }
    let emp_path = dir.join("empresas.json");
    let empresas = match must(&emp_path)? {
        Value::Array(a) => a.into_iter().map(|v| obj(v, &emp_path)).collect::<Result<Vec<_>>>()?,
        _ => bail!("{} no es un JSON válido: se esperaba una lista", emp_path.display()),
    };
    let mercado_path = dir.join("mercado.json");
    let mercado = obj(must(&mercado_path)?, &mercado_path)?;
    let carteras = if meta.get("tiene_carteras").and_then(Value::as_bool).unwrap_or(false) {
        let p = dir.join("carteras.json");
        Some(obj(must(&p)?, &p)?)
    } else {
        None
    };
    Ok(Some(PanelData { dir, meta, empresas, mercado, carteras }))
}

// ---- Acceso a campos

fn num(o: &Obj, k: &str) -> Option<f64> {
    o.get(k).and_then(Value::as_f64)
}

fn text<'a>(o: &'a Obj, k: &str) -> &'a str {
    o.get(k).and_then(Value::as_str).unwrap_or("")
}

fn field(o: &Obj, k: &str) -> Value {
    o.get(k).cloned().unwrap_or(Value::Null)
}

/// Objeto con las claves `(salida, origen)` de `o`, en ese orden; lo que falta queda en `null`.
fn pick(o: &Obj, keys: &[(&str, &str)]) -> Value {
    Value::Object(keys.iter().map(|(out, src)| (out.to_string(), field(o, src))).collect())
}

fn alertas(o: &Obj) -> Vec<String> {
    o.get("alertas").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// Diferencia con los datos faltantes como -1e308: ordena de mayor a menor dejando los vacíos al final.
fn cmp_ptr(a: Option<f64>, b: Option<f64>) -> f64 {
    a.unwrap_or(-1e308) - b.unwrap_or(-1e308)
}

/// Orden estable de mayor a menor según `cmp_ptr`.
fn sort_desc<T>(v: &mut [T], key: impl Fn(&T) -> Option<f64>) {
    v.sort_by(|a, b| {
        let d = cmp_ptr(key(a), key(b));
        if d > 0.0 {
            Ordering::Less
        } else if cmp_ptr(key(b), key(a)) > 0.0 {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    });
}

const SCREENING: [(&str, &str); 16] = [
    ("rank", "rank_global"),
    ("simbolo", "simbolo"),
    ("nombre", "nombre"),
    ("sector", "sector"),
    ("capitalizacion", "capitalizacion"),
    ("calidad", "calidad"),
    ("valor", "valor"),
    ("puntaje", "puntaje"),
    ("roe", "roe"),
    ("margen_operativo", "margen_operativo"),
    ("deuda_neta_ebitda", "deuda_neta_ebitda"),
    ("crec_ingresos", "crec_ingresos"),
    ("pe", "pe"),
    ("ev_ebitda", "ev_ebitda"),
    ("fcf_yield", "fcf_yield"),
    ("alertas", "alertas"),
];

const RIESGO: [(&str, &str); 10] = [
    ("simbolo", "simbolo"),
    ("nombre", "nombre"),
    ("sector", "sector"),
    ("retorno_1a", "retorno_1a"),
    ("cagr", "cagr"),
    ("vol", "vol"),
    ("sharpe", "sharpe"),
    ("max_dd", "max_dd"),
    ("beta", "beta"),
    ("corr_mercado", "corr_mercado"),
];

const COMPARABLE: [(&str, &str); 12] = [
    ("simbolo", "simbolo"),
    ("nombre", "nombre"),
    ("capitalizacion", "capitalizacion"),
    ("pe", "pe"),
    ("ev_ebitda", "ev_ebitda"),
    ("fcf_yield", "fcf_yield"),
    ("roe", "roe"),
    ("margen_operativo", "margen_operativo"),
    ("crec_ingresos", "crec_ingresos"),
    ("calidad", "calidad"),
    ("valor", "valor"),
    ("puntaje", "puntaje"),
];

const EMPRESA: [(&str, &str); 13] = [
    ("simbolo", "simbolo"),
    ("nombre", "nombre"),
    ("sector", "sector"),
    ("capitalizacion", "capitalizacion"),
    ("precio", "precio"),
    ("pe", "pe"),
    ("roe", "roe"),
    ("retorno_1a", "retorno_1a"),
    ("vol", "vol"),
    ("sharpe", "sharpe"),
    ("calidad", "calidad"),
    ("valor", "valor"),
    ("puntaje", "puntaje"),
];

/// Datos de la ficha que se comparan con la mediana de su sector.
const CAMPOS_MEDIANA: [&str; 21] = [
    "pe",
    "ev_ebitda",
    "ps",
    "pb",
    "fcf_yield",
    "rend_accionista",
    "roe",
    "roa",
    "margen_operativo",
    "margen_fcf",
    "deuda_neta_ebitda",
    "cobertura_intereses",
    "crec_ingresos",
    "crec_utilidad_op",
    "retorno_1a",
    "retorno_3a",
    "cagr",
    "vol",
    "sharpe",
    "max_dd",
    "beta",
];

fn filas(es: &[&Obj], keys: &[(&str, &str)]) -> Value {
    Value::Array(es.iter().map(|e| pick(e, keys)).collect())
}

/// Mediana de los valores presentes; `None` si no hay ninguno.
fn mediana(xs: impl Iterator<Item = Option<f64>>) -> Option<f64> {
    let mut v: Vec<f64> = xs.flatten().collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    Some(if n % 2 == 0 { (v[n / 2 - 1] + v[n / 2]) / 2.0 } else { v[n / 2] })
}

fn json_num(x: Option<f64>) -> Value {
    x.map_or(Value::Null, |v| json!(v))
}

impl PanelData {
    fn meta_list(&self, k: &str) -> Vec<String> {
        self.meta.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
    }

    fn param(&self, k: &str) -> Value {
        self.meta.get("parametros").and_then(|p| p.get(k)).cloned().unwrap_or(Value::Null)
    }

    fn param_n(&self, k: &str) -> usize {
        self.param(k).as_u64().unwrap_or(0) as usize
    }

    fn parametros(&self) -> Value {
        let zero = |k: &str| match self.param(k) {
            Value::Null => json!(0),
            v => v,
        };
        json!({
            "peso_calidad": zero("peso_calidad"), "peso_valor": zero("peso_valor"), "grupos_calidad": self.param("grupos_calidad"), "grupos_valor": self.param("grupos_valor"),
            "tasa_libre_riesgo": self.param("tasa_libre_riesgo"), "dias_bolsa_anio": zero("dias_bolsa_anio"), "min_sesiones": zero("min_sesiones"),
            "umbral_alerta_diaria": zero("umbral_alerta_diaria"), "top_general": zero("top_general"),
            "cantidad_extremos": zero("cantidad_extremos"),
        })
    }

    fn referencia(&self) -> Value {
        let r = self.mercado.get("referencia").and_then(Value::as_object).cloned().unwrap_or_default();
        pick(&r, &[("nombre", "nombre"), ("fuente_tasa", "fuente_tasa")])
    }

    /// Empresas del análisis con puntaje, de mayor a menor.
    fn con_puntaje(&self) -> Vec<&Obj> {
        let mut con: Vec<&Obj> = self.empresas.iter().filter(|e| num(e, "puntaje").is_some()).collect();
        con.sort_by(|a, b| num(b, "puntaje").unwrap_or(0.0).total_cmp(&num(a, "puntaje").unwrap_or(0.0)));
        con
    }

    /// Las empresas sin puntaje con la causa: sin fundamentales, sin capitalización, sin valor o sin calidad.
    fn sin_puntaje(&self) -> Value {
        Value::Array(
            self.empresas
                .iter()
                .filter(|e| num(e, "puntaje").is_none())
                .map(|e| {
                    let motivo = match () {
                        _ if text(e, "acciones") == "sin_fundamentales" => "sin fundamentales: la SEC no tiene un año fiscal completo (empresa nueva o escisión)",
                        _ if num(e, "capitalizacion").is_none() => "sin capitalización (varias clases de acciones o acciones inconsistentes)",
                        _ if num(e, "valor").is_none() => "sin valor: faltan múltiplos válidos",
                        _ if num(e, "calidad").is_none() => "sin calidad: faltan fundamentales",
                        _ => "faltan datos de valor y de calidad",
                    };
                    json!({"simbolo": field(e, "simbolo"), "motivo": motivo})
                })
                .collect(),
        )
    }

    fn resumen(&self) -> Value {
        let con = self.con_puntaje();
        let (top, revisar) = ranking_limpio(&con, 10);
        let fechas = self.meta_list("fechas");
        json!({
            "fecha_datos": field(&self.meta, "fecha_datos"), "desde": fechas.first().cloned().unwrap_or_default(), "empresas": field(&self.meta, "empresas"),
            "con_puntaje": field(&self.meta, "con_puntaje"), "sectores": self.meta_list("sectores").len(), "sesiones": fechas.len(),
            "top": filas(&top, &SCREENING), "revisar": filas(&revisar, &SCREENING), "sin_puntaje": self.sin_puntaje(),
        })
    }

    fn screening(&self) -> Value {
        let con = self.con_puntaje();
        let puntos: Vec<Value> = con
            .iter()
            .filter(|e| num(e, "calidad").is_some() && num(e, "valor").is_some())
            .map(|e| pick(e, &[("simbolo", "simbolo"), ("nombre", "nombre"), ("sector", "sector"), ("valor", "valor"), ("calidad", "calidad")]))
            .collect();
        let (top, revisar) = ranking_limpio(&con, self.param_n("top_general"));
        let mut por_sector = vec![];
        for sector in self.meta_list("sectores") {
            let d: Vec<&Obj> = con.iter().copied().filter(|e| text(e, "sector") == sector).collect();
            let Some(first) = d.first() else { continue };
            por_sector.push(json!({"sector": sector, "total": field(first, "empresas_sector"), "filas": filas(&d[..self.param_n("top_por_sector").min(d.len())], &SCREENING)}));
        }
        json!({
            "parametros": self.parametros(), "sectores": field(&self.meta, "sectores"), "fecha_datos": field(&self.meta, "fecha_datos"), "con_puntaje": con.len(),
            "puntos": puntos, "top": filas(&top, &SCREENING), "por_sector": por_sector, "sin_puntaje": self.sin_puntaje(), "revisar": filas(&revisar, &SCREENING),
        })
    }

    fn riesgo(&self) -> Value {
        let puntos: Vec<Value> = self
            .empresas
            .iter()
            .filter(|e| num(e, "cagr").is_some() && num(e, "vol").is_some())
            .map(|e| pick(e, &[("simbolo", "simbolo"), ("nombre", "nombre"), ("sector", "sector"), ("vol", "vol"), ("cagr", "cagr"), ("sharpe", "sharpe"), ("max_dd", "max_dd")]))
            .collect();
        let con_sharpe: Vec<&Obj> = self.empresas.iter().filter(|e| num(e, "sharpe").is_some()).collect();
        let n = self.param_n("cantidad_extremos");
        let mut mejores = con_sharpe.clone();
        mejores.sort_by(|a, b| num(b, "sharpe").unwrap_or(0.0).total_cmp(&num(a, "sharpe").unwrap_or(0.0)));
        let mut peores = con_sharpe;
        peores.sort_by(|a, b| num(a, "sharpe").unwrap_or(0.0).total_cmp(&num(b, "sharpe").unwrap_or(0.0)));
        let mut por_sector: Vec<Value> = self.mercado.get("sectores").and_then(Value::as_array).cloned().unwrap_or_default();
        sort_desc(&mut por_sector, |s| s.get("sharpe").and_then(Value::as_f64));
        let mut mov: Vec<&Obj> = self.empresas.iter().filter(|e| num(e, "mov_extremos").is_some_and(|m| m > 0.0)).collect();
        mov.sort_by(|a, b| num(b, "mov_extremos").unwrap_or(0.0).total_cmp(&num(a, "mov_extremos").unwrap_or(0.0)));
        let movimientos: Vec<Value> = mov.iter().take(20).map(|e| pick(e, &[("simbolo", "simbolo"), ("nombre", "nombre"), ("mov_extremos", "mov_extremos")])).collect();
        let corr = self.mercado.get("correlacion").and_then(Value::as_object).cloned().unwrap_or_default();
        json!({
            "parametros": self.parametros(), "sectores": field(&self.meta, "sectores"), "fecha_datos": field(&self.meta, "fecha_datos"), "empresas": self.empresas.len(),
            "referencia": self.referencia(), "puntos": puntos, "fechas": field(&self.meta, "fechas"), "indice": field(&self.mercado, "indice"),
            "caida": field(&self.mercado, "caida"), "mejores": filas(&mejores[..n.min(mejores.len())], &RIESGO), "peores": filas(&peores[..n.min(peores.len())], &RIESGO),
            "por_sector": por_sector, "correlacion": pick(&corr, &[("sectores", "sectores"), ("matriz", "matriz")]), "n_movimientos": mov.len(), "movimientos": movimientos,
        })
    }

    /// Las empresas ordenadas alfabéticamente por símbolo.
    fn por_simbolo(&self) -> Vec<&Obj> {
        let mut es: Vec<&Obj> = self.empresas.iter().collect();
        es.sort_by(|a, b| text(a, "simbolo").cmp(text(b, "simbolo")));
        es
    }

    fn empresas_page(&self) -> Value {
        json!({"sectores": field(&self.meta, "sectores"), "filas": filas(&self.por_simbolo(), &EMPRESA)})
    }

    fn carteras_page(&self, c: &Obj) -> Value {
        let gestores = c.get("gestores").and_then(Value::as_array).cloned().unwrap_or_default();
        let vigentes = gestores.iter().filter(|g| g.get("vigente").and_then(Value::as_bool).unwrap_or(false)).count();
        json!({"ultimo_periodo": field(c, "ultimo_periodo"), "vigentes": vigentes, "gestores": gestores, "repetidas": field(c, "repetidas"), "compras": field(c, "compras"), "ventas": field(c, "ventas")})
    }

    /// Hasta 10 empresas de la misma subindustria (o del sector, si son menos de 6), por capitalización; la empresa siempre aparece.
    fn comparables(&self, e: &Obj, del_sector: &[&Obj]) -> Value {
        let mismos: Vec<&Obj> = del_sector.iter().copied().filter(|x| text(x, "subindustria") == text(e, "subindustria")).collect();
        let mut por_cap = if mismos.len() < 6 { del_sector.to_vec() } else { mismos };
        sort_desc(&mut por_cap, |x| num(x, "capitalizacion"));
        por_cap.truncate(10);
        if !por_cap.iter().any(|x| text(x, "simbolo") == text(e, "simbolo")) {
            if por_cap.len() == 10 {
                por_cap[9] = e;
            } else {
                por_cap.push(e);
            }
        }
        filas(&por_cap, &COMPARABLE)
    }

    fn ficha(&self, e: &Obj, del_sector: &[&Obj], medianas: &BTreeMap<String, BTreeMap<&str, Option<f64>>>) -> Result<Value> {
        let simbolo = text(e, "simbolo");
        let path = self.dir.join("fichas").join(format!("{simbolo}.json"));
        let mut f = obj(must(&path)?, &path)?;
        let fechas = self.meta_list("fechas").len();
        let largo = |k: &str| f.get("precio").and_then(|p| p.get(k)).and_then(Value::as_array).map_or(0, Vec::len);
        if largo("cierre") != fechas || largo("ajustado") != fechas {
            bail!("la ficha de {simbolo} tiene {} precios y el panel {fechas} fechas", largo("cierre"));
        }
        let mut gestores: Vec<Value> = self
            .carteras
            .as_ref()
            .and_then(|c| c.get("por_ticker"))
            .and_then(|t| t.get(simbolo))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        sort_desc(&mut gestores, |g| g.get("peso").and_then(Value::as_f64));
        let mediana: Obj = medianas.get(text(e, "sector")).map(|m| m.iter().map(|(k, v)| (k.to_string(), json_num(*v))).collect()).unwrap_or_default();
        f.insert("empresa".into(), Value::Object(e.clone()));
        f.insert("mediana_sector".into(), Value::Object(mediana));
        f.insert("comparables".into(), self.comparables(e, del_sector));
        f.insert("gestores".into(), Value::Array(gestores));
        f.insert("fecha_datos".into(), field(&self.meta, "fecha_datos"));
        f.insert("referencia".into(), self.referencia());
        f.insert("tasa_libre_riesgo".into(), self.param("tasa_libre_riesgo"));
        Ok(Value::Object(f))
    }

    fn cartera(&self, g: &Value, ultimo_global: &Value) -> Result<Value> {
        let id = g.get("id").and_then(Value::as_str).unwrap_or("");
        let path = self.dir.join("carteras").join(format!("{id}.json"));
        let mut a = obj(must(&path)?, &path)?;
        a.insert("resumen".into(), g.clone());
        a.insert("ultimo_periodo_global".into(), ultimo_global.clone());
        Ok(Value::Object(a))
    }
}

/// Las `n` primeras empresas sin datos extremos y, aparte, las de datos extremos que estaban por delante de la última.
fn ranking_limpio<'a>(con: &[&'a Obj], n: usize) -> (Vec<&'a Obj>, Vec<&'a Obj>) {
    let (mut top, mut revisar) = (vec![], vec![]);
    for e in con {
        if top.len() == n {
            break;
        }
        if datos_dudosos(&alertas(e)) {
            revisar.push(*e);
        } else {
            top.push(*e);
        }
    }
    (top, revisar)
}

impl Builder {
    /// Arma todas las páginas del Panel SP500 y sus archivos de datos (public/panel/).
    pub(crate) fn panel(&self, p: Option<&PanelData>) -> Result<()> {
        const PAGINAS: [(&str, &str); 7] = [
            ("panel.html", "panel"),
            ("panel-screening.html", "panel-screening"),
            ("panel-riesgo.html", "panel-riesgo"),
            ("panel-empresas.html", "panel-empresas"),
            ("panel-carteras.html", "panel-carteras"),
            ("panel-ficha.html", "panel-empresas"),
            ("panel-cartera.html", "panel-carteras"),
        ];
        self.reset_public(PANEL_DIR)?;
        let Some(p) = p else {
            for (file, tab) in PAGINAS {
                self.missing(file, tab, SIN_DATOS)?;
            }
            return Ok(());
        };
        let escribir = |file: &str, tab: &str, body: Value| self.write(file, file.strip_suffix(".html").unwrap_or(file), tab, body);
        escribir("panel.html", "panel", p.resumen())?;
        escribir("panel-screening.html", "panel-screening", p.screening())?;
        escribir("panel-riesgo.html", "panel-riesgo", p.riesgo())?;
        escribir("panel-empresas.html", "panel-empresas", p.empresas_page())?;
        escribir("panel-ficha.html", "panel-empresas", Value::Null)?;
        match &p.carteras {
            None => {
                for f in ["panel-carteras.html", "panel-cartera.html"] {
                    self.missing(f, "panel-carteras", SIN_CARTERAS)?;
                }
            }
            Some(c) => {
                escribir("panel-carteras.html", "panel-carteras", p.carteras_page(c))?;
                escribir("panel-cartera.html", "panel-carteras", Value::Null)?;
            }
        }

        // Archivos que las vistas piden por fetch: las fechas del eje de tiempo, todas las empresas (descarga), una ficha por empresa y
        // una cartera por gestor.
        self.write_public(&format!("{PANEL_DIR}/fechas.json"), &field(&p.meta, "fechas"))?;
        self.write_public(&format!("{PANEL_DIR}/empresas.json"), &Value::Array(p.por_simbolo().into_iter().map(|e| Value::Object(e.clone())).collect()))?;
        let mut por_sector: BTreeMap<String, Vec<&Obj>> = BTreeMap::new();
        for e in &p.empresas {
            por_sector.entry(text(e, "sector").to_string()).or_default().push(e);
        }
        let medianas: BTreeMap<String, BTreeMap<&str, Option<f64>>> = por_sector
            .iter()
            .map(|(sector, es)| (sector.clone(), CAMPOS_MEDIANA.iter().map(|campo| (*campo, mediana(es.iter().map(|e| num(e, campo))))).collect()))
            .collect();
        for e in &p.empresas {
            let f = p.ficha(e, &por_sector[text(e, "sector")], &medianas)?;
            self.write_public(&format!("{PANEL_DIR}/fichas/{}.json", company_key(text(e, "simbolo"))), &f)?;
        }
        if let Some(c) = &p.carteras {
            let global = field(c, "ultimo_periodo");
            for g in c.get("gestores").and_then(Value::as_array).into_iter().flatten() {
                let cartera = p.cartera(g, &global)?;
                self.write_public(&format!("{PANEL_DIR}/carteras/{}.json", g.get("slug").and_then(Value::as_str).unwrap_or("")), &cartera)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emp(simbolo: &str, sector: &str, puntaje: Option<f64>, extra: Value) -> Obj {
        let mut o = json!({"simbolo": simbolo, "nombre": format!("{simbolo} Inc"), "sector": sector, "subindustria": "x", "capitalizacion": null, "calidad": null, "valor": null,
            "puntaje": puntaje, "rank_global": null, "empresas_sector": 2, "alertas": [], "sharpe": null, "cagr": null, "vol": null, "mov_extremos": null})
        .as_object()
        .cloned()
        .unwrap();
        for (k, v) in extra.as_object().unwrap() {
            o.insert(k.clone(), v.clone());
        }
        o
    }

    fn data(empresas: Vec<Obj>) -> PanelData {
        PanelData {
            dir: PathBuf::new(),
            meta: json!({"version": 1, "fecha_datos": "2026-12-01", "empresas": empresas.len(), "con_puntaje": 2, "fechas": ["2026-11-30", "2026-12-01"], "sectores": ["Salud", "Tecnología"],
                "parametros": {"peso_calidad": 0.5, "peso_valor": 0.5, "grupos_calidad": ["a"], "grupos_valor": ["b"], "tasa_libre_riesgo": 0.04, "top_general": 2, "top_por_sector": 1, "cantidad_extremos": 1}})
            .as_object()
            .cloned()
            .unwrap(),
            empresas,
            mercado: json!({"referencia": {"nombre": "SPY", "tasa_libre": 0.04, "fuente_tasa": "x"}, "indice": [1, 2], "caida": [0, 0],
                "sectores": [{"sector": "A", "sharpe": 0.5}, {"sector": "B", "sharpe": 1.5}, {"sector": "C", "sharpe": null}], "correlacion": {"sectores": ["A"], "matriz": [[1]]}})
            .as_object()
            .cloned()
            .unwrap(),
            carteras: None,
        }
    }

    #[test]
    fn summary_puts_doubtful_data_aside_and_explains_missing_scores() {
        let es = vec![
            emp("AAA", "Salud", Some(90.0), json!({"alertas": ["pe extremo"]})),
            emp("BBB", "Salud", Some(80.0), json!({})),
            emp("CCC", "Tecnología", None, json!({})),
            emp("DDD", "Tecnología", None, json!({"capitalizacion": 5, "valor": 1})),
            emp("EEE", "Tecnología", None, json!({"acciones": "sin_fundamentales"})),
        ];
        let r = data(es).resumen();
        assert_eq!((r["top"].as_array().unwrap().len(), r["revisar"][0]["simbolo"].as_str()), (1, Some("AAA")));
        assert_eq!(r["top"][0]["rank"], Value::Null);
        assert_eq!((r["desde"].as_str(), r["sesiones"].as_i64(), r["sectores"].as_i64()), (Some("2026-11-30"), Some(2), Some(2)));
        assert_eq!(r["sin_puntaje"][0]["motivo"], "sin capitalización (varias clases de acciones o acciones inconsistentes)");
        assert_eq!(r["sin_puntaje"][1]["motivo"], "sin calidad: faltan fundamentales");
        assert!(r["sin_puntaje"][2]["motivo"].as_str().unwrap().starts_with("sin fundamentales"));
    }

    #[test]
    fn screening_lists_the_top_by_sector() {
        let es = vec![emp("AAA", "Salud", Some(50.0), json!({"calidad": 1, "valor": 2})), emp("BBB", "Salud", Some(80.0), json!({})), emp("CCC", "Tecnología", Some(70.0), json!({}))];
        let s = data(es).screening();
        assert_eq!((s["con_puntaje"].as_i64(), s["top"][0]["simbolo"].as_str(), s["top"].as_array().unwrap().len()), (Some(3), Some("BBB"), 2));
        assert_eq!(s["puntos"].as_array().unwrap().len(), 1);
        assert_eq!((s["por_sector"][0]["sector"].as_str(), s["por_sector"][0]["filas"].as_array().unwrap().len(), s["por_sector"][0]["total"].as_i64()), (Some("Salud"), 1, Some(2)));
        assert_eq!(s["por_sector"][0]["filas"][0]["simbolo"], "BBB");
        assert_eq!(s["parametros"]["peso_calidad"], 0.5);
        assert_eq!(s["parametros"]["min_sesiones"], 0);
    }

    #[test]
    fn risk_page_orders_extremes_sectors_and_movements() {
        let es = vec![
            emp("AAA", "Salud", Some(1.0), json!({"sharpe": 0.2, "cagr": 0.1, "vol": 0.2, "mov_extremos": 3})),
            emp("BBB", "Salud", Some(1.0), json!({"sharpe": 1.2, "cagr": 0.1, "vol": 0.2, "mov_extremos": 0})),
            emp("CCC", "Salud", Some(1.0), json!({"sharpe": -0.5, "mov_extremos": 7})),
        ];
        let r = data(es).riesgo();
        assert_eq!((r["mejores"][0]["simbolo"].as_str(), r["peores"][0]["simbolo"].as_str(), r["mejores"].as_array().unwrap().len()), (Some("BBB"), Some("CCC"), 1));
        assert_eq!((r["por_sector"][0]["sector"].as_str(), r["por_sector"][2]["sector"].as_str()), (Some("B"), Some("C")));
        assert_eq!((r["n_movimientos"].as_i64(), r["movimientos"][0]["simbolo"].as_str()), (Some(2), Some("CCC")));
        assert_eq!(r["puntos"].as_array().unwrap().len(), 2);
        assert_eq!((r["empresas"].as_i64(), r["referencia"]["nombre"].as_str()), (Some(3), Some("SPY")));
    }

    #[test]
    fn comparables_keep_the_company_and_cap_at_ten() {
        let mut es: Vec<Obj> = (0..12).map(|i| emp(&format!("S{i:02}"), "Salud", Some(1.0), json!({"capitalizacion": 100 - i}))).collect();
        es.push(emp("ZZZ", "Salud", Some(1.0), json!({"capitalizacion": 1})));
        let d = data(es);
        let del: Vec<&Obj> = d.empresas.iter().collect();
        let c = d.comparables(&d.empresas[12], &del);
        let syms: Vec<&str> = c.as_array().unwrap().iter().map(|x| x["simbolo"].as_str().unwrap()).collect();
        assert_eq!((syms.len(), syms[0], syms[9]), (10, "S00", "ZZZ"));
    }

    #[test]
    fn medians_skip_missing_values() {
        assert_eq!(mediana([Some(3.0), None, Some(1.0), Some(2.0)].into_iter()), Some(2.0));
        assert_eq!(mediana([Some(1.0), Some(3.0)].into_iter()), Some(2.0));
        assert_eq!(mediana([None, None].into_iter()), None);
    }

    #[test]
    fn a_wrong_contract_version_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("meta.json"), r#"{"version":9}"#).unwrap();
        let e = load(dir.path().to_str().unwrap()).err().unwrap().to_string();
        assert!(e.starts_with("el contrato del Panel SP500 es de la versión 9 y el sitio espera la 1"), "{e}");
        assert!(load(dir.path().join("nada").to_str().unwrap()).unwrap().is_none());
        assert!(load("").unwrap().is_none());
    }
}
