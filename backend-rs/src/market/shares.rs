// Acciones en circulación (para la capitalización de mercado).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeSet, HashMap, HashSet};

use anyhow::Result;
use rohoo::{parallel_map, shares_outstanding, InfoOptions};
use rusqlite::Connection;

use super::prices::Downloader;
use crate::config::Data;
use crate::{dateutil, db, errs, repo};

const NO_SHARES_KEY: &str = "shares_missing";

impl Downloader {
    /// Acciones en circulación por ticker: primero las cotizaciones en lote y, para los que no vienen, el resumen de cada uno.
    pub async fn fetch_shares(&self, tickers: &[String]) -> HashMap<String, f64> {
        let mut out = HashMap::new();
        if tickers.is_empty() {
            return out;
        }
        let (quotes, err) = self.y.quotes_partial(tickers).await;
        if let Some(e) = err {
            log::debug!("Cotizaciones en lote incompletas: {e}");
        }
        for q in quotes {
            let v = q.shares();
            if v > 0.0 {
                out.insert(q.symbol.clone(), v);
            }
        }
        let rest: Vec<String> = tickers.iter().filter(|t| !out.contains_key(*t)).cloned().collect();
        let res = parallel_map(rest.clone(), self.workers, |t| async move {
            let info = self.y.info(&t, &InfoOptions::default()).await?;
            Ok::<_, rohoo::Error>(shares_outstanding(&info))
        })
        .await;
        for (t, r) in rest.into_iter().zip(res) {
            match r {
                Ok(v) if v > 0.0 => {
                    out.insert(t, v);
                }
                Ok(_) => {}
                Err(e) => log::debug!("Sin acciones en circulación para {t}: {e}"),
            }
        }
        out
    }

    /// Acciones de cada ticker: las ya conocidas, las guardadas en SQLite (dentro del TTL) y las que falte bajar.
    pub async fn ensure_shares(
        &self,
        d: &mut Connection,
        tickers: &[String],
        use_cache: bool,
        s: &Data,
        known: &HashMap<String, f64>,
    ) -> Result<HashMap<String, f64>> {
        let cutoff = dateutil::day(dateutil::today() - chrono::Duration::days(s.shares_ttl_days));
        let cached = repo::fresh_shares(d, &cutoff)?;
        let no_info = if use_cache { load_no_shares(d) } else { HashSet::new() };
        let (mut shares, mut todo, mut skipped) = (HashMap::new(), Vec::new(), Vec::new());
        for t in tickers {
            if let Some(v) = known.get(t) {
                shares.insert(t.clone(), *v);
            } else if let (true, Some(v)) = (use_cache, cached.get(t)) {
                shares.insert(t.clone(), *v);
            } else if no_info.contains(t) {
                skipped.push(t.clone());
            } else {
                todo.push(t.clone());
            }
        }
        log::info!("Acciones en circulación: {} ya disponibles, {} a descargar", shares.len(), todo.len());
        let fetched = self.fetch_shares(&todo).await;
        let mut missing = skipped.clone();
        for t in &todo {
            match fetched.get(t) {
                Some(v) => {
                    shares.insert(t.clone(), *v);
                }
                None => missing.push(t.clone()),
            }
        }
        repo::save_shares(d, &fetched, &db::today())?;
        if missing.len() > skipped.len() {
            save_no_shares(d, &no_info, &missing);
        }
        if !missing.is_empty() {
            log::warn!("{}", errs::DAT_NO_SHARES.msg(format!("Sin dato de acciones en circulación para {} tickers (capitalización n/d)", missing.len())));
            missing.sort();
            log::debug!("Sin acciones en circulación: {missing:?}");
        }
        Ok(shares)
    }
}

fn load_no_shares(d: &Connection) -> HashSet<String> {
    let Some(v) = db::get_meta(d, NO_SHARES_KEY) else { return HashSet::new() };
    match v.split_once('|') {
        Some((day, list)) if day == db::today() => list.split(',').filter(|t| !t.is_empty()).map(String::from).collect(),
        _ => HashSet::new(),
    }
}

fn save_no_shares(d: &Connection, before: &HashSet<String>, missing: &[String]) {
    let set: BTreeSet<&String> = before.iter().chain(missing).collect();
    let list = set.into_iter().cloned().collect::<Vec<_>>().join(",");
    if let Err(e) = db::set_meta(d, NO_SHARES_KEY, &format!("{}|{list}", db::today())) {
        log::debug!("No se pudo anotar los tickers sin acciones en circulación: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::testdb::mem;

    #[test]
    fn missing_shares_memory_lasts_one_day() {
        let d = mem();
        assert!(load_no_shares(&d).is_empty());
        save_no_shares(&d, &HashSet::from(["B".to_string()]), &["A".to_string()]);
        assert_eq!(load_no_shares(&d), HashSet::from(["A".to_string(), "B".to_string()]));
        db::set_meta(&d, NO_SHARES_KEY, "2000-01-01|A").unwrap();
        assert!(load_no_shares(&d).is_empty());
    }
}
