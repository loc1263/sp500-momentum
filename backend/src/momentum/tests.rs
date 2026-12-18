// Pruebas del cálculo completo con precios sintéticos.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use super::*;
use crate::config::Config;

fn dias(desde: &str, hasta: &str) -> Vec<String> {
    let (mut d, fin) = (dateutil::must_parse(desde), dateutil::must_parse(hasta));
    let mut out = Vec::new();
    while d <= fin {
        if !matches!(d.weekday(), Weekday::Sat | Weekday::Sun) {
            out.push(dateutil::day(d));
        }
        d += Duration::days(1);
    }
    out
}

fn ruido(i: usize, semilla: f64) -> f64 {
    ((i as f64 * 12.9898 + semilla * 78.233).sin() * 43758.5453).fract() * 0.01
}

fn camino(fechas: &[String], ret: impl Fn(usize, &str) -> f64) -> Serie {
    let mut p = 100.0;
    fechas
        .iter()
        .enumerate()
        .map(|(i, d)| {
            p *= 1.0 + ret(i, d);
            (d.clone(), p)
        })
        .collect()
}

const N: usize = 30;

/// Proxies y 30 acciones: la `k` acumula un retorno extra proporcional a `k` durante el último año.
fn mundo(hasta: &str) -> (Vec<Empresa>, BTreeMap<String, Serie>) {
    let f = dias("2021-06-01", hasta);
    let mkt: Vec<f64> = (0..f.len()).map(|i| ruido(i, 1.0)).collect();
    let mut series = BTreeMap::new();
    series.insert("SPY".to_string(), camino(&f, |i, _| mkt[i]));
    series.insert("IWM".to_string(), camino(&f, |i, _| mkt[i] + ruido(i, 2.0)));
    series.insert("IWD".to_string(), camino(&f, |i, _| mkt[i] + ruido(i, 3.0)));
    series.insert("IWF".to_string(), camino(&f, |i, _| mkt[i] + ruido(i, 4.0)));
    series.insert("^IRX".to_string(), f.iter().map(|d| (d.clone(), 4.0)).collect());
    let mut empresas = Vec::new();
    for k in 0..N {
        let t = format!("S{k:02}");
        let extra = 0.002 * k as f64 / N as f64;
        series.insert(t.clone(), camino(&f, |i, d| mkt[i] + 0.1 * ruido(i, 10.0 + k as f64) + if d >= "2025-12-01" { extra } else { 0.0 }));
        empresas.push(Empresa { simbolo: t.clone(), nombre: format!("Empresa {k}"), sector: if k % 2 == 0 { "Tecnología".into() } else { "Salud".into() }, ..Default::default() });
    }
    (empresas, series)
}

fn config() -> config::Momentum {
    let mut c = Config::default().momentum;
    c.portfolios = vec![config::Portfolio { top_n: 6, max_weight: 0.25, max_sector_weight: 0.5 }];
    c
}

fn sin_previas() -> BTreeMap<i64, Vec<Previa>> {
    BTreeMap::new()
}

fn hoy() -> NaiveDate {
    dateutil::must_parse("2026-12-18")
}

#[test]
fn the_best_residual_performers_are_selected_with_valid_weights() {
    let (empresas, series) = mundo("2026-12-17");
    let p = calcular(&config(), &Entrada { empresas: &empresas, series: &series, hoy: hoy(), previas: &sin_previas() }).unwrap();
    assert_eq!((p.fecha_senal.as_str(), p.fecha_operacion.as_str(), p.proxima_senal.as_str()), ("2026-11-30", "2026-12-01", "2026-12-31"));
    assert_eq!((p.universo.indice, p.universo.con_senal), (N, N));
    let c = &p.carteras[0];
    assert_eq!((c.acciones, c.posiciones.len()), (6, 6));
    let tickers: Vec<&str> = c.posiciones.iter().map(|x| x.ticker.as_str()).collect();
    assert!(tickers.iter().all(|t| *t >= "S20"), "{tickers:?}");
    assert!(c.posiciones.windows(2).all(|w| w[0].ajustada >= w[1].ajustada));
    let total: f64 = c.posiciones.iter().map(|x| x.peso).sum();
    assert!((total + c.caja - 1.0).abs() < 1e-9 && c.posiciones.iter().all(|x| x.peso <= 0.25 + 1e-9), "{total} {}", c.caja);
    assert!(c.sectores.iter().all(|s| s.peso <= 0.5 + 1e-9));
    assert!(c.cambios.is_none() && c.seguimiento.is_empty());
}

#[test]
fn a_previous_portfolio_gives_changes_and_tracking() {
    let (empresas, series) = mundo("2026-12-17");
    let previas = BTreeMap::from([(
        6,
        vec![Previa { fecha: "2026-10-30".into(), pesos: vec![("S29".into(), 0.5), ("S01".into(), 0.5)] }, Previa { fecha: "2026-11-30".into(), pesos: vec![("S28".into(), 1.0)] }],
    )]);
    let p = calcular(&config(), &Entrada { empresas: &empresas, series: &series, hoy: hoy(), previas: &previas }).unwrap();
    let c = &p.carteras[0];
    // La cartera del mismo día de la señal se reemplaza, no cuenta como anterior.
    assert_eq!(c.previa.as_deref(), Some("2026-10-30"));
    let x = c.cambios.as_ref().unwrap();
    assert!(x.salen.contains(&"S01".to_string()) && x.mantienen.contains(&"S29".to_string()), "{x:?}");
    assert_eq!(c.seguimiento.len(), 1);
    let s = &c.seguimiento[0];
    assert_eq!((s.fecha_senal.as_str(), s.entrada.as_str(), s.hasta.as_str(), s.cerrada), ("2026-10-30", "2026-11-02", "2026-12-17", false));
    assert!(s.rendimiento.is_finite() && s.rendimiento_spy.is_finite() && (s.cobertura - 1.0).abs() < 1e-12);
}

