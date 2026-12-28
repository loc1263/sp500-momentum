// Configuración de la sección Panel SP500 (topwx panel): precios, SEC, fundamentales, indicadores y carteras 13F. Los valores por
// defecto, incluida la lista de métricas XBRL y de gestores, viven en panel.toml (incrustado).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const PANEL_DEFAULTS: &str = include_str!("panel.toml");

/// Variable de entorno con el contacto que exige la SEC («Nombre correo@dominio.com»).
pub const SEC_USER_AGENT_ENV: &str = "SEC_USER_AGENT";

/// Valor de fábrica de `[panel.sec] user_agent`: no sirve para identificarse ante la SEC.
pub const SEC_USER_AGENT_PLACEHOLDER: &str = "Nombre Apellido correo@example.com";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    pub output_dir: String,
    pub constituents_url: String,
    pub max_failed: i64,
    pub prices: PanelPrices,
    pub sec: PanelSec,
    pub fundamentals: Fundamentals,
    pub indicators: Indicators,
    pub portfolios: PanelPortfolio,
    pub screening: PanelScreening,
    pub alerts: PanelAlerts,
    pub risk: PanelRisk,
    pub quality: Vec<MetricGroup>,
    pub value: Vec<MetricGroup>,
    pub holdings: PanelHoldings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelScreening {
    pub min_sector_companies: i64,
    pub top_general: i64,
    pub top_per_sector: i64,
    pub quality_weight: f64,
    pub value_weight: f64,
    pub min_quality_groups: i64,
    pub min_value_groups: i64,
    pub stability_quarters: i64,
    pub min_stability_quarters: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelAlerts {
    pub pe_min: f64,
    pub fcf_yield_max: f64,
    pub revenue_growth_max: f64,
    pub roe_max: f64,
    pub pe_low_fcf_negative: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelRisk {
    pub index: String,
    pub risk_free_mode: String,
    pub risk_free_symbol: String,
    pub risk_free_fixed: f64,
    pub trading_days_year: i64,
    pub min_sessions: i64,
    pub min_history_share: f64,
    pub daily_alert_threshold: f64,
    pub extremes_count: i64,
}

/// Agrupa métricas cuyos percentiles se promedian; el puntaje de un eje es el promedio de sus grupos.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MetricGroup {
    pub name: String,
    pub metrics: Vec<Metric>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metric {
    pub column: String,
    #[serde(default)]
    pub higher_is_better: bool,
    #[serde(default)]
    pub not_applicable: Vec<String>,
    #[serde(default)]
    pub positive_only: bool,
}

/// Umbrales del análisis de carteras y emparejamiento de emisores de los 13F con el S&P 500.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelHoldings {
    pub change_tolerance: f64,
    pub max_age_days: i64,
    pub consensus_top: i64,
    pub name_width_13f: i64,
    pub suffixes: Vec<String>,
    #[serde(default)]
    pub alias: BTreeMap<String, String>,
    #[serde(default)]
    pub abbreviations: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelPrices {
    pub years: i64,
    pub workers: i64,
    pub references: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelSec {
    #[serde(default, skip_serializing)]
    pub user_agent: String,
    pub tickers_url: String,
    pub facts_url: String,
    pub forms: Vec<String>,
    pub years: i64,
    pub workers: i64,
    pub retries: i64,
    pub retry_wait_ms: i64,
    pub interval_ms: i64,
    pub timeout_s: i64,
    /// Símbolo → CIK anteriores de la misma empresa (reorganizaciones): su historia se une a la del CIK actual.
    #[serde(default)]
    pub predecessors: std::collections::BTreeMap<String, Vec<i64>>,
}

impl PanelSec {
    /// Contacto para la SEC: la variable de entorno manda sobre config.toml; vacío si sigue el marcador.
    pub fn contact(&self) -> String {
        if let Ok(v) = std::env::var(SEC_USER_AGENT_ENV) {
            if !v.trim().is_empty() {
                return v.trim().to_string();
            }
        }
        let v = self.user_agent.trim();
        if !v.is_empty() && v != SEC_USER_AGENT_PLACEHOLDER {
            return v.to_string();
        }
        String::new()
    }
}

/// Tabla ancha de fundamentales: los períodos por duración y las métricas con sus conceptos XBRL.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fundamentals {
    pub periods: Vec<FundPeriod>,
    pub metrics: Vec<FundMetric>,
}

/// Se identifica por la duración en días de los hechos de flujo.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FundPeriod {
    pub name: String,
    pub min_days: i64,
    pub max_days: i64,
}

pub const KIND_FLOW: &str = "flow";
pub const KIND_STOCK: &str = "stock";

/// Los conceptos se prueban en orden y se usa el primero que tenga dato para cada período, salvo con `total`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FundMetric {
    pub name: String,
    pub kind: String,
    pub taxonomy: String,
    pub unit: String,
    pub concepts: Vec<String>,
    /// Métrica de total: cada entrada de `concepts` es un candidato a base única por empresa (evita tomar un ingreso parcial). Un
    /// candidato puede ser una suma, «A + B», o «A > + B», que solo vale si A supera a B.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub total: bool,
    /// Conceptos que no compiten: solo completan períodos sin dato en la base (solo con `total`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallback: Vec<String>,
    /// Un año fiscal menor que sus acumulados de 9 o 6 meses es un error de presentación: queda vacío.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cumulative: bool,
    /// Pago que por definición es positivo: un signo negativo solo se corrige si el acumulado menor del mismo año lo respalda.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outflow: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Indicators {
    pub decimals: i64,
    pub year_days: i64,
    pub tolerance_days: i64,
    pub shares_tolerance: f64,
    pub ps_min: f64,
    pub ps_max: f64,
    pub trading_days_year: i64,
    pub horizons_months: Vec<i64>,
    pub positions: Vec<Position>,
}

/// Ubica cada trimestre fiscal: el tipo de período acumulado y cuántos días antes del cierre del año fiscal termina.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position {
    pub period: String,
    pub days_before: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelPortfolio {
    pub quarters: i64,
    pub workers: i64,
    pub min_median_price: f64,
    pub submissions_url: String,
    pub index_url: String,
    pub file_url: String,
    pub managers: Vec<Manager>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manager {
    pub name: String,
    pub person: String,
    pub cik: i64,
}
