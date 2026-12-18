// Carteras guardadas en SQLite: de ahí salen los cambios contra la cartera anterior y el seguimiento.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::BTreeMap;

use anyhow::Result;
use rusqlite::{params, Connection};

use super::{Payload, Previa};
use crate::db;

/// Reemplaza cada cartera de la fecha de la señal (una nueva corrida del mismo mes sustituye a la anterior).
pub fn guardar(d: &mut Connection, run_at: &str, p: &Payload) -> Result<()> {
    db::tx(d, |tx| {
        for c in &p.carteras {
            tx.execute("DELETE FROM momentum_picks WHERE as_of = ? AND portfolio = ?", params![p.fecha_senal, c.acciones as i64])?;
            let mut st = tx.prepare("INSERT INTO momentum_picks (run_at, as_of, portfolio, rank, ticker, sector, signal, weight, price) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")?;
            for x in &c.posiciones {
                st.execute(params![run_at, p.fecha_senal, c.acciones as i64, x.rango as i64, x.ticker, x.sector, x.senal, x.peso, x.precio])?;
            }
        }
        Ok(())
    })
}

/// Las carteras guardadas de cada tamaño, de la más antigua a la más reciente, con los tickers como los pide Yahoo.
pub fn previas(d: &Connection) -> Result<BTreeMap<i64, Vec<Previa>>> {
    let mut st = d.prepare("SELECT portfolio, as_of, ticker, weight FROM momentum_picks ORDER BY portfolio, as_of, rank")?;
    let filas = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, f64>(3)?)))?;
    let mut out: BTreeMap<i64, Vec<Previa>> = BTreeMap::new();
    for f in filas {
        let (cartera, fecha, ticker, peso) = f?;
        let ticker = crate::panel::simbolo_yahoo(&ticker);
        let lista = out.entry(cartera).or_default();
        match lista.last_mut() {
            Some(l) if l.fecha == fecha => l.pesos.push((ticker, peso)),
            _ => lista.push(Previa { fecha, pesos: vec![(ticker, peso)] }),
        }
    }
    Ok(out)
}
