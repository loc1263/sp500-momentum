// Descarga, actualiza y carga los precios históricos de los tickers.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use rohoo::{parallel_map, Bar, Client};
use rusqlite::Connection;

use crate::config::Data;
use crate::model::{PriceRow, Prices};
use crate::repo::{self, OhlcvRow};
use crate::yahoo::{self, Kind};
use crate::{dateutil, db, errs, logx};

pub struct Downloader {
    pub y: Client,
    pub workers: usize,
}

#[derive(Default)]
pub struct FetchResult {
    pub rows: Vec<PriceRow>,
    /// Solo si se pidió con OHLCV: las últimas `OHLCV_DAYS` de cada ticker.
    pub ohlcv: Vec<OhlcvRow>,
    pub no_data: Vec<String>,
    pub gone: HashSet<String>,
}

/// Ventana de OHLCV que usa el modelo por score; sale de la misma descarga que los precios ajustados.
pub const OHLCV_DAYS: i64 = 460;

/// Marca (fecha) de la última vez que se guardó el OHLCV.
pub const OHLCV_FETCHED_KEY: &str = "ohlcv_fetched";

pub(crate) fn utc(d: NaiveDate) -> DateTime<Utc> {
    Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0).expect("medianoche"))
}

/// Barras de un ticker como filas OHLCV desde el día `from` (inclusive); si una fecha se repite gana la última.
pub(crate) fn ohlcv_rows(t: &str, bars: &[Bar], from: &str) -> Vec<OhlcvRow> {
    let mut rows: Vec<OhlcvRow> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for b in bars {
        let day = dateutil::day(b.time.date_naive());
        if b.close.is_nan() || day.as_str() < from {
            continue;
        }
        let r = OhlcvRow {
            ticker: t.into(),
            date: day.clone(),
            open: b.open,
            high: b.high,
            low: b.low,
            close: b.close,
            volume: if b.volume.is_nan() { 0.0 } else { b.volume },
        };
        match seen.get(&day) {
            Some(&k) => rows[k] = r,
            None => {
                seen.insert(day, rows.len());
                rows.push(r);
            }
        }
    }
    rows
}

struct Fetched {
    prices: Vec<PriceRow>,
    ohlcv: Vec<OhlcvRow>,
}

impl Downloader {
    pub async fn fetch(&self, tickers: &[String], start: &str, end: &str, batch_size: usize) -> Result<FetchResult> {
        self.fetch_with(tickers, start, end, batch_size, false).await
    }

