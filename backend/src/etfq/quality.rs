// Score de calidad de los ETFs con percentiles por categoría, mezclado con el momentum.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::BTreeMap;

pub const EXCLUDED_TER: &str = "ter";
pub const EXCLUDED_AUM: &str = "aum";

#[derive(Debug, Clone)]
pub struct QualityInput {
    pub ticker: String,
    pub category: String,
    pub score: f64,
    pub ter: Option<f64>,
    pub aum: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct QualityParams {
    pub max_ter: f64,
    pub min_aum: f64,
    pub weight: f64,
    pub ter_weight: f64,
    pub aum_weight: f64,
}

#[derive(Debug, Clone, Default)]
pub struct QualityRow {
    pub ticker: String,
    pub rank: usize,
    pub ter_pct: Option<f64>,
    pub aum_pct: Option<f64>,
    pub quality: Option<f64>,
    pub momentum: Option<f64>,
    pub fin: Option<f64>,
    pub excluded: Vec<String>,
}

/// Percentil de cada valor con los empates en el rango medio (0 a 100).
fn mid_rank_percentiles(values: &[f64], higher_better: bool) -> Vec<f64> {
    values
        .iter()
        .map(|v| {
            let (mut worse, mut same) = (0.0, 0.0);
            for w in values {
                if w == v {
                    same += 1.0;
                } else if (w < v) == higher_better {
                    worse += 1.0;
                }
            }
            (worse + same / 2.0) / values.len() as f64 * 100.0
        })
        .collect()
}

pub fn score_quality(input: &[QualityInput], p: &QualityParams) -> Vec<QualityRow> {
    let mut rows: Vec<QualityRow> = input.iter().map(|e| QualityRow { ticker: e.ticker.clone(), ..Default::default() }).collect();
    let mut eligible = Vec::new();
    for (i, e) in input.iter().enumerate() {
        if e.ter.is_some_and(|t| p.max_ter > 0.0 && t > p.max_ter) {
            rows[i].excluded.push(EXCLUDED_TER.into());
        }
        if e.aum.is_some_and(|a| p.min_aum > 0.0 && a < p.min_aum) {
            rows[i].excluded.push(EXCLUDED_AUM.into());
        }
        if rows[i].excluded.is_empty() {
            eligible.push(i);
        }
    }
    let scores: Vec<f64> = eligible.iter().map(|&i| input[i].score).collect();
    for (k, pct) in mid_rank_percentiles(&scores, true).into_iter().enumerate() {
        rows[eligible[k]].momentum = Some(pct);
    }
    let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for &i in &eligible {
        groups.entry(&input[i].category).or_default().push(i);
    }
    for group in groups.values() {
        percentiles_of(group, input, &mut rows, |e| e.ter, false, |r, v| r.ter_pct = Some(v));
        percentiles_of(group, input, &mut rows, |e| e.aum, true, |r, v| r.aum_pct = Some(v));
    }
    let (mut tw, mut aw) = (p.ter_weight, p.aum_weight);
    if tw < 0.0 || aw < 0.0 || tw + aw == 0.0 {
        (tw, aw) = (1.0, 1.0);
    }
    let w = p.weight.clamp(0.0, 1.0);
    let mut ranked = Vec::new();
    for &i in &eligible {
        let r = &mut rows[i];
        let (mut sum, mut weights) = (0.0, 0.0);
        if let Some(t) = r.ter_pct {
            sum += tw * t;
            weights += tw;
        }
        if let Some(a) = r.aum_pct {
            sum += aw * a;
            weights += aw;
        }
        if weights == 0.0 {
            continue;
        }
        let q = sum / weights;
        r.quality = Some(q);
        r.fin = Some((1.0 - w) * r.momentum.expect("momentum") + w * q);
        ranked.push(i);
    }
    ranked.sort_by(|&a, &b| rows[b].fin.expect("final").total_cmp(&rows[a].fin.expect("final")));
    for (pos, i) in ranked.into_iter().enumerate() {
        rows[i].rank = pos + 1;
    }
    rows
}

fn percentiles_of(
    group: &[usize],
    input: &[QualityInput],
    rows: &mut [QualityRow],
    get: impl Fn(&QualityInput) -> Option<f64>,
    higher_better: bool,
    set: impl Fn(&mut QualityRow, f64),
) {
    let with: Vec<(usize, f64)> = group.iter().filter_map(|&i| get(&input[i]).map(|v| (i, v))).collect();
    let values: Vec<f64> = with.iter().map(|(_, v)| *v).collect();
    for (k, pct) in mid_rank_percentiles(&values, higher_better).into_iter().enumerate() {
        set(&mut rows[with[k].0], pct);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inp(t: &str, cat: &str, score: f64, ter: Option<f64>, aum: Option<f64>) -> QualityInput {
        QualityInput { ticker: t.into(), category: cat.into(), score, ter, aum }
    }

    fn params(weight: f64) -> QualityParams {
        QualityParams { max_ter: 0.5, min_aum: 100e6, weight, ter_weight: 4.0, aum_weight: 1.0 }
    }

    #[test]
    fn percentiles_use_mid_rank_for_ties() {
        let p = mid_rank_percentiles(&[1.0, 2.0, 3.0], true);
        assert!((p[0] - 100.0 / 6.0).abs() < 1e-9 && p[1] == 50.0 && (p[2] - 100.0 * 2.5 / 3.0).abs() < 1e-9);
        assert_eq!(mid_rank_percentiles(&[5.0, 5.0], true), vec![50.0, 50.0]);
        assert_eq!(mid_rank_percentiles(&[0.1, 0.2], false)[0], 100.0 * 1.5 / 2.0);
    }

    #[test]
    fn filters_then_blends_quality_inside_each_category() {
        let rows = score_quality(
            &[
                inp("CHEAP", "A", 1.0, Some(0.05), Some(1e9)),
                inp("DEAR", "A", 2.0, Some(0.40), Some(5e9)),
                inp("HIGHTER", "A", 9.0, Some(0.90), Some(5e9)),
                inp("TINY", "A", 9.0, Some(0.10), Some(1e6)),
                inp("NOQ", "B", 3.0, None, None),
            ],
            &params(0.5),
        );
        assert_eq!(rows[2].excluded, ["ter"]);
        assert_eq!(rows[3].excluded, ["aum"]);
        assert_eq!(rows[4].quality, None);
        assert_eq!(rows[4].rank, 0);
        // CHEAP: TER pct 75 (mejor), AUM pct 25 -> calidad (4x75+25)/5 = 65.
        assert!((rows[0].quality.unwrap() - 65.0).abs() < 1e-9);
        assert!(rows[0].fin.is_some() && rows[1].fin.is_some());
        let first = rows.iter().position(|r| r.rank == 1).unwrap();
        assert!(rows[first].fin.unwrap() >= rows[1 - first].fin.unwrap());
    }

    #[test]
    fn invalid_weights_fall_back_to_equal() {
        let mut p = params(2.0);
        p.ter_weight = -1.0;
        let rows = score_quality(&[inp("A", "X", 1.0, Some(0.1), Some(1e9))], &p);
        assert!((rows[0].fin.unwrap() - rows[0].quality.unwrap()).abs() < 1e-9);
    }
}
