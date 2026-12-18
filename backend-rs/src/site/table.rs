// Piezas comunes de las tablas que arma el backend y que table.js hace interactivas: encabezados, filas, celdas, opciones de selector y
// los valores crudos (data-v) con que se ordena.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

/// Encabezado de tabla ordenable (lo lee table.js). `dir` es el sentido del primer clic e `initial` el orden con que vienen las filas.
#[derive(Debug, Clone, Default)]
pub struct Tcol {
    pub label: String,
    pub num: bool,
    pub dir: &'static str,
    pub initial: &'static str,
    pub views: String,
    pub help: String,
}

impl Tcol {
    pub fn new(label: &str, num: bool, dir: &'static str) -> Tcol {
        Tcol { label: label.into(), num, dir, ..Default::default() }
    }

    pub fn initial(mut self, initial: &'static str) -> Tcol {
        self.initial = initial;
        self
    }

    pub fn help(mut self, help: &str) -> Tcol {
        self.help = help.into();
        self
    }
}

/// Completa el estado inicial de los encabezados: el que tiene `initial` queda marcado como el orden actual.
pub fn cols_json(cols: &[Tcol]) -> Value {
    Value::Array(
        cols.iter()
            .map(|c| {
                let (aria, arrow) = match c.initial {
                    "asc" => ("ascending", " ▲"),
                    "desc" => ("descending", " ▼"),
                    _ => ("none", ""),
                };
                json!({"Label": c.label, "Num": c.num, "Dir": c.dir, "Initial": c.initial, "AriaSort": aria, "Views": c.views, "Help": c.help, "Arrow": arrow})
            })
            .collect(),
    )
}

/// Celda de tabla. `v` es el valor crudo para ordenar; `ext` marca un enlace externo; `dot` es un punto de color (nivel del evaluador),
/// `pill_level` un distintivo y `html` contenido ya escapado.
#[derive(Debug, Clone, Default)]
pub struct Cell {
    pub class: String,
    pub text: String,
    pub title: String,
    pub href: String,
    pub v: String,
    pub ext: bool,
    pub strong: bool,
    pub dot: String,
    pub pill_level: String,
    pub views: String,
    pub html: String,
}

impl Cell {
    pub fn text(t: impl Into<String>) -> Cell {
        Cell { text: t.into(), ..Default::default() }
    }

    pub fn class(c: impl Into<String>, t: impl Into<String>) -> Cell {
        Cell { class: c.into(), text: t.into(), ..Default::default() }
    }

    pub fn json(&self) -> Value {
        json!({"Class": self.class, "Text": self.text, "Title": self.title, "Href": self.href, "V": self.v, "Ext": self.ext, "Strong": self.strong,
            "Dot": self.dot, "PillLevel": self.pill_level, "Views": self.views, "HTML": self.html})
    }

    /// Celda del JSON de filas: las claves cortas las lee table.js y las vacías se omiten.
    fn lazy(&self) -> Value {
        let mut m = Map::new();
        let mut put = |k: &str, v: &str| {
            if !v.is_empty() {
                m.insert(k.into(), Value::String(v.into()));
            }
        };
        put("c", &self.class);
        m.insert("t".into(), Value::String(self.text.clone()));
        let mut put = |k: &str, v: Value| {
            m.insert(k.into(), v);
        };
        for (k, v) in [("i", &self.title), ("h", &self.href), ("v", &self.v)] {
            if !v.is_empty() {
                put(k, Value::String(v.clone()));
            }
        }
        if self.ext {
            put("x", Value::Bool(true));
        }
        if self.strong {
            put("s", Value::Bool(true));
        }
        for (k, v) in [("d", &self.dot), ("p", &self.pill_level), ("w", &self.views), ("m", &self.html)] {
            if !v.is_empty() {
                put(k, Value::String(v.clone()));
            }
        }
        Value::Object(m)
    }
}

/// Fila de tabla: sus atributos data-f-* y sus celdas. `attrs` es `None` cuando la fila no los lleva.
#[derive(Debug, Clone, Default)]
pub struct Row {
    pub class: String,
    pub href: String,
    pub search: String,
    pub attrs: Option<BTreeMap<String, String>>,
    pub cells: Vec<Cell>,
}

impl Row {
    pub fn json(&self) -> Value {
        let attrs = self.attrs.as_ref().map_or(Value::Null, |a| Value::Object(a.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect()));
        let cells = if self.cells.is_empty() { Value::Null } else { Value::Array(self.cells.iter().map(Cell::json).collect()) };
        json!({"Class": self.class, "Href": self.href, "Search": self.search, "Attrs": attrs, "Cells": cells})
    }

    fn lazy(&self) -> Value {
        let mut m = Map::new();
        if !self.class.is_empty() {
            m.insert("c".into(), self.class.clone().into());
        }
        if !self.href.is_empty() {
            m.insert("h".into(), self.href.clone().into());
        }
        if !self.search.is_empty() {
            m.insert("q".into(), self.search.clone().into());
        }
        if let Some(a) = self.attrs.as_ref().filter(|a| !a.is_empty()) {
            m.insert("a".into(), Value::Object(a.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect()));
        }
        m.insert("k".into(), Value::Array(self.cells.iter().map(Cell::lazy).collect()));
        Value::Object(m)
    }
}

/// Cuerpo de public/tablas/<nombre>.json: las filas que table.js baja y pinta por páginas.
pub fn lazy_rows(rows: &[Row]) -> Value {
    json!({"rows": rows.iter().map(Row::lazy).collect::<Vec<_>>()})
}

/// Lista de filas o `null` si no hay ninguna (un slice nulo de Go).
pub fn rows_json(rows: &[Row]) -> Value {
    nv(rows.iter().map(Row::json).collect())
}

/// `null` si la lista está vacía.
pub fn nv(v: Vec<Value>) -> Value {
    if v.is_empty() {
        Value::Null
    } else {
        Value::Array(v)
    }
}

pub fn strings(v: &[String]) -> Value {
    nv(v.iter().map(|s| Value::String(s.clone())).collect())
}

/// Opción de `<select>`.
pub fn option(value: &str, label: &str, selected: bool) -> Value {
    json!({"Value": value, "Label": label, "Selected": selected})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lazy_cells_skip_empty_fields() {
        let c = Cell { class: "r".into(), text: "1".into(), v: "1".into(), strong: true, ..Default::default() };
        assert_eq!(c.lazy().to_string(), r#"{"c":"r","t":"1","v":"1","s":true}"#);
        assert_eq!(Cell::default().lazy().to_string(), r#"{"t":""}"#);
    }

    #[test]
    fn rows_keep_nulls_for_empty_slices() {
        let r = Row { search: "x".into(), ..Default::default() };
        assert_eq!(r.json().to_string(), r#"{"Class":"","Href":"","Search":"x","Attrs":null,"Cells":null}"#);
        assert_eq!(r.lazy().to_string(), r#"{"q":"x","k":[]}"#);
        assert_eq!(rows_json(&[]), Value::Null);
    }

    #[test]
    fn headers_mark_the_initial_order() {
        let cols = cols_json(&[Tcol::new("#", false, "asc").initial("asc"), Tcol::new("x", true, "desc")]);
        assert_eq!(cols[0]["AriaSort"], "ascending");
        assert_eq!(cols[0]["Arrow"], " ▲");
        assert_eq!(cols[1]["AriaSort"], "none");
    }
}
