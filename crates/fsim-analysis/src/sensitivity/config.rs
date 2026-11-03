//! `config/sensitivity.json`: значения плеч и ожидания (`REQ-M7-006`).

use super::effect::{Expectation, Sign};
use super::{Factor, Metric};
use fsim_core::attrs::Attr;
use serde::Deserialize;
use std::collections::BTreeMap;

const EMBEDDED: &str = include_str!("../../../../config/sensitivity.json");
const NAMED: [&str; 5] = ["home", "rain", "fatigue", "cohesion", "familiarity"];

/// Значения плеч и ожидания одного фактора.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactorConfig {
    pub low: f64,
    pub high: f64,
    pub expectations: Vec<Expectation>,
}

/// Корень `config/sensitivity.json`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sensitivity {
    /// Пояснение к числам, не влияет на расчёт.
    #[serde(default)]
    pub note: String,
    /// Плечи по умолчанию для `attr:<name>`.
    pub default_low: f64,
    pub default_high: f64,
    /// Именованные факторы и необязательные переопределения `attr:<name>`.
    pub factors: BTreeMap<String, FactorConfig>,
    /// Ожидания по умолчанию для атрибутов.
    pub attr_expectations: Vec<Expectation>,
    /// Атрибуты без ожидаемого знака: статус `info`.
    pub neutral_attrs: Vec<String>,
}

impl Sensitivity {
    pub fn from_json(json: &str) -> Result<Self, String> {
        let s: Sensitivity =
            serde_json::from_str(json).map_err(|e| format!("sensitivity.json: {e}"))?;
        s.validate()?;
        Ok(s)
    }

    pub fn embedded() -> Result<Self, String> {
        Self::from_json(EMBEDDED)
    }

    /// Плечи фактора: собственные или общие для атрибутов.
    pub fn defaults(&self, factor: &Factor) -> (f64, f64) {
        match self.factors.get(&factor.id()) {
            Some(fc) => (fc.low, fc.high),
            None => (self.default_low, self.default_high),
        }
    }

    /// Ожидания фактора.
    pub fn expectations(&self, factor: &Factor) -> &[Expectation] {
        match self.factors.get(&factor.id()) {
            Some(fc) => &fc.expectations,
            None => &self.attr_expectations,
        }
    }

    /// Атрибут в списке нейтральных: знак не проверяется.
    pub fn is_neutral(&self, factor: &Factor) -> bool {
        match factor {
            Factor::Attr(name) => self.neutral_attrs.iter().any(|n| n == name),
            _ => false,
        }
    }

    fn validate(&self) -> Result<(), String> {
        in_unit(self.default_low, "default_low")?;
        in_unit(self.default_high, "default_high")?;
        for name in NAMED {
            if !self.factors.contains_key(name) {
                return Err(format!("sensitivity.json: нет фактора `{name}`"));
            }
        }
        for (key, fc) in &self.factors {
            Factor::parse(key)?;
            in_unit(fc.low, &format!("{key}.low"))?;
            in_unit(fc.high, &format!("{key}.high"))?;
            check_expectations(&fc.expectations, key)?;
        }
        check_expectations(&self.attr_expectations, "attr_expectations")?;
        for name in &self.neutral_attrs {
            if Attr::from_name(name).is_none() {
                return Err(format!(
                    "sensitivity.json: нейтральный атрибут `{name}` не найден"
                ));
            }
        }
        Ok(())
    }
}

fn in_unit(v: f64, what: &str) -> Result<(), String> {
    if v.is_finite() && (0.0..=1.0).contains(&v) {
        Ok(())
    } else {
        Err(format!("sensitivity.json: {what} = {v} вне 0–1"))
    }
}

fn check_expectations(list: &[Expectation], what: &str) -> Result<(), String> {
    for e in list {
        if Metric::from_id(&e.metric).is_none() {
            return Err(format!(
                "sensitivity.json: {what}: неизвестная метрика `{}`",
                e.metric
            ));
        }
        if let Some(sign) = &e.sign {
            if Sign::parse(sign).is_none() {
                return Err(format!(
                    "sensitivity.json: {what}: знак `{sign}` не + или -"
                ));
            }
        }
        if !e.min_abs.is_finite() || e.min_abs < 0.0 {
            return Err(format!("sensitivity.json: {what}: min_abs = {}", e.min_abs));
        }
        if !e.max_abs.is_finite() || e.min_abs > e.max_abs {
            return Err(format!(
                "sensitivity.json: {what}: min_abs {} > max_abs {}",
                e.min_abs, e.max_abs
            ));
        }
    }
    Ok(())
}
