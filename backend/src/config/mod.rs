// Configuración tipada: una struct por sección de config.toml. Los valores por defecto están en defaults.toml y panel.toml
// (incrustados); config.toml y config.local.toml se superponen sobre ellos clave por clave.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

mod panel;
mod validate;

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::errs;

pub use panel::*;

const DEFAULTS: &str = include_str!("defaults.toml");

/// config.local.toml junto al config.toml: valores propios de cada equipo (como el contacto de la SEC) que no se versionan.
pub const LOCAL_FILE: &str = "config.local.toml";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Data {
    pub history_years: f64,
    pub db_path: String,
    pub historical_url: String,
    pub wikipedia_url: String,
    pub wikipedia_changes_url: String,
    pub user_agent: String,
    pub http_timeout: i64,
    pub historical_timeout: i64,
    pub batch_size: i64,
    pub shares_workers: i64,
    pub price_overlap_days: i64,
    pub stale_days: i64,
    pub price_drift_tolerance: f64,
    pub no_data_ttl_days: i64,
}

impl Data {
    pub fn history_start(&self, today: NaiveDate) -> String {
        let days = (self.history_years * 365.25).round_ties_even() as i64;
        (today - Duration::days(days)).format("%Y-%m-%d").to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Momentum {
    pub output: String,
    pub years: i64,
    pub formation_months: i64,
    pub skip_months: i64,
    pub regression_months: i64,
    pub risk_adjusted: bool,
    pub vol_days: i64,
    pub min_coverage: f64,
    pub portfolios: Vec<Portfolio>,
    pub tracking: Tracking,
}

/// Seguimiento en el tiempo de una de las carteras: se arma el primer día, se revisa cada `review_days` y tiene un stop de pérdida.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tracking {
    /// Cartera que se sigue, por su `top_n`.
    pub portfolio: i64,
    pub file: String,
    pub review_days: i64,
    pub stop_loss: f64,
    pub sma_days: i64,
}

/// Una cartera del momentum: cuántas acciones y sus topes de peso.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Portfolio {
    pub top_n: i64,
    pub max_weight: f64,
    pub max_sector_weight: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tickers {
    pub aliases: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    pub log_dir: String,
    pub log_file: String,
    pub console_log: String,
    pub log_days: i64,
    pub log_max_mb: i64,
    pub report_json: String,
    pub history_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Family {
    pub name: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Etfq {
    pub trading_days_per_month: i64,
    pub horizons_months: Vec<i64>,
    pub min_vol: f64,
    pub risk_free_ticker: String,
    pub families: Vec<Family>,
    pub top_n: i64,
    pub max_ter: f64,
    pub min_aum_millions: f64,
    pub quality_weight: f64,
    pub quality_weights: Vec<f64>,
    pub category_ttl_days: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quant {
    pub weights: Vec<f64>,
    pub health_weights: Vec<f64>,
    pub top_n: i64,
    pub vol_target: f64,
    pub w_max: f64,
    pub w_min: f64,
    pub w_step: f64,
    pub sector_max: f64,
    pub mu_shrink: f64,
    pub equity_premium: f64,
    pub risk_free: f64,
    pub fundamentals_ttl_days: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evaluator {
    pub output: String,
    pub peers: i64,
    pub sp500: bool,
    pub min_coverage: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Visor {
    pub output: String,
    pub tickers: Vec<String>,
    pub cap_min_billions: f64,
    pub cap_mega_billions: f64,
    pub veteran_years: i64,
    pub veteran_cap_min_billions: f64,
    pub veteran_cache: String,
    pub etf_top: i64,
    pub etf_aum_min_millions: f64,
    pub include_leveraged: bool,
    pub rf: f64,
    pub min_coverage: f64,
}

/// Caché de precios diarios que comparten Visor, Panel, Desviación, Sectores y ETFs por gestora.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PriceCache {
    pub dir: String,
    pub years: i64,
    pub max_age_minutes: i64,
}

/// Canal de desviación estándar: regresión lineal con bandas de ±1 a ±4σ para el S&P 500, ETF e IPSA.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Desviacion {
    pub output_dir: String,
    pub years: i64,
    pub min_coverage: f64,
}

/// Página Sectores: señal de rotación mensual y seguimiento de tendencia de los 11 ETF sectoriales SPDR.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sector {
    pub output: String,
    pub years: i64,
    pub lookback: i64,
    pub top: i64,
    pub min_coverage: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub data: Data,
    pub momentum: Momentum,
    pub tickers: Tickers,
    pub output: Output,
    pub etfq: Etfq,
    pub quant: Quant,
    pub evaluator: Evaluator,
    pub price_cache: PriceCache,
    pub visor: Visor,
    pub desviacion: Desviacion,
    pub sector: Sector,
    pub panel: Panel,
}

fn defaults_table() -> Table {
    let mut t: Table = DEFAULTS.parse().expect("defaults.toml inválido");
    merge(&mut t, PANEL_DEFAULTS.parse().expect("panel.toml inválido"));
    t
}

impl Default for Config {
    fn default() -> Self {
        Value::Table(defaults_table()).try_into().expect("los valores por defecto no calzan con Config")
    }
}

/// Superpone `over` sobre `base`: las tablas se funden clave por clave; el resto (valores y listas) se reemplaza.
fn merge(base: &mut Table, over: Table) {
    for (k, v) in over {
        match (base.get_mut(&k), v) {
            (Some(Value::Table(b)), Value::Table(o)) => merge(b, o),
            (_, v) => {
                base.insert(k, v);
            }
        }
    }
}

fn parse_layer(raw: &str, name: &str) -> Result<Table> {
    raw.parse::<Table>().with_context(|| name.to_string())
}

/// Lee el config.toml (y el config.local.toml de al lado). `existed` es false si no hay archivo: se usan los valores por defecto.
pub fn load(path: &Path) -> Result<(Config, bool)> {
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((Config::default(), false)),
        Err(e) => return Err(e.into()),
    };
    let mut table = defaults_table();
    let mut layers = vec![parse_layer(&raw, &path.display().to_string())?];
    if let Ok(local) = std::fs::read_to_string(path.with_file_name(LOCAL_FILE)) {
        layers.push(parse_layer(&local, LOCAL_FILE)?);
    }
    for layer in layers {
        // Un [tickers.aliases] propio reemplaza al de fábrica en vez de sumarse.
        if layer.get("tickers").and_then(|t| t.get("aliases")).is_some() {
            if let Some(Value::Table(t)) = table.get_mut("tickers") {
                t.remove("aliases");
            }
        }
        merge(&mut table, layer);
    }
    let cfg: Config = Value::Table(table).try_into().map_err(|e: toml::de::Error| {
        let msg = e.message();
        if msg.starts_with("unknown field") {
            errs::CFG_UNKNOWN_KEY.error(format!("Clave desconocida en la configuración: {msg}"))
        } else {
            anyhow::anyhow!("{}: {msg}", path.display())
        }
    })?;
    cfg.validate().map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    Ok((cfg, true))
}

/// Rango plausible de miembros del S&P 500 (hoy ~503): una lista fuera de él indica una fuente alterada o rota.
pub const INDEX_MIN_MEMBERS: usize = 400;
pub const INDEX_MAX_MEMBERS: usize = 600;

pub fn check_index_size(n: usize, fuente: &str) -> Result<()> {
    if !(INDEX_MIN_MEMBERS..=INDEX_MAX_MEMBERS).contains(&n) {
        anyhow::bail!("{fuente} trae {n} símbolos; se esperaban entre {INDEX_MIN_MEMBERS} y {INDEX_MAX_MEMBERS}, se descarta");
    }
    Ok(())
}

/// Fracción máxima de la lista anterior que puede cambiar entre dos corridas (altas más bajas).
pub const INDEX_MAX_CHANGE: f64 = 0.10;

/// Compara la lista nueva con la de la corrida anterior; solo juzga si la anterior es una lista completa.
pub fn check_index_change(prev: &[String], cur: &[String], fuente: &str) -> Result<()> {
    if check_index_size(prev.len(), "").is_err() {
        return Ok(());
    }
    let mut antes: std::collections::HashSet<&str> = prev.iter().map(String::as_str).collect();
    let mut cambios = 0usize;
    for s in cur {
        if !antes.remove(s.as_str()) {
            cambios += 1;
        }
    }
    cambios += antes.len();
    let max = (prev.len() as f64 * INDEX_MAX_CHANGE) as usize;
    if cambios > max {
        anyhow::bail!("{fuente} cambió en {cambios} símbolos respecto de la corrida anterior (máximo {max}), se descarta");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_load_and_validate() {
        let c = Config::default();
        c.validate().unwrap();
        assert_eq!(c.momentum.regression_months, 36);
        assert_eq!(c.tickers.aliases["BK"], "BNY");
        assert_eq!(c.panel.portfolios.managers.len(), 12);
        assert!(!c.panel.fundamentals.metrics.is_empty());
    }

    #[test]
    fn repo_config_toml_loads() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../backend/config.toml");
        if !p.exists() {
            return;
        }
        let (c, existed) = load(&p).unwrap();
        assert!(existed);
        assert_eq!(c.etfq.families.len(), 5);
    }

    #[test]
    fn missing_file_uses_defaults() {
        let (c, existed) = load(Path::new("no/existe.toml")).unwrap();
        assert!(!existed);
        assert_eq!(c.data.batch_size, 100);
    }

    #[test]
    fn unknown_key_and_invalid_value_fail() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.toml");
        std::fs::write(&p, "[actual]\nmonts = 3\n").unwrap();
        let e = load(&p).unwrap_err().to_string();
        assert!(e.contains("TOP-CFG-004"), "{e}");
        std::fs::write(&p, "[data]\nbatch_size = 0\n").unwrap();
        let e = load(&p).unwrap_err().to_string();
        assert!(e.contains("TOP-CFG-005") && e.contains("batch_size"), "{e}");
    }

    #[test]
    fn local_file_overrides_and_aliases_replace() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.toml");
        std::fs::write(&p, "[tickers.aliases]\nAAA = \"BBB\"\n").unwrap();
        std::fs::write(dir.path().join(LOCAL_FILE), "[panel.sec]\nuser_agent = \"Yo yo@x.com\"\n").unwrap();
        let (c, _) = load(&p).unwrap();
        assert_eq!(c.tickers.aliases.len(), 1);
        assert_eq!(c.panel.sec.user_agent, "Yo yo@x.com");
    }

    #[test]
    fn index_checks() {
        assert!(check_index_size(503, "x").is_ok());
        assert!(check_index_size(10, "x").is_err());
        let prev: Vec<String> = (0..500).map(|i| format!("S{i}")).collect();
        let mut cur = prev.clone();
        assert!(check_index_change(&prev, &cur, "x").is_ok());
        for s in cur.iter_mut().take(40) {
            s.push('X');
        }
        assert!(check_index_change(&prev, &cur, "x").is_err());
    }

    #[test]
    fn history_start_rounding() {
        let c = Config::default();
        let today = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        assert_eq!(c.data.history_start(today), "2014-12-18");
    }
}
