//! Бонусы полезности от командного намерения (`docs/03-decisions.md` §5): `Copy`, без
//! аллокаций, в системе команды. Прибавляются к `u` кандидатов после этапа 2.

use super::Kind;
use crate::config::{IntentConfig, OverloadSide};
use crate::intent::{
    channel_of_y, channel_score, channel_scores, weak_channel, Attack, Defence, IntentInput,
    TeamIntent, CENTRE, FINAL_THIRD, LEFT, RIGHT,
};
use glam::Vec2;

/// Бонусы полезности от намерения.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntentBonus {
    attack: Attack,
    progress: f32,
    switch: f32,
    recycle: f32,
    fast_break: f32,
    overload: f32,
    width: f32,
    ref_m: f32,
    overload_channel: usize,
    /// Мораль владеющей команды для softmax; `None` — взять из конфига решений.
    pub morale: Option<f32>,
    /// Усталость владельца мяча для softmax; `None` — взять из конфига решений.
    pub fatigue: Option<f32>,
    /// Разрешённые виды действий: бит `Kind as u8`; `u16::MAX` — все.
    pub allowed_kinds: u16,
    /// Предел дистанции паса, м; `INFINITY` — без предела.
    pub max_pass_m: f32,
    /// Первый пас после остановки: офсайд не оценивается.
    pub offside_exempt: bool,
    /// Минимальная оценённая вероятность паса; ниже — действие не рассматривается.
    pub min_pass_p: f32,
    /// Множитель вероятности успеха удара (стенка при штрафном).
    pub shot_scale: f32,
}

impl IntentBonus {
    /// Нейтральный бонус: `decide` без намерения.
    pub const NEUTRAL: IntentBonus = IntentBonus {
        attack: Attack::Recycle,
        progress: 0.0,
        switch: 0.0,
        recycle: 0.0,
        fast_break: 0.0,
        overload: 0.0,
        width: 1.0,
        ref_m: 1.0,
        overload_channel: CENTRE,
        morale: None,
        fatigue: None,
        allowed_kinds: u16::MAX,
        max_pass_m: f32::INFINITY,
        offside_exempt: false,
        min_pass_p: 0.0,
        shot_scale: 1.0,
    };

    pub fn new(
        cfg: &IntentConfig,
        intent: &TeamIntent,
        width: f32,
        side: OverloadSide,
        morale: f32,
        fatigue: f32,
    ) -> Self {
        let overload_channel = match side {
            OverloadSide::Left => LEFT,
            OverloadSide::Center => CENTRE,
            OverloadSide::Right => RIGHT,
            OverloadSide::None => CENTRE,
        };
        IntentBonus {
            attack: intent.attack,
            progress: cfg.progress_gain,
            switch: cfg.switch_gain,
            recycle: cfg.recycle_gain,
            fast_break: cfg.fast_break_gain,
            overload: cfg.overload_gain,
            width: width.max(f32::EPSILON),
            ref_m: cfg.distance_ref_m.max(f32::EPSILON),
            overload_channel,
            morale: Some(morale),
            fatigue: Some(fatigue),
            allowed_kinds: u16::MAX,
            max_pass_m: f32::INFINITY,
            offside_exempt: false,
            min_pass_p: 0.0,
            shot_scale: 1.0,
        }
    }

    /// Ограничить виды действий и дальность паса (стандарты).
    pub fn restrict(mut self, allowed_kinds: u16, max_pass_m: f32) -> Self {
        self.allowed_kinds = allowed_kinds;
        self.max_pass_m = max_pass_m;
        self
    }

    /// Первый пас после остановки не проверяется на офсайд.
    pub fn offside_exempt(mut self) -> Self {
        self.offside_exempt = true;
        self
    }

    /// Не рассматривать пасы с оценённой вероятностью ниже порога.
    pub fn min_pass_p(mut self, p: f32) -> Self {
        self.min_pass_p = p;
        self
    }

    /// Множитель вероятности успеха удара (перекрытие створа стенкой).
    pub fn shot_scale(mut self, s: f32) -> Self {
        self.shot_scale = s.clamp(0.0, 1.0);
        self
    }

    /// Вид действия разрешён.
    pub fn kind_allowed(&self, kind: Kind) -> bool {
        self.allowed_kinds & (1u16 << kind as u8) != 0
    }

    /// Добавка к полезности кандидата `kind` из `from` в `to` (координаты команды).
    pub fn bonus(&self, kind: Kind, from: Vec2, to: Vec2) -> f32 {
        let fwd = (to.x - from.x).max(0.0);
        match self.attack {
            Attack::ProgressLeft => self.progress_bonus(kind, LEFT, to, fwd),
            Attack::ProgressCentre => self.progress_bonus(kind, CENTRE, to, fwd),
            Attack::ProgressRight => self.progress_bonus(kind, RIGHT, to, fwd),
            Attack::SwitchPlay => self.switch_bonus(kind, from, to),
            Attack::Recycle => self.recycle_bonus(kind, from, to),
            Attack::FastBreak => self.fast_break_bonus(kind, fwd),
            Attack::Overload => self.overload_bonus(kind, to),
        }
    }

    fn is_carry(kind: Kind) -> bool {
        kind.is_pass() || kind == Kind::Dribble
    }

    fn progress_bonus(&self, kind: Kind, ch: usize, to: Vec2, fwd: f32) -> f32 {
        if !Self::is_carry(kind) || channel_of_y(to.y, self.width) != ch {
            return 0.0;
        }
        self.progress * (fwd / self.ref_m).min(1.0)
    }

