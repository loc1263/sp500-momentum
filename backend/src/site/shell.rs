// Cáscara común del sitio: pestañas agrupadas, botones Home / About / tema, título, subtítulo y pie de página. El backend arma los datos
// de cada página y la app los pinta.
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
    /// Descripción del grupo en About; solo en su primera pestaña.
    about: &'static str,
}

/// En el orden del menú. La primera es la página de inicio; al cambiarla, ajustar también la raíz en frontend/src/rutas.js.
const TABS: [Tab; 12] = [
    Tab {
        id: "evaluador",
        group: "Análisis fundamental",
        label: "Evaluador de empresas",
        title: "Evaluador de empresas",
        file: "evaluador.html",
        sub: "Análisis fundamental de cada acción del S&P 500: rentabilidad, crecimiento, caja, deuda, valoración, tendencia y comparación con competidores. Es independiente de los scores.",
        about: "Evaluador de empresas del S&P 500: rentabilidad, crecimiento, caja, deuda, valoración, tendencia y comparación con competidores, con un veredicto por categoría. No depende de los scores.",
    },
    Tab {
        id: "desviacion",
        group: "Desviación estándar",
        label: "Canal de precios",
        title: "Canal de desviación estándar",
        file: "desviacion.html",
        sub: "Regresión lineal del precio con bandas a ±1, ±2, ±3 y ±4 desviaciones estándar, en ventanas de 10, 5, 3 y 1 año, para el S&P 500, los ETF y el IPSA de Chile.",
        about: "Canal de regresión del precio a 10, 5, 3 y 1 año para el S&P 500, los ETF y el IPSA: muestra qué está lejos de su tendencia.",
    },
    Tab {
        id: "etfq",
        group: "ETFs",
        label: "ETFs por gestora",
        title: "ETFs por gestora",
        file: "etfq.html",
        sub: "Los ETFs de iShares, Vanguard, SPDR, Invesco y Schwab, sin bonos, preferentes ni divisas: momentum ajustado por riesgo y calidad (costo y tamaño) dentro de cada categoría.",
        about: "ETFs de iShares, Vanguard, SPDR, Invesco y Schwab (sin bonos, preferentes ni divisas), ordenados por momentum ajustado por riesgo, costo y tamaño.",
    },
    Tab {
        id: "quant",
        group: "Acciones por score",
        label: "EEUU",
        title: "Modelo por score",
        file: "quant.html",
        sub: "Scores de momentum, salud financiera y técnico de las acciones del S&P 500, su promedio y Markowitz sobre las mejores.",
        about: "Scores de momentum, salud financiera y técnico del S&P 500, su promedio y carteras de Markowitz con las mejores.",
    },
    Tab {
        id: "momentum",
        group: "Momentum",
        label: "Momentum residual",
        title: "Momentum residual del S&P 500",
        file: "index.html",
        sub: "Cada mes se compran las acciones del S&P 500 con más retorno entre 12 y 2 meses atrás, una vez descontado lo que explican el mercado, el tamaño y el valor, ponderadas por el inverso de su volatilidad.",
        about: "La cartera de momentum residual de hoy, qué entra y sale, el peso por sector y el seguimiento de las carteras pasadas.",
    },
    Tab {
        id: "panel",
        group: "Panel SP500",
        label: "Resumen",
        title: "Panel SP500",
        file: "panel.html",
        sub: "Calidad, valor, riesgo y carteras de gestores de las empresas del S&P 500, con precios de Yahoo Finance y estados financieros de la SEC.",
        about: "Calidad y valor, riesgo y retorno, ficha de cada empresa y carteras de gestores según sus formularios 13F.",
    },
    Tab {
        id: "panel-screening",
        group: "Panel SP500",
        label: "Screening",
        title: "Screening · Calidad y valor",
        file: "panel-screening.html",
        sub: "Ranking de las empresas por calidad del negocio y valoración, con cada métrica medida en percentiles dentro de su sector.",
        about: "",
    },
    Tab {
        id: "panel-riesgo",
        group: "Panel SP500",
        label: "Riesgo y retorno",
        title: "Riesgo y retorno",
        file: "panel-riesgo.html",
        sub: "Retorno, volatilidad, Sharpe, caídas, beta y correlaciones entre sectores de las acciones del S&P 500.",
        about: "",
    },
    Tab {
        id: "panel-empresas",
        group: "Panel SP500",
        label: "Empresas",
        title: "Empresas del S&P 500",
        file: "panel-empresas.html",
        sub: "Todas las empresas con su ficha: valoración, calidad, precio, riesgo, fundamentales y comparables.",
        about: "",
    },
    Tab {
        id: "panel-carteras",
        group: "Panel SP500",
        label: "Carteras 13F",
        title: "Carteras de gestores",
        file: "panel-carteras.html",
        sub: "Posiciones de gestores conocidos según sus formularios 13F: consenso, compras y ventas del último trimestre.",
        about: "",
    },
    Tab {
        id: "sector",
        group: "Sectores",
        label: "Rotación y tendencia",
        title: "Sectores",
        file: "sector.html",
        sub: "Los 11 ETF sectoriales SPDR: señal de rotación mensual (los mejores por retorno a 12 meses) y seguimiento de tendencia a 5 y 20 días frente al SPY.",
        about: "Los 11 ETF sectoriales SPDR: señal de rotación mensual y tendencia a 5 y 20 días frente al SPY.",
    },
    Tab {
        id: "visor",
        group: "Visor",
        label: "Acciones y ETFs",
        title: "Visor de acciones y ETFs",
        file: "visor.html",
        sub: "Rendimientos de 1 a 12 meses y de 1 a 5 años, Sharpe, beta, caída máxima y comparación contra SPY de las acciones de EE. UU. con capitalización mayor a 100 B y de los ETFs de mayor AUM.",
        about: "Rendimientos, riesgo y comparación contra SPY de acciones de gran capitalización y de los ETFs más grandes.",
    },
];

