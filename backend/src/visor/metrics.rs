// Métricas del Visor: rendimientos de 1 a 12 meses y de 1 a 5 años, YTD, drawdown, volatilidad, beta, distancia al máximo de 52
// semanas, precio contra la media de 200 ruedas y dividend yield.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::BTreeMap;

use chrono::{Duration, NaiveDate};

use crate::stats;

pub const TRADING_DAYS: usize = 252;
pub const MONTH_DAYS: usize = 21;
const MA_DAYS: usize = 200;

pub const MONTHS: [usize; 12] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
pub const YEARS: [usize; 4] = [1, 2, 3, 5];
pub const REL_YEARS: [usize; 2] = [1, 3];

#[derive(Debug, Clone, Default)]
pub struct Series {
    pub dates: Vec<String>,
    pub close: Vec<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct Returns {
    pub dates: Vec<String>,
    pub r: Vec<f64>,
}

/// Retornos diarios de la serie; con `last` > 0 se quedan solo los últimos `last`.
pub fn returns_of(s: &Series, last: usize) -> Returns {
    if s.close.len() < 2 {
        return Returns::default();
    }
    let (mut dates, mut r) = (s.dates[1..].to_vec(), stats::pct_change(&s.close));
    if last > 0 && r.len() > last {
        dates = dates[dates.len() - last..].to_vec();
        r = r[r.len() - last..].to_vec();
    }
    Returns { dates, r }
}

/// Un NaN o infinito no es un dato: queda `None`.
fn ptr(v: f64) -> Option<f64> {
    v.is_finite().then_some(v)
}

pub fn period_return(p: &[f64], n: usize) -> Option<f64> {
    if p.len() <= n {
        return None;
    }
    ptr((p[p.len() - 1] / p[p.len() - 1 - n] - 1.0) * 100.0)
}

/// Rendimiento (%) desde el último cierre del año anterior.
pub fn ytd(s: &Series) -> Option<f64> {
    let last_date = s.dates.last()?;
    let year = &last_date[..4];
    let i = s.dates.iter().rposition(|d| &d[..4] < year)?;
    ptr((s.close[s.close.len() - 1] / s.close[i] - 1.0) * 100.0)
}

/// Rendimiento (%) de cada año calendario completo: el último cierre del año contra el último del anterior. El año en curso (el de la
/// última fecha) no se incluye, y un año sin cierre propio o sin cierre del anterior tampoco.
pub fn calendar_returns(s: &Series) -> BTreeMap<i32, f64> {
    let mut out = BTreeMap::new();
    let Some(last) = s.dates.last() else { return out };
    let mut last_close: BTreeMap<i32, f64> = BTreeMap::new();
    for (i, d) in s.dates.iter().enumerate() {
        if let Ok(y) = d[..4].parse::<i32>() {
            last_close.insert(y, s.close[i]);
        }
    }
    let current: i32 = last[..4].parse().unwrap_or(0);
    for (y, c) in &last_close {
        if let Some(prev) = last_close.get(&(y - 1)) {
            if *y < current {
                out.insert(*y, (c / prev - 1.0) * 100.0);
            }
        }
    }
    out
}

/// Acumula (%) y anualiza (%) los rendimientos anuales de los años `from..=to`; `None` si falta alguno.
pub fn compound_returns(cal: &BTreeMap<i32, f64>, from: i32, to: i32) -> (Option<f64>, Option<f64>) {
    let mut growth = 1.0;
    for y in from..=to {
        let Some(r) = cal.get(&y) else { return (None, None) };
        growth *= 1.0 + r / 100.0;
    }
    (ptr((growth - 1.0) * 100.0), ptr((growth.powf(1.0 / (to - from + 1) as f64) - 1.0) * 100.0))
}

pub fn max_drawdown(p: &[f64]) -> f64 {
    let (mut worst, mut peak) = (0.0f64, f64::NEG_INFINITY);
    for x in p {
        peak = stats::gmax(peak, *x);
        worst = stats::gmin(worst, x / peak - 1.0);
    }
    worst * 100.0
}

#[derive(Debug, Clone, Default)]
pub struct Metrics {
    pub ytd: Option<f64>,
    pub ret_months: BTreeMap<usize, Option<f64>>,
    pub ret_years: BTreeMap<usize, Option<f64>>,
    pub volatility: Option<f64>,
    pub beta: Option<f64>,
    pub cagr3: Option<f64>,
    pub max_drawdown: Option<f64>,
    pub dist_max52: Option<f64>,
    pub vs_ma200: Option<f64>,
    pub div_yield: Option<f64>,
    /// Rendimiento (%) de cada año calendario completo de la serie.
    pub cal_years: BTreeMap<i32, f64>,
}

fn tail(p: &[f64], n: usize) -> &[f64] {
    if p.len() <= n {
        p
    } else {
        &p[p.len() - n..]
    }
}

pub fn compute(s: &Series, divs: &BTreeMap<String, f64>, spy: &Returns) -> Option<Metrics> {
    let n = s.close.len();
    if n < 2 {
        return None;
    }
    let (p, last) = (&s.close, s.close[n - 1]);
    let mut m = Metrics {
        ytd: ytd(s),
        dist_max52: ptr((last / tail(p, TRADING_DAYS).iter().copied().fold(f64::NEG_INFINITY, stats::gmax) - 1.0) * 100.0),
        max_drawdown: ptr(max_drawdown(tail(p, TRADING_DAYS * 5 + 1))),
        div_yield: ptr(dividend_yield(s, divs)),
        cal_years: calendar_returns(s),
        ..Default::default()
    };
    if n >= MA_DAYS {
        m.vs_ma200 = ptr((last / stats::mean(tail(p, MA_DAYS)) - 1.0) * 100.0);
    }
    for k in MONTHS {
        m.ret_months.insert(k, period_return(p, MONTH_DAYS * k));
    }
    for y in YEARS {
        m.ret_years.insert(y, period_return(p, TRADING_DAYS * y));
    }
    if n > TRADING_DAYS * 3 {
        let r3 = returns_of(s, TRADING_DAYS * 3);
        m.volatility = ptr(stats::std(&r3.r) * (TRADING_DAYS as f64).sqrt() * 100.0);
        m.cagr3 = ptr(((last / p[n - TRADING_DAYS * 3 - 1]).powf(1.0 / 3.0) - 1.0) * 100.0);
        m.beta = beta(&r3, spy);
    }
    Some(m)
}

/// Suma de dividendos de los últimos 365 días sobre el último precio (%).
fn dividend_yield(s: &Series, divs: &BTreeMap<String, f64>) -> f64 {
    let Some(end) = s.dates.last().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()) else { return 0.0 };
    let from = (end - Duration::days(365)).format("%Y-%m-%d").to_string();
    let sum: f64 = divs.iter().filter(|(d, _)| **d > from).map(|(_, v)| v).sum();
    sum / s.close[s.close.len() - 1] * 100.0
}

