// Control de datos al final del pipeline: avisa si una métrica clave quedó vacía en la mayoría de las filas, por ejemplo porque la fuente
// dejó de entregar una serie sin dar error.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

use std::path::Path;

use serde_json::Value;

use crate::config::Config;
use crate::panel;

/// Todas las métricas vigiladas cubren normalmente el 80 % o más de las filas.
const COBERTURA_MINIMA: f64 = 0.5;

// Sin tr_eps: Yahoo ya no entrega el EPS histórico y su ausencia es conocida.
const EVALUADOR: &[&str] = &[
    "net_margin", "op_margin", "gross_margin", "roe", "roic", "rev_growth", "eps_growth", "fcf", "interest_cover", "net_debt_ebitda", "pe", "ev_ebitda", "tr_revenue",
    "tr_net_income", "tr_fcf", "tr_op_margin",
];
const VISOR: &[(&str, &[&str])] =
    &[("acciones", &["market_cap_B", "ret_1m", "ret_1y", "sharpe", "beta"]), ("etf", &["aum_B", "expense_ratio", "ret_1m", "ret_1y", "sharpe", "beta"])];
const SCORE: &[&str] = &["momentum", "health", "technical", "roe", "operating_margin", "current_ratio", "fcf_margin"];
const ETFS: &[&str] = &["category", "ter", "aum", "final"];
const PANEL: &[&str] = &["capitalizacion", "puntaje", "pe", "ps", "roe", "margen_neto", "crec_ingresos", "retorno_1a", "vol"];
const DESVIACION: &[&str] = &["mcap_bn", "z", "slope_yr_pct"];

fn tiene_dato(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// Un aviso por cada métrica con dato en menos de `COBERTURA_MINIMA` de las `n` filas.
fn revisar(origen: &str, n: usize, metricas: &[&str], con_dato: impl Fn(usize, &str) -> bool) -> Vec<String> {
    if n == 0 {
        return vec![format!("{origen}: sin filas")];
    }
    metricas
        .iter()
        .filter_map(|m| {
            let k = (0..n).filter(|&i| con_dato(i, m)).count();
            ((k as f64) < COBERTURA_MINIMA * n as f64).then(|| format!("{origen}: «{m}» solo tiene dato en {k} de {n} filas"))
        })
        .collect()
}

fn filas<'a>(v: &'a Value, ruta: &str) -> &'a [Value] {
    v.pointer(ruta).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn revisar_filas(origen: &str, filas: &[Value], metricas: &[&str]) -> Vec<String> {
    revisar(origen, filas.len(), metricas, |i, m| tiene_dato(filas[i].get(m)))
}

fn revisar_evaluador(v: &Value) -> Vec<String> {
    let empresas = filas(v, "/companies");
    revisar("Análisis fundamental", empresas.len(), EVALUADOR, |i, m| {
        let metricas = filas(&empresas[i], "/categories").iter().flat_map(|c| filas(c, "/metrics"));
        metricas.into_iter().any(|x| x["id"] == m && tiene_dato(x.get("v")))
    })
}

/// Las filas del Visor son listas con las columnas en `cols`.
fn revisar_visor(v: &Value) -> Vec<String> {
    let mut avisos = vec![];
    for (id, metricas) in VISOR {
        let origen = format!("Visor ({id})");
        let Some(s) = filas(v, "/sections").iter().find(|s| s["id"] == *id) else {
            avisos.push(format!("{origen}: falta la sección"));
            continue;
        };
        let (cols, rows) = (filas(s, "/cols"), filas(s, "/rows"));
        avisos.extend(revisar(&origen, rows.len(), metricas, |i, m| cols.iter().position(|c| c == m).is_some_and(|k| tiene_dato(rows[i].get(k)))));
    }
    avisos
}

fn leer(origen: &str, ruta: &Path, control: impl Fn(&Value) -> Vec<String>) -> Vec<String> {
    match std::fs::read_to_string(ruta).map_err(anyhow::Error::from).and_then(|s| Ok(serde_json::from_str::<Value>(&s)?)) {
        Ok(v) => control(&v),
        Err(e) => vec![format!("{origen}: no se pudo leer {}: {e}", ruta.display())],
    }
}

/// Revisa la salida del paso `id` del pipeline; los pasos sin métricas vigiladas no dan avisos.
pub fn revisar_paso(id: &str, cfg: &Config) -> Vec<String> {
    let reporte = Path::new(&cfg.output.report_json);
    match id {
        "evaluator" => leer("Análisis fundamental", Path::new(&cfg.evaluator.output), revisar_evaluador),
        "visor" => leer("Visor", Path::new(&cfg.visor.output), revisar_visor),
        "quant" => leer("Acciones por score", reporte, |v| revisar_filas("Acciones por score", filas(v, "/quant/ranking"), SCORE)),
        "etfq" => leer("ETFs", reporte, |v| revisar_filas("ETFs", filas(v, "/etfq/rows"), ETFS)),
        "panel" => leer("Panel SP500", &Path::new(&cfg.panel.output_dir).join(panel::DIR_WEB).join("empresas.json"), |v| revisar_filas("Panel SP500", filas(v, ""), PANEL)),
        "desviacion" => leer("Desviación estándar", &Path::new(&cfg.desviacion.output_dir).join("sp500").join("index.json"), |v| {
            revisar_filas("Desviación estándar", filas(v, "/rows"), DESVIACION)
        }),
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn warns_only_when_most_rows_lack_the_metric() {
        let filas = [json!({"a": 1.0, "b": null, "c": ""}), json!({"a": null, "b": null, "c": "x"}), json!({"b": 0.0, "c": ""})];
        assert_eq!(revisar_filas("X", &filas[..2], &["a", "c"]), Vec::<String>::new());
        assert_eq!(revisar_filas("X", &filas, &["a", "b"]), ["X: «a» solo tiene dato en 1 de 3 filas", "X: «b» solo tiene dato en 1 de 3 filas"]);
        assert_eq!(revisar_filas("X", &[], &["a"]), ["X: sin filas"]);
    }

    #[test]
    fn reads_the_metrics_of_the_evaluator_and_the_visor() {
        let metricas: Vec<Value> = EVALUADOR.iter().map(|m| if *m == "tr_revenue" { json!({"id": m, "v": null}) } else { json!({"id": m, "v": 1.0}) }).collect();
        let e = json!({"companies": [{"categories": [{"metrics": metricas}]}]});
        assert_eq!(revisar_evaluador(&e), ["Análisis fundamental: «tr_revenue» solo tiene dato en 0 de 1 filas"]);
        let v = json!({"sections": [{"id": "acciones", "cols": ["market_cap_B", "ret_1m", "ret_1y", "sharpe", "beta"], "rows": [[1, 2, 3, null, 5]]}]});
        assert_eq!(revisar_visor(&v), ["Visor (acciones): «sharpe» solo tiene dato en 0 de 1 filas", "Visor (etf): falta la sección"]);
    }

    #[test]
    fn a_missing_file_is_a_warning_and_other_steps_are_ignored() {
        let mut cfg = Config::default();
        cfg.visor.output = "no/existe.json".into();
        assert!(revisar_paso("visor", &cfg)[0].starts_with("Visor: no se pudo leer"));
        assert!(revisar_paso("site", &cfg).is_empty());
    }
}
