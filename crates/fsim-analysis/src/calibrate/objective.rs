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

/// `ln(1 + d)` — сглаженное отклонение для распределений и порядков.
fn term(d: f64) -> f64 {
    (1.0 + d.max(0.0)).ln()
}

/// Нижняя граница значения под логарифмом относительно границы: порядка тысячной доли.
const LOG_FLOOR: f64 = 1.0e-3;

/// Верхний предел вклада одной патологии (в кратностях порога): иначе одно значение
/// заглушает остальные.
const PATHOLOGY_CAP: f64 = 5.0;

/// Отклонение от диапазона в «удвоениях»: во сколько раз значение ниже `lo` или выше `hi`,
/// `log2`. Агрегаты разных порядков (голы, доли) сравнимы, а выигрыш от «0,5 вместо 50 ударов»
/// не теряется под логарифмом расстояния.
fn range_dev(value: f64, lo: f64, hi: f64) -> f64 {
    if lo <= 0.0 || hi <= 0.0 {
        return 0.0;
    }
    if value < lo {
        (lo / value.max(lo * LOG_FLOOR)).log2()
    } else if value > hi {
        (value / hi).log2()
    } else {
        0.0
    }
}

/// Удаление значения от середины диапазона в «удвоениях».
fn range_centre(value: f64, lo: f64, hi: f64) -> f64 {
    let mid = 0.5 * (lo + hi);
    if mid <= 0.0 {
        return 0.0;
    }
    (value.max(mid * LOG_FLOOR) / mid).log2().abs()
}

/// Посчитать цель для готовой валидации.
pub fn objective(v: &Validation, w: &Weights) -> Breakdown {
    let mut aggregates = 0.0;
    let mut ranges = 0.0;
    let mut centre = 0.0;
    for a in &v.aggregates {
        if let Some(value) = a.value {
            let boost = w.aggregate_boost.get(&a.id).copied().unwrap_or(1.0);
            aggregates += boost * range_dev(value, a.lo, a.hi);
            centre += range_centre(value, a.lo, a.hi);
        }
    }
    for r in &v.ranges {
        if let Some(value) = r.value {
            ranges += range_dev(value, r.lo, r.hi);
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
                ((p.value - p.max) / p.max).clamp(0.0, PATHOLOGY_CAP)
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
