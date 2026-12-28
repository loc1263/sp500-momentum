// Universos del canal: S&P 500 (Wikipedia), ETF (los de la sección «ETFs por gestora», sin bonos, preferentes ni divisas) e IPSA (lista fija incluida en el binario) y su
// capitalización de mercado.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use rohoo::{Client, QUOTE_BATCH_SIZE};
use serde_json::Value;

use crate::config::Config;
use crate::etfq::categoria_excluida;
use crate::market::{get_text, parse_tables};
use crate::{db, repo};

const LISTA_IPSA: &str = include_str!("ipsa_lista.csv");

/// Instrumento del universo; `sector` lleva la categoría en los ETF. `mcap` es NaN si no hay dato.
#[derive(Debug, Clone)]
pub struct Empresa {
    pub ticker: String,
    pub yf: String,
    pub name: String,
    pub sector: String,
    pub mcap: f64,
}

#[derive(Clone, Copy)]
pub enum Origen {
    Sp500,
    Etf,
    Ipsa,
}

/// Conjunto de instrumentos y cómo se ordena y presenta su ranking.
pub struct Universo {
    pub id: &'static str,
    pub label: &'static str,
    pub moneda: &'static str,
    /// Ordena por z logarítmico y no pide capitalización.
    pub etf: bool,
    pub origen: Origen,
}

/// Los tres que publica el sitio, en el orden en que se muestran.
pub const UNIVERSOS: [Universo; 3] = [
    Universo { id: "sp500", label: "S&P 500", moneda: "USD", etf: false, origen: Origen::Sp500 },
    Universo { id: "etf", label: "ETF", moneda: "USD", etf: true, origen: Origen::Etf },
    Universo { id: "ipsa", label: "IPSA (Chile)", moneda: "CLP", etf: false, origen: Origen::Ipsa },
];

impl Universo {
    pub async fn lista(&self, cfg: &Config) -> Result<Vec<Empresa>> {
        match self.origen {
            Origen::Sp500 => lista_sp500(cfg).await,
            Origen::Etf => lista_etf_gestoras(cfg),
            Origen::Ipsa => parse_lista(LISTA_IPSA, true),
        }
    }
}

/// Los ETF del último reporte de «ETFs por gestora» (topwx etfq), con su categoría de Yahoo.
fn lista_etf_gestoras(cfg: &Config) -> Result<Vec<Empresa>> {
    let d = db::open(Path::new(&cfg.data.db_path))?;
    empresas_etf(repo::latest_etfq(&d)?.as_deref())
}

/// Convierte el reporte guardado de etfq en la lista del universo; sin reporte pide correr `topwx etfq`.
/// Las categorías excluidas se filtran también aquí porque un reporte guardado por una versión anterior aún las trae.
pub fn empresas_etf(raw: Option<&str>) -> Result<Vec<Empresa>> {
    let Some(raw) = raw.filter(|r| !r.is_empty()) else {
        bail!("no hay reporte de ETFs por gestora: corre topwx etfq (o el pipeline) antes");
    };
    let p: Value = serde_json::from_str(raw).map_err(|e| anyhow!("el reporte de ETFs por gestora no es válido: {e}"))?;
    let text = |r: &Value, k: &str| r.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    Ok(p.get("rows")
        .and_then(Value::as_array)
        .map(|rows| rows.iter().map(|r| Empresa { ticker: text(r, "ticker"), yf: text(r, "ticker"), name: text(r, "name"), sector: text(r, "category"), mcap: f64::NAN }).filter(|e| !categoria_excluida(&e.sector)).collect())
        .unwrap_or_default())
}

/// Lee una lista fija (ticker, nombre, sector); los tickers de Santiago conservan el sufijo `.SN`.
pub fn parse_lista(texto: &str, santiago: bool) -> Result<Vec<Empresa>> {
    let mut rd = csv::ReaderBuilder::new().has_headers(true).flexible(true).from_reader(texto.as_bytes());
    let mut out = Vec::new();
    for r in rd.records() {
        let r = r?;
        if r.len() < 3 {
            continue;
        }
        let yf = if santiago { r[0].to_string() } else { r[0].replace('.', "-") };
        out.push(Empresa { ticker: r[0].to_string(), yf, name: r[1].to_string(), sector: r[2].to_string(), mcap: f64::NAN });
    }
    Ok(out)
}

