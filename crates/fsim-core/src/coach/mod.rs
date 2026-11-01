//! ИИ тренера по ходу матча (`REQ-M6-008`, `docs/06-match-rules.md` §4): замены,
//! сдвиг стиля по счёту и анализ метрик в перерыве. Модуль чистый: без случайности,
//! без аллокаций в решении, все числа — в `config/coach.json`.

pub mod halftime;
pub mod style;
pub mod subs;

pub use halftime::HalftimeStats;
pub use style::StyleDelta;
pub use subs::{BenchView, CoachView, SlotView, Sub};

use crate::data::Position;

/// Режим тренера: по умолчанию выключен, поэтому золотые хэши не меняются.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CoachMode {
    #[default]
    Off,
    On,
}

/// Сколько запасных учитывает чистое решение (в `generator.json` запасных меньше).
pub const MAX_BENCH: usize = 12;

/// Линия полевого игрока для правил замен; вратаря в ней нет.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Def,
    Mid,
    Fwd,
}

/// Линия позиции; вратарь — `None`.
pub fn line_of(pos: Position) -> Option<Line> {
    match pos {
        Position::GK => None,
        Position::CB | Position::FB | Position::WB => Some(Line::Def),
        Position::DM | Position::CM | Position::AM => Some(Line::Mid),
        Position::W | Position::ST => Some(Line::Fwd),
    }
}
