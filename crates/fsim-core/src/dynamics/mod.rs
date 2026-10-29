//! Динамика игрока в матче (`docs/06-match-rules.md` §5, `docs/01-data-model.md` §8,
//! `REQ-M6-001`): усталость, уверенность, мораль, форма дня и эффективные навыки.
//! Состояние — фиксированные массивы, обновление без аллокаций.

pub mod model;

pub use model::DynAttrs;

use crate::config::DynamicsConfig;
use crate::physics::body::BodyParams;
use crate::positioning::team::TeamSetup;
use crate::rng::Rng;
use crate::skills::{Mental, Skills};
use crate::world::{World, PLAYERS};

/// Игроков в команде.
const SLOTS: usize = 11;
/// Пересчёт эффективных навыков раз в игровую минуту, с.
const REFRESH_PERIOD_S: f32 = 60.0;

pub struct Dynamics {
    /// 0 — свежий, 1 — полностью уставший.
    pub fatigue: [f32; PLAYERS],
    /// 0–1, старт 0.5.
    pub confidence: [f32; PLAYERS],
    /// Командная мораль 0–1, старт 0.5.
    pub morale: [f32; 2],
    /// Множитель формы дня около 1.
    pub form: [f32; PLAYERS],
    /// Дополнительные атрибуты после кривых.
    pub attrs: [[DynAttrs; SLOTS]; 2],
    base_skills: [[Skills; SLOTS]; 2],
    base_mental: [[Mental; SLOTS]; 2],
    base_concentration: [[f32; SLOTS]; 2],
    base_body: [[BodyParams; SLOTS]; 2],
    next_refresh: u32,
    refresh_ticks: u32,
    temperature_c: f32,
    stakes: f32,
}

impl Dynamics {
    /// Стартовое состояние: форма дня разыгрывается один раз из `Stream::Init`.
    pub fn new(teams: &[TeamSetup; 2], cfg: &DynamicsConfig, rng: &mut Rng, hz: u32) -> Self {
        let mut d = Dynamics {
            fatigue: [0.0; PLAYERS],
            confidence: [cfg.confidence.start; PLAYERS],
            morale: [cfg.morale.start; 2],
            form: [1.0; PLAYERS],
            attrs: [[DynAttrs::default(); SLOTS]; 2],
            base_skills: [[Skills::default(); SLOTS]; 2],
            base_mental: [[Mental::default(); SLOTS]; 2],
            base_concentration: [[0.0; SLOTS]; 2],
            base_body: [[BodyParams {
                max_speed: 0.0,
                accel: 0.0,
                decel: 0.0,
                lat_accel: 0.0,
            }; SLOTS]; 2],
            next_refresh: 0,
            refresh_ticks: (REFRESH_PERIOD_S * hz as f32).ceil() as u32,
            temperature_c: cfg.default_temperature_c,
            stakes: cfg.default_stakes,
        };
        for (k, team) in teams.iter().enumerate() {
            d.attrs[k] = team.dyn_attrs;
            d.base_skills[k] = team.skills;
            d.base_mental[k] = team.mental;
            d.base_concentration[k] = team.concentration;
            d.base_body[k] = team.body;
            for i in 0..SLOTS {
                d.form[k * SLOTS + i] = model::sample_form(rng, &d.attrs[k][i], d.stakes, cfg);
            }
        }
        d
    }

    /// Расход усталости за тик; в паузах (`paused`) — восстановление.
    pub fn update(&mut self, world: &World, paused: bool, cfg: &DynamicsConfig, dt: f32) {
        for n in 0..PLAYERS {
            let (team, slot) = (n / SLOTS, n % SLOTS);
            let a = &self.attrs[team][slot];
            if paused {
                let r = model::recovery_per_s(a, cfg) * dt;
                self.fatigue[n] = model::clamp01(self.fatigue[n] - r);
                continue;
            }
            let speed = libm::sqrtf(
                world.players.vel_x[n] * world.players.vel_x[n]
                    + world.players.vel_y[n] * world.players.vel_y[n],
            );
            let vmax = self.base_body[team][slot].max_speed;
            let d = model::drain_per_s(speed, vmax, a, self.temperature_c, cfg) * dt;
            self.fatigue[n] = model::clamp01(self.fatigue[n] + d);
        }
    }

    /// Медленное восстановление в паузах и перерыве; `seconds` — длительность паузы.
    pub fn recover(&mut self, seconds: f32, cfg: &DynamicsConfig) {
        for n in 0..PLAYERS {
            let (team, slot) = (n / SLOTS, n % SLOTS);
            let r = model::recovery_per_s(&self.attrs[team][slot], cfg) * seconds;
            self.fatigue[n] = model::clamp01(self.fatigue[n] - r);
        }
    }

    /// Возврат уверенности и морали к 0.5.
    pub fn decay(&mut self, cfg: &DynamicsConfig, dt: f32) {
        let kc = (cfg.confidence.decay_per_s * dt).min(1.0);
        for c in &mut self.confidence {
            *c += (0.5 - *c) * kc;
        }
        let km = (cfg.morale.decay_per_s * dt).min(1.0);
        for m in &mut self.morale {
            *m += (0.5 - *m) * km;
        }
    }

    /// Пересчитать эффективные навыки команды из базовых значений.
    pub fn apply_effective(
        &self,
        team: usize,
        setup: &mut TeamSetup,
        body: &mut [BodyParams; PLAYERS],
        cfg: &DynamicsConfig,
    ) {
        for i in 0..SLOTS {
            self.apply_player(team, i, setup, body, cfg);
        }
    }

