//! Телеметрия матча для проверок распределений и физики (`docs/07-validation.md` §2,
//! `REQ-M7-001`). Все поля — массивы фиксированного размера, без аллокаций и ГПСЧ: запись
//! не влияет на ход матча.

use crate::metrics::ShapeMetrics;
use crate::world::PLAYERS;
use glam::Vec2;

mod buckets;
mod init;
mod merge;
pub mod pathology;
pub use buckets::{
    distance_bin, minute_bucket, pass_len_bin, shot_zone_of, xg_bin, GOAL_BUCKET_COUNT,
    GOAL_BUCKET_MINUTES, PASS_LEN_BINS, PASS_LEN_EDGES_M, POSS_PASS_BINS, SHAPE_FIELDS,
    SHOT_DIST_BINS, SHOT_DIST_BIN_M, SHOT_XG_BIN, SHOT_XG_BINS, SHOT_ZONE_COUNT, SPRINT_MIN_S,
    SPRINT_SPEED_MS,
};
pub use pathology::PathologyTelemetry;

/// Телеметрия одного матча. `Copy` по построению: только массивы фиксированного размера.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Telemetry {
    pub goals_by_bucket: [[u32; GOAL_BUCKET_COUNT]; 2],
    pub shot_zone: [[u32; SHOT_ZONE_COUNT]; 2],
    pub goal_zone: [[u32; SHOT_ZONE_COUNT]; 2],
    pub shot_dist_hist: [[u32; SHOT_DIST_BINS]; 2],
    pub shot_xg_hist: [[u32; SHOT_XG_BINS]; 2],
    pub shot_xg_goal_hist: [[u32; SHOT_XG_BINS]; 2],
    pub pass_len_hist: [[u32; PASS_LEN_BINS]; 2],
    pub pass_len_ok_hist: [[u32; PASS_LEN_BINS]; 2],
    pub poss_passes_hist: [[u32; POSS_PASS_BINS]; 2],
    pub poss_shot_end: [u32; 2],
    pub poss_ticks: [u32; 2],
    pub dist_m: [f32; PLAYERS],
    pub sprints: [u32; PLAYERS],
    pub max_speed_ms: [f32; PLAYERS],
    pub live_ticks: u32,
    pub shape_samples: [u32; 2],
    pub shape_sum: [[f32; SHAPE_FIELDS]; 2],
    /// Сырые счётчики детекторов патологий (`REQ-M7-002`).
    pub pathology: PathologyTelemetry,
    /// Тик начала второго тайма: минута матча считается от него.
    #[serde(skip)]
    half_start_tick: u32,
    #[serde(skip)]
    sprint_run: [u32; PLAYERS],
    #[serde(skip)]
    sprint_counted: [bool; PLAYERS],
    #[serde(skip)]
    poss_open: bool,
    #[serde(skip)]
    poss_team: u8,
    #[serde(skip)]
    poss_passes: u8,
    #[serde(skip)]
    poss_shot: bool,
    #[serde(skip)]
    pass_len_bin: u8,
    #[serde(skip)]
    last_shot_zone: [u8; 2],
    #[serde(skip)]
    last_shot_xg_bin: [u8; 2],
}

impl Telemetry {
    /// Суммирует телеметрию пакета матчей: счётчики и суммы складываются, максимумы берутся
    /// поэлементно. Временное состояние текущего владения не переносится.
    pub fn merge(&mut self, other: &Telemetry) {
        merge::add2(&mut self.goals_by_bucket, &other.goals_by_bucket);
        merge::add2(&mut self.shot_zone, &other.shot_zone);
        merge::add2(&mut self.goal_zone, &other.goal_zone);
        merge::add2(&mut self.shot_dist_hist, &other.shot_dist_hist);
        merge::add2(&mut self.shot_xg_hist, &other.shot_xg_hist);
        merge::add2(&mut self.shot_xg_goal_hist, &other.shot_xg_goal_hist);
        merge::add2(&mut self.pass_len_hist, &other.pass_len_hist);
        merge::add2(&mut self.pass_len_ok_hist, &other.pass_len_ok_hist);
        merge::add2(&mut self.poss_passes_hist, &other.poss_passes_hist);
        merge::add1(&mut self.poss_shot_end, &other.poss_shot_end);
        merge::add1(&mut self.poss_ticks, &other.poss_ticks);
        merge::add1(&mut self.shape_samples, &other.shape_samples);
        merge::add2f(&mut self.shape_sum, &other.shape_sum);
        merge::add1f(&mut self.dist_m, &other.dist_m);
        merge::add1(&mut self.sprints, &other.sprints);
        self.pathology.merge(&other.pathology);
        self.live_ticks = self.live_ticks.saturating_add(other.live_ticks);
        for (a, b) in self.max_speed_ms.iter_mut().zip(other.max_speed_ms.iter()) {
            *a = a.max(*b);
        }
    }

    /// Тик начала второго тайма: минута второго тайма считается от него.
    pub fn on_halftime(&mut self, tick: u32) {
        self.half_start_tick = tick;
    }

