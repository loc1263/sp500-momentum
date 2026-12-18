// Composición Point-in-Time del S&P 500: descarga (CSV histórico y Wikipedia), guardado en SQLite y consulta por fecha.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use chrono::NaiveDate;
use rusqlite::Connection;

use super::htmltable::parse_tables;
use crate::config::{self, Data};
use crate::repo::{self, HistoryRow, IndexChange};
use crate::{db, errs};

/// Tope de lo que se lee de una descarga de texto (CSV y HTML).
const MAX_BODY: usize = 64 << 20;

pub fn parse_tickers(s: &str) -> Vec<String> {
    s.replace(['[', ']', '\''], "")
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| t.replace('.', "-"))
        .collect()
}

pub async fn get_text(url: &str, user_agent: &str, timeout: Duration) -> Result<String> {
    let client = reqwest::Client::builder().timeout(timeout).user_agent(user_agent).build()?;
    let resp = client.get(url).send().await?;
    let status = resp.status();
    let body = resp.bytes().await?;
    if body.len() > MAX_BODY {
        bail!("la respuesta de {url} supera {} MB", MAX_BODY >> 20);
    }
    log::debug!("GET {url} -> HTTP {}, {} bytes", status.as_u16(), body.len());
    if status.as_u16() >= 400 {
        bail!("HTTP {} en {url}", status.as_u16());
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

fn seconds(n: i64) -> Duration {
    Duration::from_secs(n.max(0) as u64)
}

const DATE_LAYOUTS: &[&str] = &["%Y-%m-%d", "%Y/%m/%d", "%m/%d/%Y", "%Y-%m-%d %H:%M:%S", "%B %d, %Y"];

pub(crate) fn parse_any_date(s: &str) -> Option<String> {
    let s = s.trim();
    DATE_LAYOUTS.iter().find_map(|l| {
        NaiveDate::parse_from_str(s, l)
            .ok()
            .or_else(|| chrono::NaiveDateTime::parse_from_str(s, l).ok().map(|d| d.date()))
            .map(|d| d.format("%Y-%m-%d").to_string())
    })
}

pub async fn download_historical(d: &mut Connection, s: &Data) -> Result<()> {
    log::info!("Descargando listas históricas del S&P 500...");
    let text = get_text(&s.historical_url, &s.user_agent, seconds(s.historical_timeout)).await?;
    let rows = parse_historical(&text)?;
    let latest = rows.iter().max_by(|a, b| a.date.cmp(&b.date)).expect("hay filas");
    config::check_index_size(parse_tickers(&latest.tickers).len(), "La última lista del CSV histórico")?;
    repo::replace_history(d, &rows)?;
    db::set_meta(d, "constituents_history_fetched", &db::today())?;
    log::info!("Listas históricas guardadas: {} a {} ({} filas)", rows[0].date, rows[rows.len() - 1].date, rows.len());
    Ok(())
}

pub(crate) fn parse_historical(text: &str) -> Result<Vec<HistoryRow>> {
    let mut rd = csv::ReaderBuilder::new().has_headers(false).flexible(true).from_reader(text.as_bytes());
    let records: Vec<csv::StringRecord> = rd.records().collect::<Result<_, _>>()?;
    if records.len() < 2 {
        bail!("el CSV histórico está vacío");
    }
    let header: Vec<String> = records[0].iter().map(|c| c.trim().to_lowercase()).collect();
    log::debug!("CSV histórico: {} filas, columnas={header:?}", records.len() - 1);
    let date_col = header.iter().position(|c| c.contains("date")).ok_or_else(|| anyhow!("el CSV histórico no tiene columna de fecha"))?;
    let tick_col = header
        .iter()
        .position(|c| c.contains("ticker") || c.contains("symbol") || c.contains("constituent"))
        .or_else(|| (0..header.len()).find(|i| *i != date_col))
        .ok_or_else(|| anyhow!("el CSV histórico no tiene columna de tickers"))?;
    log::debug!("Columnas usadas: fecha={}, tickers={}", header[date_col], header[tick_col]);
    let mut rows = Vec::new();
    for rec in records.iter().skip(1) {
        if rec.len() <= date_col.max(tick_col) {
            continue;
        }
        let Some(day) = parse_any_date(&rec[date_col]) else { continue };
        rows.push(HistoryRow { date: day, tickers: parse_tickers(&rec[tick_col]).join(",") });
    }
    if rows.is_empty() {
        bail!("el CSV histórico no tiene filas con fecha");
    }
    Ok(rows)
}

pub async fn download_current(d: &mut Connection, s: &Data) -> Result<()> {
    log::info!("Obteniendo lista actual del S&P 500 (Wikipedia)...");
    let text = get_text(&s.wikipedia_url, &s.user_agent, seconds(s.http_timeout)).await?;
    let tickers = parse_current(&text)?;
    config::check_index_size(tickers.len(), "La lista actual de Wikipedia")?;
    if let Ok(prev) = repo::current(d) {
        config::check_index_change(&prev, &tickers, "La lista actual de Wikipedia")?;
    }
    repo::replace_current(d, &tickers)?;
    db::set_meta(d, "constituents_current_fetched", &db::today())?;
    log::info!("Lista actual guardada: {} tickers", tickers.len());
    Ok(())
}

pub(crate) fn parse_current(page: &str) -> Result<Vec<String>> {
    for t in parse_tables(page) {
        let Some(first) = t.rows.first() else { continue };
        let Some(col) = first.cells.iter().position(|c| c == "Symbol") else { continue };
        let out: Vec<String> = t.rows[1..]
            .iter()
            .filter(|r| !r.header)
            .filter_map(|r| r.cells.get(col))
            .filter(|c| !c.is_empty())
            .map(|c| c.replace('.', "-"))
            .collect();
        if !out.is_empty() {
            return Ok(out);
        }
    }
    bail!("no se encontró la tabla con la columna Symbol en Wikipedia")
}

pub async fn download_index_changes(d: &mut Connection, s: &Data) -> Result<()> {
    log::info!("Descargando cambios del índice (Wikipedia)...");
    let text = get_text(&s.wikipedia_changes_url, &s.user_agent, seconds(s.http_timeout)).await?;
    let (rows, bad) = parse_changes(&text)?;
    if bad > 0 {
        log::warn!("{}", errs::DAT_BAD_DATES.msg(format!("{bad} filas con fecha no interpretable, se ignoran")));
    }
    repo::replace_changes(d, &rows)?;
    db::set_meta(d, "index_changes_fetched", &db::today())?;
    let lo = rows.iter().map(|r| r.date.as_str()).min().expect("filas");
    let hi = rows.iter().map(|r| r.date.as_str()).max().expect("filas");
    log::info!("Cambios del índice guardados: {} filas ({lo} a {hi})", rows.len());
    Ok(())
}

pub(crate) fn parse_changes(page: &str) -> Result<(Vec<IndexChange>, usize)> {
    let no_table = || errs::NET_WIKI_FORMAT.error("No se encontró la tabla de cambios en Wikipedia (¿cambió el formato de la página?)");
    for t in parse_tables(page) {
        let ok = t.rows.len() >= 2 && t.rows[0].header && t.rows[0].cells.iter().any(|c| c == "Added");
        if !ok {
            continue;
        }
        let norm = |cells: &[String], i: usize| -> Option<String> {
            let v = cells.get(i)?.trim();
            (!v.is_empty()).then(|| v.replace('.', "-"))
        };
        let (mut rows, mut bad) = (Vec::new(), 0usize);
        for r in t.rows.iter().skip(1) {
            if r.header || r.cells.len() < 5 {
                continue;
            }
            let Some(day) = parse_any_date(&r.cells[0]) else {
                bad += 1;
                continue;
            };
            let reason = r.cells.get(5).map(|v| v.trim()).filter(|v| !v.is_empty()).map(String::from);
            rows.push(IndexChange { date: day, added: norm(&r.cells, 1), removed: norm(&r.cells, 3), reason });
        }
        if rows.is_empty() {
            return Err(no_table());
        }
        return Ok((rows, bad));
    }
    Err(no_table())
}

pub async fn ensure_constituents(d: &mut Connection, s: &Data, use_cache: bool) {
    for (key, label) in [
        ("constituents_history_fetched", "histórica (CSV)"),
        ("index_changes_fetched", "cambios del índice (Wikipedia)"),
        ("constituents_current_fetched", "actual (Wikipedia)"),
    ] {
        if use_cache && db::fetched_today(d, key) {
            log::info!("Composición {label}: usando caché SQLite (descargada hoy)");
            continue;
        }
        let res = match key {
            "constituents_history_fetched" => download_historical(d, s).await,
            "index_changes_fetched" => download_index_changes(d, s).await,
            _ => download_current(d, s).await,
        };
        if let Err(e) = res {
            log::error!("{}", errs::NET_COMPOSITION.msg(format!("Error descargando composición {label}: {e}")));
            log::warn!("{}", errs::NET_FALLBACK.msg(format!("Se usará lo que haya en SQLite para la composición {label}")));
        }
    }
}

/// Composición del índice por fecha, con los alias de tickers aplicados.
pub struct Constituents {
    aliases: BTreeMap<String, String>,
    dates: Vec<String>,
    lists: Vec<Vec<String>>,
    pub current: Vec<String>,
}

impl Constituents {
    fn alias(&self, t: &str) -> String {
        self.aliases.get(t).cloned().unwrap_or_else(|| t.to_string())
    }

    fn canon<'a>(&self, tickers: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        tickers.into_iter().map(|t| self.alias(t)).filter(|t| seen.insert(t.clone())).collect()
    }

    pub fn new(d: &Connection, aliases: &BTreeMap<String, String>) -> Result<Self> {
        let mut c = Constituents { aliases: aliases.clone(), dates: vec![], lists: vec![], current: vec![] };
        for r in repo::history(d)? {
            let list = if r.tickers.is_empty() { vec![] } else { c.canon(r.tickers.split(',')) };
            c.dates.push(r.date);
            c.lists.push(list);
        }
        let cur = repo::current(d)?;
        c.current = c.canon(cur.iter().map(String::as_str));
        c.apply_changes(d)?;
        let (first, last) = match (c.dates.first(), c.dates.last()) {
            (Some(f), Some(l)) => (f.as_str(), l.as_str()),
            _ => ("None", "None"),
        };
        log::debug!("Constituents: {} filas históricas ({first} a {last}), {} actuales", c.dates.len(), c.current.len());
        Ok(c)
    }

    /// Completa lo posterior al último día del CSV con las altas y bajas de la tabla de cambios de Wikipedia.
    fn apply_changes(&mut self, d: &Connection) -> Result<()> {
        let Some(csv_last) = self.dates.last().cloned() else { return Ok(()) };
        let changes = repo::changes_after(d, &csv_last)?;
        if changes.is_empty() {
            log::info!("Composición: el CSV llega a {csv_last} y no hay cambios posteriores en Wikipedia");
            return Ok(());
        }
        let mut members: BTreeSet<String> = self.lists.last().expect("lista").iter().cloned().collect();
        let mut by_date: BTreeMap<&str, Vec<(String, String)>> = BTreeMap::new();
        for ch in &changes {
            by_date.entry(&ch.date).or_default().push((self.alias(&ch.added), self.alias(&ch.removed)));
        }
        let aliased_empty = self.alias("");
        for (day, pairs) in by_date {
            for (added, removed) in pairs {
                if removed != aliased_empty && !removed.is_empty() {
                    if !members.remove(&removed) {
                        log::debug!("{day}: baja {removed} no estaba en la lista");
                    }
                }
                if added != aliased_empty && !added.is_empty() {
                    members.insert(added);
                }
            }
            self.dates.push(day.to_string());
            self.lists.push(members.iter().cloned().collect());
        }
        log::info!(
            "Composición: CSV hasta {csv_last} + {} cambios de Wikipedia hasta {} ({} tickers)",
            changes.len(),
            self.dates.last().expect("fecha"),
            members.len()
        );
        if !self.current.is_empty() {
            let cur: BTreeSet<&String> = self.current.iter().collect();
            let missing: Vec<&&String> = cur.iter().filter(|t| !members.contains(**t)).collect();
            let extra: Vec<&String> = members.iter().filter(|t| !cur.contains(t)).collect();
            log::info!("Verificación vs. lista actual de Wikipedia: faltan {}, sobran {}", missing.len(), extra.len());
            log::debug!("Faltan: {missing:?} | Sobran: {extra:?}");
        }
        Ok(())
    }

    /// Todos los tickers que pasaron por el índice entre `start` y `end` (inclusive), más los actuales.
    pub fn all_between(&self, start: &str, end: &str) -> Vec<String> {
        let mut set: BTreeSet<&str> = BTreeSet::new();
        if !self.dates.is_empty() {
            let i0 = self.dates.partition_point(|d| d.as_str() <= start).saturating_sub(1);
            let i1 = self.dates.partition_point(|d| d.as_str() <= end);
            for lst in &self.lists[i0..i1.max(i0)] {
                set.extend(lst.iter().map(String::as_str));
            }
        }
        set.extend(self.current.iter().map(String::as_str));
        set.into_iter().map(String::from).collect()
    }

    /// Para pruebas: arma la composición sin pasar por SQLite.
    #[cfg(test)]
    pub fn from_parts(dates: Vec<&str>, lists: Vec<Vec<&str>>, current: Vec<&str>) -> Self {
        Constituents {
            aliases: BTreeMap::new(),
            dates: dates.into_iter().map(String::from).collect(),
            lists: lists.into_iter().map(|l| l.into_iter().map(String::from).collect()).collect(),
            current: current.into_iter().map(String::from).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::testdb::mem;

    #[test]
    fn tickers_parse_and_dates_normalize() {
        assert_eq!(parse_tickers("['BRK.B', 'AAPL' ,]"), ["BRK-B", "AAPL"]);
        assert_eq!(parse_any_date("January 2, 2024").unwrap(), "2024-01-02");
        assert_eq!(parse_any_date("1/2/2024").unwrap(), "2024-01-02");
        assert_eq!(parse_any_date("2024-01-02 10:00:00").unwrap(), "2024-01-02");
        assert!(parse_any_date("n/a").is_none());
    }

    #[test]
    fn historical_csv_is_read() {
        let rows = parse_historical("date,tickers\n2024-01-02,\"AAPL,MSFT\"\n2024-01-03,\"AAPL,BRK.B\"\nbad,x\n").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].tickers, "AAPL,BRK-B");
        assert!(parse_historical("date,tickers\n").is_err());
    }

    #[test]
    fn current_and_changes_tables() {
        let cur = "<table><tr><th>Symbol</th></tr><tr><td>BRK.B</td></tr><tr><td>AAPL</td></tr></table>";
        assert_eq!(parse_current(cur).unwrap(), ["BRK-B", "AAPL"]);
        assert!(parse_current("<p>nada</p>").is_err());
        let ch = "<table><tr><th>Date</th><th>Added</th><th>x</th><th>Removed</th><th>y</th><th>Reason</th></tr>\
                  <tr><td>January 5, 2024</td><td>NEW</td><td>n</td><td>OLD.A</td><td>n</td><td>merger</td></tr>\
                  <tr><td>???</td><td>X</td><td>n</td><td></td><td>n</td><td></td></tr></table>";
        let (rows, bad) = parse_changes(ch).unwrap();
        assert_eq!((rows.len(), bad), (1, 1));
        assert_eq!(rows[0].removed.as_deref(), Some("OLD-A"));
        assert!(parse_changes("<table></table>").unwrap_err().to_string().contains("TOP-NET-004"));
    }

    #[test]
    fn changes_extend_the_csv_list() {
        let mut d = mem();
        repo::replace_history(&mut d, &[HistoryRow { date: "2024-01-02".into(), tickers: "A,B".into() }]).unwrap();
        repo::replace_current(&mut d, &["A".into(), "C".into()]).unwrap();
        let ch = IndexChange { date: "2024-02-01".into(), added: Some("C".into()), removed: Some("B".into()), reason: None };
        repo::replace_changes(&mut d, &[ch]).unwrap();
        let c = Constituents::new(&d, &BTreeMap::new()).unwrap();
        assert_eq!(c.lists.last().unwrap(), &["A", "C"]);
        assert_eq!(c.all_between("2024-01-01", "2024-01-31"), ["A", "B", "C"]);
    }

    #[test]
    fn all_between_uses_the_list_in_force_at_start() {
        let c = Constituents::from_parts(vec!["2020-01-01", "2021-01-01", "2022-01-01"], vec![vec!["A"], vec!["B"], vec!["C"]], vec![]);
        assert_eq!(c.all_between("2020-06-01", "2021-06-01"), ["A", "B"]);
        assert_eq!(c.all_between("2021-01-01", "2021-12-31"), ["B"]);
        assert_eq!(c.all_between("2019-01-01", "2019-12-31"), Vec::<String>::new());
    }

    #[test]
    fn aliases_unify_symbols() {
        let mut d = mem();
        repo::replace_history(&mut d, &[HistoryRow { date: "2024-01-02".into(), tickers: "BK,BNY".into() }]).unwrap();
        let al = BTreeMap::from([("BK".to_string(), "BNY".to_string())]);
        let c = Constituents::new(&d, &al).unwrap();
        assert_eq!(c.lists[0], ["BNY"]);
    }
}