/// About no está en los grupos: va en la esquina junto a Home.
const ABOUT: Tab = Tab { id: "about", group: "", label: "About", title: "About", file: "about.html", sub: "Qué se muestra en esta aplicación y cómo leerlo.", about: "" };

/// Datos de la corrida que muestran el subtítulo y el pie (salen de report.json; todos son opcionales).
#[derive(Debug, Clone, Default)]
pub struct Meta {
    pub generated: String,
    pub run_date: String,
}

/// Nombre y descripción de cada grupo del menú, en su orden: las secciones de About.
pub fn secciones() -> Vec<(&'static str, &'static str)> {
    TABS.iter().filter(|t| !t.about.is_empty()).map(|t| (t.group, t.about)).collect()
}

pub fn meta_of(r: Option<&Report>) -> Meta {
    let Some(r) = r else { return Meta::default() };
    Meta { generated: r.generated_at.replacen('T', " ", 1), run_date: r.run_date.clone().unwrap_or_default() }
}

fn nav_link(label: &str, href: &str, active: bool) -> Value {
    json!({"Label": label, "Href": href, "Active": active})
}

/// Campos de la cáscara de la pestaña `current`, en el orden del JSON de cada página: el nombre de la vista (`Page`) va primero.
pub fn shell(page: &str, current: &str, m: &Meta, generated_fallback: &str, body: Value) -> Value {
    let mut cur = &ABOUT;
    let mut groups: Vec<(&str, Vec<Value>)> = vec![];
    for t in &TABS {
        if t.id == current {
            cur = t;
        }
        if groups.last().is_none_or(|g| g.0 != t.group) {
            groups.push((t.group, vec![]));
        }
        let g = groups.last_mut().expect("grupo");
        g.1.push(nav_link(t.label, t.file, t.id == current));
    }
    let mut sub = cur.sub.to_string();
    if !m.run_date.is_empty() && cur.id != ABOUT.id {
        sub.push_str(&format!(" Corrida del {}.", m.run_date));
    }
    let generated = if m.generated.is_empty() { generated_fallback } else { &m.generated };
    let title = cur.title;
    json!({
        "Page": page,
        "SiteName": SITE_NAME,
        "DocTitle": format!("{SITE_NAME} · {title}"),
        "Title": title,
        "Sub": sub,
        "Footer": format!("Generado el {generated}. Herramienta de análisis, no una recomendación de inversión."),
        "Groups": groups.into_iter().map(|(label, links)| json!({"Label": label, "Links": links})).collect::<Vec<_>>(),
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
        let m = Meta { generated: "2026-12-01 10:00:00".into(), run_date: "2026-12-01".into() };
        let s = shell("panel", "panel-riesgo", &m, "", Value::Null);
        let groups = s["Groups"].as_array().unwrap();
        let labels: Vec<_> = groups.iter().map(|g| g["Label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["Análisis fundamental", "Desviación estándar", "ETFs", "Acciones por score", "Momentum", "Panel SP500", "Sectores", "Visor"]);
        assert_eq!(secciones().iter().map(|s| s.0).collect::<Vec<_>>(), labels);
        let panel = groups.iter().find(|g| g["Label"] == "Panel SP500").unwrap();
        assert_eq!(panel["Links"].as_array().unwrap().len(), 5);
        assert!(panel["Links"].as_array().unwrap().iter().any(|l| l["Active"] == true));
        assert_eq!(s["Title"], "Riesgo y retorno");
        assert!(s["Sub"].as_str().unwrap().ends_with(" Corrida del 2026-12-01."));
        assert_eq!(s["Footer"], "Generado el 2026-12-01 10:00:00. Herramienta de análisis, no una recomendación de inversión.");
    }

    #[test]
    fn home_is_the_evaluator_page_and_about_has_no_run_date() {
        let m = Meta { run_date: "2026-12-01".into(), ..Default::default() };
        let home = shell("evaluador", "evaluador", &m, "fallback", Value::Null);
        assert_eq!((home["Title"].as_str(), home["Home"]["Active"].as_bool()), (Some("Evaluador de empresas"), Some(true)));
        assert_eq!(home["Home"]["Href"], "evaluador.html");
        assert!(home["Footer"].as_str().unwrap().starts_with("Generado el fallback."));
        let about = shell("about", "about", &m, "", Value::Null);
        assert_eq!((about["Sub"].as_str(), about["About"]["Active"].as_bool()), (Some("Qué se muestra en esta aplicación y cómo leerlo."), Some(true)));
    }

    #[test]
    fn the_frontend_routes_match_the_menu() {
        let leer = |f: &str| std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../frontend/src").join(f)).unwrap();
        let (rutas, paginas) = (leer("rutas.js"), leer("pages.js"));
        let pagina = |t: &Tab| t.file.trim_end_matches(".html").to_string();
        assert!(rutas.contains(&format!("path === '/' ? '{}'", pagina(&TABS[0]))), "la raíz no abre la primera pestaña");
        for t in TABS.iter().chain([&ABOUT]) {
            assert!(paginas.contains(&format!("'{}'", pagina(t))), "falta {} en pages.js", t.file);
        }
    }
}
