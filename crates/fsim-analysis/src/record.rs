//! Запись одного матча пакетного прогона (`REQ-M7-003`).

use fsim_core::live_match::{LiveMatch, MatchStats};
use fsim_core::sink::NoopSink;
use fsim_core::telemetry::Telemetry;
use serde::Serialize;

/// Сводка матча: счётчики [`MatchStats`] и вся телеметрия (`REQ-M7-001`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MatchRecord {
    pub seed: u64,
    pub goals: [u32; 2],
    pub shots: [u32; 2],
    pub shots_on_target: [u32; 2],
    pub xg: [f32; 2],
    pub passes: [u32; 2],
    pub passes_ok: [u32; 2],
    /// Голы со стандартов: с угловых, прямых штрафных и пенальти.
    pub set_piece_goals: [u32; 2],
    pub fouls: [u32; 2],
    pub yellows: [u32; 2],
    pub reds: [u32; 2],
    pub offsides: [u32; 2],
    pub corners: [u32; 2],
    pub home: Option<u8>,
    /// Индекс [`fsim_core::data::Position::ALL`] для каждого глобального слота (22).
    pub pos: [u8; 22],
    pub telemetry: Telemetry,
}

impl MatchRecord {
    /// Снимок законченного матча.
    pub fn from_match(m: &LiveMatch<NoopSink>, seed: u64, home: Option<u8>, pos: [u8; 22]) -> Self {
        let s: &MatchStats = &m.stats;
        MatchRecord {
            seed,
            goals: s.goals,
            shots: s.shots,
            shots_on_target: s.shots_on_target,
            xg: s.xg,
            passes: s.passes,
            passes_ok: s.passes_ok,
            set_piece_goals: [
                s.goals_from_corners[0] + s.fk_goals[0] + s.penalty_goals[0],
                s.goals_from_corners[1] + s.fk_goals[1] + s.penalty_goals[1],
            ],
            fouls: s.fouls,
            yellows: s.yellows,
            reds: s.reds,
            offsides: s.offsides,
            corners: s.corners,
            home,
            pos,
            telemetry: *m.telemetry(),
        }
    }
}