    /// Минута матча: первый тайм от тика, второй — от начала второго тайма.
    pub fn match_minute(&self, tick: u32, hz: u32, second_half: bool) -> f32 {
        let hz = hz.max(1) as f32;
        if second_half {
            45.0 + tick.saturating_sub(self.half_start_tick) as f32 / hz / 60.0
        } else {
            tick as f32 / hz / 60.0
        }
    }

    /// Удар: зона, дистанция и xG. Запоминает зону и xG-корзину для возможного гола.
    pub fn on_shot(&mut self, team: usize, from: Vec2, dist_goal: f32, xg: f32, pitch_len: f32) {
        let zone = shot_zone_of(team, from, pitch_len);
        let dist_bin = distance_bin(dist_goal);
        let xg_bin = xg_bin(xg);
        self.shot_zone[team][zone] += 1;
        self.shot_dist_hist[team][dist_bin] += 1;
        self.shot_xg_hist[team][xg_bin] += 1;
        self.last_shot_zone[team] = zone as u8;
        self.last_shot_xg_bin[team] = xg_bin as u8;
        if self.poss_open && self.poss_team as usize == team {
            self.poss_shot = true;
        }
    }

    /// Гол: корзина минуты, зона удара (для гола со льда — зона мяча) и xG-корзина гола.
    pub fn on_goal(
        &mut self,
        team: usize,
        half: usize,
        minute: f32,
        ball: Vec2,
        pitch_len: f32,
        from_shot: bool,
    ) {
        let bucket = minute_bucket(half, minute);
        self.goals_by_bucket[team][bucket] += 1;
        let zone = if from_shot {
            self.last_shot_zone[team] as usize
        } else {
            shot_zone_of(team, ball, pitch_len)
        };
        self.goal_zone[team][zone] += 1;
        if from_shot {
            self.shot_xg_goal_hist[team][self.last_shot_xg_bin[team] as usize] += 1;
        }
    }

    /// Пас запущен: корзина длины от бьющего до точки цели.
    pub fn on_pass(&mut self, team: usize, from: Vec2, to: Vec2) {
        let len = from.distance(to);
        let bin = pass_len_bin(len);
        self.pass_len_hist[team][bin] += 1;
        self.pass_len_bin = bin as u8;
        self.pathology.on_pass(len, team);
    }

    /// Пас принят партнёром: та же корзина длины и счётчик передач владения.
    pub fn on_pass_ok(&mut self, team: usize) {
        self.pass_len_ok_hist[team][self.pass_len_bin as usize] += 1;
        self.pathology.on_pass_ok(team);
        if self.poss_open && self.poss_team as usize == team {
            self.poss_passes = self.poss_passes.saturating_add(1);
        }
    }

    /// Новое владение: предыдущее закрывается (число передач или удар в конце).
    pub fn on_acquire(&mut self, team: usize) {
        self.pathology.on_acquire();
        if self.poss_open {
            let prev = self.poss_team as usize;
            if self.poss_shot {
                self.poss_shot_end[prev] += 1;
            } else {
                let bin = (self.poss_passes as usize).min(POSS_PASS_BINS - 1);
                self.poss_passes_hist[prev][bin] += 1;
            }
        }
        self.poss_open = true;
        self.poss_team = team as u8;
        self.poss_passes = 0;
        self.poss_shot = false;
    }

    /// Был ли в текущем владении команды зарегистрированный удар или пенальти.
    pub fn possession_had_shot(&self, team: usize) -> bool {
        self.poss_open && self.poss_team as usize == team && self.poss_shot
    }

    /// Тик живой игры: дистанция, максимальная скорость и спринты игроков, тики владения.
    pub fn on_live_tick(
        &mut self,
        players: &crate::world::Players,
        live: bool,
        dt: f32,
        hz: u32,
        owner: Option<usize>,
    ) {
        if !live {
            return;
        }
        self.live_ticks = self.live_ticks.saturating_add(1);
        if let Some(team) = owner {
            self.poss_ticks[team] = self.poss_ticks[team].saturating_add(1);
        }
        let min_ticks = (hz.max(1) as f32 * SPRINT_MIN_S).ceil() as u32;
        for i in 0..PLAYERS {
            let (vx, vy) = (players.vel_x[i], players.vel_y[i]);
            let speed = (vx * vx + vy * vy).sqrt();
            self.dist_m[i] += speed * dt;
            if speed > self.max_speed_ms[i] {
                self.max_speed_ms[i] = speed;
            }
            if speed > SPRINT_SPEED_MS {
                self.sprint_run[i] = self.sprint_run[i].saturating_add(1);
                if self.sprint_run[i] >= min_ticks && !self.sprint_counted[i] {
                    self.sprints[i] += 1;
                    self.sprint_counted[i] = true;
                }
            } else {
                self.sprint_run[i] = 0;
                self.sprint_counted[i] = false;
            }
        }
    }

    /// Один отсчёт формы обороняющейся команды (раз в игровую секунду).
    pub fn on_shape(&mut self, team: usize, m: &ShapeMetrics) {
        self.shape_samples[team] += 1;
        let sum = &mut self.shape_sum[team];
        for (dst, src) in sum
            .iter_mut()
            .zip([m.back_x, m.front_x, m.depth, m.length, m.width, m.mean_x])
        {
            *dst += src;
        }
    }
}
