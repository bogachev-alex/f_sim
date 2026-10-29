//! Отладочный блок кадра для визуализатора (`REQ-M5-005`): командные намерения, топ-4
//! кандидата решения владельца и активные рывки. Только чтение состояния матча.

use crate::info::{
    CANDIDATE_FIELDS, DEBUG_CANDIDATES, DEBUG_FIELDS, DEBUG_RUNS, DECISION_FIELDS, RUN_FIELDS,
    TEAM_INTENT_FIELDS,
};
use fsim_core::decision::{Decision, Kind, NO_SLOT, SLOTS};
use fsim_core::intent::{Attack, Defence};
use fsim_core::live_match::LiveMatch;
use fsim_core::positioning::team_to_world;
use fsim_core::runs::RunKind;
use fsim_core::sink::FrameSink;

const INTENTS: usize = 0;
const DECISION: usize = 2 * TEAM_INTENT_FIELDS as usize;
const CANDIDATES: usize = DECISION + DECISION_FIELDS as usize;
const RUNS: usize = CANDIDATES + DEBUG_CANDIDATES as usize * CANDIDATE_FIELDS as usize;

/// Индексы видов решений по порядку объявления `decision::Kind`.
fn kind_index(kind: Kind) -> f32 {
    match kind {
        Kind::PassFeet => 0.0,
        Kind::PassSpace => 1.0,
        Kind::Through => 2.0,
        Kind::Long => 3.0,
        Kind::Dribble => 4.0,
        Kind::Shield => 5.0,
        Kind::Clearance => 6.0,
        Kind::Shot => 7.0,
    }
}

/// Индексы намерений по порядку объявления `intent::{Attack, Defence}`.
fn attack_index(a: Attack) -> f32 {
    match a {
        Attack::ProgressLeft => 0.0,
        Attack::ProgressCentre => 1.0,
        Attack::ProgressRight => 2.0,
        Attack::SwitchPlay => 3.0,
        Attack::Recycle => 4.0,
        Attack::FastBreak => 5.0,
        Attack::Overload => 6.0,
    }
}

fn defence_index(d: Defence) -> f32 {
    match d {
        Defence::Press => 0.0,
        Defence::HoldBlock => 1.0,
        Defence::ShiftToFlank => 2.0,
        Defence::TouchlineTrap => 3.0,
        Defence::Retreat => 4.0,
    }
}

/// Индексы видов рывков по порядку объявления `runs::RunKind`.
fn run_kind_index(kind: RunKind) -> f32 {
    match kind {
        RunKind::Behind => 0.0,
        RunKind::Overlap => 1.0,
        RunKind::Check => 2.0,
    }
}

/// Пустой блок: нет решения, нет намерений, слоты-заглушки.
pub fn pads() -> [f32; DEBUG_FIELDS as usize] {
    let mut out = [-1.0; DEBUG_FIELDS as usize];
    for i in 0..DEBUG_CANDIDATES as usize {
        out[CANDIDATES + i * CANDIDATE_FIELDS as usize + 1] = 255.0;
    }
    for t in 0..2 {
        for r in 0..DEBUG_RUNS as usize {
            out[RUNS + (t * DEBUG_RUNS as usize + r) * RUN_FIELDS as usize] = 255.0;
        }
    }
    out
}

/// Глобальный индекс игрока или 255, если адресат не задан.
fn global_slot(team: usize, slot: u8) -> f32 {
    if slot == NO_SLOT {
        255.0
    } else {
        (team * SLOTS + slot as usize) as f32
    }
}

/// Индекс выбранного кандидата в `top` (по совпадению всех полей) или -1.
fn chosen_index(d: &Decision) -> i32 {
    let c = &d.chosen;
    d.top[..d.n_top]
        .iter()
        .position(|t| t.kind == c.kind && t.slot == c.slot && t.dir == c.dir && t.u == c.u)
        .map_or(-1, |i| i as i32)
}

fn fill_intents<S: FrameSink>(m: &LiveMatch<S>, out: &mut [f32; DEBUG_FIELDS as usize]) {
    for team in 0..2 {
        let i = INTENTS + team * TEAM_INTENT_FIELDS as usize;
        let intent = m.intent(team);
        out[i] = attack_index(intent.attack);
        out[i + 1] = defence_index(intent.defence);
    }
}

fn fill_decision<S: FrameSink>(m: &LiveMatch<S>, out: &mut [f32; DEBUG_FIELDS as usize]) {
    let Some(d) = m.last_decision.as_ref() else {
        return;
    };
    let half = m.half_len();
    let team = m.decision_team as usize;
    out[DECISION] = m.decision_tick as f32;
    out[DECISION + 1] = team as f32;
    out[DECISION + 2] = chosen_index(d) as f32;
    for (i, c) in d.top[..d.n_top.min(DEBUG_CANDIDATES as usize)]
        .iter()
        .enumerate()
    {
        let o = CANDIDATES + i * CANDIDATE_FIELDS as usize;
        let p = team_to_world(team, c.point, half);
        out[o] = kind_index(c.kind);
        out[o + 1] = global_slot(team, c.slot);
        out[o + 2] = p.x;
        out[o + 3] = p.y;
        out[o + 4] = c.u;
        out[o + 5] = c.p;
    }
}

fn fill_runs<S: FrameSink>(m: &LiveMatch<S>, out: &mut [f32; DEBUG_FIELDS as usize]) {
    let half = m.half_len();
    for team in 0..2 {
        let active = m.runs(team).active;
        for (i, run) in active.iter().enumerate() {
            let Some(run) = run else {
                continue;
            };
            let o = RUNS + (team * DEBUG_RUNS as usize + i) * RUN_FIELDS as usize;
            let p = team_to_world(team, run.target, half);
            out[o] = (team * SLOTS + run.slot as usize) as f32;
            out[o + 1] = run_kind_index(run.kind);
            out[o + 2] = p.x;
            out[o + 3] = p.y;
        }
    }
}

/// Собирает отладочный блок текущего состояния матча.
pub fn block<S: FrameSink>(m: &LiveMatch<S>) -> [f32; DEBUG_FIELDS as usize] {
    let mut out = pads();
    fill_intents(m, &mut out);
    fill_decision(m, &mut out);
    fill_runs(m, &mut out);
    out
}
