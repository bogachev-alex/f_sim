//! Выбор замены (`REQ-M6-008`): усталость, жёлтая у защитника, счёт после 60-й.
//! Правила в порядке приоритета, решение детерминировано и без аллокаций.

use super::{line_of, Line, MAX_BENCH};
use crate::config::CoachConfig;
use crate::data::{Position, STARTERS};

/// Слот на поле глазами тренера.
#[derive(Clone, Copy, Debug, Default)]
pub struct SlotView {
    pub line: Option<Line>,
    pub fatigue: f32,
    pub yellow: bool,
    pub sent_off: bool,
    /// Атакующий навык (`finish`) и оборонительный (`tackle`).
    pub attack: f32,
    pub defend: f32,
}

/// Запасной глазами тренера: позиция и те же два навыка.
#[derive(Clone, Copy, Debug)]
pub struct BenchView {
    pub pos: Position,
    pub attack: f32,
    pub defend: f32,
}

/// Снимок состояния команды для чистого решения.
#[derive(Clone, Copy, Debug, Default)]
pub struct CoachView {
    pub minute: f32,
    pub score_diff: i32,
    /// Средняя сила атаки соперника 0–1.
    pub opp_attack: f32,
    pub slots: [SlotView; STARTERS],
    /// `None` — запасной уже выходил или его нет.
    pub bench: [Option<BenchView>; MAX_BENCH],
    pub subs_used: u8,
    pub windows_used: u8,
    pub last_sub_minute: Option<f32>,
    /// Перерыв: окно замены бесплатное.
    pub halftime: bool,
}

/// Замена: слот на поле и индекс запасного.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sub {
    pub slot: usize,
    pub bench_idx: usize,
}

/// Проверка лимитов замен, окон и минимального интервала.
fn window_open(view: &CoachView, cfg: &CoachConfig) -> bool {
    if view.subs_used >= cfg.max_subs {
        return false;
    }
    if view.halftime {
        return true;
    }
    if view.windows_used >= cfg.max_windows {
        return false;
    }
    view.last_sub_minute
        .is_none_or(|m| view.minute - m >= cfg.min_gap_s / 60.0)
}

/// Слот с наименьшей оценкой среди подходящих; при равенстве — меньший индекс.
fn pick_slot(
    view: &CoachView,
    want: impl Fn(&SlotView) -> bool,
    score: impl Fn(&SlotView) -> f32,
) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    for (i, s) in view.slots.iter().enumerate().skip(1) {
        if s.sent_off || !want(s) {
            continue;
        }
        let v = score(s);
        if best.is_none_or(|(bv, _)| v < bv) {
            best = Some((v, i));
        }
    }
    best.map(|(_, i)| i)
}

/// Запасной с наибольшей оценкой; при равенстве — меньший индекс.
fn pick_bench(
    view: &CoachView,
    want: impl Fn(&BenchView) -> bool,
    score: impl Fn(&BenchView) -> f32,
) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    for (i, b) in view.bench.iter().enumerate() {
        let Some(b) = b else { continue };
        if !want(b) {
            continue;
        }
        let v = score(b);
        if best.is_none_or(|(bv, _)| v > bv) {
            best = Some((v, i));
        }
    }
    best.map(|(_, i)| i)
}

/// (a) Самый уставший полевой после `fatigue_min_minute` — на лучшего в своей линии.
fn fatigue(view: &CoachView, cfg: &CoachConfig) -> Option<Sub> {
    if view.minute < cfg.fatigue_min_minute {
        return None;
    }
    let want = |s: &SlotView| s.line.is_some() && s.fatigue >= cfg.fatigue_threshold;
    let slot = pick_slot(view, want, |s| -s.fatigue)?;
    let line = view.slots[slot].line?;
    let bench_idx = pick_bench(
        view,
        |b| line_of(b.pos) == Some(line),
        |b| b.attack + b.defend,
    )?;
    Some(Sub { slot, bench_idx })
}

