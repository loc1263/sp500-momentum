// Salida por terminal propia de topwx: el resumen del momentum y el de cada etapa del Panel.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use crate::momentum::Payload;
use crate::{logx, numfmt};

const BANNER_WIDTH: usize = 70;
/// Filas de la cartera que se imprimen por consola.
const TABLA_MAX: usize = 25;

pub fn momentum(p: &Payload) {
    for c in &p.carteras {
        logx::banner(&format!("MOMENTUM RESIDUAL S&P 500 - {} acciones", c.acciones), BANNER_WIDTH);
        logx::out(&format!(
            "Señal al cierre del {} (operación al cierre del {}); {} de {} acciones con señal",
            p.fecha_senal, p.fecha_operacion, p.universo.con_senal, p.universo.indice
        ));
        logx::out("");
        let headers: Vec<String> = ["#", "Ticker", "Sector", "Señal residual", "Señal/riesgo", "Retorno 12-2", "Vol. anual", "Peso"].iter().map(|s| s.to_string()).collect();
        let rows: Vec<Vec<String>> = c
            .posiciones
            .iter()
            .take(TABLA_MAX)
            .map(|x| {
                vec![
                    x.rango.to_string(),
                    x.ticker.clone(),
                    x.sector.clone(),
                    format!("{}%", numfmt::signed(x.senal * 100.0, 1)),
                    format!("{:.2}", x.ajustada),
                    format!("{}%", numfmt::signed(x.bruto * 100.0, 1)),
                    format!("{:.1}%", x.vol_anual * 100.0),
                    format!("{:.2}%", x.peso * 100.0),
                ]
            })
            .collect();
        logx::table(&headers, &rows, 3);
        if c.posiciones.len() > TABLA_MAX {
            logx::out(&format!("... y {} más (todas en el JSON).", c.posiciones.len() - TABLA_MAX));
        }
        if c.caja > 0.0005 {
            logx::out(&format!("Caja: {:.1}% (los topes por acción y sector no permiten invertir todo).", c.caja * 100.0));
        }
        match &c.cambios {
            Some(x) => logx::out(&format!("Cambios vs. {}: entran {}, salen {}, se mantienen {}.", c.previa.as_deref().unwrap_or("-"), x.entran.len(), x.salen.len(), x.mantienen.len())),
            None => logx::out("Cambios: primera cartera guardada, sin una anterior para comparar."),
        }
    }
    logx::out(&format!("Próxima señal: cierre del {}.", p.proxima_senal));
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
