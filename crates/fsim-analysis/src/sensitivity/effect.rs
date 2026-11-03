//! Парные эффекты и проверка ожиданий (`docs/07-validation.md` §8, `REQ-M7-006`).

use crate::aggregate::{ci95, mean};
use serde::Deserialize;

/// Точечные оценки плеч, парная разность и половина 95% интервала разности.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paired {
    pub low_mean: f64,
    pub high_mean: f64,
    pub effect: f64,
    pub ci: f64,
}

/// Парный эффект `high − low` по совпадающим индексам.
pub fn paired(low: &[f64], high: &[f64]) -> Paired {
    let n = low.len().min(high.len());
    let low = &low[..n];
    let high = &high[..n];
    let diffs: Vec<f64> = low.iter().zip(high).map(|(l, h)| h - l).collect();
    Paired {
        low_mean: mean(low),
        high_mean: mean(high),
        effect: mean(&diffs),
        ci: ci95(&diffs),
    }
}

/// Ожидаемый знак эффекта.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Plus,
    Minus,
}

impl Sign {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "+" => Some(Sign::Plus),
            "-" => Some(Sign::Minus),
            _ => None,
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Sign::Plus => "+",
            Sign::Minus => "-",
        }
    }
}

/// Вид проверки: абсолютный эффект или отношение `high / low`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpectKind {
    #[default]
    Absolute,
    /// Для `goals_per_match`: отношение средних не ниже `min_abs`.
    RatioMin,
}

/// Ожидание по метрике из `config/sensitivity.json`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expectation {
    pub metric: String,
    #[serde(default)]
    pub kind: ExpectKind,
    #[serde(default)]
    pub sign: Option<String>,
    pub min_abs: f64,
    #[serde(default = "default_max_abs")]
    pub max_abs: f64,
}

fn default_max_abs() -> f64 {
    1.0e9
}

/// Статус проверки ожидания.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectStatus {
    Ok,
    WrongSign,
    TooSmall,
    TooLarge,
    Inconclusive,
    Info,
}

impl ExpectStatus {
    pub fn label(self) -> &'static str {
        match self {
            ExpectStatus::Ok => "ok",
            ExpectStatus::WrongSign => "не тот знак",
            ExpectStatus::TooSmall => "мало",
            ExpectStatus::TooLarge => "много",
            ExpectStatus::Inconclusive => "неясно",
            ExpectStatus::Info => "инфо",
        }
    }
}

/// Проверить эффект против ожидания. `sign: None` — справочная строка без требования.
pub fn check(exp: &Expectation, p: &Paired) -> ExpectStatus {
    match exp.kind {
        ExpectKind::RatioMin => {
            let ratio = if p.low_mean > 0.0 {
                p.high_mean / p.low_mean
            } else {
                f64::INFINITY
            };
            if ratio < exp.min_abs {
                ExpectStatus::TooSmall
            } else if ratio > exp.max_abs {
                ExpectStatus::TooLarge
            } else {
                ExpectStatus::Ok
            }
        }
        ExpectKind::Absolute => {
            let Some(sign) = exp.sign.as_deref().and_then(Sign::parse) else {
                return ExpectStatus::Info;
            };
            let lo = p.effect - p.ci;
            let hi = p.effect + p.ci;
            if lo <= 0.0 && hi >= 0.0 {
                return ExpectStatus::Inconclusive;
            }
            let right = match sign {
                Sign::Plus => p.effect > 0.0,
                Sign::Minus => p.effect < 0.0,
            };
            if !right {
                return ExpectStatus::WrongSign;
            }
            let a = p.effect.abs();
            if a < exp.min_abs {
                ExpectStatus::TooSmall
            } else if a > exp.max_abs {
                ExpectStatus::TooLarge
            } else {
                ExpectStatus::Ok
            }
        }
    }
}

/// Человеческое описание ожидания для таблицы.
pub fn describe(exp: &Expectation) -> String {
    match exp.kind {
        ExpectKind::RatioMin => format!("≥ {:.2}×", exp.min_abs),
        ExpectKind::Absolute => match exp.sign.as_deref().and_then(Sign::parse) {
            None => "инфо".into(),
            Some(s) if exp.max_abs >= 1.0e9 => format!("{} ≥ {:.2}", s.text(), exp.min_abs),
            Some(s) => format!("{} {:.2}–{:.2}", s.text(), exp.min_abs, exp.max_abs),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exp(sign: Option<&str>, min_abs: f64, max_abs: f64) -> Expectation {
        Expectation {
            metric: "goal_diff".into(),
            kind: ExpectKind::Absolute,
            sign: sign.map(str::to_string),
            min_abs,
            max_abs,
        }
    }

    fn p(effect: f64, ci: f64) -> Paired {
        Paired {
            low_mean: 1.0,
            high_mean: 1.0 + effect,
            effect,
            ci,
        }
    }

    #[test]
    fn paired_mean_and_ci_are_hand_computable() {
        let r = paired(&[0.0, 2.0, 4.0], &[1.0, 4.0, 6.0]);
        assert!((r.low_mean - 2.0).abs() < 1e-9);
        assert!((r.high_mean - 11.0 / 3.0).abs() < 1e-9);
        // разности 1, 2, 2: среднее 5/3, выборочная дисперсия 1/3.
        assert!((r.effect - 5.0 / 3.0).abs() < 1e-9);
        let var: f64 = 1.0 / 3.0;
        assert!((r.ci - 1.96 * var.sqrt() / 3f64.sqrt()).abs() < 1e-9);
        let zero = paired(&[1.0, 2.0], &[1.0, 2.0]);
        assert_eq!(zero.effect, 0.0);
        assert_eq!(zero.ci, 0.0);
    }

    #[test]
    fn every_status_branch() {
        assert_eq!(
            check(&exp(Some("+"), 0.1, 0.5), &p(0.3, 0.05)),
            ExpectStatus::Ok
        );
        assert_eq!(
            check(&exp(Some("+"), 0.0, 0.5), &p(-0.3, 0.05)),
            ExpectStatus::WrongSign
        );
        assert_eq!(
            check(&exp(Some("+"), 0.2, 0.5), &p(0.1, 0.01)),
            ExpectStatus::TooSmall
        );
        assert_eq!(
            check(&exp(Some("+"), 0.0, 0.2), &p(0.3, 0.01)),
            ExpectStatus::TooLarge
        );
        assert_eq!(
            check(&exp(Some("+"), 0.0, 0.5), &p(0.1, 0.2)),
            ExpectStatus::Inconclusive
        );
        assert_eq!(
            check(&exp(None, 0.0, 0.5), &p(0.3, 0.01)),
            ExpectStatus::Info
        );
        let ratio = Expectation {
            metric: "goals_per_match".into(),
            kind: ExpectKind::RatioMin,
            sign: None,
            min_abs: 0.7,
            max_abs: 5.0,
        };
        let mut q = p(0.0, 0.1);
        q.low_mean = 10.0;
        q.high_mean = 10.0;
        q.effect = 0.0;
        assert_eq!(check(&ratio, &q), ExpectStatus::Ok);
        q.high_mean = 4.0;
        assert_eq!(check(&ratio, &q), ExpectStatus::TooSmall);
    }
}
