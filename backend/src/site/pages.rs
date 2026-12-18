// Páginas sencillas del sitio: About, Sectores y Desviación estándar.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::path::Path;

use anyhow::Result;
use serde_json::{json, Value};

use super::{write_file, Builder};
use crate::desviacion;
use crate::report::Report;

/// Carpeta de public/ con las filas de cada tabla grande: la página lleva solo los encabezados y filtros, y table.js baja las filas y
/// pinta únicamente la página actual.
pub const TABLAS_DIR: &str = "tablas";

const DESVIACION_DIR: &str = "desviacion";

fn items(list: &[(&str, &str)]) -> Value {
    Value::Array(list.iter().map(|(n, t)| json!({"Name": n, "Text": t})).collect())
}

fn about_page() -> Value {
    json!({
        "Sections": items(&[
            ("Momentum residual", "La cartera de momentum de hoy: las acciones del S&P 500 con más retorno entre 12 y 2 meses atrás una vez descontados el mercado, el tamaño y el valor, ponderadas por el inverso de su volatilidad, con qué entra y sale respecto del mes anterior y el seguimiento de las carteras pasadas."),
            ("ETFs por gestora", "Los ETFs de iShares, Vanguard, SPDR, Invesco y Schwab: momentum ajustado por riesgo y calidad (costo y tamaño) dentro de cada categoría. Es una foto de hoy."),
            ("Modelo por score", "Scores de momentum, salud financiera y técnico para todo el S&P 500, su promedio y Markowitz sobre las mejores. Es una foto de hoy."),
            ("Evaluador de empresas", "Análisis fundamental de cada acción del S&P 500: rentabilidad, crecimiento, caja, deuda, valoración, tendencia y comparación con competidores, con un veredicto por categoría. Es independiente de los scores y usa reglas generales que dependen del sector."),
        ]),
        "Concepts": items(&[
            ("Momentum", "La idea de que las acciones que más subieron en los últimos meses tienden a seguir subiendo un tiempo. Se mide con el retorno de los meses 12 a 2 hacia atrás: el último mes se omite porque suele revertir."),
            ("Momentum residual", "Es el mismo retorno, pero de lo que el mercado, el tamaño y el valor no explican. Cada mes se regresa el retorno de cada acción contra esos factores en los últimos 36 meses y se acumulan los residuos (sin el alfa) de la ventana de formación. Una acción que solo subió porque subió el mercado no puntúa."),
            ("Factores", "Mercado = SPY menos la tasa libre de riesgo (letras a 13 semanas), tamaño = IWM menos SPY y valor = IWD menos IWF. Son aproximaciones con ETF de los factores de Fama y French, sin rezago de publicación."),
            ("Rebalanceo", "Cada mes se recalcula la señal al cierre del último día del mes y se opera al cierre del día hábil siguiente. Cada cambio tiene un costo de comisión."),
            ("Inverso de la volatilidad", "Cada acción pesa en proporción a 1 ÷ su volatilidad de los últimos 60 días, con un tope por acción y por sector. Lo que supera un tope se reparte entre las demás; si no se puede invertir todo, el resto queda en caja."),
            ("Volatilidad", "Cuánto oscila el precio en un año (desviación estándar anual). Más alta = más riesgo, para bien y para mal."),
            ("Caída máxima", "La mayor baja desde un máximo hasta el mínimo que le siguió. Muestra lo que habría dolido en el peor momento."),
            ("Tasa libre de riesgo", "Lo que rinde una inversión sin riesgo (por ejemplo, bonos del Tesoro). Es el punto de comparación: 4% en el modelo por score."),
            ("Sharpe", "Retorno por unidad de riesgo: (retorno esperado − tasa libre de riesgo) ÷ volatilidad. Más alto = más retorno para el riesgo asumido."),
            ("Markowitz", "Reparte el dinero entre varias acciones según su retorno esperado, su riesgo y cómo se mueven juntas. Sin posiciones cortas y con tope por acción y por sector."),
            ("Máximo retorno", "Cartera de Markowitz con el mayor retorno esperado cuya volatilidad no supera el tope fijado (por ejemplo, 20% anual)."),
            ("Máximo Sharpe", "Cartera de Markowitz con el mejor Sharpe: la que más retorno da por cada unidad de riesgo."),
            ("Mínima varianza", "Cartera de Markowitz de menor volatilidad posible con esas acciones, sin mirar el retorno. La más tranquila."),
            ("Score (0-100)", "Posición de la acción frente a las demás en un indicador: 100 = la mejor, 0 = la peor. El score final promedia momentum, salud y técnico."),
            ("Salud financiera", "Score de los últimos balances: rentabilidad, solvencia (deuda), liquidez y generación de caja. La caja pesa el doble."),
            ("Score técnico", "Score del precio y el volumen: tendencia (medias móviles, ADX), impulso (MACD, RSI), volumen y posición en el rango de 52 semanas."),
            ("TER y AUM", "En los ETFs: el TER es el costo anual de mantenerlos (menor es mejor) y el AUM es el patrimonio que administran (mayor da más liquidez)."),
        ]),
        "Sources": items(&[
            ("Precios y datos financieros", "Yahoo Finance (precios ajustados, volumen y últimos estados financieros)."),
            ("Composición del S&P 500", "Lista actual de empresas con su sector GICS."),
        ]),
        "Limits": [
            "Momentum residual: es la cartera de hoy, no una simulación del pasado; los factores son aproximaciones con ETF y el sector es el actual de cada empresa.",
            "Modelo por score: datos financieros de los últimos publicados, sin histórico.",
            "Sin impuestos ni deslizamiento (diferencia entre el precio de cierre y el obtenido).",
        ],
    })
}