    fn switch_bonus(&self, kind: Kind, from: Vec2, to: Vec2) -> f32 {
        if !kind.is_pass() || from.y * to.y >= 0.0 {
            return 0.0;
        }
        self.switch * ((to.y - from.y).abs() / self.width).min(1.0)
    }

    fn recycle_bonus(&self, kind: Kind, from: Vec2, to: Vec2) -> f32 {
        if kind == Kind::Shield {
            return self.recycle;
        }
        if !kind.is_pass() || to.x > from.x {
            return 0.0;
        }
        let back = ((from.x - to.x) / self.ref_m).min(1.0);
        let side = ((to.y - from.y).abs() / self.width).min(1.0);
        self.recycle * back.max(side)
    }

    fn fast_break_bonus(&self, kind: Kind, fwd: f32) -> f32 {
        if !Self::is_carry(kind) {
            return 0.0;
        }
        self.fast_break * (fwd / self.ref_m).min(1.0)
    }

    fn overload_bonus(&self, kind: Kind, to: Vec2) -> f32 {
        let hit = channel_of_y(to.y, self.width) == self.overload_channel;
        if !Self::is_carry(kind) || !hit {
            return 0.0;
        }
        self.overload
    }
}

const MIDDLE_THIRD: f32 = 1.0 / 3.0;
const TINY: f32 = 1e-6;

fn lateral(inp: &IntentInput) -> f32 {
    (inp.ball.y.abs() / (inp.width * 0.5)).min(1.0)
}
fn ball_x(inp: &IntentInput) -> f32 {
    (inp.ball.x / inp.length).clamp(0.0, 1.0)
}
fn switch_target(inp: &IntentInput) -> usize {
    if inp.ball.y > 0.0 {
        return LEFT;
    }
    if inp.ball.y < 0.0 {
        return RIGHT;
    }
    if channel_score(LEFT, inp) >= channel_score(RIGHT, inp) {
        LEFT
    } else {
        RIGHT
    }
}
fn overload_channel(inp: &IntentInput) -> usize {
    match inp.style.overload_side {
        OverloadSide::Left => LEFT,
        OverloadSide::Center => CENTRE,
        OverloadSide::Right => RIGHT,
        OverloadSide::None => weak_channel(inp),
    }
}
pub(crate) fn attack_score(a: Attack, inp: &IntentInput) -> f32 {
    let s = channel_scores(inp);
    let max = s[0].max(s[1]).max(s[2]).max(TINY);
    let norm = |ch: usize| s[ch] / max;
    let (st, cfg) = (inp.style, inp.cfg);
    let (wz, sw, bg) = (cfg.weak_zone_gain, cfg.style_weight, cfg.ball_gain);
    let bx = ball_x(inp);
    let ball_ch = channel_of_y(inp.ball.y, inp.width);
    let in_middle = (MIDDLE_THIRD..FINAL_THIRD).contains(&bx);
    let side = |ch: usize| if in_middle && ball_ch == ch { bg } else { 0.0 };
    let own_third = if bx < MIDDLE_THIRD { bg } else { 0.0 };
    let middle = if in_middle { bg } else { 0.0 };
    let last_third = if bx >= FINAL_THIRD { bg } else { 0.0 };
    match a {
        Attack::ProgressLeft => {
            wz * norm(LEFT) + sw * (st.directness + st.tempo) + middle + side(LEFT)
        }
        Attack::ProgressCentre => {
            wz * norm(CENTRE) + sw * (st.directness + st.tempo) + middle + side(CENTRE)
        }
        Attack::ProgressRight => {
            wz * norm(RIGHT) + sw * (st.directness + st.tempo) + middle + side(RIGHT)
        }
        Attack::SwitchPlay => {
            wz * norm(switch_target(inp)) * lateral(inp) + sw * (st.width_in + st.tempo)
        }
        Attack::Recycle => {
            own_third
                + sw * (st.patience + 1.0 - st.directness)
                + cfg.score_gain * inp.score_diff
                + late_hold(inp)
        }
        Attack::FastBreak => {
            last_third
                + sw * (st.counter_attack + st.tempo)
                + cfg.chase_gain * (-inp.score_diff).max(0.0)
        }
        Attack::Overload => wz * norm(overload_channel(inp)) + sw * (1.0 + st.tempo),
    }
}
pub(crate) fn defence_score(d: Defence, inp: &IntentInput) -> f32 {
    let (st, sw, bg) = (inp.style, inp.cfg.style_weight, inp.cfg.ball_gain);
    let (bx, lat) = (ball_x(inp), lateral(inp));
    match d {
        Defence::Press => sw * (st.press_intensity + st.tempo) + bg * (1.0 - bx),
        Defence::HoldBlock => sw * (st.block_height + st.compactness) + bg * bx,
        Defence::ShiftToFlank => sw * (st.compactness + st.width_in) + bg * lat,
        Defence::TouchlineTrap => {
            sw * (st.compactness + st.press_intensity) + bg * lat * (1.0 - bx)
        }
        Defence::Retreat => sw * (2.0 - st.block_height - st.press_intensity) + bg * (1.0 - bx),
    }
}
fn late_hold(inp: &IntentInput) -> f32 {
    let late = inp.minute >= inp.cfg.minute_late && inp.score_diff > 0.0;
    if late {
        inp.cfg.late_hold_gain
    } else {
        0.0
    }
}
