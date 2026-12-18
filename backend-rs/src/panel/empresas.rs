// Empresas del S&P 500: símbolo, nombre y clasificación sectorial (GICS), y su normalización de símbolos.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use anyhow::{bail, Result};
use regex::Regex;

use super::{escribir_csv, Opciones, FILE_EMPRESAS};
use crate::config::{self, Config};

/// Símbolo aceptable (BRK.B, BF-B): da nombre a archivos de salida, así que no puede traer separadores de ruta.
pub fn simbolo_valido(s: &str) -> bool {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Z0-9][A-Z0-9.\-]{0,11}$").expect("regex")).is_match(s)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Empresa {
    pub simbolo: String,
    pub nombre: String,
    pub sector: String,
    pub subindustria: String,
}

/// Yahoo y la SEC escriben BRK-B donde el índice dice BRK.B.
pub fn simbolo_yahoo(s: &str) -> String {
    s.replace('.', "-")
}

pub fn simbolo_sec(s: &str) -> String {
    s.replace('.', "-")
}

/// Lee el CSV de constituyentes por nombre de columna, aunque haya otras columnas con comas.
pub fn leer_empresas(texto: &str) -> Result<Vec<Empresa>> {
    let mut rd = csv::ReaderBuilder::new().has_headers(false).flexible(true).from_reader(texto.as_bytes());
    let filas: Vec<csv::StringRecord> = rd.records().collect::<Result<_, _>>()?;
    let Some(cab) = filas.first() else { bail!("CSV de empresas vacío") };
    let col: HashMap<&str, usize> = cab.iter().enumerate().map(|(i, h)| (h, i)).collect();
    for n in ["Symbol", "Security", "GICS Sector", "GICS Sub-Industry"] {
        if !col.contains_key(n) {
            bail!("falta la columna {n:?} en el CSV de empresas");
        }
    }
    let campo = |f: &csv::StringRecord, n: &str| f.get(col[n]).unwrap_or("").to_string();
    let mut out = Vec::new();
    for f in &filas[1..] {
        let e = Empresa { simbolo: campo(f, "Symbol"), nombre: campo(f, "Security"), sector: campo(f, "GICS Sector"), subindustria: campo(f, "GICS Sub-Industry") };
        if !simbolo_valido(&e.simbolo) {
            bail!("símbolo no válido en el CSV de empresas: {:?}", e.simbolo);
        }
        out.push(e);
    }
    Ok(out)
}

/// Empresas a procesar: las pedidas por línea de comandos (en ese orden) o, si no, todo el S&P 500; con `limite` se recorta. Un símbolo
/// pedido que no está en el índice se conserva sin clasificación.
pub async fn empresas(cfg: &Config, o: &Opciones) -> Result<Vec<Empresa>> {
    let http = reqwest::Client::builder().timeout(Duration::from_secs(60)).build()?;
    let resp = http.get(&cfg.panel.constituents_url).send().await?;
    if !resp.status().is_success() {
        bail!("HTTP {} en {}", resp.status().as_u16(), cfg.panel.constituents_url);
    }
    let todas = leer_empresas(&String::from_utf8_lossy(&resp.bytes().await?))?;
    config::check_index_size(todas.len(), "El CSV de empresas")?;
    if let Ok(previas) = empresas_guardadas(&o.ruta(cfg, FILE_EMPRESAS)) {
        config::check_index_change(&simbolos(&previas), &simbolos(&todas), "El CSV de empresas")?;
    }
    Ok(elegir(todas, o))
}

/// Lista que dejó la corrida anterior; error si no existe o no se puede leer.
fn empresas_guardadas(ruta: &Path) -> Result<Vec<Empresa>> {
    let mut rd = csv::ReaderBuilder::new().has_headers(true).flexible(true).from_path(ruta)?;
    let mut out = Vec::new();
    for r in rd.records() {
        let r = r?;
        if let Some(s) = r.get(0) {
            out.push(Empresa { simbolo: s.to_string(), ..Default::default() });
        }
    }
    Ok(out)
}

pub fn elegir(todas: Vec<Empresa>, o: &Opciones) -> Vec<Empresa> {
    let mut elegidas = if o.simbolos.is_empty() {
        todas
    } else {
        o.simbolos.iter().map(|s| todas.iter().find(|t| &t.simbolo == s).cloned().unwrap_or(Empresa { simbolo: s.clone(), ..Default::default() })).collect()
    };
    if o.limite > 0 {
        elegidas.truncate(o.limite);
    }
    elegidas
}

pub fn simbolos(es: &[Empresa]) -> Vec<String> {
    es.iter().map(|e| e.simbolo.clone()).collect()
}

pub fn guardar_empresas(ruta: &Path, es: &[Empresa]) -> Result<()> {
    escribir_csv(ruta, |w| {
        w.write_record(["Symbol", "Name", "Sector", "SubIndustry"])?;
        for e in es {
            w.write_record([&e.simbolo, &e.nombre, &e.sector, &e.subindustria])?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = "Symbol,Security,GICS Sector,GICS Sub-Industry,Headquarters\nBRK.B,Berkshire Hathaway,Financials,\"Multi-Sector Holdings\",\"Omaha, NE\"\nAAPL,Apple Inc.,Information Technology,Technology Hardware,Cupertino\n";

    #[test]
    fn reads_columns_by_name_and_validates_symbols() {
        let es = leer_empresas(CSV).unwrap();
        assert_eq!(es.len(), 2);
        assert_eq!((es[0].simbolo.as_str(), es[0].sector.as_str(), es[0].subindustria.as_str()), ("BRK.B", "Financials", "Multi-Sector Holdings"));
        assert!(leer_empresas("Symbol,Security\nA,B\n").unwrap_err().to_string().contains("falta la columna"));
        assert!(leer_empresas("Symbol,Security,GICS Sector,GICS Sub-Industry\n../x,A,B,C\n").is_err());
        assert!(leer_empresas("").is_err());
        assert!(simbolo_valido("BF-B") && !simbolo_valido("bf") && !simbolo_valido("A/B") && !simbolo_valido(""));
        assert_eq!((simbolo_yahoo("BRK.B").as_str(), simbolo_sec("BF.B").as_str()), ("BRK-B", "BF-B"));
    }

    #[test]
    fn selection_keeps_requested_order_and_unknown_symbols() {
        let todas = leer_empresas(CSV).unwrap();
        let o = Opciones { simbolos: vec!["AAPL".into(), "ZZZ".into()], ..Default::default() };
        let e = elegir(todas.clone(), &o);
        assert_eq!((e[0].nombre.as_str(), e[1].simbolo.as_str(), e[1].nombre.as_str()), ("Apple Inc.", "ZZZ", ""));
        assert_eq!(elegir(todas.clone(), &Opciones { limite: 1, ..Default::default() }).len(), 1);
        assert_eq!(simbolos(&todas), ["BRK.B", "AAPL"]);
    }

    #[test]
    fn saved_list_roundtrips_through_the_csv() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("e.csv");
        guardar_empresas(&p, &leer_empresas(CSV).unwrap()).unwrap();
        assert_eq!(empresas_guardadas(&p).unwrap().len(), 2);
        assert!(empresas_guardadas(&dir.path().join("no.csv")).is_err());
    }
}
