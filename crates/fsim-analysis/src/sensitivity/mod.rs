//! Чувствительность исходов к одному фактору (`REQ-M7-006`, `docs/07-validation.md` §8).
//!
//! Фактор меняет ровно одну вещь в одинаковой паре составов; оба плеча играют на одних и
//! тех же seed, поэтому эффект считается парной разностью.

pub mod config;
pub mod effect;
pub mod html;
pub mod metric;
pub mod run;
pub mod text;

pub use config::Sensitivity;
pub use effect::{paired, ExpectStatus, Expectation, Paired, Sign};
pub use metric::Metric;
pub use run::{run_all, run_factor, FactorResult, FactorRow};

use fsim_core::attrs::{Attr, ATTR_COUNT};

/// Фактор эксперимента.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Factor {
    Home,
    Rain,
    Fatigue,
    Cohesion,
    Familiarity,
    /// Атрибут всех полевых и запасных A: `attr:<name>`.
    Attr(String),
}

impl Factor {
    /// Разбор имени; имя атрибута должно быть в `config/attributes.json`.
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "home" => Ok(Factor::Home),
            "rain" => Ok(Factor::Rain),
            "fatigue" => Ok(Factor::Fatigue),
            "cohesion" => Ok(Factor::Cohesion),
            "familiarity" => Ok(Factor::Familiarity),
            _ => match s.strip_prefix("attr:") {
                Some(name) if Attr::from_name(name).is_some() => Ok(Factor::Attr(name.into())),
                Some(name) => Err(format!(
                    "атрибут `{name}` не найден в config/attributes.json"
                )),
                None => Err(format!("неизвестный фактор `{s}`")),
            },
        }
    }

    /// Канонический идентификатор фактора.
    pub fn id(&self) -> String {
        match self {
            Factor::Home => "home".into(),
            Factor::Rain => "rain".into(),
            Factor::Fatigue => "fatigue".into(),
            Factor::Cohesion => "cohesion".into(),
            Factor::Familiarity => "familiarity".into(),
            Factor::Attr(name) => format!("attr:{name}"),
        }
    }

    /// Атрибут фактора, если он задаётся через атрибут.
    pub fn attr(&self) -> Option<Attr> {
        match self {
            Factor::Fatigue => Attr::from_name("stamina"),
            Factor::Attr(name) => Attr::from_name(name),
            _ => None,
        }
    }

    /// Все факторы для `--all`: именованные, затем все атрибуты в порядке конфига.
    pub fn all() -> Vec<Factor> {
        let mut out = vec![
            Factor::Home,
            Factor::Rain,
            Factor::Fatigue,
            Factor::Cohesion,
            Factor::Familiarity,
        ];
        out.extend(Attr::NAMES.iter().map(|n| Factor::Attr((*n).into())));
        out
    }
}

/// Имя атрибута по индексу — для проверок конфига.
pub fn attr_name(index: usize) -> Option<&'static str> {
    Attr::NAMES.get(index).copied()
}

/// Число атрибутов; тест конфига сверяет с `config/attributes.json`.
pub const ATTRS: usize = ATTR_COUNT;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_names_and_attrs() {
        assert_eq!(Factor::parse("home").unwrap(), Factor::Home);
        assert_eq!(Factor::parse("rain").unwrap(), Factor::Rain);
        assert_eq!(Factor::parse("fatigue").unwrap(), Factor::Fatigue);
        assert_eq!(Factor::parse("cohesion").unwrap(), Factor::Cohesion);
        assert_eq!(Factor::parse("familiarity").unwrap(), Factor::Familiarity);
        assert_eq!(
            Factor::parse("attr:pace").unwrap(),
            Factor::Attr("pace".into())
        );
        assert!(Factor::parse("attr:nonsense")
            .unwrap_err()
            .contains("nonsense"));
        assert!(Factor::parse("nonsense").is_err());
        assert_eq!(Factor::all().len(), 5 + ATTRS);
    }
}
