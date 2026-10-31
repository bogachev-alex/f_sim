//! Стандарты (`REQ-M6-006`): расстановки при ауте и ударе от ворот. Чистые функции в
//! системе разыгрывающей команды: `X` — к чужим воротам, `Y` — вправо от атакующей команды.

use crate::config::SetPiecesConfig;
use crate::positioning::team::TeamSetup;
use crate::rules::RestartKind;
use glam::Vec2;

mod corner;
mod free_kick;
mod goal_kick;
mod penalty;
mod throw_in;
mod util;

pub use corner::{choose_delivery, zone_point, Delivery, ZONE_COUNT};
pub use free_kick::{choose_taker, shot_scale, wall_size, WALL_DISTANCE_M};
pub use penalty::{choose_penalty_taker, in_penalty_area, keeper_correct_p, PENALTY_MARK_M};

pub const SLOTS: usize = 11;
/// Глубина штрафной площади от линии ворот, м.
pub const PENALTY_AREA_DEPTH_M: f32 = 16.5;
/// Ширина штрафной площади, м.
pub const PENALTY_AREA_WIDTH_M: f32 = 40.32;
/// Глубина вратарской площади, м.
pub const GOAL_AREA_DEPTH_M: f32 = 5.5;
/// Ширина вратарской площади, м.
pub const GOAL_AREA_WIDTH_M: f32 = 18.32;
/// Минимальное расстояние соперника от мяча при ауте, м.
pub const THROW_IN_MARK_DISTANCE_M: f32 = 2.0;

/// Размеры поля для расстановки, м.
#[derive(Clone, Copy, Debug)]
pub struct PitchDims {
    pub length_m: f32,
    pub width_m: f32,
}

impl PitchDims {
    fn half_len(self) -> f32 {
        self.length_m * 0.5
    }

    fn half_wid(self) -> f32 {
        self.width_m * 0.5
    }
}

/// Расстановка обеих команд в системе разыгрывающей команды и номера вариантов аута.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub own: [Vec2; SLOTS],
    pub opp: [Vec2; SLOTS],
    /// Слоты короткого, среднего и длинного вариантов; `usize::MAX`, если нет.
    pub outlets: [usize; 3],
    pub markers: usize,
    /// Битовая маска слотов соперника в стенке.
    pub wall: u16,
    /// Слот «ложного» бьющего; `usize::MAX`, если нет.
    pub dummy: usize,
}

/// Индекс статистики розыгрыша: прямые и непрямые штрафные делят одну строку.
pub fn restart_index(kind: RestartKind) -> usize {
    match kind {
        RestartKind::Kickoff => 0,
        RestartKind::GoalKick => 1,
        RestartKind::ThrowIn => 2,
        RestartKind::Corner => 3,
        RestartKind::IndirectFreeKick | RestartKind::DirectFreeKick => 4,
        RestartKind::Penalty => 5,
    }
}

/// Входные данные расстановки: обычные якоря и точка розыгрыша в системе `own_team`.
pub struct LayoutInput<'a> {
    pub taker: usize,
    pub point: Vec2,
    pub own: &'a [Vec2; SLOTS],
    pub opp: &'a [Vec2; SLOTS],
    pub own_team: &'a TeamSetup,
    pub opp_team: &'a TeamSetup,
    pub pitch: PitchDims,
    pub cfg: &'a SetPiecesConfig,
}

/// Расстановка при мёртвом мяче.
pub fn layout(kind: RestartKind, input: &LayoutInput) -> Layout {
    let mut l = Layout {
        own: *input.own,
        opp: *input.opp,
        outlets: [usize::MAX; 3],
        markers: 0,
        wall: 0,
        dummy: usize::MAX,
    };
    match kind {
        RestartKind::ThrowIn => {
            throw_in::apply(
                input.point,
                input.taker,
                input.own_team,
                input.pitch,
                input.cfg,
                &mut l,
            );
        }
        RestartKind::GoalKick => {
            goal_kick::apply(
                input.taker,
                input.own_team,
                input.opp_team,
                input.pitch,
                input.cfg,
                &mut l,
            );
        }
        RestartKind::Corner => corner::apply(input, &mut l),
        RestartKind::DirectFreeKick | RestartKind::IndirectFreeKick => {
            free_kick::apply(kind, input, &mut l);
        }
        RestartKind::Penalty => penalty::apply(input, &mut l),
        _ => {}
    }
    l
}
