//! Правила матча (`REQ-M6-004`): линия офсайда, измерение судьи и штрафной розыгрыш.
//! Чистые функции используются и движком, и оценкой паса в решении.

use crate::rng::Rng;
use glam::Vec2;

/// В пределах этого числа сигм ошибки судьи положение у линии измеряется с шумом.
const MEASURE_WINDOW_SIGMAS: f32 = 3.0;

/// Вид розыгрыша с остановки.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestartKind {
    Kickoff,
    GoalKick,
    ThrowIn,
    Corner,
    IndirectFreeKick,
}

/// Зафиксированный офсайд: тик, команда-нарушитель, слот, точка и линия на момент паса.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OffsideEvent {
    pub tick: u32,
    pub team: u8,
    pub slot: u8,
    /// Позиция помеченного игрока в момент паса, мировые координаты.
    pub pos: Vec2,
    /// Линия офсайда в координатах команды, м.
    pub line: f32,
}

/// Линия офсайда команды в её координатах: максимум из второго с конца соперника
/// (вратарь входит), x мяча и середины поля.
pub fn offside_line(opp: &[Vec2], ball_x: f32, halfway_x: f32) -> f32 {
    let (mut first, mut second) = (f32::MIN, f32::MIN);
    for o in opp {
        let x = o.x;
        if x > first {
            second = first;
            first = x;
        } else if x > second {
            second = x;
        }
    }
    second.max(ball_x).max(halfway_x)
}

/// Игрок в положении вне игры, если он дальше линии на допуск.
pub fn is_offside(x: f32, line: f32, margin_m: f32) -> bool {
    x > line + margin_m
}

/// Оценка положения судьёй: шум только у игроков не дальше `MEASURE_WINDOW_SIGMAS` ошибок
/// от линии, чтобы расход случайных чисел был мал.
pub fn measured_x(x: f32, line: f32, error_m: f32, rng: &mut Rng) -> f32 {
    if (x - line).abs() > MEASURE_WINDOW_SIGMAS * error_m {
        return x;
    }
    x + rng.next_normal() * error_m
}

/// Вероятность того, что игрок в точке `x` окажется в офсайде: логистика от расстояния
/// за линию. Ровно на линии — 0,5.
pub fn flag_probability(x: f32, line: f32, margin_m: f32, scale_m: f32) -> f32 {
    let z = (x - line - margin_m) / scale_m;
    1.0 / (1.0 + libm::expf(-z))
}
