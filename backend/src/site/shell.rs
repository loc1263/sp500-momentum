// Cáscara común del sitio: pestañas agrupadas, botones Home / About / tema, título, subtítulo y pie de página. El backend arma los datos
// de cada página y Vue los pinta.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use serde_json::{json, Value};

use crate::report::Report;

const SITE_NAME: &str = "Momentum y Scores";

struct Tab {
    id: &'static str,
    group: &'static str,
    label: &'static str,
    title: &'static str,
    sub: &'static str,
    file: &'static str,
}

const TABS: [Tab; 13] = [
    Tab {
        id: "actual",
        group: "Momentum",
        label: "Top actual",
        title: "",
        file: "index.html",
        sub: "Momentum: cada N meses se compran, con ponderación igual, las acciones que más subieron en los últimos N meses.",
    },
    Tab {
        id: "etfq",
        group: "ETFs",
        label: "ETFs por gestora",
        title: "ETFs por gestora",
        file: "etfq.html",
        sub: "Los ETFs de iShares, Vanguard, SPDR, Invesco y Schwab: momentum ajustado por riesgo y calidad (costo y tamaño) dentro de cada categoría.",
    },
    Tab {
        id: "quant",
        group: "Acciones por score",
        label: "EEUU",
        title: "Modelo por score",
        file: "quant.html",
        sub: "Scores de momentum, salud financiera y técnico de las acciones del S&P 500, su promedio y Markowitz sobre las mejores.",
    },
    Tab {
        id: "evaluador",
        group: "Análisis fundamental",
        label: "Evaluador de empresas",
        title: "Evaluador de empresas",
        file: "evaluador.html",
        sub: "Análisis fundamental de cada acción del S&P 500: rentabilidad, crecimiento, caja, deuda, valoración, tendencia y comparación con competidores. Es independiente de los scores.",
    },
    Tab {
        id: "visor",
        group: "Visor",
        label: "Acciones y ETFs",
        title: "Visor de acciones y ETFs",
        file: "visor.html",
        sub: "Rendimientos de 1 a 12 meses y de 1 a 5 años, Sharpe, beta, caída máxima y comparación contra SPY de las acciones de EE. UU. con capitalización mayor a 100 B y de los ETFs de mayor AUM.",
    },
    Tab {
        id: "panel",
        group: "Panel SP500",
        label: "Resumen",
        title: "Panel SP500",
        file: "panel.html",
        sub: "Calidad, valor, riesgo y carteras de gestores de las empresas del S&P 500, con precios de Yahoo Finance y estados financieros de la SEC.",
    },
    Tab {
        id: "panel-screening",
        group: "Panel SP500",
        label: "Screening",
        title: "Screening · Calidad y valor",
        file: "panel-screening.html",
        sub: "Ranking de las empresas por calidad del negocio y valoración, con cada métrica medida en percentiles dentro de su sector.",
    },
    Tab {
        id: "panel-riesgo",
        group: "Panel SP500",
        label: "Riesgo y retorno",
        title: "Riesgo y retorno",
        file: "panel-riesgo.html",
        sub: "Retorno, volatilidad, Sharpe, caídas, beta y correlaciones entre sectores de las acciones del S&P 500.",
    },
    Tab {
        id: "panel-empresas",
        group: "Panel SP500",
        label: "Empresas",
        title: "Empresas del S&P 500",
        file: "panel-empresas.html",
        sub: "Todas las empresas con su ficha: valoración, calidad, precio, riesgo, fundamentales y comparables.",
    },
    Tab {
        id: "panel-carteras",
        group: "Panel SP500",
        label: "Carteras 13F",
        title: "Carteras de gestores",
        file: "panel-carteras.html",
        sub: "Posiciones de gestores conocidos según sus formularios 13F: consenso, compras y ventas del último trimestre.",
    },
    Tab {
        id: "sector",
        group: "Sectores",
        label: "Rotación y tendencia",
        title: "Sectores",
        file: "sector.html",
        sub: "Los 11 ETF sectoriales SPDR: señal de rotación mensual (los mejores por retorno a 12 meses) y seguimiento de tendencia a 5 y 20 días frente al SPY.",
    },
    Tab {
        id: "desviacion",
        group: "Desviación estándar",
        label: "Canal de precios",
        title: "Canal de desviación estándar",
        file: "desviacion.html",
        sub: "Regresión lineal del precio con bandas a ±1, ±2, ±3 y ±4 desviaciones estándar, en ventanas de 10 y 5 años, para el S&P 500, los ETF y el IPSA de Chile.",
    },
    Tab {
        id: "grafo",
        group: "Grafo",
        label: "Empresas tecnológicas",
        title: "Grafo de empresas tecnológicas",
        file: "grafo.html",
        sub: "Relaciones entre empresas tecnológicas de EE. UU.: quién suministra a quién, quién invierte en quién y quién compite con quién, con la evidencia de cada enlace.",
    },
];

