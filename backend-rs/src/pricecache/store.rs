// Caché de precios diarios por instrumento, compartida por todas las secciones: guarda en disco el cierre, el cierre ajustado, los
// dividendos y los splits, y en cada corrida pide a Yahoo solo los días nuevos (o nada, si lo guardado es reciente).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, NaiveDate, Utc};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use regex::Regex;
use rohoo::ChartResult;
use serde::{Deserialize, Serialize};

/// Días que se retrocede desde la última fecha guardada al pedir los días nuevos. Esas barras repetidas son las que se comparan con
/// lo guardado para saber si Yahoo reescribió el pasado.
pub const OVERLAP_DAYS: i64 = 7;

/// Diferencia relativa tolerada en el cierre ajustado de una barra repetida. Un dividendo o un split desplazan todo el pasado por mucho
/// más que esto; lo que queda por debajo es ruido de redondeo de Yahoo.
const OVERLAP_TOL: f64 = 1e-5;

/// Tope de lo que se descomprime de un archivo de precios: un .json.gz alterado no debe agotar la memoria.
const MAX_CHART_BYTES: u64 = 64 << 20;

/// Historial guardado de un instrumento. `close` es el cierre sin ajustar por dividendos y `adj` el ajustado; `divs` y `splits` van por
/// fecha. `from` es el inicio de la ventana pedida a Yahoo (no la primera barra: un instrumento joven empieza después).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Chart {
    pub dates: Vec<String>,
    pub close: Vec<f64>,
    pub adj: Vec<f64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub divs: BTreeMap<String, f64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub splits: BTreeMap<String, f64>,
    pub from: String,
    pub fetched: DateTime<Utc>,
}

pub fn chart_path(dir: &str, ticker: &str) -> PathBuf {
    let re = Regex::new(r"[^A-Za-z0-9.\-]").expect("regex");
    Path::new(dir).join(format!("{}.json.gz", re.replace_all(ticker, "_")))
}

pub fn load_chart(path: &Path) -> Option<Chart> {
    let f = std::fs::File::open(path).ok()?;
    let mut text = String::new();
    GzDecoder::new(f).take(MAX_CHART_BYTES).read_to_string(&mut text).ok()?;
    let c: Chart = serde_json::from_str(&text).ok()?;
    (!c.dates.is_empty() && c.dates.len() == c.close.len() && c.dates.len() == c.adj.len()).then_some(c)
}