    /// Baja las barras diarias y saca de ellas los precios ajustados de [start, end). Con `with_ohlcv` pide además la ventana de
    /// `OHLCV_DAYS` hasta hoy y devuelve también esas filas: una sola petición por ticker.
    async fn fetch_with(&self, tickers: &[String], start: &str, end: &str, batch_size: usize, with_ohlcv: bool) -> Result<FetchResult> {
        let (mut from, to) = (parse_day(start)?, parse_day(end)?);
        let mut ohlcv_from = String::new();
        if with_ohlcv {
            let w = dateutil::today() - Duration::days(OHLCV_DAYS);
            ohlcv_from = dateutil::day(w);
            from = from.min(w);
        }
        let mut res = FetchResult::default();
        let batch_size = batch_size.max(1);
        let n_batches = tickers.len().div_ceil(batch_size);
        let (mut limited, mut failed): (Vec<String>, Vec<Vec<String>>) = (vec![], vec![]);
        for (bi, batch) in tickers.chunks(batch_size).enumerate() {
            let out = parallel_map(batch.to_vec(), self.workers, |t| {
                let (ohlcv_from, start, end) = (ohlcv_from.clone(), start.to_string(), end.to_string());
                async move {
                    let bars = self.y.daily_bars(&t, utc(from), utc(to)).await?;
                    let mut by_day: BTreeMap<String, f64> = BTreeMap::new();
                    for b in &bars {
                        let day = dateutil::day(b.time.date_naive());
                        if day.as_str() >= start.as_str() && day.as_str() < end.as_str() && !b.adj_close.is_nan() {
                            by_day.insert(day, b.adj_close);
                        }
                    }
                    let prices = by_day.into_iter().map(|(date, close)| PriceRow { ticker: t.clone(), date, close }).collect();
                    let ohlcv = if with_ohlcv { ohlcv_rows(&t, &bars, &ohlcv_from) } else { vec![] };
                    Ok::<_, rohoo::Error>(Fetched { prices, ohlcv })
                }
            })
            .await;
            let (mut got, mut n_rows) = (0, 0);
            for (t, r) in batch.iter().zip(out) {
                match r {
                    Ok(f) if !f.prices.is_empty() => {
                        got += 1;
                        n_rows += f.prices.len();
                        res.rows.extend(f.prices);
                        res.ohlcv.extend(f.ohlcv);
                        continue;
                    }
                    Ok(_) => {
                        res.gone.insert(t.clone());
                        log::debug!("{t}: sin datos de precios (sin barras)");
                    }
                    Err(e) => match yahoo::classify(&e) {
                        Kind::Absent => {
                            res.gone.insert(t.clone());
                            log::debug!("{t}: sin datos de precios ({e})");
                        }
                        Kind::RateLimit => limited.push(t.clone()),
                        Kind::Other => failed.push(vec![t.clone(), e.to_string()]),
                    },
                }
                res.no_data.push(t.clone());
            }
            log::info!("Lote {}/{n_batches}: {got} tickers con datos, {n_rows} filas", bi + 1);
        }
        logx::warn_table(&["Ticker", "Error"], &failed, &errs::NET_YAHOO.msg(format!("{} tickers con error de Yahoo", failed.len())));
        self.fill_trailing_gaps(&mut res, to).await;
        if !limited.is_empty() {
            log::error!(
                "{}",
                errs::NET_RATE_LIMIT.msg(format!(
                    "Yahoo siguió limitando {} tickers tras {} reintentos; quedan sin datos: {}",
                    limited.len(),
                    yahoo::RATE_LIMIT_RETRIES,
                    limited.join(", ")
                ))
            );
        }
        Ok(res)
    }

    pub async fn download_recent(&self, tickers: &[String], start: &str, end: &str, batch_size: usize) -> Result<Prices> {
        let res = self.fetch(tickers, start, end, batch_size).await?;
        Ok(Prices::from_rows(&res.rows))
    }

    pub async fn download_prices(&self, d: &mut Connection, tickers: &[String], start: &str, end: &str, s: &Data) -> Result<()> {
        let known = repo::known_no_data(d, s.no_data_ttl_days)?;
        let (skip, todo): (Vec<&String>, Vec<String>) = {
            let skip = tickers.iter().filter(|t| known.contains(*t)).collect();
            let todo = tickers.iter().filter(|t| !known.contains(*t)).cloned().collect();
            (skip, todo)
        };
        if !skip.is_empty() {
            log::info!("Precios: {} tickers sin datos en Yahoo (consultados hace menos de {} días) no se vuelven a pedir", skip.len(), s.no_data_ttl_days);
        }
        log::info!("Descargando precios de {} tickers ({start} a {end}) en lotes de {}...", todo.len(), s.batch_size);
        let mut res = self.fetch_with(&todo, start, end, s.batch_size as usize, true).await?;
        if res.rows.is_empty() && !todo.is_empty() && repo::has_prices(d) {
            return Err(errs::NET_YAHOO.error("No se descargó ningún precio; se conservan los guardados (revisa la conexión)"));
        }
        // Los tickers que fallaron por un motivo pasajero (p. ej. rate limit) conservan los precios que ya tenían.
        let keep = transient_tickers(&res);
        if !keep.is_empty() {
            log::warn!("{}", errs::NET_YAHOO.msg(format!("{} tickers no se pudieron bajar ahora y conservan sus precios anteriores: {}", keep.len(), keep.join(", "))));
        }
        repo::replace_prices(d, &res.rows, &keep)?;
        save_ohlcv(d, &res.ohlcv)?;
        repo::remember_no_data(d, &sorted(&res.gone), &unique_tickers(&res.rows))?;
        for (k, v) in [("prices_fetched", db::today()), ("prices_start", start.to_string()), ("prices_end", end.to_string())] {
            db::set_meta(d, k, &v)?;
        }
        log::info!("Precios guardados: {} filas | tickers sin datos: {}", res.rows.len(), res.no_data.len() + skip.len());
        res.no_data.sort();
        log::debug!("Tickers sin datos (delisted/renombrados): {:?}", res.no_data);
        Ok(())
    }

