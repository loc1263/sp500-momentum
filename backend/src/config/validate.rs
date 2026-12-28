// Validación de los valores de la configuración: rechaza los que harían fallar una corrida o dar un resultado absurdo y lo dice
// con la clave y el valor, antes de empezar a descargar.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::fmt::Debug;

use super::{Config, KIND_FLOW, KIND_STOCK};
use crate::errs;

/// Acumula los errores como «[sección] clave: motivo (valor)».
#[derive(Default)]
struct Problems(Vec<String>);

impl Problems {
    fn add(&mut self, section: &str, key: &str, why: &str, value: impl Debug) {
        self.0.push(format!("[{section}] {key}: {why} (valor: {value:?})"));
    }

    fn positive(&mut self, s: &str, k: &str, v: f64) {
        if !(v > 0.0) || v.is_infinite() {
            self.add(s, k, "debe ser mayor que 0", v);
        }
    }

    fn at_least0(&mut self, s: &str, k: &str, v: f64) {
        if !(v >= 0.0) || v.is_infinite() {
            self.add(s, k, "no puede ser negativo", v);
        }
    }

    fn fraction(&mut self, s: &str, k: &str, v: f64) {
        if !(0.0..=1.0).contains(&v) {
            self.add(s, k, "debe estar entre 0 y 1", v);
        }
    }

    fn filled(&mut self, s: &str, k: &str, v: &str) {
        if v.trim().is_empty() {
            self.add(s, k, "no puede estar vacío", v);
        }
    }

    /// Una URL de descarga, si se indica, debe usar https: así un config.toml alterado no baja datos en claro.
    fn https(&mut self, s: &str, k: &str, v: &str) {
        let v = v.trim();
        if !v.is_empty() && !v.to_lowercase().starts_with("https://") {
            self.add(s, k, "debe empezar con https://", v);
        }
    }

    fn min(&mut self, s: &str, k: &str, v: i64, min: i64) {
        if v < min {
            self.add(s, k, &format!("debe ser al menos {min}"), v);
        }
    }
}