fn beta(r: &Returns, spy: &Returns) -> Option<f64> {
    let by_spy: BTreeMap<&str, f64> = spy.dates.iter().map(String::as_str).zip(spy.r.iter().copied()).collect();
    let (mut x, mut y) = (Vec::new(), Vec::new());
    for (i, d) in r.dates.iter().enumerate() {
        if let Some(v) = by_spy.get(d.as_str()) {
            x.push(r.r[i]);
            y.push(*v);
        }
    }
    if x.len() <= TRADING_DAYS || !(stats::std(&spy.r) > 0.0) {
        return None;
    }
    let (mx, my) = (stats::mean(&x), stats::mean(&y));
    let (mut cov, mut vy) = (0.0, 0.0);
    for i in 0..x.len() {
        cov += (x[i] - mx) * (y[i] - my);
        vy += (y[i] - my) * (y[i] - my);
    }
    (vy != 0.0).then(|| cov / vy).and_then(ptr)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use chrono::{Datelike, Weekday};

    pub fn series(start: &str, values: &[f64]) -> Series {
        let mut d = NaiveDate::parse_from_str(start, "%Y-%m-%d").unwrap();
        let mut s = Series::default();
        for v in values {
            while matches!(d.weekday(), Weekday::Sat | Weekday::Sun) {
                d += Duration::days(1);
            }
            s.dates.push(d.format("%Y-%m-%d").to_string());
            s.close.push(*v);
            d += Duration::days(1);
        }
        s
    }

    fn near(got: Option<f64>, want: f64) {
        assert!(got.is_some_and(|g| (g - want).abs() < 1e-9), "{got:?} != {want}");
    }

    #[test]
    fn period_return_needs_enough_history() {
        let p = [100.0, 110.0, 121.0];
        near(period_return(&p, 1), 10.0);
        near(period_return(&p, 2), 21.0);
        assert!(period_return(&[100.0, 110.0], 2).is_none());
    }

    #[test]
    fn ytd_uses_the_last_close_of_the_previous_year() {
        let s = series("2025-12-29", &[100.0, 100.0, 120.0, 150.0]);
        assert_eq!((&s.dates[2][..4], &s.dates[3][..4]), ("2025", "2026"));
        near(ytd(&s), 25.0);
        assert!(ytd(&series("2026-01-05", &[100.0, 110.0])).is_none());
    }

    #[test]
    fn drawdown_calendar_and_compound() {
        assert!((max_drawdown(&[100.0, 80.0, 90.0, 120.0, 90.0]) + 25.0).abs() < 1e-9);
        let s = Series {
            dates: ["2022-12-30", "2023-12-29", "2024-12-31", "2025-06-02"].map(String::from).to_vec(),
            close: vec![100.0, 110.0, 99.0, 150.0],
        };
        let cal = calendar_returns(&s);
        assert_eq!(cal.keys().copied().collect::<Vec<_>>(), [2023, 2024]);
        let (cum, ann) = compound_returns(&cal, 2023, 2024);
        near(cum, -1.0);
        assert!(ann.unwrap() < 0.0);
        assert_eq!(compound_returns(&cal, 2022, 2024), (None, None));
    }

    #[test]
    fn beta_of_a_series_twice_as_volatile_as_spy_is_two() {
        let n = TRADING_DAYS * 3 + 10;
        let (mut spy, mut twice) = (vec![100.0], vec![100.0]);
        for i in 1..n {
            let r = 0.01 * (i as f64).sin();
            spy.push(spy[i - 1] * (1.0 + r));
            twice.push(twice[i - 1] * (1.0 + 2.0 * r));
        }
        let (s, rf) = (series("2020-01-01", &twice), series("2020-01-01", &spy));
        let m = compute(&s, &BTreeMap::new(), &returns_of(&rf, TRADING_DAYS * 3)).unwrap();
        assert!(m.beta.is_some_and(|b| (b - 2.0).abs() < 0.01), "{:?}", m.beta);
        assert!(m.volatility.is_some() && m.cagr3.is_some() && m.vs_ma200.is_some());
    }

    #[test]
    fn short_history_leaves_the_long_metrics_empty() {
        let divs = BTreeMap::from([("2026-01-06".to_string(), 1.0)]);
        let m = compute(&series("2026-01-05", &[100.0, 101.0, 102.0]), &divs, &Returns::default()).unwrap();
        assert!(m.beta.is_none() && m.volatility.is_none() && m.vs_ma200.is_none() && m.ret_years[&1].is_none());
        near(m.div_yield, 1.0 / 102.0 * 100.0);
        assert!(compute(&series("2026-01-05", &[100.0]), &BTreeMap::new(), &Returns::default()).is_none());
    }
}
