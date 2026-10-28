//! Командное намерение (`docs/03-decisions.md` §5): раз в `period_s` команда выбирает
//! атакующее и оборонительное намерение по стилю, положению мяча, счёту и слабому каналу.
//! Детерминированно, с гистерезисом (`commit_margin`) и минимальным удержанием.
use crate::config::{IntentConfig, Style};
use crate::decision::intent::{attack_score, defence_score};
use crate::value::Xt;
use glam::Vec2;
/// Последняя треть поля, в которой ищется слабая зона.
/// Точка центра канала в последней трети: 5/6 длины поля.
pub(crate) const FINAL_THIRD: f32 = 2.0 / 3.0;
const WEAK_ZONE_X: f32 = 5.0 / 6.0;
/// Защита от деления на ноль.
const TINY: f32 = 1e-6;
pub const LEFT: usize = 0;
pub const CENTRE: usize = 1;
pub const RIGHT: usize = 2;
const CHANNELS: [usize; 3] = [LEFT, CENTRE, RIGHT];
/// Атакующее намерение (`docs/03-decisions.md` §5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attack {
    ProgressLeft,
    ProgressCentre,
    ProgressRight,
    SwitchPlay,
    Recycle,
    FastBreak,
    Overload,
}
/// Оборонительное намерение (`docs/03-decisions.md` §5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Defence {
    Press,
    HoldBlock,
    ShiftToFlank,
    TouchlineTrap,
    Retreat,
}
const ATTACKS: [Attack; 7] = [
    Attack::ProgressLeft,
    Attack::ProgressCentre,
    Attack::ProgressRight,
    Attack::SwitchPlay,
    Attack::Recycle,
    Attack::FastBreak,
    Attack::Overload,
];
const DEFENCES: [Defence; 5] = [
    Defence::Press,
    Defence::HoldBlock,
    Defence::ShiftToFlank,
    Defence::TouchlineTrap,
    Defence::Retreat,
];
/// Намерение команды: атака, оборона, тик принятия и признак смены на этом тике.
#[derive(Clone, Copy, Debug)]
pub struct TeamIntent {
    pub attack: Attack,
    pub defence: Defence,
    pub since_tick: u32,
    pub changed: bool,
}
impl TeamIntent {
    pub const INITIAL: TeamIntent = TeamIntent {
        attack: Attack::Recycle,
        defence: Defence::HoldBlock,
        since_tick: 0,
        changed: false,
    };
}
/// Вход выбора намерения: всё в системе команды, `X` к воротам соперника.
pub struct IntentInput<'a> {
    pub cfg: &'a IntentConfig,
    pub xt: &'a Xt,
    pub style: &'a Style,
    pub ball: Vec2,
    pub opp_pos: &'a [Vec2],
    pub length: f32,
    pub width: f32,
    /// Счёт с точки зрения команды: свои голы минус голы соперника.
    pub score_diff: f32,
    pub minute: f32,
    pub tick: u32,
    pub hz: u32,
}
pub(crate) fn channel_of_y(y: f32, width: f32) -> usize {
    let edge = width / 6.0;
    if y < -edge {
        LEFT
    } else if y > edge {
        RIGHT
    } else {
        CENTRE
    }
}
fn channel_y(ch: usize, width: f32) -> f32 {
    match ch {
        LEFT => -width / 3.0,
        RIGHT => width / 3.0,
        _ => 0.0,
    }
}
pub(crate) fn channel_score(ch: usize, inp: &IntentInput) -> f32 {
    let point = Vec2::new(inp.length * WEAK_ZONE_X, channel_y(ch, inp.width));
    let mut presence = 0.0;
    for o in inp.opp_pos {
        if o.x >= inp.length * FINAL_THIRD && channel_of_y(o.y, inp.width) == ch {
            presence += 1.0 / (1.0 + o.distance(point));
        }
    }
    let centre = inp
        .xt
        .at(Vec2::new(inp.length * WEAK_ZONE_X, 0.0))
        .max(TINY);
    inp.xt.at(point) / centre * (1.0 - presence.min(1.0))
}
pub(crate) fn channel_scores(inp: &IntentInput) -> [f32; 3] {
    let mut s = [0.0; 3];
    for ch in CHANNELS {
        s[ch] = channel_score(ch, inp);
    }
    s
}
/// Слабый канал: максимум `xT(центр канала) × (1 − присутствие соперников)`.
pub fn weak_channel(inp: &IntentInput) -> usize {
    let s = channel_scores(inp);
    let mut best = LEFT;
    for ch in CHANNELS {
        if s[ch] > s[best] {
            best = ch;
        }
    }
    best
}
pub fn update(prev: &TeamIntent, inp: &IntentInput) -> TeamIntent {
    let held = inp.tick.saturating_sub(prev.since_tick);
    if held < (inp.cfg.min_hold_s * inp.hz as f32).ceil() as u32 {
        return TeamIntent {
            changed: false,
            ..*prev
        };
    }
    let mut attack = ATTACKS[0];
    let mut alt_attack = ATTACKS[0];
    for a in ATTACKS {
        let s = attack_score(a, inp);
        if s > attack_score(attack, inp) {
            alt_attack = attack;
            attack = a;
        } else if a != attack && s > attack_score(alt_attack, inp) {
            alt_attack = a;
        }
    }
    let mut defence = DEFENCES[0];
    let mut alt_defence = DEFENCES[0];
    for d in DEFENCES {
        let s = defence_score(d, inp);
        if s > defence_score(defence, inp) {
            alt_defence = defence;
            defence = d;
        } else if d != defence && s > defence_score(alt_defence, inp) {
            alt_defence = d;
        }
    }
    let max_ticks = (inp.cfg.max_hold_s * inp.hz as f32).ceil() as u32;
    let stale = held >= max_ticks;
    let attack = if stale && alt_attack != prev.attack {
        alt_attack
    } else {
        attack
    };
    let defence = if stale && alt_defence != prev.defence {
        alt_defence
    } else {
        defence
    };
    let margin = inp.cfg.commit_margin;
    let keep_attack =
        !stale && attack_score(prev.attack, inp) + margin >= attack_score(attack, inp);
    let keep_defence =
        !stale && defence_score(prev.defence, inp) + margin >= defence_score(defence, inp);
    let next = TeamIntent {
        attack: if keep_attack { prev.attack } else { attack },
        defence: if keep_defence { prev.defence } else { defence },
        since_tick: prev.since_tick,
        changed: false,
    };
    let changed = next.attack != prev.attack || next.defence != prev.defence;
    TeamIntent {
        since_tick: if changed { inp.tick } else { prev.since_tick },
        changed,
        ..next
    }
}