#[test]
fn too_few_stocks_with_a_signal_is_an_error() {
    let (mut empresas, series) = mundo("2026-12-17");
    for k in 0..40 {
        empresas.push(Empresa { simbolo: format!("X{k:02}"), ..Default::default() });
    }
    let e = calcular(&config(), &Entrada { empresas: &empresas, series: &series, hoy: hoy(), previas: &sin_previas() }).unwrap_err().to_string();
    assert!(e.contains("TOP-MOM-003"), "{e}");
}

#[test]
fn missing_factors_or_short_history_are_errors() {
    let (empresas, mut series) = mundo("2026-12-17");
    let completo = series.clone();
    series.remove("IWD");
    let e = calcular(&config(), &Entrada { empresas: &empresas, series: &series, hoy: hoy(), previas: &sin_previas() }).unwrap_err().to_string();
    assert!(e.contains("TOP-MOM-001"), "{e}");
    let mut corto = completo;
    for s in corto.values_mut() {
        s.retain(|d, _| d.as_str() >= "2025-01-01");
    }
    let e = calcular(&config(), &Entrada { empresas: &empresas, series: &corto, hoy: hoy(), previas: &sin_previas() }).unwrap_err().to_string();
    assert!(e.contains("TOP-MOM-002"), "{e}");
}

#[test]
fn every_configured_portfolio_is_built_from_the_same_signal() {
    let (empresas, series) = mundo("2026-12-17");
    let mut c = config();
    c.portfolios = vec![
        config::Portfolio { top_n: 8, max_weight: 0.25, max_sector_weight: 0.5 },
        config::Portfolio { top_n: 4, max_weight: 0.30, max_sector_weight: 0.5 },
    ];
    let p = calcular(&c, &Entrada { empresas: &empresas, series: &series, hoy: hoy(), previas: &sin_previas() }).unwrap();
    assert_eq!(p.carteras.iter().map(|x| x.acciones).collect::<Vec<_>>(), [8, 4]);
    let (grande, chica) = (&p.carteras[0], &p.carteras[1]);
    assert_eq!(grande.posiciones[0].ticker, chica.posiciones[0].ticker);
    assert!((chica.posiciones.iter().map(|x| x.peso).sum::<f64>() + chica.caja - 1.0).abs() < 1e-9);
}

#[test]
fn the_open_month_never_enters_the_signal() {
    // Aunque haya datos de diciembre, la señal es del cierre de noviembre.
    let (empresas, series) = mundo("2026-12-17");
    let a = calcular(&config(), &Entrada { empresas: &empresas, series: &series, hoy: hoy(), previas: &sin_previas() }).unwrap();
    let (_, otras) = mundo("2026-12-10");
    let b = calcular(&config(), &Entrada { empresas: &empresas, series: &otras, hoy: hoy(), previas: &sin_previas() }).unwrap();
    assert_eq!(a.fecha_senal, b.fecha_senal);
    let (ta, tb): (Vec<_>, Vec<_>) = (a.carteras[0].posiciones.iter().map(|x| &x.ticker).collect(), b.carteras[0].posiciones.iter().map(|x| &x.ticker).collect());
    assert_eq!(ta, tb);
}

#[test]
fn a_crowded_sector_is_limited_to_its_quota_and_the_next_best_fill_in() {
    let (mut empresas, series) = mundo("2026-12-17");
    // Las mejores por señal (k alto) son todas de un solo sector.
    for (k, e) in empresas.iter_mut().enumerate() {
        e.sector = if k >= 15 { "Tecnología".into() } else { "Salud".into() };
    }
    let p = calcular(&config(), &Entrada { empresas: &empresas, series: &series, hoy: hoy(), previas: &sin_previas() }).unwrap();
    let c = &p.carteras[0];
    assert_eq!((c.cupo_sector, c.posiciones.len()), (3, 6));
    let tec = c.posiciones.iter().filter(|x| x.sector == "Tecnología").count();
    assert_eq!(tec, 3);
    assert!(c.posiciones.iter().filter(|x| x.sector == "Salud").all(|x| x.ticker.as_str() < "S15"));
    assert!(c.caja < 1e-9, "{}", c.caja);
}

#[test]
fn quota_is_at_least_one_and_selection_stops_when_the_ranking_runs_out() {
    assert_eq!(cupo_por_sector(30, 0.25), 7);
    assert_eq!(cupo_por_sector(2, 0.1), 1);
    let r = ["a", "a", "a", "b"];
    assert_eq!(seleccionar(&r, 3, 2, |x| *x), [&"a", &"a", &"b"]);
    assert_eq!(seleccionar(&r, 4, 1, |x| *x), [&"a", &"b"]);
}
