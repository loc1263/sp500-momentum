// Salida por terminal propia de topwx: el resumen del momentum y el de cada etapa del Panel.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use crate::momentum::diaria::{Cambio, Diaria};
use crate::momentum::Payload;
use crate::{logx, numfmt};

/// Filas de la cartera que se imprimen por consola.
const TABLA_MAX: usize = 25;
/// Ancho máximo de línea del resumen del momentum (estilo listado de COBOL).
const ANCHO: usize = 80;

/// Mayúsculas y sin tildes, como un listado de COBOL.
fn cobol(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' | 'Á' => 'A',
            'é' | 'É' => 'E',
            'í' | 'Í' => 'I',
            'ó' | 'Ó' => 'O',
            'ú' | 'Ú' | 'ü' | 'Ü' => 'U',
            'ñ' | 'Ñ' => 'N',
            c => c.to_ascii_uppercase(),
        })
        .collect()
}

fn recortar(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn banner(texto: &str) -> Vec<String> {
    let borde = "*".repeat(ANCHO);
    vec![borde.clone(), recortar(&format!("* {}", cobol(texto)), ANCHO), borde]
}

/// Columnas de ancho fijo: `(encabezado, ancho, a la derecha)`; el texto largo se recorta y la línea nunca pasa de `ANCHO`.
fn columnas(cols: &[(&str, usize, bool)], filas: &[Vec<String>]) -> Vec<String> {
    let linea = |celdas: Vec<String>| {
        let partes: Vec<String> = cols
            .iter()
            .zip(celdas)
            .map(|((_, w, der), c)| {
                let c = recortar(&cobol(&c), *w);
                if *der { format!("{c:>w$}", w = *w) } else { format!("{c:<w$}", w = *w) }
            })
            .collect();
        recortar(partes.join(" ").trim_end(), ANCHO)
    };
    let mut out = vec![linea(cols.iter().map(|c| c.0.to_string()).collect())];
    out.push(cols.iter().map(|c| "-".repeat(c.1)).collect::<Vec<_>>().join(" "));
    out.extend(filas.iter().map(|f| linea(f.clone())));
    out
}

fn pct(x: f64) -> String {
    format!("{}%", numfmt::signed(x * 100.0, 1))
}

fn lista(v: &[String]) -> String {
    if v.is_empty() { "-".to_string() } else { v.join(", ") }
}

/// Texto largo en líneas de a lo sumo `ANCHO` columnas, con `sangria` espacios a la izquierda.
fn parrafo(texto: &str, sangria: usize) -> Vec<String> {
    let (mut out, mut actual) = (Vec::new(), " ".repeat(sangria));
    for palabra in cobol(texto).split_whitespace() {
        if actual.trim().len() > 0 && actual.chars().count() + 1 + palabra.chars().count() > ANCHO {
            out.push(std::mem::replace(&mut actual, " ".repeat(sangria)));
        }
        if actual.trim().len() > 0 {
            actual.push(' ');
        }
        actual.push_str(palabra);
    }
    if actual.trim().len() > 0 {
        out.push(actual);
    }
    out
}

/// El resumen del momentum como lo imprime la consola: líneas de a lo sumo 80 columnas, en mayúsculas y columnas fijas.
pub fn momentum_lines(p: &Payload, cambios: &[(String, Cambio)]) -> Vec<String> {
    let mut out = Vec::new();
    for c in &p.carteras {
        out.push(String::new());
        out.extend(banner(&format!("MOMENTUM RESIDUAL S&P 500 - CARTERA DE {} ACCIONES", c.acciones)));
        out.push(cobol(&format!("SEÑAL AL CIERRE: {}   OPERACION: {}", p.fecha_senal, p.fecha_operacion)));
        out.push(cobol(&format!("ACCIONES CON SEÑAL: {} DE {}", p.universo.con_senal, p.universo.indice)));
        out.push(String::new());
        let cols = [("#", 2, true), ("TICKER", 6, false), ("SECTOR", 14, false), ("SEÑAL", 8, true), ("S/RIESGO", 8, true), ("RET12-2", 8, true), ("VOL", 6, true), ("PESO", 6, true)];
        let filas: Vec<Vec<String>> = c
            .posiciones
            .iter()
            .take(TABLA_MAX)
            .map(|x| vec![x.rango.to_string(), x.ticker.clone(), x.sector.clone(), pct(x.senal), format!("{:.2}", x.ajustada), pct(x.bruto), format!("{:.1}%", x.vol_anual * 100.0), format!("{:.2}%", x.peso * 100.0)])
            .collect();
        out.extend(columnas(&cols, &filas));
        if c.posiciones.len() > TABLA_MAX {
            out.push(format!("... Y {} MAS (TODAS EN EL JSON)", c.posiciones.len() - TABLA_MAX));
        }
        if c.caja > 0.0005 {
            out.extend(parrafo(&format!("CAJA: {:.1}% (LOS TOPES NO PERMITEN INVERTIR TODO)", c.caja * 100.0), 0));
        }
        out.push(match &c.cambios {
            Some(x) => recortar(&cobol(&format!("CAMBIOS VS {}: ENTRAN {}, SALEN {}, SE MANTIENEN {}", c.previa.as_deref().unwrap_or("-"), x.entran.len(), x.salen.len(), x.mantienen.len())), ANCHO),
            None => "CAMBIOS: PRIMERA CARTERA GUARDADA, SIN ANTERIOR PARA COMPARAR".to_string(),
        });
    }
    if let Some(d) = &p.diaria {
        out.extend(seguimiento_lines(d, cambios));
    }
    out.push(String::new());
    out.push(cobol(&format!("PROXIMA SEÑAL: CIERRE DEL {}", p.proxima_senal)));
    out
}

pub fn momentum(p: &Payload, cambios: &[(String, Cambio)]) {
    for l in momentum_lines(p, cambios) {
        logx::out(&l);
    }
}

/// Carteras seguidas: una línea por cartera, lo que cambió hoy y el detalle de la más reciente.
fn seguimiento_lines(d: &Diaria, cambios: &[(String, Cambio)]) -> Vec<String> {
    let mut out = vec![String::new()];
    out.extend(banner(&format!("SEGUIMIENTO DE CARTERAS DE {} ACCIONES", d.acciones)));
    out.push(format!("CARTERAS SEGUIDAS: {}   ULTIMO DATO: {}", d.carteras.len(), d.ultima));
    out.push(String::new());
    let cols = [("CARTERA", 10, false), ("DIAS", 4, true), ("REND", 8, true), ("SPY", 8, true), ("DIF", 8, true), ("REVISION", 10, false)];
    let filas: Vec<Vec<String>> = d
        .carteras
        .iter()
        .map(|c| vec![c.id.clone(), c.dias.to_string(), pct(c.rendimiento), pct(c.rendimiento_spy), pct(c.rendimiento - c.rendimiento_spy), c.proxima_revision.clone()])
        .collect();
    out.extend(columnas(&cols, &filas));
    let mut hubo = false;
    for (id, c) in cambios {
        let texto = if c.primera {
            format!("CARTERA NUEVA {id}: {}", lista(&c.entran))
        } else if c.entran.is_empty() && c.salen_stop.is_empty() && c.salen_revision.is_empty() {
            if c.revisada { format!("{id}: REVISION, NO SALE NINGUNA") } else { continue }
        } else {
            format!("{id}: ENTRAN {}; SALEN STOP {}; SALEN REVISION {}", lista(&c.entran), lista(&c.salen_stop), lista(&c.salen_revision))
        };
        if !hubo {
            out.push(String::new());
            hubo = true;
        }
        out.extend(parrafo(&texto, 0));
    }
    if !hubo {
        out.push(String::new());
        out.push("SIN CAMBIOS HOY".to_string());
    }
    if let Some(c) = d.carteras.first() {
        out.push(String::new());
        out.extend(parrafo(&format!("DETALLE CARTERA {} (PARTIO CON: {})", c.id, c.apertura.join(", ")), 0));
        out.push(String::new());
        let cols = [("TICKER", 6, false), ("ENTRADA", 10, false), ("DIAS", 4, true), ("REND", 8, true), ("VS MEDIA", 8, true), ("PESO", 6, true)];
        let filas: Vec<Vec<String>> = c
            .abiertas
            .iter()
            .map(|x| vec![x.ticker.clone(), x.entrada.clone(), x.dias.to_string(), pct(x.rendimiento), x.dist_sma.map_or("-".to_string(), pct), format!("{:.1}%", x.peso * 100.0)])
            .collect();
        out.extend(columnas(&cols, &filas));
        if c.caja > 0.0005 {
            out.push(format!("CAJA: {:.1}% (RANURAS SIN ACCION CANDIDATA)", c.caja * 100.0));
        }
    }
    out
}

/// Resumen de una etapa: título en recuadro, tabla con lo generado (cantidad, concepto y archivo) y el resto como notas sangradas.
pub fn etapa(title: &str, detalle: &[String]) {
    const ARROW: &str = " → ";
    const NOTE_TAG: &str = "  · ";
    logx::title(title);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::momentum::diaria::{Abierta, Diaria, VistaCartera};
    use crate::momentum::{Cartera, Parametros, Posicion, Universo};

    fn payload() -> Payload {
        let pos = |i: usize| Posicion {
            rango: i,
            ticker: format!("T{i}"),
            nombre: "Empresa".into(),
            sector: "Consumer Discretionary".into(),
            senal: 1.352,
            ajustada: 3.78,
            bruto: -0.1,
            vol_anual: 0.909,
            peso: 0.0523,
            precio: 10.0,
        };
        Payload {
            generado: "x".into(),
            fecha_senal: "2026-11-30".into(),
            fecha_operacion: "2026-12-01".into(),
            proxima_senal: "2026-12-31".into(),
            parametros: Parametros { formacion: 12, salto: 1, regresion: 36, ajustada_por_riesgo: true, vol_dias: 60 },
            universo: Universo { indice: 503, con_precios: 500, con_senal: 495 },
            carteras: vec![Cartera { acciones: 10, tope_accion: 0.15, tope_sector: 0.3, cupo_sector: 3, previa: None, cambios: None, posiciones: (1..=30).map(pos).collect(), sectores: vec![], caja: 0.12, seguimiento: vec![] }],
            diaria: Some(Diaria {
                acciones: 10,
                revision_dias: 30,
                stop_loss: 0.2,
                sma_dias: 200,
                ultima: "2026-12-18".into(),
                carteras: vec![VistaCartera {
                    id: "2026-12-18".into(),
                    inicio: "2026-12-18".into(),
                    ultima: "2026-12-18".into(),
                    proxima_revision: "2027-01-17".into(),
                    dias: 0,
                    rendimiento: 0.0,
                    rendimiento_spy: 0.0,
                    caja: 0.0,
                    apertura: (1..=10).map(|i| format!("TICKER{i}")).collect(),
                    abiertas: vec![Abierta { ticker: "HPE".into(), nombre: "HPE".into(), sector: "IT".into(), entrada: "2026-12-18".into(), dias: 0, precio_entrada: 1.0, precio: 1.0, rendimiento: 0.0, dist_sma: Some(0.083), peso: 0.1 }],
                    cerradas: vec![],
                    curva: vec![],
                }],
            }),
        }
    }

    #[test]
    fn the_momentum_summary_is_uppercase_ascii_and_never_wider_than_80_columns() {
        let cambio = Cambio { primera: true, entran: (1..=10).map(|i| format!("TICKER{i}")).collect(), ..Default::default() };
        let l = momentum_lines(&payload(), &[("2026-12-18".to_string(), cambio)]);
        assert!(l.iter().all(|x| x.chars().count() <= 80), "{:?}", l.iter().find(|x| x.chars().count() > 80));
        assert!(l.iter().all(|x| x.is_ascii() && *x == x.to_uppercase() || x.starts_with("...")), "{l:?}");
        assert!(l.contains(&"*".repeat(80)));
        assert!(l.iter().any(|x| x.starts_with("# TICKER SECTOR") || x.starts_with(" #")), "{l:?}");
        assert!(l.iter().any(|x| x.contains("CARTERA NUEVA 2026-12-18: TICKER1, TICKER2")));
    }

    #[test]
    fn columns_are_fixed_width_and_long_text_is_cut() {
        let l = columnas(&[("A", 3, false), ("B", 4, true)], &[vec!["abcdef".into(), "1".into()]]);
        assert_eq!(l, vec!["A      B".to_string(), "--- ----".to_string(), "ABC    1".to_string()]);
    }
}
