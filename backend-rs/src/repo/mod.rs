// Acceso a SQLite: un archivo por agregado. Todo el SQL del proyecto vive aquí (y el esquema en db).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

mod cache;
mod constituents;
mod payload;
mod picks;
mod prices;

pub use cache::*;
pub use constituents::*;
pub use payload::*;
pub use picks::*;
pub use prices::*;

use rusqlite::types::Value;

/// NaN se guarda como NULL.
pub(crate) fn nullable(v: f64) -> Value {
    if v.is_nan() {
        Value::Null
    } else {
        Value::Real(v)
    }
}

#[cfg(test)]
pub(crate) mod testdb {
    use rusqlite::Connection;

    pub fn mem() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        crate::db::migrate(&c).unwrap();
        c
    }
}