/// (b) Защитник с жёлтой после `yellow_minute`, если команда отстаёт или атака сильна.
fn yellow(view: &CoachView, cfg: &CoachConfig) -> Option<Sub> {
    if view.minute < cfg.yellow_minute {
        return None;
    }
    if view.score_diff >= 0 && view.opp_attack < cfg.yellow_risk_threshold {
        return None;
    }
    let want = |s: &SlotView| s.line == Some(Line::Def) && s.yellow;
    let slot = pick_slot(view, want, |s| s.defend)?;
    let bench_idx = pick_bench(view, |b| line_of(b.pos) == Some(Line::Def), |b| b.defend)?;
    Some(Sub { slot, bench_idx })
}

/// (c) Отставание после `trail_minute`: слабейший по атаке защитник/полузащитник —
/// на нападающего.
fn trailing(view: &CoachView, cfg: &CoachConfig) -> Option<Sub> {
    if view.score_diff >= 0 || view.minute < cfg.trail_minute {
        return None;
    }
    let want = |s: &SlotView| matches!(s.line, Some(Line::Def | Line::Mid));
    let slot = pick_slot(view, want, |s| s.attack)?;
    let bench_idx = pick_bench(view, |b| line_of(b.pos) == Some(Line::Fwd), |b| b.attack)?;
    Some(Sub { slot, bench_idx })
}

/// (d) Лидерство после `lead_minute`: нападающий — на защитника/полузащитника.
fn leading(view: &CoachView, cfg: &CoachConfig) -> Option<Sub> {
    if view.score_diff < 1 || view.minute < cfg.lead_minute {
        return None;
    }
    let want = |s: &SlotView| s.line == Some(Line::Fwd);
    let slot = pick_slot(view, want, |s| s.defend)?;
    let bench_idx = pick_bench(
        view,
        |b| matches!(line_of(b.pos), Some(Line::Def | Line::Mid)),
        |b| b.defend,
    )?;
    Some(Sub { slot, bench_idx })
}

/// Решение тренера на текущем тике: первая подходящая замена по приоритету.
pub fn choose(view: &CoachView, cfg: &CoachConfig) -> Option<Sub> {
    if !window_open(view, cfg) {
        return None;
    }
    fatigue(view, cfg)
        .or_else(|| yellow(view, cfg))
        .or_else(|| trailing(view, cfg))
        .or_else(|| leading(view, cfg))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embedded;

    fn view() -> CoachView {
        CoachView {
            minute: 80.0,
            ..CoachView::default()
        }
    }

    #[test]
    fn keeper_and_early_minute_are_excluded() {
        let c = embedded::config().unwrap();
        let mut v = view();
        v.slots[0].fatigue = 1.0;
        v.bench[0] = Some(BenchView {
            pos: Position::GK,
            attack: 0.5,
            defend: 0.5,
        });
        assert_eq!(choose(&v, &c.coach), None);
        v.minute = 10.0;
        v.slots[5] = SlotView {
            line: Some(Line::Mid),
            fatigue: 1.0,
            ..SlotView::default()
        };
        v.bench[1] = Some(BenchView {
            pos: Position::CM,
            attack: 0.5,
            defend: 0.5,
        });
        assert_eq!(choose(&v, &c.coach), None);
    }

    #[test]
    fn trailing_rule_prefers_forward() {
        let c = embedded::config().unwrap();
        let mut v = view();
        v.score_diff = -1;
        v.slots[5] = SlotView {
            line: Some(Line::Mid),
            attack: 0.6,
            ..SlotView::default()
        };
        v.bench[0] = Some(BenchView {
            pos: Position::ST,
            attack: 0.9,
            defend: 0.2,
        });
        assert_eq!(
            choose(&v, &c.coach),
            Some(Sub {
                slot: 5,
                bench_idx: 0
            })
        );
    }
}