impl Config {
    /// Revisa toda la configuración y devuelve un único error con todo lo que está mal.
    pub fn validate(&self) -> anyhow::Result<()> {
        let mut p = Problems::default();
        let d = &self.data;
        p.positive("data", "history_years", d.history_years);
        p.filled("data", "db_path", &d.db_path);
        p.https("data", "historical_url", &d.historical_url);
        p.https("data", "wikipedia_url", &d.wikipedia_url);
        p.https("data", "wikipedia_changes_url", &d.wikipedia_changes_url);
        p.positive("data", "http_timeout", d.http_timeout as f64);
        p.positive("data", "historical_timeout", d.historical_timeout as f64);
        p.positive("data", "batch_size", d.batch_size as f64);
        p.positive("data", "shares_workers", d.shares_workers as f64);
        p.at_least0("data", "price_overlap_days", d.price_overlap_days as f64);
        p.at_least0("data", "stale_days", d.stale_days as f64);
        p.at_least0("data", "price_drift_tolerance", d.price_drift_tolerance);
        p.at_least0("data", "no_data_ttl_days", d.no_data_ttl_days as f64);

        let m = &self.momentum;
        p.positive("momentum", "years", m.years as f64);
        p.positive("momentum", "formation_months", m.formation_months as f64);
        p.positive("momentum", "skip_months", m.skip_months as f64);
        p.positive("momentum", "regression_months", m.regression_months as f64);
        p.positive("momentum", "vol_days", m.vol_days as f64);
        p.fraction("momentum", "min_coverage", m.min_coverage);
        if m.skip_months >= m.formation_months {
            p.add("momentum", "skip_months", "debe ser menor que formation_months", m.skip_months);
        }
        if m.regression_months + 1 < m.formation_months {
            p.add("momentum", "regression_months", "no puede ser menor que la formación", m.regression_months);
        }
        if (m.years * 12) < m.regression_months + 3 {
            p.add("momentum", "years", "no alcanza para regression_months más los meses de la formación", m.years);
        }
        if m.portfolios.is_empty() {
            p.add("momentum", "portfolios", "debe tener al menos una cartera", m.portfolios.len());
        }
        for (i, c) in m.portfolios.iter().enumerate() {
            p.positive("momentum.portfolios", "top_n", c.top_n as f64);
            p.fraction("momentum.portfolios", "max_weight", c.max_weight);
            p.fraction("momentum.portfolios", "max_sector_weight", c.max_sector_weight);
            if c.top_n as f64 * c.max_weight < 1.0 - 1e-9 {
                p.add("momentum.portfolios", "max_weight", "top_n x max_weight no alcanza a invertir todo", c.max_weight);
            }
            if m.portfolios[..i].iter().any(|o| o.top_n == c.top_n) {
                p.add("momentum.portfolios", "top_n", "no puede repetirse entre carteras", c.top_n);
            }
        }
        let t = &m.tracking;
        p.positive("momentum.tracking", "review_days", t.review_days as f64);
        p.positive("momentum.tracking", "sma_days", t.sma_days as f64);
        p.fraction("momentum.tracking", "stop_loss", t.stop_loss);
        if !m.portfolios.iter().any(|c| c.top_n == t.portfolio) {
            p.add("momentum.tracking", "portfolio", "debe ser el top_n de una de las carteras", t.portfolio);
        }

        let e = &self.etfq;
        p.positive("etfq", "trading_days_per_month", e.trading_days_per_month as f64);
        if e.horizons_months.is_empty() {
            p.add("etfq", "horizons_months", "debe tener al menos un plazo", &e.horizons_months);
        }
        for h in &e.horizons_months {
            p.positive("etfq", "horizons_months", *h as f64);
        }
        p.at_least0("etfq", "min_vol", e.min_vol);
        p.positive("etfq", "top_n", e.top_n as f64);
        p.at_least0("etfq", "max_ter", e.max_ter);
        p.at_least0("etfq", "min_aum_millions", e.min_aum_millions);
        p.fraction("etfq", "quality_weight", e.quality_weight);
        let n = e.quality_weights.len();
        if n != 0 && n != 2 {
            p.add("etfq", "quality_weights", "debe tener 2 pesos (TER y AUM)", &e.quality_weights);
        }
        for w in &e.quality_weights {
            p.at_least0("etfq", "quality_weights", *w);
        }
        p.at_least0("etfq", "category_ttl_days", e.category_ttl_days as f64);

        let q = &self.quant;
        p.positive("quant", "top_n", q.top_n as f64);
        p.positive("quant", "vol_target", q.vol_target);
        p.positive("quant", "w_step", q.w_step);
        p.at_least0("quant", "w_min", q.w_min);
        if q.w_min > q.w_max {
            p.add("quant", "w_max", "no puede ser menor que w_min", q.w_max);
        }
        if !(q.sector_max > 0.0 && q.sector_max <= 1.0) {
            p.add("quant", "sector_max", "debe ser una fracción mayor que 0 y hasta 1", q.sector_max);
        }
        p.fraction("quant", "mu_shrink", q.mu_shrink);
        p.at_least0("quant", "fundamentals_ttl_days", q.fundamentals_ttl_days as f64);

        let ev = &self.evaluator;
        p.filled("evaluator", "output", &ev.output);
        p.at_least0("evaluator", "peers", ev.peers as f64);
        p.fraction("evaluator", "min_coverage", ev.min_coverage);

        let v = &self.visor;
        p.filled("visor", "output", &v.output);
        p.at_least0("visor", "cap_min_billions", v.cap_min_billions);
        p.at_least0("visor", "cap_mega_billions", v.cap_mega_billions);
        p.at_least0("visor", "veteran_years", v.veteran_years as f64);
        p.at_least0("visor", "veteran_cap_min_billions", v.veteran_cap_min_billions);
        p.at_least0("visor", "etf_top", v.etf_top as f64);
        p.at_least0("visor", "etf_aum_min_millions", v.etf_aum_min_millions);
        p.fraction("visor", "min_coverage", v.min_coverage);

        let ds = &self.desviacion;
        p.filled("desviacion", "output_dir", &ds.output_dir);
        p.min("desviacion", "years", ds.years, 1);
        p.fraction("desviacion", "min_coverage", ds.min_coverage);

        let sc = &self.sector;
        p.filled("sector", "output", &sc.output);
        if sc.years < 2 {
            p.add("sector", "years", "debe ser al menos 2 (la señal usa 12 meses más el cierre anterior)", sc.years);
        }
        p.min("sector", "lookback", sc.lookback, 1);
        if !(1..=11).contains(&sc.top) {
            p.add("sector", "top", "debe estar entre 1 y 11", sc.top);
        }
        p.fraction("sector", "min_coverage", sc.min_coverage);

        self.validate_panel(&mut p);

        if p.0.is_empty() {
            return Ok(());
        }
        Err(errs::CFG_INVALID.error(format!("{} valores inválidos en la configuración:\n  {}", p.0.len(), p.0.join("\n  "))))
    }