    pub async fn update_prices(&self, d: &mut Connection, tickers: &[String], start: &str, end: &str, s: &Data) -> Result<()> {
        let last = repo::last_dates(d)?;
        let newest_day = last.values().max().cloned().unwrap_or_default();
        let newest = dateutil::parse(&newest_day).ok_or_else(|| anyhow::anyhow!("sin fechas de precios guardadas"))?;
        let stale_before = dateutil::day(newest - Duration::days(s.stale_days));
        let skip = repo::known_no_data(d, s.no_data_ttl_days)?;
        let (mut fresh, mut active) = (Vec::new(), Vec::new());
        for t in tickers {
            match last.get(t) {
                None if !skip.contains(t) => fresh.push(t.clone()),
                Some(l) if *l >= stale_before => active.push(t.clone()),
                _ => {}
            }
        }
        log::info!(
            "Actualización incremental de precios: {} tickers nuevos, {} a actualizar, {} sin cotizar",
            fresh.len(),
            active.len(),
            tickers.len() - fresh.len() - active.len()
        );
        let mut refetch = fresh;
        if !active.is_empty() {
            let min_last = active.iter().map(|t| last[t].as_str()).min().expect("activos");
            let m = dateutil::parse(min_last).expect("fecha guardada");
            let since = dateutil::day(m - Duration::days(s.price_overlap_days));
            let res = self.fetch_with(&active, &since, end, s.batch_size as usize, true).await?;
            let stored = repo::stored_since(d, &since)?;
            let mut drift: HashMap<&str, f64> = HashMap::new();
            for r in &res.rows {
                if let Some(old) = stored.get(&(r.ticker.clone(), r.date.clone())) {
                    let e = drift.entry(&r.ticker).or_insert(0.0);
                    *e = e.max((r.close / old - 1.0).abs());
                }
            }
            let (mut changed, mut no_overlap) = (Vec::new(), Vec::new());
            for t in &active {
                match drift.get(t.as_str()) {
                    None => no_overlap.push(t.clone()),
                    Some(v) if *v > s.price_drift_tolerance => changed.push(t.clone()),
                    _ => {}
                }
            }
            changed.sort();
            no_overlap.sort();
            refetch.extend(changed.iter().cloned());
            refetch.extend(no_overlap.iter().cloned());
            log::info!(
                "Precios: {} tickers cambiaron su ajuste (dividendo/split) y se vuelven a bajar completos; {} sin solape",
                changed.len(),
                no_overlap.len()
            );
            log::debug!("Ajuste cambiado: {changed:?} | sin solape: {no_overlap:?}");
            let redo: HashSet<&String> = changed.iter().chain(&no_overlap).collect();
            let keep: Vec<PriceRow> = res.rows.iter().filter(|r| !redo.contains(&r.ticker)).cloned().collect();
            repo::save_prices(d, &keep)?;
            let keep_ohlcv: Vec<OhlcvRow> = res.ohlcv.iter().filter(|r| !redo.contains(&r.ticker)).cloned().collect();
            save_ohlcv(d, &keep_ohlcv)?;
        }
        if !refetch.is_empty() {
            let mut res = self.fetch_with(&refetch, start, end, s.batch_size as usize, true).await?;
            let transient: HashSet<String> = transient_tickers(&res).into_iter().collect();
            let replace: Vec<String> = refetch.iter().filter(|t| !transient.contains(*t)).cloned().collect();
            repo::delete_price_tickers(d, &replace)?;
            repo::save_prices(d, &res.rows)?;
            save_ohlcv(d, &res.ohlcv)?;
            repo::remember_no_data(d, &sorted(&res.gone), &unique_tickers(&res.rows))?;
            res.no_data.sort();
            log::debug!("Tickers sin datos (delisted/renombrados): {:?}", res.no_data);
        }
        db::set_meta(d, "prices_fetched", &db::today())?;
        db::set_meta(d, "prices_end", end)?;
        Ok(())
    }

