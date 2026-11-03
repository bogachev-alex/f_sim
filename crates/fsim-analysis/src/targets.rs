//! Цели §1 `docs/07-validation.md` и сравнение с фактом (`REQ-M7-003`).

use serde::{Deserialize, Serialize};

const EMBEDDED: &str = include_str!("../../../config/targets.json");

/// Файл целей: только список агрегатов.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Targets {
    pub aggregates: Vec<Target>,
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
    /// Разбор и проверка: `lo < hi`, идентификаторы уникальны и непусты.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let t: Targets = serde_json::from_str(json).map_err(|e| format!("targets.json: {e}"))?;
        if t.aggregates.is_empty() {
            return Err("targets.json: пустой список агрегатов".into());
        }
        for (i, a) in t.aggregates.iter().enumerate() {
            if a.id.is_empty() {
                return Err(format!("targets.json: пустой id в записи {i}"));
            }
            if a.lo >= a.hi || a.lo.is_nan() || a.hi.is_nan() {
                return Err(format!(
                    "targets.json: `{}`: lo = {}, hi = {}, нужно lo < hi",
                    a.id, a.lo, a.hi
                ));
            }
            if t.aggregates[..i].iter().any(|b| b.id == a.id) {
                return Err(format!("targets.json: повтор id `{}`", a.id));
            }
        }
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
