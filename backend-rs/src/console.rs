// Salida por terminal propia de topwx: el resumen del Top actual y el de cada etapa del Panel.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use crate::{logx, market, numfmt};

const BANNER_WIDTH: usize = 70;

#[allow(clippy::too_many_arguments)]
pub fn actual(
    top_n: usize,
    months: i64,
    min_cap_b: f64,
    as_of: &str,
    window_start: &str,
    window_rows: usize,
    headers: &[String],
    rows: &[Vec<String>],
    weight: f64,
    notes: &[String],
    alternates: &[Vec<String>],
) {
    logx::banner(&format!("TOP {top_n} S&P 500{} - últimos {months} meses", market::title(min_cap_b)), BANNER_WIDTH);
    logx::out(&format!("Datos al cierre del {as_of} (ventana {window_start} a {as_of}, {window_rows} ruedas)"));
    if min_cap_b != 0.0 {
        logx::out(&format!("Universo: {} (cap. aprox. >= US$ {} B)", market::label(min_cap_b), numfmt::g(min_cap_b)));
    }
    logx::out("");
    logx::table(headers, rows, 1);
    logx::out(&format!("→ Ponderación igual: {weight:.1}% cada una. Se rebalancea cada {months} meses."));
    for n in notes {
        logx::out(n);
    }
    if !alternates.is_empty() {
        logx::out("Suplentes (puestos siguientes, como reemplazo posible de alguna acción del top):");
        logx::table(headers, alternates, 1);
    }
}

/// Resumen de una etapa: título en recuadro, tabla con lo generado (cantidad, concepto y archivo) y el resto como notas sangradas.
pub fn etapa(title: &str, detalle: &[String]) {
    const ARROW: &str = " → ";
    const NOTE_TAG: &str = "  · ";
    logx::banner(title, BANNER_WIDTH);
    let (mut rows, mut notes): (Vec<Vec<String>>, Vec<&String>) = (vec![], vec![]);
    for d in detalle {
        let Some((left, file)) = d.split_once(ARROW) else {
            notes.push(d);
            continue;
        };
        let (qty, concept) = match left.split_once(' ') {
            Some((q, rest)) if !q.is_empty() && q.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') => (q, rest),
            _ => ("", left),
        };
        rows.push(vec![qty.to_string(), concept.to_string(), file.to_string()]);
    }
    if !rows.is_empty() {
        let w = rows.iter().map(|r| r[0].chars().count()).chain(["Cantidad".len()]).max().unwrap_or(8);
        for r in &mut rows {
            r[0] = format!("{:>w$}", r[0]);
        }
        logx::table(&[format!("{:>w$}", "Cantidad"), "Concepto".into(), "Archivo".into()], &rows, 3);
    }
    for n in notes {
        logx::out(&format!("{NOTE_TAG}{n}"));
    }
}
