//! Цели `docs/07-validation.md` §1, §2, §9 и сравнение с фактом (`REQ-M7-003`, `REQ-M7-004`).

use serde::{Deserialize, Serialize};

mod check;

const EMBEDDED: &str = include_str!("../../../config/targets.json");

/// Файл целей: агрегаты §1, распределения §2, диапазоны, порядки и пороги патологий §9.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Targets {
    /// Справка о статусе чисел: порядок величины, уточняется по FBref/Metrica.
    #[serde(default)]
    pub note: String,
    pub aggregates: Vec<Target>,
    #[serde(default)]
    pub distributions: Vec<DistTarget>,
    #[serde(default)]
    pub ranges: Vec<RangeTarget>,
    #[serde(default)]
    pub orderings: Vec<OrderTarget>,
    #[serde(default)]
    pub pathologies: Vec<PathTarget>,
}

/// Цель одного агрегата.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub label: String,
    pub lo: f64,
    pub hi: f64,
}

/// Цель распределения: эталонные доли и порог KS.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DistTarget {
    pub id: String,
    pub label: String,
    pub bins: Vec<String>,
    pub reference: Vec<f64>,
    pub max_ks: f64,
}

/// Цель скалярного диапазона.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RangeTarget {
    pub id: String,
    pub label: String,
    pub lo: f64,
    pub hi: f64,
}

/// Булев порядок (например, CM дальше CB).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderTarget {
    pub id: String,
    pub label: String,
}

/// Порог патологии: красный при значении выше `max`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathTarget {
    pub id: String,
    pub label: String,
    pub max: f64,
}

/// Положение факта относительно цели.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Low,
    High,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Low => "низко",
            Status::High => "высоко",
        }
    }
}

/// Статус факта: границы включительно.
pub fn status(lo: f64, hi: f64, fact: f64) -> Status {
    if fact < lo {
        Status::Low
    } else if fact > hi {
        Status::High
    } else {
        Status::Ok
    }
}

impl Targets {
    /// Разбор и проверка: диапазоны, уникальность id, доли эталонов и пороги.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let t: Targets = serde_json::from_str(json).map_err(|e| format!("targets.json: {e}"))?;
        check::validate(&t)?;
        Ok(t)
    }

    /// Встроенный `config/targets.json` (работает из любого каталога).
    pub fn embedded() -> Result<Self, String> {
        Self::from_json(EMBEDDED)
    }

    pub fn get(&self, id: &str) -> Option<&Target> {
        self.aggregates.iter().find(|t| t.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_ids_are_unique() {
        let t = Targets::embedded().unwrap();
        for (i, a) in t.aggregates.iter().enumerate() {
            assert!(!t.aggregates[..i].iter().any(|b| b.id == a.id));
        }
    }

    #[test]
    fn range_must_be_ordered() {
        let json = r#"{"aggregates":[{"id":"x","label":"x","lo":3.0,"hi":2.0}]}"#;
        assert!(Targets::from_json(json).is_err());
    }
}
