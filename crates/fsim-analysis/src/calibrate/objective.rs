//! Целевая функция калибровки: взвешенное отклонение валидации (`REQ-M8-001`).

use crate::validation::Validation;
use serde::{Deserialize, Serialize};

use super::config::Weights;

/// Слагаемое цели: имя и уже взвешенный вклад.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub name: String,
    pub value: f64,
}

/// Значение цели и разбивка по слагаемым (сумма частей равна `total`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Breakdown {
    pub total: f64,
    pub parts: Vec<Part>,
}

impl Breakdown {
    /// Цель для конфига, не прошедшего проверки.
    pub fn penalty(value: f64) -> Self {
        Breakdown {
            total: value,
            parts: vec![Part {
                name: "penalty".into(),
                value,
            }],
        }
    }

    /// Вклад слагаемого по имени.
    pub fn part(&self, name: &str) -> f64 {
        self.parts
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.value)
            .unwrap_or(0.0)
    }
}

/// `ln(1 + d)` — сглаженное отклонение.
fn term(d: f64) -> f64 {
    (1.0 + d.max(0.0)).ln()
}

fn range_dev(value: f64, lo: f64, hi: f64) -> f64 {
    let width = hi - lo;
    if width <= 0.0 {
        return 0.0;
    }
    if value < lo {
        (lo - value) / width
    } else if value > hi {
        (value - hi) / width
    } else {
        0.0
    }
}

fn range_centre(value: f64, lo: f64, hi: f64) -> f64 {
    let width = hi - lo;
    if width <= 0.0 {
        0.0
    } else {
        (value - 0.5 * (lo + hi)).abs() / width
    }
}

/// Посчитать цель для готовой валидации.
pub fn objective(v: &Validation, w: &Weights) -> Breakdown {
    let mut aggregates = 0.0;
    let mut ranges = 0.0;
    let mut centre = 0.0;
    for a in &v.aggregates {
        if let Some(value) = a.value {
            aggregates += term(range_dev(value, a.lo, a.hi));
            centre += range_centre(value, a.lo, a.hi);
        }
    }
    for r in &v.ranges {
        if let Some(value) = r.value {
            ranges += term(range_dev(value, r.lo, r.hi));
            centre += range_centre(value, r.lo, r.hi);
        }
    }
    let distributions: f64 = v
        .distributions
        .iter()
        .map(|d| {
            if d.max_ks <= 0.0 {
                0.0
            } else {
                term(((d.ks - d.max_ks) / d.max_ks).max(0.0))
            }
        })
        .sum();
    let orderings: f64 = v.orderings.iter().map(|o| term(!o.ok as u8 as f64)).sum();
    let pathologies: f64 = v
        .pathologies
        .iter()
        .map(|p| {
            if p.max <= 0.0 {
                0.0
            } else {
                term(((p.value - p.max) / p.max).max(0.0))
            }
        })
        .sum();
    let parts = vec![
        Part {
            name: "aggregates".into(),
            value: w.aggregates * aggregates,
        },
        Part {
            name: "distributions".into(),
            value: w.distributions * distributions,
        },
        Part {
            name: "ranges".into(),
            value: w.ranges * ranges,
        },
        Part {
            name: "orderings".into(),
            value: w.orderings * orderings,
        },
        Part {
            name: "pathologies".into(),
            value: w.pathologies * pathologies,
        },
        Part {
            name: "centre_pull".into(),
            value: w.centre_pull * centre,
        },
    ];
    let total = parts.iter().map(|p| p.value).sum();
    Breakdown { total, parts }
}
