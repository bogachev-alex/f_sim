//! Отсчёты детекторов патологий (`REQ-M7-002`): чистые записи в фиксированные массивы.

use super::{
    depth_bin, PathologyTelemetry, ATTACK_THIRD_START_FRAC, BOX_CENTRE_HALF_WIDTH_M,
    JITTER_MIN_ANGLE_DEG, JITTER_MIN_SPEED_MS, JITTER_PERIOD_S, KEEPER_FAR_M, LONG_PASS_REF_M,
    STRETCH_REF_M, STUCK_BINS, SWARM_BINS, SWARM_RADIUS_M,
};
use crate::metrics::players_near_ball;
use crate::positioning::world_to_team;
use crate::setpieces::PENALTY_AREA_DEPTH_M;
use crate::team_play::SLOTS;
use crate::world::World;
use glam::Vec2;

impl PathologyTelemetry {
    /// Тик живой игры: отсчёт дрожания раз в `JITTER_PERIOD_S` живого времени.
    pub fn on_live_tick(&mut self, world: &World, live: bool, hz: u32) {
        if !live {
            return;
        }
        self.jitter_ticks = self.jitter_ticks.saturating_add(1);
        let period = ((hz.max(1) as f32 * JITTER_PERIOD_S).ceil() as u32).max(1);
        if self.jitter_ticks >= period {
            self.jitter_ticks = 0;
            self.sample_jitter(world);
        }
    }

    /// Отсчёт смен направления по 11 игрокам каждой команды.
    pub fn sample_jitter(&mut self, world: &World) {
        for team in 0..2 {
            let c = &mut self.jitter[team];
            c.sample_team(world, team, JITTER_MIN_SPEED_MS, JITTER_MIN_ANGLE_DEG);
            self.jitter_reversals[team] = c.reversals;
            self.jitter_samples[team] = c.samples;
        }
    }

    /// Отсчёт роя: полевые игроки обеих команд ближе `SWARM_RADIUS_M` к мячу.
    pub fn sample_swarm(&mut self, world: &World) {
        let n = players_near_ball(world, SWARM_RADIUS_M);
        self.swarm_sum = self.swarm_sum.saturating_add(n as u64);
        self.swarm_samples = self.swarm_samples.saturating_add(1);
        self.swarm_hist[n.min(SWARM_BINS - 1)] += 1;
        self.swarm_max = self.swarm_max.max(n.min(u8::MAX as usize) as u8);
    }

    /// Секунда атаки в последней трети: пустая центральная зона штрафной обороны.
    pub fn sample_empty_box(&mut self, world: &World, attacking: usize, pitch_len: f32) {
        let half = pitch_len * 0.5;
        let ball = Vec2::new(world.ball_pos.x, world.ball_pos.y);
        if world_to_team(attacking, ball, half).x < pitch_len * ATTACK_THIRD_START_FRAC {
            return;
        }
        let def = 1 - attacking;
        self.empty_box_samples[def] += 1;
        if !box_defended(world, def, half) {
            self.empty_box_hits[def] += 1;
        }
    }

    /// Живая секунда вратаря: доля времени дальше `KEEPER_FAR_M` от линии ворот.
    pub fn sample_keeper(&mut self, world: &World, team: usize, pitch_len: f32, taker: bool) {
        self.keeper_samples[team] += 1;
        if taker {
            return;
        }
        let n = team * SLOTS;
        let p = Vec2::new(world.players.pos_x[n], world.players.pos_y[n]);
        if world_to_team(team, p, pitch_len * 0.5).x > KEEPER_FAR_M {
            self.keeper_far_samples[team] += 1;
        }
    }

    /// Секунда глубины обороны: гистограмма и прогоны выше порогов растяжения.
    pub fn sample_depth(&mut self, team: usize, depth: f32, hz: u32) {
        self.depth_hist[team][depth_bin(depth)] += 1;
        let hz = hz.max(1) as f32;
        for (i, &ref_m) in STRETCH_REF_M.iter().enumerate() {
            if depth > ref_m {
                self.stretch_run[team][i] = self.stretch_run[team][i].saturating_add(1);
                let s = self.stretch_run[team][i] as f32 / hz;
                self.stretch_run_max_s[team][i] = self.stretch_run_max_s[team][i].max(s);
            } else {
                self.stretch_run[team][i] = 0;
            }
        }
    }

    /// Смена владения сбрасывает текущие прогоны растяжения.
    pub fn on_possession(&mut self, team: usize) {
        if self.poss_team != team as u8 {
            self.poss_team = team as u8;
            self.stretch_run = [[0; 3]; 2];
        }
    }

    /// Завершённое залипание: гистограмма и максимум длительности.
    pub fn on_stuck_end(&mut self, seconds: f32) {
        self.stuck_hist[super::stuck_bin(seconds).min(STUCK_BINS - 1)] += 1;
        self.max_stuck_s = self.max_stuck_s.max(seconds);
    }

    /// Завершённая цепочка пинг-понга: гистограмма и максимум длины.
    pub fn on_pingpong_end(&mut self, len: u32) {
        if len == 0 {
            return;
        }
        self.pingpong_hist[super::pingpong_bin(len)] += 1;
        self.max_pingpong = self.max_pingpong.max(len);
    }

    /// Запуск паса: длинный пас команды учитывается как попытка.
    pub fn on_pass(&mut self, len: f32, team: usize) {
        self.long_pass_pending = len >= LONG_PASS_REF_M;
        if self.long_pass_pending {
            self.long_pass_att[team] += 1;
            self.long_pass_team = team as u8;
        }
    }

    /// Пас принят партнёром: длинный пас становится успешным.
    pub fn on_pass_ok(&mut self, team: usize) {
        if self.long_pass_pending && self.long_pass_team as usize == team {
            self.long_pass_ok[team] += 1;
        }
        self.long_pass_pending = false;
    }

    /// Новое владение закрывает ожидание паса.
    pub fn on_acquire(&mut self) {
        self.long_pass_pending = false;
    }
}

/// Есть ли полевой игрок обороны в центральной зоне своей штрафной.
fn box_defended(world: &World, team: usize, half: f32) -> bool {
    for slot in 1..SLOTS {
        let n = team * SLOTS + slot;
        let p = Vec2::new(world.players.pos_x[n], world.players.pos_y[n]);
        let t = world_to_team(team, p, half);
        if (0.0..=PENALTY_AREA_DEPTH_M).contains(&t.x) && t.y.abs() <= BOX_CENTRE_HALF_WIDTH_M {
            return true;
        }
    }
    false
}
