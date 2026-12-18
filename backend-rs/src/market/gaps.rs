// Reconstruye los cierres diarios que Yahoo deja en null en el chart diario de un ticker (con las barras horarias sí vienen).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, HashMap};

use chrono::{Duration, NaiveDate};
use rohoo::{parallel_map, ChartParams};

use super::prices::{utc, Downloader, FetchResult};
use crate::dateutil;
use crate::model::PriceRow;

/// Acota qué se considera un hueco de datos y no un ticker que dejó de cotizar.
const MAX_GAP_DAYS: i64 = 14;

struct LastClose {
    day: String,
    adj: f64,
}

impl Downloader {
    /// Completa en `rows` los huecos finales de los tickers rezagados (ver `fill_trailing_gaps`) y devuelve las filas con los cierres
    /// agregados. `to` es el fin exclusivo del rango pedido.
    pub async fn fill_gaps(&self, rows: Vec<PriceRow>, to: NaiveDate) -> Vec<PriceRow> {
        let mut res = FetchResult { rows, ..Default::default() };
        self.fill_trailing_gaps(&mut res, to).await;
        res.rows
    }

    /// Completa los tickers cuyo último cierre diario es anterior al más reciente del lote. Cada día faltante toma el último cierre
    /// horario, escalado para continuar la serie ajustada (el ajuste por dividendos del chart diario no existe en el horario).
    pub(crate) async fn fill_trailing_gaps(&self, res: &mut FetchResult, to: NaiveDate) {
        let mut last: HashMap<&str, LastClose> = HashMap::new();
        let mut newest = String::new();
        for r in &res.rows {
            if last.get(r.ticker.as_str()).is_none_or(|l| r.date > l.day) {
                last.insert(&r.ticker, LastClose { day: r.date.clone(), adj: r.close });
            }
            if r.date > newest {
                newest = r.date.clone();
            }
        }
        let Some(n) = dateutil::parse(&newest) else { return };
        let limit = dateutil::day(n - Duration::days(MAX_GAP_DAYS));
        let mut todo: Vec<String> = last
            .iter()
            .filter(|(_, l)| l.day < newest && l.day >= limit)
            .map(|(t, _)| t.to_string())
            .collect();
        if todo.is_empty() {
            return;
        }
        todo.sort();
        let anchors: BTreeMap<String, (String, f64)> = todo.iter().map(|t| (t.clone(), (last[t.as_str()].day.clone(), last[t.as_str()].adj))).collect();
        let to_str = dateutil::day(to);
        let out = parallel_map(todo.clone(), self.workers, |t| {
            let (l_day, l_adj) = anchors[&t].clone();
            let (newest, to_str) = (newest.clone(), to_str.clone());
            async move {
                let d = dateutil::parse(&l_day).expect("fecha guardada");
                let params = ChartParams::between(utc(d), utc(to + Duration::days(1)), "1h");
                let chart = self.y.chart_range(&t, &params).await?;
                let mut by_day: BTreeMap<String, f64> = BTreeMap::new();
                for b in &chart.bars {
                    if !b.adj_close.is_nan() {
                        by_day.insert(dateutil::day(b.time.date_naive()), b.adj_close);
                    }
                }
                let ratio = match by_day.get(&l_day) {
                    Some(h) if *h > 0.0 => l_adj / h,
                    _ => 1.0,
                };
                let rows: Vec<PriceRow> = by_day
                    .into_iter()
                    .filter(|(day, _)| *day > l_day && *day <= newest && *day < to_str)
                    .map(|(date, c)| PriceRow { ticker: t.clone(), date, close: c * ratio })
                    .collect();
                Ok::<_, rohoo::Error>(rows)
            }
        })
        .await;
        let mut filled = 0;
        for (t, r) in todo.iter().zip(out) {
            match r {
                Err(e) => log::debug!("{t}: no se pudo completar el hueco de precios: {e}"),
                Ok(rows) => {
                    if let (Some(a), Some(b)) = (rows.first(), rows.last()) {
                        filled += 1;
                        log::debug!("{t}: {} cierres diarios completados desde barras horarias ({} a {})", rows.len(), a.date, b.date);
                    }
                    res.rows.extend(rows);
                }
            }
        }
        if filled > 0 {
            log::info!("Precios: {filled} tickers con huecos en el chart diario de Yahoo completados con barras horarias");
        }
    }
}
