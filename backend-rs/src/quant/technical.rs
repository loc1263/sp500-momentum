// Indicadores técnicos (RSI, MACD, estocástico, ADX, OBV) y su score.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use super::series::*;
use crate::stats::{self, gmin};

pub const DAY_YEAR: usize = 252;

pub const TECHNICAL_GROUPS: [&str; 4] = ["tendencia", "impulso", "volumen", "posicion"];

#[derive(Debug, Clone, Default)]
pub struct Bars {
    pub high: Vec<f64>,
    pub low: Vec<f64>,
    pub close: Vec<f64>,
    pub volume: Vec<f64>,
}

pub fn rsi(close: &[f64], n: usize) -> Vec<f64> {
    let delta = diff(close);
    let gain = wilder(&clip_lower(&delta, 0.0), n);
    let neg: Vec<f64> = delta.iter().map(|v| -v).collect();
    let loss = wilder(&clip_lower(&neg, 0.0), n);
    zip2(&gain, &loss, |g, l| {
        let l = if l == 0.0 { NAN } else { l };
        let mut ratio = 1.0 + g / l;
        if ratio.is_nan() {
            ratio = f64::INFINITY;
        }
        100.0 - 100.0 / ratio
    })
}

pub fn macd(close: &[f64], fast: usize, slow: usize, signal: usize) -> (Vec<f64>, Vec<f64>) {
    let line = zip2(&ema_span(close, fast), &ema_span(close, slow), |a, b| a - b);
    let sig = ema_span(&line, signal);
    let hist = zip2(&line, &sig, |a, b| a - b);
    (line, hist)
}

pub fn stochastic(high: &[f64], low: &[f64], close: &[f64], n: usize, smooth: usize) -> Vec<f64> {
    let (lowest, highest) = (rolling_min(low, n), rolling_max(high, n));
    let k: Vec<f64> = (0..close.len())
        .map(|i| {
            let rng = highest[i] - lowest[i];
            let rng = if rng == 0.0 { NAN } else { rng };
            100.0 * (close[i] - lowest[i]) / rng
        })
        .collect();
    rolling_mean(&k, smooth)
}

pub fn adx(high: &[f64], low: &[f64], close: &[f64], n: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let up = diff(high);
    let down: Vec<f64> = diff(low).iter().map(|v| -v).collect();
    let plus_cond: Vec<bool> = (0..up.len()).map(|i| up[i] > down[i] && up[i] > 0.0).collect();
    let minus_cond: Vec<bool> = (0..up.len()).map(|i| down[i] > up[i] && down[i] > 0.0).collect();
    let (plus, minus) = (where_cond(&up, &plus_cond, 0.0), where_cond(&down, &minus_cond, 0.0));
    let prev = shift(close, 1);
    let tr: Vec<f64> = (0..close.len())
        .map(|i| {
            let mut t = NAN;
            for v in [high[i] - low[i], (high[i] - prev[i]).abs(), (low[i] - prev[i]).abs()] {
                if !v.is_nan() && (t.is_nan() || v > t) {
                    t = v;
                }
            }
            t
        })
        .collect();
    let atr = wilder(&tr, n);
    let (wp, wm) = (wilder(&plus, n), wilder(&minus, n));
    let plus_di: Vec<f64> = (0..atr.len()).map(|i| 100.0 * wp[i] / atr[i]).collect();
    let minus_di: Vec<f64> = (0..atr.len()).map(|i| 100.0 * wm[i] / atr[i]).collect();
    let dx: Vec<f64> = (0..atr.len())
        .map(|i| {
            let sum = plus_di[i] + minus_di[i];
            let sum = if sum == 0.0 { NAN } else { sum };
            100.0 * (plus_di[i] - minus_di[i]).abs() / sum
        })
        .collect();
    (wilder(&dx, n), plus_di, minus_di)
}

pub fn obv(close: &[f64], volume: &[f64]) -> Vec<f64> {
    let flow: Vec<f64> = diff(close)
        .iter()
        .zip(volume)
        .map(|(d, v)| {
            let s = sign(*d);
            (if s.is_nan() { 0.0 } else { s }) * v
        })
        .collect();
    cumsum(&flow)
}

