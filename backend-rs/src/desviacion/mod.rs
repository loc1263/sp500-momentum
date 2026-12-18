// Canal de desviación estándar: baja los precios de cada universo, calcula los canales y escribe los JSON del sitio.
//
// Por universo deja `<dir>/<id>/index.json` (tabla) y `<dir>/<id>/series/<TICKER>.json` (gráfico de cada instrumento).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

mod canal;
mod universo;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{bail, Result};
use chrono::Local;
use rohoo::{parallel_map, Client};
use serde::Serialize;

pub use canal::*;
pub use universo::*;

use crate::config::Config;
use crate::pricecache::Cache;
use crate::{errs, jsonio};

/// `index.json` de un universo.
#[derive(Debug, Serialize)]
pub struct Payload {
    pub generado: String,
    pub id: String,
    pub label: String,
    pub moneda: String,
    pub etf: bool,
    #[serde(rename = "N")]
    pub n: usize,
    pub rows: Vec<Fila>,
}

pub struct Resultado {
    pub payload: Payload,
    pub series: BTreeMap<String, Serie>,
}

/// Procesa los universos; si uno falla se avisa y se sigue con los demás, y solo es error que ninguno quede listo.
pub async fn run(cfg: &Config, y: Client) -> Result<()> {
    let dir = Path::new(&cfg.desviacion.output_dir);
    let mut listos = 0;
    for u in &UNIVERSOS {
        let r = match calcular_universo(cfg, &y, u).await {
            Ok(r) => r,
            Err(e) => {
                log::warn!("{}", errs::DES_UNIVERSO.msg(format!("{}: {e}", u.label)));
                continue;
            }
        };
        escribir(&dir.join(u.id), &r)?;
        listos += 1;
        log::info!("Desviación: {}: {} instrumentos guardados en {}", u.label, r.payload.rows.len(), dir.join(u.id).display());
    }
    if listos == 0 {
        return Err(errs::DES_TODOS.error("no se pudo calcular ningún universo"));
    }
    Ok(())
}

async fn calcular_universo(cfg: &Config, y: &Client, u: &Universo) -> Result<Resultado> {
    let mut emp = u.lista(cfg).await.map_err(|e| anyhow::anyhow!("lista del universo: {e}"))?;
    if emp.is_empty() {
        bail!("lista vacía");
    }
    if !u.etf {
        capitalizaciones(y, &mut emp).await;
    }
    log::info!("Desviación: {}: bajando {} años de precios de {} instrumentos...", u.label, cfg.desviacion.years, emp.len());
    let pc = Cache::new(cfg, y.clone());
    let years = cfg.desviacion.years;
    let res = parallel_map(emp.clone(), cfg.data.shares_workers as usize, |e| {
        let pc = &pc;
        async move { pc.get(&e.yf, years).await }
    })
    .await;
    pc.log_summary(&format!("Desviación: {}", u.label));

    let (mut filas, mut series) = (Vec::new(), BTreeMap::new());
    let (mut sin_datos, mut cortos, mut invalidos) = (BTreeSet::new(), Vec::new(), Vec::new());
    for (e, r) in emp.iter().zip(res) {
        let ch = match r {
            Ok(c) => c,
            Err(err) => {
                log::debug!("Desviación: sin precios de {}: {err}", e.ticker);
                sin_datos.insert(e.ticker.clone());
                continue;
            }
        };
        let n = SESIONES_LARGO.min(ch.adj.len());
        if n < MIN_SESIONES {
            cortos.push(e.ticker.clone());
            continue;
        }
        let (f, s) = calcular(e, &ch.dates, &ch.adj, n);
        if !f.valida() {
            invalidos.push(e.ticker.clone());
            continue;
        }
        filas.push(f);
        series.insert(e.ticker.clone(), s);
    }
    if !sin_datos.is_empty() {
        let l: Vec<&str> = sin_datos.iter().map(String::as_str).collect();
        log::warn!("{}", errs::DES_SIN_DATOS.msg(format!("{}: sin precios de {} de {} instrumentos: {}", u.label, l.len(), emp.len(), l.join(", "))));
    }
    if !cortos.is_empty() {
        log::info!("Desviación: {}: omitidos por tener menos de {MIN_SESIONES} sesiones: {}", u.label, cortos.join(", "));
    }
    if !invalidos.is_empty() {
        log::info!("Desviación: {}: omitidos por precio plano o no positivo (sin canal calculable): {}", u.label, invalidos.join(", "));
    }
    let con_datos = emp.len() - sin_datos.len();
    if (con_datos as f64) < cfg.desviacion.min_coverage * emp.len() as f64 {
        return Err(errs::DES_POCOS.error(format!("solo {con_datos} de {} instrumentos tienen datos (mínimo {:.0}%)", emp.len(), cfg.desviacion.min_coverage * 100.0)));
    }
    if filas.is_empty() {
        bail!("ningún instrumento con {MIN_SESIONES} sesiones o más");
    }
    ordenar(&mut filas, u.etf);
    Ok(Resultado {
        series,
        payload: Payload {
            generado: Local::now().format("%Y-%m-%d %H:%M").to_string(),
            id: u.id.into(),
            label: u.label.into(),
            moneda: u.moneda.into(),
            etf: u.etf,
            n: SESIONES_LARGO,
            rows: filas,
        },
    })
}

