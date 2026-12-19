// Página «Momentum» (Home): la cartera de momentum residual de hoy, qué entra y sale respecto de la anterior, el peso por sector y el
// seguimiento de las carteras pasadas.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use anyhow::Result;
use serde_json::{json, Value};

use super::fmt::{dec, fnum, num_class, pct_frac, share, ticker_url, usd};
use super::table::{rows_json, Cell, Row};
use super::Builder;
use crate::momentum::diaria::{Abierta, Cerrada, Diaria, Motivo, VistaCartera};
use crate::momentum::{Cartera, Payload, Posicion, Seguimiento};

fn list(tickers: &[String]) -> String {
    if tickers.is_empty() {
        "-".into()
    } else {
        tickers.join(", ")
    }
}

/// Celda numérica con su valor crudo, que usa el orden de la tabla y el CSV.
fn num(class: String, text: String, v: f64) -> Cell {
    Cell { v: fnum(v), ..Cell::class(class, text) }
}

fn pos_row(p: &Posicion) -> Row {
    Row {
        cells: vec![
            Cell { v: p.rango.to_string(), ..Cell::text(p.rango.to_string()) },
            Cell { text: p.ticker.clone(), href: ticker_url("acciones", &p.ticker), ext: true, ..Default::default() },
            Cell::text(p.nombre.clone()),
            Cell::text(p.sector.clone()),
            num(num_class(Some(p.senal)), pct_frac(Some(p.senal), 1), p.senal),
            num(num_class(Some(p.ajustada)), dec(Some(p.ajustada), 2), p.ajustada),
            num(num_class(Some(p.bruto)), pct_frac(Some(p.bruto), 1), p.bruto),
            num("r".into(), share(p.vol_anual, 1), p.vol_anual),
            num("r".into(), share(p.peso, 2), p.peso),
            num("r".into(), usd(Some(p.precio)), p.precio),
        ],
        ..Default::default()
    }
}

fn seg_row(s: &Seguimiento) -> Row {
    let dif = s.rendimiento - s.rendimiento_spy;
    Row {
        cells: vec![
            Cell::text(s.fecha_senal.clone()),
            Cell::text(s.entrada.clone()),
            Cell::text(s.hasta.clone()),
            Cell::class("r", s.dias.to_string()),
            Cell::text(if s.cerrada { "cerrada" } else { "en curso" }),
            Cell::class("r", s.acciones.to_string()),
            Cell::class(num_class(Some(s.rendimiento)), pct_frac(Some(s.rendimiento), 1)),
            Cell::class(num_class(Some(s.rendimiento_spy)), pct_frac(Some(s.rendimiento_spy), 1)),
            Cell::class(num_class(Some(dif)), pct_frac(Some(dif), 1)),
        ],
        ..Default::default()
    }
}

fn abierta_row(a: &Abierta) -> Row {
    Row {
        cells: vec![
            Cell { text: a.ticker.clone(), href: ticker_url("acciones", &a.ticker), ext: true, ..Default::default() },
            Cell::text(a.nombre.clone()),
            Cell::text(a.sector.clone()),
            Cell::text(a.entrada.clone()),
            num("r".into(), a.dias.to_string(), a.dias as f64),
            num("r".into(), usd(Some(a.precio_entrada)), a.precio_entrada),
            num("r".into(), usd(Some(a.precio)), a.precio),
            num(num_class(Some(a.rendimiento)), pct_frac(Some(a.rendimiento), 1), a.rendimiento),
            match a.dist_sma {
                Some(d) => num(num_class(Some(d)), pct_frac(Some(d), 1), d),
                None => Cell::class("r", "-"),
            },
            num("r".into(), share(a.peso, 1), a.peso),
        ],
        ..Default::default()
    }
}

fn cerrada_row(c: &Cerrada, stop: f64) -> Row {
    let motivo = match c.motivo {
        Motivo::Stop => format!("Stop de -{}", share(stop, 0)),
        Motivo::Revision => "Revisión".to_string(),
    };
    Row {
        cells: vec![
            Cell { text: c.ticker.clone(), href: ticker_url("acciones", &c.ticker), ext: true, ..Default::default() },
            Cell::text(c.nombre.clone()),
            Cell::text(c.sector.clone()),
            Cell::text(c.entrada.clone()),
            Cell::text(c.salida.clone()),
            num("r".into(), c.dias.to_string(), c.dias as f64),
            num("r".into(), usd(Some(c.precio_entrada)), c.precio_entrada),
            num("r".into(), usd(Some(c.precio_salida)), c.precio_salida),
            num(num_class(Some(c.rendimiento)), pct_frac(Some(c.rendimiento), 1), c.rendimiento),
            Cell::text(motivo),
        ],
        ..Default::default()
    }
}

