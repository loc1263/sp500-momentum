// Borra lo viejo para que el disco no se llene: datos de caché vencidos y archivos de precios en desuso.
//
// No se borra, a propósito: momentum_picks y etf_scores (de ahí salen los cambios contra la cartera anterior y el seguimiento de cada
// una; pesan muy poco) ni los precios dentro de la ventana de `[data] history_years`.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::path::Path;
use std::time::SystemTime;

use anyhow::Result;
use chrono::{Duration, NaiveDate};
use rusqlite::Connection;

use crate::config::Config;
use crate::{dateutil, db, repo};

/// Un instrumento en uso reescribe su archivo en cada corrida: pasado este plazo sin cambios ya no está en ninguna lista.
const UNUSED_PRICE_DAYS: u64 = 90;

/// Borra de la caché de precios los historiales en desuso y los temporales que dejó una escritura interrumpida.
fn prune_price_files(dir: &str, now: SystemTime) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    let age_days = |e: &std::fs::DirEntry| e.metadata().and_then(|m| m.modified()).ok().and_then(|t| now.duration_since(t).ok()).map_or(0, |d| d.as_secs() / 86_400);
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name.ends_with(".json.gz") && age_days(e) > UNUSED_PRICE_DAYS) || (name.ends_with(".tmp") && age_days(e) > 0)
        })
        .filter(|e| std::fs::remove_file(e.path()).is_ok())
        .count()
}

pub struct Rows {
    pub name: &'static str,
    pub n: usize,
}

pub fn prune_stale_data(d: &Connection, cfg: &Config, today: NaiveDate) -> Result<Vec<Rows>> {
    let before = |days: i64| dateutil::day(today - Duration::days(days));
    Ok(vec![
        Rows { name: "precios fuera de la ventana", n: repo::delete_prices_before(d, &cfg.data.history_start(today))? },
        Rows { name: "datos financieros vencidos", n: repo::delete_fundamentals_before(d, &before(cfg.quant.fundamentals_ttl_days))? },
        Rows { name: "tickers sin datos vencidos", n: repo::forget_no_data_before(d, &before(cfg.data.no_data_ttl_days))? },
    ])
}

pub fn run(cfg: &Config) -> Result<Vec<Rows>> {
    let d = db::open(Path::new(&cfg.data.db_path))?;
    let mut rows = prune_stale_data(&d, cfg, dateutil::today())?;
    if rows.iter().any(|r| r.n > 0) {
        d.execute_batch("VACUUM")?;
    }
    rows.push(Rows { name: "archivos de precios en desuso", n: prune_price_files(&cfg.price_cache.dir, SystemTime::now()) });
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
    fn prunes_only_unused_price_files() {
        let dir = tempfile::tempdir().unwrap();
        for f in ["A.json.gz", "A.json.gz.1.tmp", "nota.txt"] {
            std::fs::write(dir.path().join(f), "x").unwrap();
        }
        let path = dir.path().to_str().unwrap();
        let later = |days: u64| SystemTime::now() + std::time::Duration::from_secs(days * 86_400);
        assert_eq!(prune_price_files(path, later(0)), 0);
        assert_eq!(prune_price_files(path, later(UNUSED_PRICE_DAYS + 2)), 2);
        assert!(dir.path().join("nota.txt").exists());
    }

    #[test]
    fn prunes_prices_outside_window() {
        let mut d = mem();
        let cfg = Config::default();
        let today = dateutil::must_parse("2026-12-18");
        let row = |day: &str| PriceRow { ticker: "A".into(), date: day.into(), close: 1.0 };
        repo::save_prices(&mut d, &[row("2000-01-03"), row("2026-12-01")]).unwrap();
        let out = prune_stale_data(&d, &cfg, today).unwrap();
        assert_eq!(out[0].n, 1);
        assert_eq!(out.len(), 3);
    }
}