/// About no está en los grupos: va en la esquina junto a Home.
const ABOUT: Tab = Tab { id: "about", group: "", label: "About", title: "About", file: "about.html", sub: "Qué se muestra en esta aplicación y cómo leerlo." };

/// Datos de la corrida que muestran el subtítulo y el pie (salen de report.json; todos son opcionales).
#[derive(Debug, Clone, Default)]
pub struct Meta {
    pub generated: String,
    pub run_date: String,
    pub top_n: i64,
    pub months: i64,
}

pub fn meta_of(r: Option<&Report>) -> Meta {
    let Some(r) = r else { return Meta::default() };
    Meta { generated: r.generated_at.replacen('T', " ", 1), run_date: r.run_date.clone().unwrap_or_default(), top_n: r.settings.top_n, months: r.settings.months }
}

fn title_of(t: &Tab, m: &Meta) -> String {
    match () {
        _ if !t.title.is_empty() => t.title.to_string(),
        _ if m.top_n > 0 => format!("Top {} del S&P 500", m.top_n),
        _ => "Top N del S&P 500".to_string(),
    }
}

fn nav_link(label: &str, href: &str, active: bool) -> Value {
    json!({"Label": label, "Href": href, "Active": active})
}

/// Campos de la cáscara de la pestaña `current`, en el orden del JSON de cada página: el nombre de la vista (`Page`) va primero.
pub fn shell(page: &str, current: &str, m: &Meta, generated_fallback: &str, body: Value) -> Value {
    let mut cur = &ABOUT;
    let mut groups: Vec<(&str, bool, Vec<Value>)> = vec![];
    for t in &TABS {
        if t.id == current {
            cur = t;
        }
        if groups.last().is_none_or(|g| g.0 != t.group) {
            groups.push((t.group, false, vec![]));
        }
        let g = groups.last_mut().expect("grupo");
        g.2.push(nav_link(t.label, t.file, t.id == current));
        g.1 = g.1 || t.id == current;
    }
    let mut sub = cur.sub.to_string();
    if !m.run_date.is_empty() && cur.id != ABOUT.id {
        sub.push_str(&format!(" Corrida del {}.", m.run_date));
    }
    let generated = if m.generated.is_empty() { generated_fallback } else { &m.generated };
    let title = title_of(cur, m);
    json!({
        "Page": page,
        "SiteName": SITE_NAME,
        "DocTitle": format!("{SITE_NAME} · {title}"),
        "Title": title,
        "Sub": sub,
        "Footer": format!("Generado el {generated}. Herramienta de análisis, no una recomendación de inversión."),
        "Groups": groups.into_iter().map(|(label, on, links)| json!({"Label": label, "On": on, "Links": links})).collect::<Vec<_>>(),
        "Home": nav_link("Home", TABS[0].file, current == TABS[0].id),
        "About": nav_link(ABOUT.label, ABOUT.file, current == ABOUT.id),
        "Body": body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_collect_consecutive_tabs_and_mark_the_active_one() {
        let m = Meta { generated: "2026-12-01 10:00:00".into(), run_date: "2026-12-01".into(), top_n: 10, months: 3 };
        let s = shell("panel", "panel-riesgo", &m, "", Value::Null);
        let groups = s["Groups"].as_array().unwrap();
        assert_eq!(groups.len(), 9);
        let panel = groups.iter().find(|g| g["Label"] == "Panel SP500").unwrap();
        assert_eq!((panel["On"].as_bool(), panel["Links"].as_array().unwrap().len()), (Some(true), 5));
        assert_eq!(s["Title"], "Riesgo y retorno");
        assert!(s["Sub"].as_str().unwrap().ends_with(" Corrida del 2026-12-01."));
        assert_eq!(s["Footer"], "Generado el 2026-12-01 10:00:00. Herramienta de análisis, no una recomendación de inversión.");
    }

    #[test]
    fn home_title_uses_top_n_and_about_has_no_run_date() {
        let m = Meta { run_date: "2026-12-01".into(), top_n: 10, ..Default::default() };
        let home = shell("actual", "actual", &m, "fallback", Value::Null);
        assert_eq!((home["Title"].as_str(), home["Home"]["Active"].as_bool()), (Some("Top 10 del S&P 500"), Some(true)));
        assert!(home["Footer"].as_str().unwrap().starts_with("Generado el fallback."));
        let about = shell("about", "about", &m, "", Value::Null);
        assert_eq!((about["Sub"].as_str(), about["About"]["Active"].as_bool()), (Some("Qué se muestra en esta aplicación y cómo leerlo."), Some(true)));
        assert_eq!(shell("x", "actual", &Meta::default(), "", Value::Null)["Title"], "Top N del S&P 500");
    }
}
