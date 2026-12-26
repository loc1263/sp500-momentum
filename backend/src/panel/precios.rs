// Etapa de precios: baja de Yahoo Finance los precios diarios (Close sin ajustar y AdjClose con dividendos) y los splits de las empresas
// del S&P 500, más las referencias de mercado (el índice y la tasa de las letras del Tesoro).
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::BTreeMap;
use std::time::Instant;

use anyhow::Result;
use rohoo::{parallel_map, Client};

use super::empresas::{empresas, guardar_empresas, simbolo_yahoo, simbolos};
use super::{escribir_csv, miles, Informe, Opciones, FILE_EMPRESAS, FILE_PRECIOS, FILE_REFERENCIAS, FILE_SPLITS};
use crate::config::Config;
use crate::jsonnum;
use crate::pricecache::{Cache, Chart};
use crate::{errs, logx};

const DECIMALES_PRECIO: usize = 4;

/// Precios de un símbolo: una fila por sesión con cierre, y los splits como razón (nuevas por cada vieja acción).
struct Serie {
    fechas: Vec<String>,
    close: Vec<f64>,
    adj: Vec<f64>,
    splits: Vec<(String, String)>,
}

/// Convierte el historial de la caché de precios; ya viene sin las sesiones con cierre o cierre ajustado incompletos.
fn serie_precios(ch: Chart) -> Serie {
    let splits: BTreeMap<String, String> = ch.splits.iter().map(|(d, r)| (d.clone(), jsonnum::fixed(*r))).collect();
    Serie { fechas: ch.dates, close: ch.close, adj: ch.adj, splits: splits.into_iter().collect() }
}

async fn descargar_serie(pc: &Cache, years: i64, simbolo: &str) -> Result<Serie> {
    Ok(serie_precios(pc.get(&simbolo_yahoo(simbolo), years).await?))
}

/// Cuántos símbolos desactualizados se detallan uno a uno; si hay más se resumen en un solo aviso.
const MAX_AVISOS_ATRASADOS: usize = 10;

/// Fecha de último precio más frecuente (en un empate, la más reciente). Un símbolo adelantado o atrasado no mueve la referencia, a
/// diferencia del máximo, que marcaría como atrasado a todo el resto.
pub fn fecha_moda(fechas: &[String]) -> String {
    let (mut n, mut moda): (BTreeMap<&str, usize>, &str) = (BTreeMap::new(), "");
    for f in fechas {
        *n.entry(f).or_default() += 1;
        let (nf, nm) = (n[f.as_str()], n.get(moda).copied().unwrap_or(0));
        if nf > nm || (nf == nm && f.as_str() > moda) {
            moda = f;
        }
    }
    moda.to_string()
}

fn fmt_precio(x: f64) -> String {
    format!("{x:.DECIMALES_PRECIO$}")
}