fn resumen_row(c: &VistaCartera) -> Row {
    let dif = c.rendimiento - c.rendimiento_spy;
    Row {
        cells: vec![
            Cell::text(c.id.clone()),
            num("r".into(), c.dias.to_string(), c.dias as f64),
            Cell::text(c.apertura.join(", ")),
            num("r".into(), c.abiertas.len().to_string(), c.abiertas.len() as f64),
            num("r".into(), c.cerradas.len().to_string(), c.cerradas.len() as f64),
            num(num_class(Some(c.rendimiento)), pct_frac(Some(c.rendimiento), 1), c.rendimiento),
            num(num_class(Some(c.rendimiento_spy)), pct_frac(Some(c.rendimiento_spy), 1), c.rendimiento_spy),
            num(num_class(Some(dif)), pct_frac(Some(dif), 1), dif),
            Cell::text(c.proxima_revision.clone()),
        ],
        ..Default::default()
    }
}

/// Una cartera seguida: resumen contra el SPY, qué tenía al partir, posiciones abiertas y cerradas y la curva en base 100.
fn cartera_seguida_view(c: &VistaCartera, stop: f64) -> Value {
    let dif = c.rendimiento - c.rendimiento_spy;
    let abiertas: Vec<Row> = c.abiertas.iter().map(abierta_row).collect();
    let cerradas: Vec<Row> = c.cerradas.iter().map(|x| cerrada_row(x, stop)).collect();
    json!({
        "Key": c.id, "Start": c.inicio, "Last": c.ultima, "Next": c.proxima_revision, "Days": c.dias,
        "Initial": c.apertura.join(", "),
        "Now": c.abiertas.iter().map(|a| a.ticker.clone()).collect::<Vec<_>>().join(", "),
        "Return": pct_frac(Some(c.rendimiento), 1), "ReturnClass": num_class(Some(c.rendimiento)),
        "Spy": pct_frac(Some(c.rendimiento_spy), 1), "SpyClass": num_class(Some(c.rendimiento_spy)),
        "Diff": pct_frac(Some(dif), 1), "DiffClass": num_class(Some(dif)),
        "Cash": if c.caja > 0.0005 { share(c.caja, 1) } else { String::new() },
        "Open": rows_json(&abiertas), "Closed": rows_json(&cerradas),
        "Curve": {
            "Dates": c.curva.iter().map(|p| p.fecha.clone()).collect::<Vec<_>>(),
            "Portfolio": c.curva.iter().map(|p| (p.cartera * 100.0).round() / 100.0).collect::<Vec<_>>(),
            "Spy": c.curva.iter().map(|p| (p.spy * 100.0).round() / 100.0).collect::<Vec<_>>(),
        },
    })
}

/// Las carteras seguidas, la más reciente primero: una tabla resumen y el detalle de cada una.
fn diaria_view(d: &Diaria) -> Value {
    let resumen: Vec<Row> = d.carteras.iter().map(resumen_row).collect();
    json!({
        "Count": d.acciones, "Last": d.ultima, "ReviewDays": d.revision_dias, "StopLoss": share(d.stop_loss, 0), "SmaDays": d.sma_dias,
        "Summary": rows_json(&resumen),
        "Carteras": d.carteras.iter().map(|c| cartera_seguida_view(c, d.stop_loss)).collect::<Vec<_>>(),
    })
}

/// Los datos de una cartera: lo propio de su tamaño y sus topes.
fn view(c: &Cartera) -> Value {
    let changes = c.cambios.as_ref().map_or(Value::Null, |x| {
        json!({"Previous": c.previa.clone().unwrap_or_default(), "None": x.entran.is_empty() && x.salen.is_empty(),
            "Entered": list(&x.entran), "Exited": list(&x.salen), "Kept": list(&x.mantienen)})
    });
    let posiciones: Vec<Row> = c.posiciones.iter().map(pos_row).collect();
    let sectores: Vec<Row> = c
        .sectores
        .iter()
        .map(|s| Row { cells: vec![Cell::text(s.sector.clone()), Cell::class("r", s.acciones.to_string()), Cell::class("r", share(s.peso, 1))], ..Default::default() })
        .collect();
    let seguimiento: Vec<Row> = c.seguimiento.iter().map(seg_row).collect();
    json!({
        "Key": c.acciones.to_string(), "PickCount": c.acciones, "SectorQuota": c.cupo_sector,
        "StockCap": share(c.tope_accion, 0), "SectorCap": share(c.tope_sector, 0),
        "Cash": if c.caja > 0.0005 { share(c.caja, 1) } else { String::new() },
        "Changes": changes, "FirstRun": c.cambios.is_none(),
        "Picks": rows_json(&posiciones), "Sectors": rows_json(&sectores), "Tracking": rows_json(&seguimiento),
    })
}

