// Borra lo viejo para que el disco no se llene: datos de caché vencidos.
//
// No se borra, a propósito: actual_picks/actual_alternates y etf_scores (de ahí salen el calendario de rebalanceo, los cambios contra la
// corrida anterior y el seguimiento de cada selección; pesan muy poco) ni los precios dentro de la ventana de `[data] history_years`.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::path::Path;

use anyhow::Result;
use chrono::{Duration, NaiveDate};
use rusqlite::Connection;

use crate::config::Config;
use crate::{dateutil, db, repo};

pub struct Rows {
    pub name: &'static str,
    pub n: usize,
}

pub fn prune_stale_data(d: &Connection, cfg: &Config, today: NaiveDate) -> Result<Vec<Rows>> {
    let before = |days: i64| dateutil::day(today - Duration::days(days));
    Ok(vec![
        Rows { name: "precios fuera de la ventana", n: repo::delete_prices_before(d, &cfg.data.history_start(today))? },
        Rows { name: "acciones en circulación vencidas", n: repo::delete_shares_before(d, &before(cfg.data.shares_ttl_days))? },
        Rows { name: "datos financieros vencidos", n: repo::delete_fundamentals_before(d, &before(cfg.quant.fundamentals_ttl_days))? },
        Rows { name: "tickers sin datos vencidos", n: repo::forget_no_data_before(d, &before(cfg.data.no_data_ttl_days))? },
    ])
}

pub fn run(cfg: &Config) -> Result<Vec<Rows>> {
    let d = db::open(Path::new(&cfg.data.db_path))?;
    let rows = prune_stale_data(&d, cfg, dateutil::today())?;
    if rows.iter().any(|r| r.n > 0) {
        d.execute_batch("VACUUM")?;
    }
    let parts: Vec<String> = rows.iter().map(|r| format!("{}: {}", r.name, r.n)).collect();
    log::info!("Limpieza: {}", parts.join(", "));
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PriceRow;
    use crate::repo::testdb::mem;

    #[test]
    fn prunes_prices_outside_window() {
        let mut d = mem();
        let cfg = Config::default();
        let today = dateutil::must_parse("2026-12-18");
        let row = |day: &str| PriceRow { ticker: "A".into(), date: day.into(), close: 1.0 };
        repo::save_prices(&mut d, &[row("2000-01-03"), row("2026-12-01")]).unwrap();
        let out = prune_stale_data(&d, &cfg, today).unwrap();
        assert_eq!(out[0].n, 1);
        assert_eq!(out.len(), 4);
    }
}