    pub async fn ensure_prices(&self, d: &mut Connection, tickers: &[String], start: &str, end: &str, use_cache: bool, s: &Data) -> Result<()> {
        let cached_start = db::get_meta(d, "prices_start").unwrap_or_default();
        let has_data = repo::has_prices(d);
        if !use_cache {
            return self.download_prices(d, tickers, start, end, s).await;
        }
        if db::fetched_today(d, "prices_fetched") && !cached_start.is_empty() && cached_start.as_str() <= start {
            log::info!("Precios: usando caché SQLite (descargados hoy, desde {cached_start})");
            return Ok(());
        }
        if !has_data || cached_start.is_empty() {
            log::info!("Precios: no hay datos guardados, descarga completa");
            return self.download_prices(d, tickers, start, end, s).await;
        }
        if start < cached_start.as_str() {
            log::info!("Precios: la caché empieza en {cached_start} y se piden desde {start}, descarga completa");
            return self.download_prices(d, tickers, start, end, s).await;
        }
        self.update_prices(d, tickers, start, end, s).await
    }
}

fn parse_day(s: &str) -> Result<NaiveDate> {
    dateutil::parse(s).ok_or_else(|| anyhow::anyhow!("fecha inválida: {s}"))
}

fn unique_tickers(rows: &[PriceRow]) -> Vec<String> {
    let mut seen = HashSet::new();
    rows.iter().filter(|r| seen.insert(r.ticker.as_str())).map(|r| r.ticker.clone()).collect()
}

fn sorted(set: &HashSet<String>) -> Vec<String> {
    set.iter().cloned().collect::<BTreeSet<_>>().into_iter().collect()
}

/// Guarda el OHLCV que salió de la descarga de precios y anota que quedó al día.
fn save_ohlcv(d: &mut Connection, rows: &[OhlcvRow]) -> Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let oldest = dateutil::day(dateutil::today() - Duration::days(OHLCV_DAYS));
    repo::save_ohlcv(d, rows, &oldest)?;
    db::set_meta(d, OHLCV_FETCHED_KEY, &db::today())
}

/// Tickers sin datos que no figuran como dados de baja: fallaron por un motivo pasajero y hay que conservar lo que ya se tenía.
fn transient_tickers(res: &FetchResult) -> Vec<String> {
    let mut out: Vec<String> = res.no_data.iter().filter(|t| !res.gone.contains(*t)).cloned().collect();
    out.sort();
    out
}

pub fn load_prices(d: &Connection) -> Result<Prices> {
    Ok(log_loaded(repo::price_matrix(d)?))
}

pub fn load_prices_since(d: &Connection, since: &str) -> Result<Prices> {
    Ok(log_loaded(repo::price_matrix_since(d, since)?))
}

fn log_loaded(p: Prices) -> Prices {
    let (first, last) = if p.rows() > 0 {
        (dateutil::day(p.dates[0]), dateutil::day(p.dates[p.rows() - 1]))
    } else {
        ("None".into(), "None".into())
    };
    log::info!("Precios cargados desde SQLite: shape=({}, {}) ({first} a {last})", p.rows(), p.cols());
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::America::New_York;

    fn bar(day: &str, close: f64, volume: f64) -> Bar {
        let d = dateutil::must_parse(day);
        Bar {
            time: New_York.from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap()).unwrap(),
            open: close,
            high: close,
            low: close,
            close,
            adj_close: close,
            volume,
        }
    }

    #[test]
    fn ohlcv_rows_filter_dedupe_and_zero_volume() {
        let bars = [bar("2024-01-02", 1.0, f64::NAN), bar("2024-01-03", f64::NAN, 5.0), bar("2024-01-04", 2.0, 5.0), bar("2024-01-04", 3.0, 6.0)];
        let rows = ohlcv_rows("A", &bars, "2024-01-02");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].volume, 0.0);
        assert_eq!(rows[1].close, 3.0);
        assert_eq!(ohlcv_rows("A", &bars, "2024-01-04").len(), 1);
    }

    #[test]
    fn transient_excludes_gone() {
        let mut r = FetchResult::default();
        r.no_data = vec!["B".into(), "A".into(), "G".into()];
        r.gone.insert("G".into());
        assert_eq!(transient_tickers(&r), ["A", "B"]);
        let row = PriceRow { ticker: "X".into(), date: "d".into(), close: 1.0 };
        assert_eq!(unique_tickers(&[row.clone(), row]), ["X"]);
    }
}