/// Deja primero al instrumento más barato respecto de su canal y numera el ranking. En los ETF (índices exponenciales) la referencia
/// es el z logarítmico.
pub fn ordenar(filas: &mut [Fila], por_log: bool) {
    filas.sort_by(|a, b| if por_log { a.z_log.total_cmp(&b.z_log) } else { a.z.total_cmp(&b.z) });
    for (i, f) in filas.iter_mut().enumerate() {
        f.rank = i + 1;
    }
}

/// Reemplaza `<dir>` por el resultado nuevo; ante un error a medio camino no queda una mezcla de corridas.
fn escribir(dir: &Path, r: &Resultado) -> Result<()> {
    let mut nuevo = dir.as_os_str().to_os_string();
    nuevo.push(".nuevo");
    let tmp = std::path::PathBuf::from(nuevo);
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    jsonio::write_atomic(&tmp.join("index.json"), &serde_json::to_string(&r.payload)?)?;
    for (t, s) in &r.series {
        jsonio::write_atomic(&tmp.join("series").join(format!("{t}.json")), &serde_json::to_string(s)?)?;
    }
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    std::fs::rename(&tmp, dir)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fila(z: f64, z_log: f64) -> Fila {
        let n = 600;
        let e = Empresa { ticker: "A".into(), yf: "A".into(), name: "A".into(), sector: "S".into(), mcap: f64::NAN };
        let px: Vec<f64> = (0..n).map(|i| 100.0 + i as f64 + (i as f64).sin()).collect();
        let fechas: Vec<String> = (0..n).map(|i| format!("d{i:05}")).collect();
        let mut f = calcular(&e, &fechas, &px, n).0;
        f.z = z;
        f.z_log = z_log;
        f
    }

    #[test]
    fn ranking_puts_the_cheapest_first_by_z_or_by_log_z() {
        let mut v = vec![fila(1.0, -2.0), fila(-1.0, 3.0), fila(0.0, 0.0)];
        ordenar(&mut v, false);
        assert_eq!(v.iter().map(|f| f.z).collect::<Vec<_>>(), [-1.0, 0.0, 1.0]);
        assert_eq!(v[0].rank, 1);
        ordenar(&mut v, true);
        assert_eq!(v.iter().map(|f| f.z_log).collect::<Vec<_>>(), [-2.0, 0.0, 3.0]);
    }

    #[test]
    fn output_dir_is_replaced_atomically_with_one_series_file_per_instrument() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("sp500");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("viejo.json"), "x").unwrap();
        let f = fila(0.0, 0.0);
        let e = Empresa { ticker: "A".into(), yf: "A".into(), name: "A".into(), sector: "S".into(), mcap: f64::NAN };
        let px: Vec<f64> = (0..600).map(|i| 100.0 + i as f64).collect();
        let s = calcular(&e, &(0..600).map(|i| format!("d{i:05}")).collect::<Vec<_>>(), &px, 600).1;
        let r = Resultado {
            payload: Payload { generado: "t".into(), id: "sp500".into(), label: "S&P 500".into(), moneda: "USD".into(), etf: false, n: 2500, rows: vec![f] },
            series: BTreeMap::from([("A".to_string(), s)]),
        };
        escribir(&out, &r).unwrap();
        assert!(!out.join("viejo.json").exists());
        let idx: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(out.join("index.json")).unwrap()).unwrap();
        assert_eq!(idx["N"], 2500);
        assert!(idx["rows"][0].get("m3_5").is_some() && idx["rows"][0].get("mcap_bn").unwrap().is_null());
        assert!(out.join("series/A.json").exists());
        assert!(!dir.path().join("sp500.nuevo").exists());
    }
}