/// Lee la tabla vigente de Wikipedia: símbolo, nombre y sector GICS.
async fn lista_sp500(cfg: &Config) -> Result<Vec<Empresa>> {
    let d = &cfg.data;
    let page = get_text(&d.wikipedia_url, &d.user_agent, Duration::from_secs(d.http_timeout as u64)).await?;
    parse_sp500(&page)
}

pub fn parse_sp500(page: &str) -> Result<Vec<Empresa>> {
    for t in parse_tables(page) {
        let Some(first) = t.rows.first() else { continue };
        let pos = |name: &str| first.cells.iter().position(|c| c == name);
        let (Some(sym), Some(nom), Some(sec)) = (pos("Symbol"), pos("Security"), pos("GICS Sector")) else { continue };
        let out: Vec<Empresa> = t.rows[1..]
            .iter()
            .filter(|r| !r.header && r.cells.len() > sym.max(nom).max(sec) && !r.cells[sym].is_empty())
            .map(|r| {
                let tk = r.cells[sym].clone();
                Empresa { yf: tk.replace('.', "-"), ticker: tk, name: r.cells[nom].clone(), sector: r.cells[sec].clone(), mcap: f64::NAN }
            })
            .collect();
        if !out.is_empty() {
            return Ok(out);
        }
    }
    bail!("no se encontró la tabla del S&P 500 (Symbol, Security, GICS Sector) en Wikipedia")
}

/// Pide las cotizaciones por lotes y completa `mcap`; los que no responden quedan en NaN.
pub async fn capitalizaciones(y: &Client, emp: &mut [Empresa]) {
    let idx: HashMap<String, usize> = emp.iter().enumerate().map(|(i, e)| (e.yf.clone(), i)).collect();
    for lote in 0..emp.len().div_ceil(QUOTE_BATCH_SIZE) {
        let (ini, fin) = (lote * QUOTE_BATCH_SIZE, ((lote + 1) * QUOTE_BATCH_SIZE).min(emp.len()));
        let syms: Vec<String> = emp[ini..fin].iter().map(|e| e.yf.clone()).collect();
        let (qs, err) = y.quotes_partial(&syms).await;
        if let Some(e) = err {
            log::debug!("Desviación: cotizaciones {ini}-{fin}: {e}");
        }
        for q in qs {
            if let Some(&j) = idx.get(&q.symbol) {
                if q.market_cap > 0.0 {
                    emp[j].mcap = q.market_cap;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipsa_list_keeps_the_santiago_suffix() {
        let l = parse_lista(LISTA_IPSA, true).unwrap();
        assert!(l.len() >= 25);
        assert_eq!(l[0].ticker, "CHILE.SN");
        assert_eq!(l[0].yf, "CHILE.SN");
        assert!(l.iter().all(|e| !e.name.is_empty() && !e.sector.is_empty() && e.mcap.is_nan()));
        let us = parse_lista("ticker,name,sector\nBRK.B,Berkshire,Fin\n", false).unwrap();
        assert_eq!((us[0].ticker.as_str(), us[0].yf.as_str()), ("BRK.B", "BRK-B"));
    }

    #[test]
    fn etf_list_comes_from_the_saved_report() {
        let l = empresas_etf(Some(r#"{"rows":[{"ticker":"SPY","name":"SPDR S&P 500","category":"Large Blend"}]}"#)).unwrap();
        assert_eq!((l[0].ticker.as_str(), l[0].sector.as_str()), ("SPY", "Large Blend"));
        assert!(empresas_etf(None).unwrap_err().to_string().contains("topwx etfq"));
        assert!(empresas_etf(Some("no json")).is_err());
    }

    #[test]
    fn etf_list_leaves_out_excluded_categories() {
        let l = empresas_etf(Some(r#"{"rows":[{"ticker":"BND","category":"Intermediate Core Bond"},{"ticker":"SPY","category":"Large Blend"}]}"#)).unwrap();
        assert_eq!(l.iter().map(|e| e.ticker.as_str()).collect::<Vec<_>>(), ["SPY"]);
    }

    #[test]
    fn sp500_table_needs_symbol_security_and_sector() {
        let html = "<table><tr><th>Symbol</th><th>Security</th><th>GICS Sector</th></tr><tr><td>BRK.B</td><td>Berkshire</td><td>Financials</td></tr></table>";
        let l = parse_sp500(html).unwrap();
        assert_eq!((l[0].ticker.as_str(), l[0].yf.as_str(), l[0].sector.as_str()), ("BRK.B", "BRK-B", "Financials"));
        assert!(parse_sp500("<table><tr><th>Symbol</th></tr></table>").is_err());
    }
}