/// Copia los archivos de `src` a `dst` conservando la estructura de carpetas.
fn copy_tree(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let target = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_tree(&e.path(), &target)?;
        } else {
            write_file(&target, &std::fs::read(e.path())?)?;
        }
    }
    Ok(())
}

impl Builder {
    pub(crate) fn about(&self, r: Option<&Report>) -> Result<()> {
        if r.is_none() {
            return self.missing("about.html", "about", "No se pudo cargar el reporte. Ejecute topwx export (o el pipeline) en backend/ y vuelva a generar el sitio.");
        }
        self.write("about.html", "about", "about", about_page())
    }

    /// Pasa al sitio el JSON de topwx sector; los gráficos los pinta sector.js al abrir la página.
    pub(crate) fn sector(&self, p: Option<&Value>) -> Result<()> {
        match p {
            None => self.missing("sector.html", "sector", "Sin datos de sectores. Ejecute topwx sector (o el pipeline) en backend/ y vuelva a generar el sitio."),
            Some(p) => self.write("sector.html", "sector", "sector", p.clone()),
        }
    }

    /// Copia a public/desviacion los JSON de topwx desviacion (uno por universo, más una serie por instrumento) y arma la lista de
    /// universos disponibles; la tabla y los gráficos los pinta desviacion.js al abrir la página.
    pub(crate) fn desviacion(&self, dir: &str) -> Result<()> {
        self.reset_public(DESVIACION_DIR)?;
        let mut universos = vec![];
        for u in &desviacion::UNIVERSOS {
            let src = Path::new(dir).join(u.id);
            if !src.join("index.json").exists() {
                continue;
            }
            copy_tree(&src, &self.public.join(DESVIACION_DIR).join(u.id))?;
            universos.push(json!({"ID": u.id, "Label": u.label, "Selected": universos.is_empty()}));
        }
        if universos.is_empty() {
            return self.missing("desviacion.html", "desviacion", "Sin canal de desviación estándar. Ejecute topwx desviacion (o el pipeline) en backend/ y vuelva a generar el sitio.");
        }
        self.write("desviacion.html", "desviacion", "desviacion", json!({"Universos": universos}))
    }
}
