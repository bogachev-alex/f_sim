//! Прогон двух плеч фактора и парные эффекты (`REQ-M7-006`).

use super::config::Sensitivity;
use super::effect::{check, describe, paired, ExpectStatus, Paired};
use super::{Factor, Metric};
use crate::runner::{run_batch, BatchSpec, HomeMode, Tweak};
use fsim_core::attrs::Attr;
use fsim_core::config::{Config, Formations};
use fsim_gen::GenConfig;

/// Общие параметры прогона: конфиги, ожидания и число потоков.
pub struct RunCtx<'a> {
    pub cfg: &'a Config,
    pub gen_cfg: &'a GenConfig,
    pub formations: &'a Formations,
    pub sens: &'a Sensitivity,
    pub threads: usize,
}

/// Заполненность трибун в плече «дома»: без публики домашний фактор движка равен нулю
/// (мораль и уверенность растут пропорционально `crowd_fill`), а в `context.json` она 0.
const HOME_CROWD_FILL: f32 = 0.7;

/// Порог значения `home`: не меньше — A дома, иначе без домашней стороны.
const HOME_AT: f64 = 0.5;

/// Строка метрики: оба средних, эффект и статус ожидания.
#[derive(Clone, Debug, PartialEq)]
pub struct FactorRow {
    pub metric: Metric,
    pub paired: Paired,
    pub expected: Option<String>,
    pub status: Option<ExpectStatus>,
}

/// Все метрики одного фактора на общих seed.
#[derive(Clone, Debug, PartialEq)]
pub struct FactorResult {
    pub factor: Factor,
    pub low: f64,
    pub high: f64,
    pub rows: Vec<FactorRow>,
}

impl FactorResult {
    /// Строка метрики, если она посчитана.
    pub fn row(&self, metric: Metric) -> Option<&FactorRow> {
        self.rows.iter().find(|r| r.metric == metric)
    }

    /// Итоговый статус фактора: худший из значимых ожиданий.
    pub fn worst(&self) -> Option<ExpectStatus> {
        let rank = |s: ExpectStatus| match s {
            ExpectStatus::WrongSign => 5,
            ExpectStatus::TooLarge => 4,
            ExpectStatus::TooSmall => 3,
            ExpectStatus::Inconclusive => 2,
            ExpectStatus::Ok => 1,
            ExpectStatus::Info => 0,
        };
        self.rows
            .iter()
            .filter_map(|r| r.status)
            .max_by_key(|s| rank(*s))
    }
}

/// Параметр плеча для фактора.
fn arm(base: &BatchSpec, factor: &Factor, value: f64) -> BatchSpec {
    let mut s = base.clone();
    s.home = HomeMode::None;
    s.tweak = Tweak::default();
    match factor {
        Factor::Home => {
            if value >= HOME_AT {
                s.home = HomeMode::A;
                s.tweak.crowd = Some(HOME_CROWD_FILL);
            }
        }
        Factor::Rain => s.tweak.rain = Some(value as f32),
        Factor::Fatigue => {
            s.tweak.attr = Attr::from_name("stamina").map(|a| (a, value as f32));
        }
        Factor::Cohesion => s.tweak.cohesion = Some(value as f32),
        Factor::Familiarity => s.tweak.familiarity = Some(value as f32),
        Factor::Attr(name) => {
            s.tweak.attr = Attr::from_name(name).map(|a| (a, value as f32));
        }
    }
    s
}

fn values(recs: &[crate::record::MatchRecord], metric: Metric) -> Vec<f64> {
    recs.iter().map(|m| metric.value(m)).collect()
}

/// Сыграть оба плеча и посчитать все метрики.
pub fn run_factor(
    factor: &Factor,
    low: f64,
    high: f64,
    base: &BatchSpec,
    ctx: &RunCtx,
) -> Result<FactorResult, String> {
    let s_low = arm(base, factor, low);
    let s_high = arm(base, factor, high);
    let r_low = run_batch(&s_low, ctx.cfg, ctx.gen_cfg, ctx.formations, ctx.threads)?;
    let r_high = run_batch(&s_high, ctx.cfg, ctx.gen_cfg, ctx.formations, ctx.threads)?;
    let neutral = ctx.sens.is_neutral(factor);
    let expectations = ctx.sens.expectations(factor);
    let mut rows = Vec::with_capacity(Metric::ALL.len());
    for metric in Metric::ALL {
        let p = paired(&values(&r_low, metric), &values(&r_high, metric));
        let exp = expectations.iter().find(|e| e.metric == metric.id());
        let (expected, status) = match exp {
            None => (None, None),
            Some(e) if neutral => (Some(describe(e)), Some(ExpectStatus::Info)),
            Some(e) => (Some(describe(e)), Some(check(e, &p))),
        };
        rows.push(FactorRow {
            metric,
            paired: p,
            expected,
            status,
        });
    }
    Ok(FactorResult {
        factor: factor.clone(),
        low,
        high,
        rows,
    })
}

/// Все факторы `--all` с плечами по умолчанию из конфига.
pub fn run_all(base: &BatchSpec, ctx: &RunCtx) -> Result<Vec<FactorResult>, String> {
    let mut out = Vec::new();
    for factor in Factor::all() {
        let (low, high) = ctx.sens.defaults(&factor);
        out.push(run_factor(&factor, low, high, base, ctx)?);
    }
    Ok(out)
}