    fn apply_player(
        &self,
        team: usize,
        slot: usize,
        setup: &mut TeamSetup,
        body: &mut [BodyParams; PLAYERS],
        cfg: &DynamicsConfig,
    ) {
        let n = team * SLOTS + slot;
        let f = self.form[n];
        let cm = f * model::conf_mult(self.confidence[n], cfg);
        let sk = cm * model::tech_mult(self.fatigue[n], cfg);
        setup.skills[slot] = self.base_skills[team][slot].scaled(sk);
        setup.mental[slot] = self.base_mental[team][slot].scaled(cm);
        setup.concentration[slot] = model::clamp01(
            self.base_concentration[team][slot]
                * cm
                * model::concentration_mult(self.fatigue[n], cfg),
        );
        let mut b = self.base_body[team][slot];
        let pm = model::phys_mult(self.fatigue[n], cfg);
        b.max_speed *= pm;
        b.accel *= pm;
        setup.body[slot] = b;
        body[n] = b;
    }

    /// Пересчёт всех эффективных навыков, если прошла игровая минута.
    pub fn refresh_due(
        &mut self,
        tick: u32,
        teams: &mut [TeamSetup; 2],
        body: &mut [BodyParams; PLAYERS],
        cfg: &DynamicsConfig,
    ) -> bool {
        if tick < self.next_refresh {
            return false;
        }
        self.next_refresh = tick + self.refresh_ticks;
        for (k, setup) in teams.iter_mut().enumerate() {
            self.apply_effective(k, setup, body, cfg);
        }
        true
    }

    /// Немедленный пересчёт одного игрока после события.
    pub fn refresh_player(
        &self,
        team: usize,
        slot: usize,
        setup: &mut TeamSetup,
        body: &mut [BodyParams; PLAYERS],
        cfg: &DynamicsConfig,
    ) {
        self.apply_player(team, slot, setup, body, cfg);
    }

    fn bump(&mut self, team: usize, slot: usize, amount: f32, cfg: &DynamicsConfig) {
        let swing = model::confidence_swing(self.attrs[team][slot].pressure_handling, cfg);
        let c = &mut self.confidence[team * SLOTS + slot];
        *c = model::clamp01(*c + amount * swing);
    }

    pub fn on_pass_completed(
        &mut self,
        team: usize,
        passer: usize,
        receiver: usize,
        cfg: &DynamicsConfig,
    ) {
        self.bump(team, passer, cfg.confidence.pass_ok_gain, cfg);
        self.bump(team, receiver, cfg.confidence.pass_ok_gain * 0.5, cfg);
    }

    pub fn on_pass_lost(&mut self, team: usize, passer: usize, cfg: &DynamicsConfig) {
        self.bump(team, passer, -cfg.confidence.pass_lost_loss, cfg);
    }

    pub fn on_bad_touch(&mut self, team: usize, slot: usize, cfg: &DynamicsConfig) {
        self.bump(team, slot, -cfg.confidence.bad_touch_loss, cfg);
    }

    pub fn on_tackle_won(&mut self, team: usize, slot: usize, cfg: &DynamicsConfig) {
        self.bump(team, slot, cfg.confidence.tackle_won_gain, cfg);
    }

    pub fn on_tackle_lost(&mut self, team: usize, slot: usize, cfg: &DynamicsConfig) {
        self.bump(team, slot, -cfg.confidence.tackle_lost_loss, cfg);
    }

    pub fn on_shot_on_target(&mut self, team: usize, slot: usize, cfg: &DynamicsConfig) {
        self.bump(team, slot, cfg.confidence.shot_on_target_gain, cfg);
    }

    pub fn on_goal(&mut self, team: usize, scorer: Option<usize>, cfg: &DynamicsConfig) {
        self.morale[team] = model::clamp01(self.morale[team] + cfg.morale.goal_gain);
        match scorer {
            Some(slot) => self.bump(team, slot, cfg.confidence.goal_gain, cfg),
            None => {
                for i in 0..SLOTS {
                    self.bump(team, i, cfg.confidence.goal_gain * 0.5, cfg);
                }
            }
        }
    }

    /// Пропущенный гол: штраф всей команде, вратарю больше; мораль сглаживает лидерство.
    pub fn on_conceded(&mut self, team: usize, cfg: &DynamicsConfig) {
        for i in 0..SLOTS {
            let loss = if i == 0 {
                cfg.confidence.keeper_conceded_loss
            } else {
                cfg.confidence.conceded_loss
            };
            self.bump(team, i, -loss, cfg);
        }
        let lead = model::top_leadership(&self.attrs[team]);
        self.morale[team] = model::clamp01(self.morale[team] - model::morale_conceded(lead, cfg));
    }

    /// Карточка: пока не вызывается (карточки появятся позже).
    #[allow(dead_code)]
    pub fn on_card(&mut self, team: usize, slot: usize, cfg: &DynamicsConfig) {
        self.bump(team, slot, -cfg.confidence.bad_touch_loss, cfg);
        self.morale[team] = model::clamp01(self.morale[team] - cfg.morale.conceded_loss * 0.5);
    }

    /// Средняя усталость полевых игроков команды.
    pub fn mean_outfield_fatigue(&self, team: usize) -> f32 {
        (1..SLOTS)
            .map(|i| self.fatigue[team * SLOTS + i])
            .sum::<f32>()
            / (SLOTS - 1) as f32
    }

    /// Средняя уверенность команды.
    pub fn mean_confidence(&self, team: usize) -> f32 {
        self.confidence[team * SLOTS..(team + 1) * SLOTS]
            .iter()
            .sum::<f32>()
            / SLOTS as f32
    }
}