/// Lo común a todas las carteras (fechas y parámetros de la señal) y una tabla por cartera, en el orden de la configuración.
fn page(p: &Payload) -> Value {
    let q = &p.parametros;
    json!({
        "AsOf": p.fecha_senal, "Exec": p.fecha_operacion, "Next": p.proxima_senal,
        "Formation": q.formacion, "Skip": q.salto, "Regression": q.regresion, "VolDays": q.vol_dias, "RiskAdjusted": q.ajustada_por_riesgo,
        "Index": p.universo.indice, "WithSignal": p.universo.con_senal,
        "Carteras": p.carteras.iter().map(view).collect::<Vec<_>>(),
        "Diaria": p.diaria.as_ref().map_or(Value::Null, diaria_view),
    })
}

impl Builder {
    pub(crate) fn momentum(&self, p: Option<&Payload>) -> Result<()> {
        match p {
            None => self.missing("index.html", "momentum", "Sin momentum residual. Ejecute topwx momentum (o el pipeline) en backend/ y vuelva a generar el sitio."),
            Some(p) => self.write("index.html", "momentum", "momentum", page(p)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::momentum::{Cambios, Parametros, PesoSector, Universo};

    fn cartera(acciones: usize, cambios: Option<Cambios>) -> Cartera {
        Cartera {
            acciones,
            tope_accion: 0.08,
            tope_sector: 0.25,
            cupo_sector: 5,
            previa: cambios.as_ref().map(|_| "2026-10-30".to_string()),
            cambios,
            posiciones: vec![Posicion { rango: 1, ticker: "AAPL".into(), nombre: "Apple".into(), sector: "Information Technology".into(), senal: 0.25, ajustada: 2.5, bruto: -0.1, vol_anual: 0.3, peso: 0.05, precio: 200.5 }],
            sectores: vec![PesoSector { sector: "Information Technology".into(), peso: 0.25, acciones: 20 }],
            caja: 0.0,
            seguimiento: vec![Seguimiento {
                fecha_senal: "2026-10-30".into(),
                entrada: "2026-11-02".into(),
                hasta: "2026-12-01".into(),
                dias: 29,
                cerrada: true,
                acciones: 95,
                rendimiento: 0.03,
                rendimiento_spy: 0.01,
                cobertura: 0.99,
            }],
        }
    }

    fn diaria() -> Diaria {
        use crate::momentum::diaria::Punto;
        let cartera = |id: &str, rend: f64| VistaCartera {
            id: id.into(),
            inicio: id.into(),
            ultima: "2027-01-20".into(),
            proxima_revision: "2027-02-17".into(),
            dias: 33,
            rendimiento: rend,
            rendimiento_spy: 0.02,
            caja: 0.0,
            apertura: vec!["AAPL".into(), "MRNA".into()],
            abiertas: vec![Abierta { ticker: "AAPL".into(), nombre: "Apple".into(), sector: "Information Technology".into(), entrada: id.into(), dias: 33, precio_entrada: 100.0, precio: 105.0, rendimiento: 0.05, dist_sma: None, peso: 0.1 }],
            cerradas: vec![Cerrada { ticker: "MRNA".into(), nombre: "Moderna".into(), sector: "Health Care".into(), entrada: id.into(), salida: "2027-01-19".into(), dias: 32, precio_entrada: 100.0, precio_salida: 78.0, rendimiento: -0.22, motivo: Motivo::Stop }],
            curva: vec![Punto { fecha: id.into(), cartera: 100.0, spy: 100.0 }, Punto { fecha: "2027-01-20".into(), cartera: 105.004, spy: 102.0 }],
        };
        Diaria { acciones: 10, revision_dias: 30, stop_loss: 0.2, sma_dias: 200, ultima: "2027-01-20".into(), carteras: vec![cartera("2027-01-05", 0.05), cartera("2026-12-18", -0.01)] }
    }

    fn payload(cambios: Option<Cambios>) -> Payload {
        Payload {
            generado: "2026-12-18 10:00".into(),
            fecha_senal: "2026-11-30".into(),
            fecha_operacion: "2026-12-01".into(),
            proxima_senal: "2026-12-31".into(),
            parametros: Parametros { formacion: 12, salto: 1, regresion: 36, ajustada_por_riesgo: true, vol_dias: 60 },
            universo: Universo { indice: 503, con_precios: 500, con_senal: 480 },
            carteras: vec![cartera(10, None), cartera(20, cambios)],
            diaria: Some(diaria()),
        }
    }

    #[test]
    fn page_lists_every_portfolio_in_order_with_the_common_data_once() {
        let p = page(&payload(None));
        assert!(p["Options"].is_null());
        assert_eq!((p["AsOf"].as_str(), p["Exec"].as_str(), p["Index"].as_u64(), p["WithSignal"].as_u64(), p["RiskAdjusted"].as_bool()), (Some("2026-11-30"), Some("2026-12-01"), Some(503), Some(480), Some(true)));
        let carteras = p["Carteras"].as_array().unwrap();
        assert_eq!(carteras.iter().map(|c| c["Key"].as_str().unwrap()).collect::<Vec<_>>(), ["10", "20"]);
        let a = &carteras[1];
        assert_eq!((a["FirstRun"].as_bool(), a["Changes"].is_null(), a["StockCap"].as_str(), a["SectorCap"].as_str(), a["Cash"].as_str()), (Some(true), true, Some("8%"), Some("25%"), Some("")));
        assert_eq!(a["SectorQuota"], 5);
        let cells = a["Picks"][0]["Cells"].as_array().unwrap();
        assert_eq!(cells.len(), 10);
        assert_eq!((cells[4]["Text"].as_str(), cells[4]["Class"].as_str(), cells[5]["Text"].as_str(), cells[6]["Text"].as_str(), cells[8]["Text"].as_str()), (Some("+25,0%"), Some("r pos"), Some("2,50"), Some("-10,0%"), Some("5,00%")));
        assert_eq!(a["Sectors"][0]["Cells"][2]["Text"], "25,0%");
        // El valor crudo (sin formato) es el que baja al CSV.
        assert_eq!((cells[0]["V"].as_str(), cells[4]["V"].as_str(), cells[7]["V"].as_str(), cells[8]["V"].as_str(), cells[9]["V"].as_str()), (Some("1"), Some("0.25"), Some("0.3"), Some("0.05"), Some("200.5")));
    }

    #[test]
    fn changes_and_tracking_are_listed() {
        let c = Cambios { entran: vec!["NVDA".into()], salen: vec![], mantienen: vec!["AAPL".into()] };
        let p = page(&payload(Some(c)));
        let a = &p["Carteras"][1];
        assert_eq!((a["Changes"]["Entered"].as_str(), a["Changes"]["Exited"].as_str(), a["Changes"]["None"].as_bool()), (Some("NVDA"), Some("-"), Some(false)));
        let t = a["Tracking"][0]["Cells"].as_array().unwrap();
        assert_eq!((t[4]["Text"].as_str(), t[6]["Text"].as_str(), t[8]["Text"].as_str()), (Some("cerrada"), Some("+3,0%"), Some("+2,0%")));
    }

    #[test]
    fn every_tracked_portfolio_has_a_summary_row_and_its_own_detail() {
        let d = &page(&payload(None))["Diaria"];
        assert_eq!((d["StopLoss"].as_str(), d["Count"].as_u64(), d["Summary"].as_array().unwrap().len()), (Some("20%"), Some(10), 2));
        let r = d["Summary"][0]["Cells"].as_array().unwrap();
        assert_eq!((r.len(), r[0]["Text"].as_str(), r[2]["Text"].as_str(), r[5]["Text"].as_str(), r[7]["Text"].as_str()), (9, Some("2027-01-05"), Some("AAPL, MRNA"), Some("+5,0%"), Some("+3,0%")));
        let c = &d["Carteras"][1];
        assert_eq!((c["Key"].as_str(), c["Initial"].as_str(), c["Now"].as_str(), c["Return"].as_str(), c["Cash"].as_str()), (Some("2026-12-18"), Some("AAPL, MRNA"), Some("AAPL"), Some("-1,0%"), Some("")));
        let ab = c["Open"][0]["Cells"].as_array().unwrap();
        assert_eq!((ab.len(), ab[7]["Text"].as_str(), ab[8]["Text"].as_str(), ab[9]["Text"].as_str()), (10, Some("+5,0%"), Some("-"), Some("10,0%")));
        let ce = c["Closed"][0]["Cells"].as_array().unwrap();
        assert_eq!((ce.len(), ce[8]["Text"].as_str(), ce[9]["Text"].as_str()), (10, Some("-22,0%"), Some("Stop de -20%")));
        assert_eq!((c["Curve"]["Dates"].as_array().unwrap().len(), c["Curve"]["Portfolio"][1].as_f64()), (2, Some(105.0)));
    }

    #[test]
    fn without_a_tracking_portfolio_the_page_has_no_diaria() {
        let mut p = payload(None);
        p.diaria = None;
        assert!(page(&p)["Diaria"].is_null());
    }
}
