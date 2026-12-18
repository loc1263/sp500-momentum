// Ensambla el reporte de ETFs uniendo momentum, calidad y categoría en el payload final.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use super::quality::{score_quality, QualityInput, QualityParams};
use super::{Fund, NO_CATEGORY};
use crate::config;
use crate::etf::Scores;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub max_ter: f64,
    pub min_aum_millions: f64,
    pub quality_weight: f64,
    pub ter_weight: f64,
    pub aum_weight: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Issuer {
    pub name: String,
    pub funds: usize,
    pub ranked: usize,
    pub scored: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Row {
    pub rank: Option<usize>,
    pub ticker: String,
    pub name: String,
    pub issuer: String,
    pub category: String,
    pub group_size: usize,
    #[serde(default)]
    pub momentum_rank: usize,
    #[serde(default)]
    pub momentum_score: f64,
    pub returns: BTreeMap<String, f64>,
    pub ter: Option<f64>,
    pub aum: Option<f64>,
    #[serde(default)]
    pub ter_pct: Option<f64>,
    #[serde(default)]
    pub aum_pct: Option<f64>,
    pub quality: Option<f64>,
    pub momentum: Option<f64>,
    #[serde(rename = "final")]
    pub fin: Option<f64>,
    pub excluded: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Payload {
    pub as_of: String,
    #[serde(default)]
    pub generated_at: String,
    pub horizons: Vec<i64>,
    pub risk_free: Option<String>,
    pub settings: Settings,
    pub issuers: Vec<Issuer>,
    pub not_ranked: usize,
    pub rows: Vec<Row>,
}

impl Payload {
    pub fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(self)
    }
}

pub struct Params<'a> {
    pub config: &'a config::Etfq,
    pub horizons: Vec<i64>,
    pub not_ranked: usize,
}

