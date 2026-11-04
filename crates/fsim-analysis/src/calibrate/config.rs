//! `config/calibration.json`: параметры поиска, пары стилей и веса цели (`REQ-M8-001`).

use serde::{Deserialize, Serialize};

/// Один калибруемый коэффициент: файл без `.json`, точечный путь и границы.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Param {
    pub file: String,
    pub path: String,
    pub lo: f64,
    pub hi: f64,
}

impl Param {
    /// Доля положения значения в `[lo, hi]`.
    pub fn norm(&self, value: f64) -> f64 {
        (value - self.lo) / (self.hi - self.lo)
    }

    /// Значение из доли `[0, 1]`.
    pub fn denorm(&self, x: f64) -> f64 {
        self.lo + x * (self.hi - self.lo)
    }

    /// Середина диапазона.
    pub fn mid(&self) -> f64 {
        0.5 * (self.lo + self.hi)
    }

    pub fn width(&self) -> f64 {
        self.hi - self.lo
    }
}

/// Пара стилей, на которой считается цель.
pub type Pair = [String; 2];

/// Оценка на общей выборке обучения.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvalConfig {
    pub matches_per_pair: usize,
    pub seed0: u64,
    pub seed_stride: u64,
    pub home: String,
}

/// Веса слагаемых цели.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weights {
    pub aggregates: f64,
    pub distributions: f64,
    pub ranges: f64,
    pub orderings: f64,
    pub pathologies: f64,
    pub centre_pull: f64,
    /// Множители веса отдельных агрегатов по `id` (по умолчанию 1): подчёркивают метрики, которые
    /// оптимизатор иначе приносит в жертву остальным.
    #[serde(default)]
    pub aggregate_boost: std::collections::BTreeMap<String, f64>,
}

/// Параметры CMA-ES.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CmaesConfig {
    pub population: usize,
    pub sigma0: f64,
    pub max_generations: usize,
    pub seed: u64,
    /// Значение цели при конфиге, не прошедшем проверки.
    pub penalty: f64,
}

/// Отложенная проверочная выборка.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Holdout {
    pub seed0: u64,
    pub matches_per_pair: usize,
    pub every: usize,
}

/// Корень `config/calibration.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Calibration {
    #[serde(default)]
    pub note: String,
    pub params: Vec<Param>,
    pub pairs: Vec<Pair>,
    pub eval: EvalConfig,
    pub weights: Weights,
    pub cmaes: CmaesConfig,
    pub holdout: Holdout,
}

impl Calibration {
    /// Разбор и проверка всех чисел и имён.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let c: Calibration =
            serde_json::from_str(json).map_err(|e| format!("calibration.json: {e}"))?;
        c.validate()?;
        Ok(c)
    }

    /// Загрузка файла с диска.
    pub fn from_file(path: &std::path::Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_json(&text)
    }

    /// Проверка диапазонов, пар, весов и размеров выборки.
    pub fn validate(&self) -> Result<(), String> {
        if self.params.is_empty() {
            return Err("calibration.json: пустой список params".into());
        }
        for p in &self.params {
            if p.file.trim().is_empty() || p.path.trim().is_empty() {
                return Err("calibration.json: пустой file или path".into());
            }
            if !p.lo.is_finite() || !p.hi.is_finite() || p.lo >= p.hi {
                return Err(format!(
                    "calibration.json: {}:{}: lo {} >= hi {}",
                    p.file, p.path, p.lo, p.hi
                ));
            }
        }
        if self.pairs.is_empty() {
            return Err("calibration.json: пустой список pairs".into());
        }
        for pair in &self.pairs {
            if pair[0].trim().is_empty() || pair[1].trim().is_empty() {
                return Err("calibration.json: пустое имя стиля в pairs".into());
            }
        }
        if !matches!(self.eval.home.as_str(), "none" | "alternate" | "A" | "B") {
            return Err(format!(
                "calibration.json: eval.home = `{}`, допустимо none|alternate|A|B",
                self.eval.home
            ));
        }
        if self.eval.matches_per_pair == 0 || self.eval.seed_stride == 0 {
            return Err("calibration.json: eval: нулевая выборка или seed_stride".into());
        }
        if self.cmaes.population < 4 {
            return Err("calibration.json: cmaes.population < 4".into());
        }
        if !self.cmaes.sigma0.is_finite() || self.cmaes.sigma0 <= 0.0 {
            return Err("calibration.json: cmaes.sigma0 <= 0".into());
        }
        if self.cmaes.max_generations == 0 {
            return Err("calibration.json: cmaes.max_generations = 0".into());
        }
        if !self.cmaes.penalty.is_finite() || self.cmaes.penalty <= 0.0 {
            return Err("calibration.json: cmaes.penalty <= 0".into());
        }
        if self.holdout.matches_per_pair == 0 || self.holdout.every == 0 {
            return Err("calibration.json: holdout: нулевая выборка или every".into());
        }
        for (name, w) in [
            ("aggregates", self.weights.aggregates),
            ("distributions", self.weights.distributions),
            ("ranges", self.weights.ranges),
            ("orderings", self.weights.orderings),
            ("pathologies", self.weights.pathologies),
            ("centre_pull", self.weights.centre_pull),
        ] {
            if !w.is_finite() || w < 0.0 {
                return Err(format!("calibration.json: вес {name} = {w}"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: &str = r#"{
      "params":[{"file":"decision","path":"pass.pressure_gain","lo":0.3,"hi":1.5}],
      "pairs":[["balanced","balanced"]],
      "eval":{"matches_per_pair":1,"seed0":1,"seed_stride":10,"home":"none"},
      "weights":{"aggregates":1,"distributions":1,"ranges":1,"orderings":1,
                 "pathologies":1,"centre_pull":0},
      "cmaes":{"population":4,"sigma0":0.2,"max_generations":1,"seed":1,"penalty":10},
      "holdout":{"seed0":2,"matches_per_pair":1,"every":1}
    }"#;

    #[test]
    fn minimal_config_parses_and_bad_variants_fail() {
        assert!(Calibration::from_json(MIN).is_ok());
        let unknown = MIN.replace("\"seed\":1", "\"seed\":1,\"bogus\":2");
        assert!(Calibration::from_json(&unknown).is_err());
        let bad_range = MIN.replace("\"lo\":0.3,\"hi\":1.5", "\"lo\":2.0,\"hi\":1.5");
        assert!(Calibration::from_json(&bad_range).is_err());
        let empty = MIN.replace("[[\"balanced\",\"balanced\"]]", "[]");
        assert!(Calibration::from_json(&empty).is_err());
    }

    #[test]
    fn normalisation_roundtrip() {
        let p = Param {
            file: "x".into(),
            path: "y".into(),
            lo: 2.0,
            hi: 12.0,
        };
        assert!((p.denorm(p.norm(7.0)) - 7.0).abs() < 1e-12);
    }
}