    fn validate_panel(&self, p: &mut Problems) {
        let c = &self.panel;
        p.filled("panel", "output_dir", &c.output_dir);
        p.filled("panel", "constituents_url", &c.constituents_url);
        p.https("panel", "constituents_url", &c.constituents_url);
        p.https("panel.sec", "tickers_url", &c.sec.tickers_url);
        p.https("panel.sec", "facts_url", &c.sec.facts_url);
        p.https("panel.portfolios", "submissions_url", &c.portfolios.submissions_url);
        p.https("panel.portfolios", "index_url", &c.portfolios.index_url);
        p.https("panel.portfolios", "file_url", &c.portfolios.file_url);
        p.at_least0("panel", "max_failed", c.max_failed as f64);
        p.min("panel.prices", "years", c.prices.years, 1);
        p.min("panel.prices", "workers", c.prices.workers, 1);
        p.min("panel.sec", "years", c.sec.years, 1);
        p.min("panel.sec", "workers", c.sec.workers, 1);
        p.min("panel.sec", "retries", c.sec.retries, 1);
        p.at_least0("panel.sec", "interval_ms", c.sec.interval_ms as f64);
        p.positive("panel.sec", "timeout_s", c.sec.timeout_s as f64);
        for (simbolo, ciks) in &c.sec.predecessors {
            if ciks.iter().any(|c| *c <= 0) {
                p.add("panel.sec", "predecessors", "los CIK deben ser positivos", simbolo);
            }
        }
        if c.sec.forms.is_empty() {
            p.add("panel.sec", "forms", "no puede estar vacía", &c.sec.forms);
        }
        if c.fundamentals.periods.is_empty() || c.fundamentals.metrics.is_empty() {
            p.add("panel.fundamentals", "periods/metrics", "no pueden estar vacías", "");
        }
        let mut names = std::collections::HashSet::new();
        for m in &c.fundamentals.metrics {
            if !names.insert(m.name.as_str()) {
                p.add("panel.fundamentals.metrics", "name", "repetida", &m.name);
            }
            if m.kind != KIND_FLOW && m.kind != KIND_STOCK {
                p.add("panel.fundamentals.metrics", "kind", "debe ser flow o stock", format!("{}: {}", m.name, m.kind));
            }
            if m.concepts.is_empty() {
                p.add("panel.fundamentals.metrics", "concepts", "no puede estar vacía", &m.name);
            }
            if !m.total && (!m.fallback.is_empty() || m.concepts.iter().any(|c| c.contains('+'))) {
                p.add("panel.fundamentals.metrics", "concepts", "las sumas y fallback requieren total = true", &m.name);
            }
        }
        let periods: std::collections::HashSet<&str> = c.fundamentals.periods.iter().map(|x| x.name.as_str()).collect();
        let ind = &c.indicators;
        if ind.positions.is_empty() {
            p.add("panel.indicators", "positions", "no puede estar vacía", "");
        }
        for pos in &ind.positions {
            if !periods.contains(pos.period.as_str()) {
                p.add("panel.indicators.positions", "period", "no existe en [panel.fundamentals.periods]", &pos.period);
            }
        }
        if let Some(last) = ind.positions.last() {
            if last.days_before != 0 {
                p.add("panel.indicators.positions", "days_before", "la última posición (cierre del año) debe tener 0", last.days_before);
            }
        }
        p.fraction("panel.indicators", "shares_tolerance", ind.shares_tolerance);
        p.min("panel.indicators", "trading_days_year", ind.trading_days_year, 2);
        p.min("panel.portfolios", "quarters", c.portfolios.quarters, 1);
        let s = &c.screening;
        if s.min_sector_companies < 1
            || s.stability_quarters < 2
            || s.min_stability_quarters < 2
            || s.min_stability_quarters > s.stability_quarters
        {
            p.add("panel.screening", "min_sector_companies/stability_quarters", "valores fuera de rango", s);
        }
        p.at_least0("panel.screening", "quality_weight", s.quality_weight);
        p.at_least0("panel.screening", "value_weight", s.value_weight);
        if c.quality.is_empty() || c.value.is_empty() {
            p.add("panel", "quality/value", "los ejes no pueden quedar sin grupos", "");
        }
        if c.risk.trading_days_year < 2 || c.risk.min_sessions < 2 {
            p.add("panel.risk", "trading_days_year/min_sessions", "deben ser al menos 2", &c.risk);
        }
        if c.risk.risk_free_mode != "irx" && c.risk.risk_free_mode != "fixed" {
            p.add("panel.risk", "risk_free_mode", "debe ser irx o fixed", &c.risk.risk_free_mode);
        }
        p.at_least0("panel.holdings", "change_tolerance", c.holdings.change_tolerance);
        if c.holdings.consensus_top < 1 || c.holdings.name_width_13f < 1 || c.holdings.max_age_days < 0 {
            p.add("panel.holdings", "consensus_top/name_width_13f/max_age_days", "valores fuera de rango", c.holdings.consensus_top);
        }
        p.min("panel.portfolios", "workers", c.portfolios.workers, 1);
    }
}
