// Datos de mercado que necesitan el Top actual y el modelo por score: composición Point-in-Time del S&P 500, precios ajustados,
// acciones en circulación y universos por capitalización.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

mod constituents;
mod gaps;
mod htmltable;
mod prices;
mod shares;
mod universe;

pub use constituents::*;
pub use htmltable::{parse_tables, Row, Table};
pub use prices::*;
pub use universe::*;

use anyhow::Result;
use chrono::{Duration, NaiveDate};
use rusqlite::Connection;

use crate::config::Config;
use crate::dateutil;
use crate::model::Prices;

pub struct Data {
    pub constituents: Constituents,
    pub prices: Prices,
    pub history_start: String,
}

impl Downloader {
    /// Actualiza composición y precios y carga los de los últimos `days` días (todo el histórico si `days` es 0). Si la ventana
    /// trae menos de `min_rows` ruedas, carga todo el histórico.
    pub async fn refresh_recent(&self, d: &mut Connection, cfg: &Config, use_cache: bool, today: NaiveDate, days: i64, min_rows: usize) -> Result<Data> {
        let mut data = self.refresh(d, cfg, use_cache, today, days).await?;
        if data.prices.rows() < min_rows {
            log::debug!("La ventana de {days} días tiene {} ruedas (< {min_rows}): se carga todo el histórico", data.prices.rows());
            data.prices = load_prices(d)?;
        }
        Ok(data)
    }

    async fn refresh(&self, d: &mut Connection, cfg: &Config, use_cache: bool, today: NaiveDate, load_days: i64) -> Result<Data> {
        let history_start = cfg.data.history_start(today);
        ensure_constituents(d, &cfg.data, use_cache).await;
        let constituents = Constituents::new(d, &cfg.tickers.aliases)?;
        let tickers = constituents.all_between(&history_start, &dateutil::day(today));
        log::info!("Tickers únicos que pasaron por el S&P 500 en el histórico: {}", tickers.len());
        let price_end = dateutil::day(today + Duration::days(1));
        self.ensure_prices(d, &tickers, &history_start, &price_end, use_cache, &cfg.data).await?;
        let prices = if load_days > 0 {
            load_prices_since(d, &dateutil::day(today - Duration::days(load_days)))?
        } else {
            load_prices(d)?
        };
        Ok(Data { constituents, prices, history_start })
    }
}