pub fn assemble(funds: &[Fund], scores: &Scores, categories: &HashMap<String, String>, listed: &HashMap<String, usize>, p: &Params, as_of: &str, generated_at: &str) -> Payload {
    let by_ticker: HashMap<&str, &Fund> = funds.iter().map(|f| (f.ticker.as_str(), f)).collect();
    let c = p.config;
    let (tw, aw) = if c.quality_weights.len() == 2 { (c.quality_weights[0], c.quality_weights[1]) } else { (1.0, 1.0) };
    let category_of = |t: &str| categories.get(t).filter(|c| !c.is_empty()).cloned().unwrap_or_else(|| NO_CATEGORY.to_string());
    let input: Vec<QualityInput> = scores
        .rows
        .iter()
        .map(|s| {
            let f = by_ticker[s.ticker.as_str()];
            QualityInput { ticker: s.ticker.clone(), category: category_of(&s.ticker), score: s.score, ter: f.ter, aum: f.aum }
        })
        .collect();
    let scored = score_quality(&input, &QualityParams { max_ter: c.max_ter, min_aum: c.min_aum_millions * 1e6, weight: c.quality_weight, ter_weight: tw, aum_weight: aw });

    let mut group_size: HashMap<&str, usize> = HashMap::new();
    for (i, q) in scored.iter().enumerate() {
        if q.excluded.is_empty() {
            *group_size.entry(&input[i].category).or_default() += 1;
        }
    }
    let (mut ranked_by, mut scored_by): (HashMap<&str, usize>, HashMap<&str, usize>) = (HashMap::new(), HashMap::new());
    let mut rows: Vec<Row> = Vec::with_capacity(scores.rows.len());
    for (i, s) in scores.rows.iter().enumerate() {
        let (q, f) = (&scored[i], by_ticker[s.ticker.as_str()]);
        if q.rank > 0 {
            *scored_by.entry(&f.issuer).or_default() += 1;
        }
        *ranked_by.entry(&f.issuer).or_default() += 1;
        rows.push(Row {
            rank: (q.rank > 0).then_some(q.rank),
            ticker: s.ticker.clone(),
            name: f.name.clone(),
            issuer: f.issuer.clone(),
            category: input[i].category.clone(),
            group_size: group_size.get(input[i].category.as_str()).copied().unwrap_or(0),
            momentum_rank: s.rank,
            momentum_score: s.score,
            returns: s.returns.iter().map(|(h, v)| (h.to_string(), *v)).collect(),
            ter: f.ter,
            aum: f.aum,
            ter_pct: q.ter_pct,
            aum_pct: q.aum_pct,
            quality: q.quality,
            momentum: q.momentum,
            fin: q.fin,
            excluded: q.excluded.clone(),
        });
    }
    rows.sort_by(|x, y| match (x.rank, y.rank) {
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => x.momentum_rank.cmp(&y.momentum_rank),
    });
    let issuers = c
        .families
        .iter()
        .map(|fam| if fam.label.is_empty() { fam.name.as_str() } else { fam.label.as_str() })
        .filter(|name| listed.get(*name).copied().unwrap_or(0) > 0)
        .map(|name| Issuer { name: name.to_string(), funds: listed[name], ranked: ranked_by.get(name).copied().unwrap_or(0), scored: scored_by.get(name).copied().unwrap_or(0) })
        .collect();
    Payload {
        as_of: as_of.into(),
        generated_at: generated_at.into(),
        horizons: p.horizons.clone(),
        risk_free: (!scores.risk_free.is_empty()).then(|| scores.risk_free.clone()),
        settings: Settings { max_ter: c.max_ter, min_aum_millions: c.min_aum_millions, quality_weight: c.quality_weight, ter_weight: tw, aum_weight: aw },
        issuers,
        not_ranked: p.not_ranked,
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::etf::Score;

    fn score(t: &str, rank: usize, s: f64) -> Score {
        Score { ticker: t.into(), rank, score: s, returns: BTreeMap::from([(3, 0.1), (12, 0.2), (6, 0.15)]), vol: 0.2, max_dd: -0.1, sma_dist: 0.02 }
    }

    fn fund(t: &str, issuer: &str, ter: f64, aum: f64) -> Fund {
        Fund { ticker: t.into(), name: format!("{t} fund"), issuer: issuer.into(), ter: Some(ter), aum: Some(aum) }
    }

    #[test]
    fn rows_are_ranked_first_then_excluded_by_momentum() {
        let cfg = Config::default();
        let funds = [fund("AAA", "iShares", 0.05, 5e9), fund("BBB", "iShares", 0.90, 5e9), fund("CCC", "Vanguard", 0.10, 5e9)];
        let scores = Scores { rows: vec![score("BBB", 1, 3.0), score("AAA", 2, 2.0), score("CCC", 3, 1.0)], risk_free: "VUSB".into(), cash_like: vec![] };
        let listed = HashMap::from([("iShares".to_string(), 2), ("Vanguard".to_string(), 1)]);
        let p = assemble(&funds, &scores, &HashMap::from([("AAA".to_string(), "Large Blend".to_string())]), &listed, &Params { config: &cfg.etfq, horizons: vec![3, 6, 12], not_ranked: 4 }, "2026-12-17", "t");
        assert_eq!(p.rows.iter().map(|r| r.ticker.as_str()).collect::<Vec<_>>(), ["AAA", "CCC", "BBB"]);
        assert_eq!(p.rows[2].excluded, ["ter"]);
        assert_eq!(p.rows[2].rank, None);
        assert_eq!(p.rows[0].category, "Large Blend");
        assert_eq!(p.rows[1].category, NO_CATEGORY);
        assert_eq!(p.risk_free.as_deref(), Some("VUSB"));
        assert_eq!(p.issuers[0].name, "iShares");
        assert_eq!((p.issuers[0].ranked, p.issuers[0].scored), (2, 1));
        let json: serde_json::Value = serde_json::from_str(&p.json().unwrap()).unwrap();
        assert!(json["rows"][2]["rank"].is_null());
        let keys: Vec<&String> = json["rows"][0]["returns"].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["12", "3", "6"]);
        assert!(json["rows"][0]["final"].is_number());
    }
}
