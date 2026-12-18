// Acceso a la caché de precios: `get` entrega el historial de un instrumento bajando de Yahoo solo lo que falta.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

mod store;

use std::sync::atomic::{AtomicU64, Ordering};

use chrono::{DateTime, Duration, Months, Utc};
use rohoo::{ChartParams, Client};

use crate::config::Config;
pub use store::*;

/// Almacén de historiales en disco de la corrida; seguro para uso concurrente.
pub struct Cache {
    y: Client,
    dir: String,
    years: i64,
    max_age: Duration,
    fresh: AtomicU64,
    incr: AtomicU64,
    full: AtomicU64,
}

#[derive(Debug, thiserror::Error)]
pub enum GetError {
    #[error(transparent)]
    Yahoo(#[from] rohoo::Error),
    #[error("respuesta sin precios")]
    Empty,
}

fn years_ago(now: DateTime<Utc>, years: i64) -> DateTime<Utc> {
    now.checked_sub_months(Months::new((years.max(0) * 12) as u32)).unwrap_or(now)
}

impl Cache {
    /// Arma la caché según `[price_cache]`. Con la carpeta vacía no guarda nada y cada `get` baja el historial completo.
    pub fn new(cfg: &Config, y: Client) -> Self {
        let pc = &cfg.price_cache;
        Cache {
            y,
            dir: pc.dir.clone(),
            years: pc.years,
            max_age: Duration::minutes(pc.max_age_minutes),
            fresh: AtomicU64::new(0),
            incr: AtomicU64::new(0),
            full: AtomicU64::new(0),
        }
    }

    /// Últimos `years` años del instrumento. Lo guardado se usa tal cual si se bajó hace menos de `max_age_minutes`; si es más viejo se
    /// piden los días nuevos y se suman; si el pasado cambió, no hay nada guardado o no alcanza hacia atrás, se baja completo. Se
    /// descarga siempre la ventana más larga entre `years` y `[price_cache] years`, para que otra sección con más años no obligue a
    /// bajarlo de nuevo.
    pub async fn get(&self, ticker: &str, years: i64) -> Result<Chart, GetError> {
        let now = Utc::now();
        let window = self.years.max(years);
        let need = years_ago(now, years).format("%Y-%m-%d").to_string();
        let keep_from = years_ago(now, window).date_naive();

        let path = (!self.dir.is_empty()).then(|| chart_path(&self.dir, ticker));
        if let Some(path) = &path {
            if let Some(old) = load_chart(path).filter(|o| !o.from.is_empty() && o.from <= need) {
                if self.max_age > Duration::zero() && now - old.fetched < self.max_age {
                    self.fresh.fetch_add(1, Ordering::Relaxed);
                    return Ok(old.since(&need));
                }
                if let Some(start) = old.overlap_start() {
                    let res = self.y.chart_range(ticker, &ChartParams { start: Some(super::market::utc(start)), interval: Some("1d".into()), ..Default::default() }).await?;
                    if let Some(merged) = extend(&old, &res, keep_from, now) {
                        self.incr.fetch_add(1, Ordering::Relaxed);
                        self.save(path, ticker, &merged);
                        return Ok(merged.since(&need));
                    }
                    log::debug!("Precios: {ticker} cambió su historial (split o dividendo); se baja completo");
                }
            }
        }
        let res = self.y.chart_range(ticker, &ChartParams { start: Some(super::market::utc(keep_from)), interval: Some("1d".into()), ..Default::default() }).await?;
        let ch = chart_of(&res, keep_from, now);
        if ch.dates.is_empty() {
            return Err(GetError::Empty);
        }
        self.full.fetch_add(1, Ordering::Relaxed);
        if let Some(path) = &path {
            self.save(path, ticker, &ch);
        }
        Ok(ch.since(&need))
    }

    fn save(&self, path: &std::path::Path, ticker: &str, ch: &Chart) {
        if let Err(e) = save_chart(path, ch) {
            log::debug!("Precios: no se pudo guardar el historial de {ticker}: {e}");
        }
    }

    /// Deja en el log lo que hizo la caché desde el último resumen.
    pub fn log_summary(&self, section: &str) {
        let (fresh, incr, full) = (self.fresh.swap(0, Ordering::Relaxed), self.incr.swap(0, Ordering::Relaxed), self.full.swap(0, Ordering::Relaxed));
        if !self.dir.is_empty() {
            log::info!("{section}: precios: {fresh} desde la caché, {incr} completados con días nuevos, {full} bajados completos");
        }
    }
}