/// Escribe en un temporal propio y renombra: procesos que coincidan sobre un mismo ticker no se pisan a medias.
pub fn save_chart(path: &Path, c: &Chart) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{}.{}.tmp", path.file_name().and_then(|n| n.to_str()).unwrap_or("chart"), std::process::id()));
    let res = (|| {
        let mut zw = GzEncoder::new(std::fs::File::create(&tmp)?, Compression::default());
        serde_json::to_writer(&mut zw, c).map_err(std::io::Error::other)?;
        zw.finish()?;
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

fn day(d: DateTime<chrono_tz::Tz>) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// Historial a guardar a partir de una respuesta de Yahoo; se omiten las barras sin cierre, sin cierre ajustado o con el ajustado no
/// positivo.
pub fn chart_of(res: &ChartResult, from: NaiveDate, now: DateTime<Utc>) -> Chart {
    let mut c = Chart {
        divs: res.dividends.clone(),
        splits: res.splits.clone(),
        from: from.format("%Y-%m-%d").to_string(),
        fetched: now,
        ..Default::default()
    };
    for b in &res.bars {
        if b.close.is_nan() || b.adj_close.is_nan() || b.adj_close <= 0.0 {
            continue;
        }
        c.dates.push(day(b.time));
        c.close.push(b.close);
        c.adj.push(b.adj_close);
    }
    c
}

impl Chart {
    /// Fecha desde la que se piden los días nuevos.
    pub fn overlap_start(&self) -> Option<NaiveDate> {
        let last = NaiveDate::parse_from_str(self.dates.last()?, "%Y-%m-%d").ok()?;
        Some(last - Duration::days(OVERLAP_DAYS))
    }

    /// Historial desde `from` (inclusive), con los dividendos y splits de ese tramo.
    pub fn since(&self, from: &str) -> Chart {
        let i = self.dates.partition_point(|d| d.as_str() < from);
        let tail = |m: &BTreeMap<String, f64>| m.iter().filter(|(d, _)| d.as_str() >= from).map(|(d, v)| (d.clone(), *v)).collect();
        Chart {
            dates: self.dates[i..].to_vec(),
            close: self.close[i..].to_vec(),
            adj: self.adj[i..].to_vec(),
            divs: tail(&self.divs),
            splits: tail(&self.splits),
            from: self.from.clone(),
            fetched: self.fetched,
        }
    }
}

/// Agrega a `old` las barras de `res`, que parten unos días antes de la última fecha guardada. Devuelve `None` si el pasado cambió
/// (split, dividendo o ajuste de Yahoo) o si no hay forma de comprobarlo: entonces hay que bajar el historial completo.
///
/// La última fecha guardada no se compara: puede ser una barra de una rueda abierta que aún cambia. Las anteriores son cierres
/// definitivos y solo difieren si Yahoo recalculó el ajuste.
pub fn extend(old: &Chart, res: &ChartResult, keep_from: NaiveDate, now: DateTime<Utc>) -> Option<Chart> {
    if !res.splits.is_empty() {
        return None;
    }
    let nw = chart_of(res, keep_from, now);
    if nw.dates.is_empty() {
        return None;
    }
    let prev: BTreeMap<&str, f64> = old.dates.iter().map(String::as_str).zip(old.adj.iter().copied()).collect();
    let last = old.dates.last()?.as_str();
    let mut compared = 0;
    for (d, adj) in nw.dates.iter().zip(&nw.adj) {
        if d.as_str() >= last {
            continue;
        }
        if let Some(p) = prev.get(d.as_str()) {
            compared += 1;
            if (adj - p).abs() > OVERLAP_TOL * p {
                return None;
            }
        }
    }
    if compared == 0 {
        return None;
    }
    let mut out = Chart { splits: old.splits.clone(), from: nw.from.clone(), fetched: now, divs: old.divs.clone(), ..Default::default() };
    out.divs.extend(res.dividends.clone());
    for (i, d) in old.dates.iter().enumerate() {
        if *d >= nw.dates[0] {
            break;
        }
        out.dates.push(d.clone());
        out.close.push(old.close[i]);
        out.adj.push(old.adj[i]);
    }
    out.dates.extend(nw.dates);
    out.close.extend(nw.close);
    out.adj.extend(nw.adj);
    let from = out.from.clone();
    Some(out.since(&from))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use chrono_tz::America::New_York;
    use rohoo::{Bar, ChartMeta};

    fn res(days: &[(&str, f64)], splits: bool) -> ChartResult {
        let bars = days
            .iter()
            .map(|(d, c)| {
                let nd = NaiveDate::parse_from_str(d, "%Y-%m-%d").unwrap();
                Bar {
                    time: New_York.from_local_datetime(&nd.and_hms_opt(0, 0, 0).unwrap()).unwrap(),
                    open: *c,
                    high: *c,
                    low: *c,
                    close: *c,
                    adj_close: *c,
                    volume: 1.0,
                }
            })
            .collect();
        let meta = ChartMeta { symbol: "X".into(), currency: "USD".into(), instrument_type: "EQUITY".into(), exchange_timezone_name: "America/New_York".into(), location: New_York };
        let mut r = ChartResult { meta, bars, dividends: BTreeMap::new(), splits: BTreeMap::new() };
        if splits {
            r.splits.insert("2024-01-02".into(), 2.0);
        }
        r
    }

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn save_load_roundtrip_and_name_sanitizing() {
        let dir = tempfile::tempdir().unwrap();
        let p = chart_path(dir.path().to_str().unwrap(), "^GSPC/x");
        assert!(p.to_string_lossy().ends_with("_GSPC_x.json.gz"));
        let c = chart_of(&res(&[("2024-01-02", 10.0), ("2024-01-03", 11.0)], false), d("2023-01-01"), Utc::now());
        save_chart(&p, &c).unwrap();
        assert_eq!(load_chart(&p).unwrap().dates, c.dates);
        assert!(load_chart(&dir.path().join("nada.json.gz")).is_none());
    }

    #[test]
    fn chart_of_skips_invalid_bars() {
        let mut r = res(&[("2024-01-02", 10.0), ("2024-01-03", f64::NAN), ("2024-01-04", 5.0)], false);
        r.bars[2].adj_close = 0.0;
        assert_eq!(chart_of(&r, d("2023-01-01"), Utc::now()).dates, ["2024-01-02"]);
    }

    #[test]
    fn extend_appends_new_days_when_the_past_matches() {
        let now = Utc::now();
        let old = chart_of(&res(&[("2024-01-02", 10.0), ("2024-01-03", 11.0), ("2024-01-04", 12.0)], false), d("2023-01-01"), now);
        let nw = res(&[("2024-01-03", 11.0), ("2024-01-04", 99.0), ("2024-01-05", 13.0)], false);
        let out = extend(&old, &nw, d("2023-01-01"), now).unwrap();
        assert_eq!(out.dates, ["2024-01-02", "2024-01-03", "2024-01-04", "2024-01-05"]);
        assert_eq!(out.adj[2], 99.0);
        // El pasado cambió: no se extiende.
        let moved = res(&[("2024-01-02", 10.0), ("2024-01-03", 22.0), ("2024-01-05", 13.0)], false);
        assert!(extend(&old, &moved, d("2023-01-01"), now).is_none());
        // Un split o la falta de solape obligan a bajar completo.
        assert!(extend(&old, &res(&[("2024-01-03", 11.0)], true), d("2023-01-01"), now).is_none());
        assert!(extend(&old, &res(&[("2024-02-01", 1.0)], false), d("2023-01-01"), now).is_none());
    }

    #[test]
    fn since_trims_series_and_events() {
        let mut c = chart_of(&res(&[("2024-01-02", 10.0), ("2024-01-03", 11.0)], false), d("2023-01-01"), Utc::now());
        c.divs.insert("2024-01-02".into(), 1.0);
        c.divs.insert("2024-01-03".into(), 2.0);
        let s = c.since("2024-01-03");
        assert_eq!((s.dates.len(), s.divs.len()), (1, 1));
        assert_eq!(c.overlap_start().unwrap(), d("2023-12-27"));
    }
}
