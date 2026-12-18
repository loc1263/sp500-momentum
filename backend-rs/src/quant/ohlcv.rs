// Descarga y asegura los datos OHLCV de los tickers.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::BTreeSet;

use anyhow::Result;
use chrono::Duration;
use rohoo::parallel_map;
use rusqlite::Connection;

use crate::market::{ohlcv_rows, utc, Downloader, OHLCV_DAYS, OHLCV_FETCHED_KEY};
use crate::repo::{self, OhlcvRow};
use crate::yahoo::{self, Kind};
use crate::{dateutil, db, errs, logx};

pub const HISTORY_DAYS: i64 = OHLCV_DAYS;

/// Asegura el OHLCV de los tickers. Normalmente ya quedó guardado hoy por la descarga de precios (una sola petición por ticker da el
/// cierre ajustado y el OHLCV), incluso con `--no-cache`, porque esa descarga corrió en esta misma corrida. Solo si no quedó al día
/// (p. ej. base creada antes de ese cambio) lo baja aparte.
pub async fn ensure_ohlcv(dl: &Downloader, d: &mut Connection, tickers: &[String], batch_size: usize) -> Result<()> {
    if db::fetched_today(d, OHLCV_FETCHED_KEY) {
        log::info!("OHLCV: ya descargado hoy junto con los precios");
        return Ok(());
    }
    let today = dateutil::today();
    let (start, end) = (today - Duration::days(HISTORY_DAYS), today + Duration::days(1));
    log::info!("Descargando OHLCV de {} tickers ({} a {}) en lotes de {batch_size}...", tickers.len(), dateutil::day(start), dateutil::day(end));
    let (mut rows, mut missing, mut failed): (Vec<OhlcvRow>, Vec<String>, Vec<Vec<String>>) = (vec![], vec![], vec![]);
    let n_batches = tickers.len().div_ceil(batch_size.max(1));
    let from = dateutil::day(start);
    for (bi, batch) in tickers.chunks(batch_size.max(1)).enumerate() {
        let out = parallel_map(batch.to_vec(), dl.workers, |t| {
            let from = from.clone();
            async move {
                let bars = dl.y.daily_bars(&t, utc(start), utc(end)).await?;
                Ok::<_, rohoo::Error>(ohlcv_rows(&t, &bars, &from))
            }
        })
        .await;
        let mut got = 0;
        for (t, r) in batch.iter().zip(out) {
            match r {
                Ok(v) if !v.is_empty() => {
                    got += 1;
                    rows.extend(v);
                }
                Err(e) if yahoo::classify(&e) == Kind::RateLimit => {
                    log::error!("{}", errs::NET_RATE_LIMIT.msg(format!("Yahoo siguió limitando a {t} tras {} reintentos; queda sin datos", yahoo::RATE_LIMIT_RETRIES)));
                    missing.push(t.clone());
                }
                Err(e) if yahoo::classify(&e) == Kind::Other => {
                    failed.push(vec![t.clone(), e.to_string()]);
                    missing.push(t.clone());
                }
                other => {
                    log::debug!("{t}: sin OHLCV ({})", other.err().map_or("sin barras".to_string(), |e| e.to_string()));
                    missing.push(t.clone());
                }
            }
        }
        log::info!("Lote {}/{n_batches}: {got} tickers con datos", bi + 1);
    }
    logx::warn_table(&["Ticker", "Error"], &failed, &errs::NET_YAHOO.msg(format!("{} tickers con error de Yahoo", failed.len())));
    if rows.is_empty() {
        log::warn!("{}", errs::DAT_NO_OHLCV.msg("No se pudo descargar ningún OHLCV; se usa lo guardado"));
        return Ok(());
    }
    repo::replace_ohlcv(d, &rows)?;
    db::set_meta(d, OHLCV_FETCHED_KEY, &db::today())?;
    if !missing.is_empty() {
        log::warn!("{}", errs::DAT_NO_OHLCV.msg(format!("Sin OHLCV para {} tickers (quedan fuera del score técnico)", missing.len())));
        log::debug!("Sin OHLCV: {:?}", missing.iter().collect::<BTreeSet<_>>());
    }
    log::info!("OHLCV guardado: {} filas", rows.len());
    Ok(())
}