/// Puntaje de 0 a 1 que sube hasta `peak` y baja a la mitad hacia `top` (RSI, estocástico, MFI).
fn peak_score(value: f64, low: f64, peak: f64, top: f64) -> f64 {
    if value <= peak {
        clip_both((value - low) / (peak - low), 0.0, 1.0)
    } else {
        1.0 - 0.5 * clip_both((value - peak) / (top - peak), 0.0, 1.0)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TechInd {
    pub close: f64,
    pub ema20: f64,
    pub ema50: f64,
    pub ema200: f64,
    pub macd: f64,
    pub macd_signal: f64,
    pub macd_hist: f64,
    pub macd_hist_3d: f64,
    pub rsi: f64,
    pub stoch: f64,
    pub pct_b: f64,
    pub adx: f64,
    pub plus_di: f64,
    pub minus_di: f64,
    pub obv: f64,
    pub obv_ema: f64,
    pub obv_20d: f64,
    pub mfi: f64,
    pub high52: f64,
    pub low52: f64,
}

impl TechInd {
    fn nans() -> Self {
        TechInd {
            close: NAN, ema20: NAN, ema50: NAN, ema200: NAN, macd: NAN, macd_signal: NAN, macd_hist: NAN, macd_hist_3d: NAN, rsi: NAN,
            stoch: NAN, pct_b: NAN, adx: NAN, plus_di: NAN, minus_di: NAN, obv: NAN, obv_ema: NAN, obv_20d: NAN, mfi: NAN, high52: NAN, low52: NAN,
        }
    }
}

fn tail(x: &[f64], n: usize) -> &[f64] {
    &x[x.len().saturating_sub(n)..]
}

fn zero_nan(v: f64) -> f64 {
    if v == 0.0 {
        NAN
    } else {
        v
    }
}

pub fn compute_indicators(b: &Bars) -> TechInd {
    let n = DAY_YEAR + 60;
    let (high, low, close, volume) = (tail(&b.high, n), tail(&b.low, n), tail(&b.close, n), tail(&b.volume, n));
    if tail(close, DAY_YEAR).iter().any(|v| v.is_nan()) || close.len() < DAY_YEAR {
        return TechInd::nans();
    }
    let (ema20, ema50, ema200) = (ema_span(close, 20), ema_span(close, 50), ema_span(close, 200));
    let (line, hist) = macd(close, 12, 26, 9);
    let (sma20, std20) = (rolling_mean(close, 20), rolling_std(close, 20));
    let (adx_line, plus_di, minus_di) = adx(high, low, close, 14);
    let flow = obv(close, volume);
    let li = close.len() - 1;
    let pct_b = (close[li] - (sma20[li] - 2.0 * std20[li])) / zero_nan(4.0 * std20[li]);
    TechInd {
        close: close[li],
        ema20: last(&ema20),
        ema50: last(&ema50),
        ema200: last(&ema200),
        macd: last(&line),
        macd_signal: last(&line) - last(&hist),
        macd_hist: last(&hist),
        macd_hist_3d: last(&shift(&hist, 3)),
        rsi: last(&rsi(close, 14)),
        stoch: last(&stochastic(high, low, close, 14, 3)),
        pct_b,
        adx: last(&adx_line),
        plus_di: last(&plus_di),
        minus_di: last(&minus_di),
        obv: last(&flow),
        obv_ema: last(&ema_span(&flow, 20)),
        obv_20d: last(&shift(&flow, 20)),
        mfi: rohoo::mfi_skip_nan(high, low, close, volume, 14).map_or(NAN, |m| last(&m)),
        high52: last(&rolling_max(high, DAY_YEAR)),
        low52: last(&rolling_min(low, DAY_YEAR)),
    }
}

fn b2f(b: bool) -> f64 {
    f64::from(u8::from(b))
}

#[derive(Debug, Clone, Copy)]
pub struct TechnicalScore {
    pub groups: [f64; 4],
    pub group_mean: f64,
    pub technical: f64,
    pub rsi: f64,
    pub macd_hist: f64,
    pub vs_ema50: f64,
    pub vs_ema200: f64,
}

pub fn score_one(ind: &TechInd) -> TechnicalScore {
    let c = ind.close;
    let alignment = stats::mean(&[b2f(c > ind.ema20), b2f(c > ind.ema50), b2f(c > ind.ema200), b2f(ind.ema20 > ind.ema50), b2f(ind.ema50 > ind.ema200)]);
    let mut direction = 0.5 + 0.5 * sign(ind.plus_di - ind.minus_di) * (gmin(ind.adx, 50.0) / 50.0);
    if ind.adx.is_nan() {
        direction = NAN;
    }
    let macd_votes = stats::mean(&[b2f(ind.macd > ind.macd_signal), b2f(ind.macd > 0.0), b2f(ind.macd_hist > ind.macd_hist_3d)]);
    let mut groups = [
        stats::mean_skip_nan(&[alignment, direction]),
        stats::mean_skip_nan(&[macd_votes, peak_score(ind.rsi, 30.0, 70.0, 100.0), peak_score(ind.stoch, 0.0, 80.0, 100.0), clip_both(ind.pct_b, 0.0, 1.0)]),
        stats::mean_skip_nan(&[(b2f(ind.obv > ind.obv_ema) + b2f(ind.obv > ind.obv_20d)) / 2.0, peak_score(ind.mfi, 30.0, 70.0, 100.0)]),
        stats::mean_skip_nan(&[c / ind.high52, (c - ind.low52) / zero_nan(ind.high52 - ind.low52)]),
    ];
    let measured = !c.is_nan() && !ind.ema200.is_nan() && !ind.high52.is_nan();
    let mut out_groups = [NAN; 4];
    for (i, g) in groups.iter_mut().enumerate() {
        if !measured {
            *g = NAN;
        }
        out_groups[i] = *g * 100.0;
    }
    TechnicalScore {
        groups: out_groups,
        group_mean: stats::mean(&groups),
        technical: NAN,
        rsi: ind.rsi,
        macd_hist: ind.macd_hist / c,
        vs_ema50: c / ind.ema50 - 1.0,
        vs_ema200: c / ind.ema200 - 1.0,
    }
}

/// Convierte el promedio de grupos de cada acción en su percentil dentro del universo (0 a 100).
pub fn technical_rank(scores: &mut [TechnicalScore]) {
    let means: Vec<f64> = scores.iter().map(|s| s.group_mean).collect();
    for (s, r) in scores.iter_mut().zip(stats::rank_pct(&means, true)) {
        s.technical = r * 100.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bars(n: usize, f: impl Fn(usize) -> f64) -> Bars {
        let close: Vec<f64> = (0..n).map(&f).collect();
        Bars { high: close.iter().map(|c| c * 1.01).collect(), low: close.iter().map(|c| c * 0.99).collect(), close, volume: vec![1000.0; n] }
    }

    #[test]
    fn rsi_hits_100_on_a_straight_climb_and_0_on_a_fall() {
        let up: Vec<f64> = (0..40).map(|i| 100.0 + i as f64).collect();
        assert!((last(&rsi(&up, 14)) - 100.0).abs() < 1e-9);
        let down: Vec<f64> = (0..40).map(|i| 200.0 - i as f64).collect();
        assert!(last(&rsi(&down, 14)).abs() < 1e-9);
    }

    #[test]
    fn short_or_gappy_history_gives_nan_indicators() {
        assert!(compute_indicators(&bars(100, |i| 100.0 + i as f64)).close.is_nan());
        let mut b = bars(300, |i| 100.0 + i as f64);
        b.close[290] = NAN;
        assert!(compute_indicators(&b).ema200.is_nan());
    }

    #[test]
    fn a_steady_uptrend_scores_high_and_ranks_above_a_downtrend() {
        let up = compute_indicators(&bars(320, |i| 100.0 * 1.003f64.powi(i as i32)));
        let down = compute_indicators(&bars(320, |i| 100.0 * 0.997f64.powi(i as i32)));
        assert!(up.close > up.ema50 && up.ema50 > up.ema200);
        let mut s = [score_one(&up), score_one(&down), score_one(&TechInd::nans())];
        assert!(s[0].group_mean > 0.7, "{:?}", s[0]);
        assert!(s[2].group_mean.is_nan());
        technical_rank(&mut s);
        assert_eq!(s[0].technical, 100.0);
        assert_eq!(s[1].technical, 50.0);
        assert!(s[2].technical.is_nan());
        assert!(s[0].vs_ema50 > 0.0 && s[1].vs_ema200 < 0.0);
    }

    #[test]
    fn peak_score_rises_then_halves() {
        assert_eq!(peak_score(30.0, 30.0, 70.0, 100.0), 0.0);
        assert_eq!(peak_score(70.0, 30.0, 70.0, 100.0), 1.0);
        assert_eq!(peak_score(100.0, 30.0, 70.0, 100.0), 0.5);
        assert!(peak_score(f64::NAN, 30.0, 70.0, 100.0).is_nan());
    }

    #[test]
    fn obv_and_stochastic_basics() {
        assert_eq!(obv(&[1.0, 2.0, 1.0, 1.0], &[10.0, 10.0, 5.0, 7.0]), vec![0.0, 10.0, 5.0, 5.0]);
        let h = [2.0, 3.0, 4.0];
        let l = [1.0, 1.0, 2.0];
        let c = [1.5, 2.0, 4.0];
        let k = stochastic(&h, &l, &c, 2, 1);
        assert!((k[2] - 100.0 * (4.0 - 1.0) / (4.0 - 1.0)).abs() < 1e-9);
    }
}