/// Corre la etapa y escribe precios, splits, referencias y empresas.
pub async fn precios(cfg: &Config, y: Client, o: &Opciones) -> Result<Informe> {
    let inicio = Instant::now();
    let es = empresas(cfg, o).await.map_err(|e| anyhow::anyhow!("lista de empresas: {e}"))?;
    let pc = &cfg.panel.prices;
    let years = if o.anios > 0 { o.anios } else { pc.years };
    let syms = simbolos(&es);
    log::info!("Panel: precios: {} símbolos, {years} años, {} tareas", syms.len(), pc.workers);
    let mut cfg_cache = cfg.clone();
    cfg_cache.panel.prices.years = years;
    let cache = Cache::new(&cfg_cache, y);
    let res = parallel_map(syms.clone(), pc.workers as usize, |s| {
        let cache = &cache;
        async move { descargar_serie(cache, years, &s).await }
    })
    .await;

    let (mut ok, mut fallidos): (Vec<(String, Serie)>, Vec<String>) = (vec![], vec![]);
    for (s, r) in syms.iter().zip(res) {
        match r {
            Err(e) => {
                let m = format!("{s}: {e}");
                log::debug!("Panel: precios: {m}");
                fallidos.push(m);
            }
            Ok(serie) => {
                log::debug!("Panel: precios: {s}: {} filas, {} splits", serie.fechas.len(), serie.splits.len());
                ok.push((s.clone(), serie));
            }
        }
    }
    fallidos.sort();
    if fallidos.len() as i64 > cfg.panel.max_failed {
        return Err(errs::PAN_POCOS.error(format!("precios: {} símbolos fallidos (máximo {}), p. ej. {}", fallidos.len(), cfg.panel.max_failed, fallidos[0])));
    }
    if !fallidos.is_empty() {
        log::warn!("{}", errs::PAN_SIN_DATOS.msg(format!("precios: {} símbolos sin datos: {fallidos:?}", fallidos.len())));
    }

    // Referencias: si alguna falla, el análisis usa su alternativa y queda un aviso.
    let mut refs: Vec<(String, Serie)> = Vec::new();
    for r in &pc.references {
        match descargar_serie(&cache, years, r).await {
            Ok(s) => refs.push((r.clone(), s)),
            Err(e) => log::warn!("{}", errs::PAN_SIN_DATOS.msg(format!("referencia {r}: {e}"))),
        }
    }

    ok.sort_by(|a, b| a.0.cmp(&b.0));
    let escribir_filas = |w: &mut csv::Writer<std::fs::File>, series: &[(String, Serie)]| -> Result<usize> {
        w.write_record(["Symbol", "Date", "Close", "AdjClose"])?;
        let mut n = 0;
        for (s, p) in series {
            for (i, d) in p.fechas.iter().enumerate() {
                w.write_record([s, d, &fmt_precio(p.close[i]), &fmt_precio(p.adj[i])])?;
            }
            n += p.fechas.len();
        }
        Ok(n)
    };
    let (ruta_precios, ruta_splits, ruta_refs, ruta_empresas) = (o.ruta(cfg, FILE_PRECIOS), o.ruta(cfg, FILE_SPLITS), o.ruta(cfg, FILE_REFERENCIAS), o.ruta(cfg, FILE_EMPRESAS));
    let mut n_filas = 0;
    escribir_csv(&ruta_precios, |w| {
        n_filas = escribir_filas(w, &ok)?;
        Ok(())
    })?;
    let mut n_splits = 0;
    escribir_csv(&ruta_splits, |w| {
        w.write_record(["Symbol", "Date", "Ratio"])?;
        for (s, p) in &ok {
            for (d, r) in &p.splits {
                w.write_record([s, d, r])?;
            }
            n_splits += p.splits.len();
        }
        Ok(())
    })?;
    escribir_csv(&ruta_refs, |w| escribir_filas(w, &refs).map(|_| ()))?;
    guardar_empresas(&ruta_empresas, &es)?;

    // Un símbolo cuyo último precio es anterior al de la mayoría (p. ej. sin cierres tras un split) queda desactualizado.
    let ultimas: Vec<String> = ok.iter().map(|(_, p)| p.fechas[p.fechas.len() - 1].clone()).collect();
    let referencia = fecha_moda(&ultimas);
    let atrasados: Vec<Vec<String>> = ok.iter().zip(&ultimas).filter(|(_, u)| **u < referencia).map(|((s, _), u)| vec![s.clone(), u.clone()]).collect();
    let total = atrasados.len();
    let mostrados: Vec<Vec<String>> = atrasados.into_iter().take(MAX_AVISOS_ATRASADOS).collect();
    logx::warn_table(
        &["Símbolo", "Último precio"],
        &mostrados,
        &errs::PAN_DATO.msg(format!("{total} símbolos con el último precio anterior al {referencia} (se muestran {})", mostrados.len())),
    );
    cache.log_summary("Panel");
    log::info!("Panel: precios: {} filas en {}, {} splits en {}, {} fallidos", miles(n_filas), ruta_precios.display(), miles(n_splits), ruta_splits.display(), fallidos.len());
    Ok(Informe {
        etapa: "precios".into(),
        procesados: ok.len(),
        fallidos,
        duracion: inicio.elapsed(),
        detalle: vec![
            format!("{} filas → {}", miles(n_filas), ruta_precios.display()),
            format!("{} splits → {}", miles(n_splits), ruta_splits.display()),
            format!("{} empresas con sector → {}", miles(es.len()), ruta_empresas.display()),
            format!("{} referencias de mercado → {}", refs.len(), ruta_refs.display()),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_date_ignores_a_single_lagging_or_leading_symbol() {
        let f = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(fecha_moda(&f(&["2026-12-17", "2026-12-17", "2026-12-18", "2026-12-10"])), "2026-12-17");
        assert_eq!(fecha_moda(&f(&["2026-12-17", "2026-12-18"])), "2026-12-18");
        assert_eq!(fecha_moda(&[]), "");
    }

    #[test]
    fn prices_use_four_decimals_and_splits_are_sorted_ratios() {
        assert_eq!(fmt_precio(192.04), "192.0400");
        let ch = Chart {
            dates: vec!["2024-01-02".into()],
            close: vec![1.0],
            adj: vec![1.0],
            splits: [("2024-06-10".to_string(), 4.0), ("2023-01-05".to_string(), 0.5)].into_iter().collect(),
            ..Default::default()
        };
        let s = serie_precios(ch);
        assert_eq!(s.splits, [("2023-01-05".to_string(), "0.5".to_string()), ("2024-06-10".to_string(), "4".to_string())]);
    }
}
