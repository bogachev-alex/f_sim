//! Сырые счётчики детекторов патологий (`docs/07-validation.md` §9, `REQ-M7-002`).
//! Только измерения: фиксированные массивы, без аллокаций и ГПСЧ, на ход матча не влияют.

use super::merge;
use crate::metrics::ReversalCounter;

mod bins;
mod sample;
pub use bins::{
    depth_bin, pingpong_bin, stuck_bin, ATTACK_THIRD_START_FRAC, BOX_CENTRE_HALF_WIDTH_M,
    DEPTH_BINS, DEPTH_BIN_M, JITTER_MIN_ANGLE_DEG, JITTER_MIN_SPEED_MS, JITTER_PERIOD_S,
    KEEPER_FAR_M, LONG_PASS_REF_M, PINGPONG_BINS, STRETCH_REF_M, STUCK_BINS, STUCK_EDGES_S,
    SWARM_BINS, SWARM_RADIUS_M,
};

/// Счётчики детекторов патологий одного матча. `Copy` по построению.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct PathologyTelemetry {
    /// Смены направления движения, сумма 11 игроков команды.
    pub jitter_reversals: [u32; 2],
    /// Отсчёты дрожания, сумма 11 игроков команды.
    pub jitter_samples: [u32; 2],
    /// Сумма числа полевых игроков в радиусе роя по отсчётам.
    pub swarm_sum: u64,
    /// Число отсчётов роя.
    pub swarm_samples: u32,
    /// Гистограмма числа полевых игроков в радиусе роя.
    pub swarm_hist: [u32; SWARM_BINS],
    /// Максимум полевых игроков в радиусе роя.
    pub swarm_max: u8,
    /// Гистограмма длин завершённых цепочек пинг-понга.
    pub pingpong_hist: [u32; PINGPONG_BINS],
    /// Самая длинная цепочка пинг-понга, скопирована в конце матча.
    pub max_pingpong: u32,
    /// Гистограмма длительностей залипания мяча.
    pub stuck_hist: [u32; STUCK_BINS],
    /// Самое долгое залипание, с; скопировано в конце матча.
    pub max_stuck_s: f32,
    /// Секунды атаки в последней трети для обороняющейся команды.
    pub empty_box_samples: [u32; 2],
    /// Секунды без полевого игрока обороны в центральной зоне штрафной.
    pub empty_box_hits: [u32; 2],
    /// Голы без зарегистрированного удара или пенальти во владении (без автоголов).
    pub goals_without_shot: u32,
    /// Живые секунды с вратарём дальше `KEEPER_FAR_M` от своей линии.
    pub keeper_far_samples: [u32; 2],
    /// Живые секунды вратаря команды.
    pub keeper_samples: [u32; 2],
    /// Длинные пасы (>= `LONG_PASS_REF_M`), принятые партнёром.
    pub long_pass_ok: [u32; 2],
    /// Длинные пасы (>= `LONG_PASS_REF_M`) по командам.
    pub long_pass_att: [u32; 2],
    /// Гистограмма глубины обороны по 5 м, последняя корзина открытая.
    pub depth_hist: [[u32; DEPTH_BINS]; 2],
    /// Самый долгий непрерывный прогон глубины выше порога, с.
    pub stretch_run_max_s: [[f32; 3]; 2],
    #[serde(skip)]
    jitter: [ReversalCounter; 2],
    #[serde(skip)]
    jitter_ticks: u32,
    #[serde(skip)]
    stretch_run: [[u32; 3]; 2],
    #[serde(skip)]
    poss_team: u8,
    #[serde(skip)]
    long_pass_pending: bool,
    #[serde(skip)]
    long_pass_team: u8,
    #[serde(skip)]
    finalized: bool,
}

impl PathologyTelemetry {
    pub fn new() -> Self {
        PathologyTelemetry {
            jitter_reversals: [0; 2],
            jitter_samples: [0; 2],
            swarm_sum: 0,
            swarm_samples: 0,
            swarm_hist: [0; SWARM_BINS],
            swarm_max: 0,
            pingpong_hist: [0; PINGPONG_BINS],
            max_pingpong: 0,
            stuck_hist: [0; STUCK_BINS],
            max_stuck_s: 0.0,
            empty_box_samples: [0; 2],
            empty_box_hits: [0; 2],
            goals_without_shot: 0,
            keeper_far_samples: [0; 2],
            keeper_samples: [0; 2],
            long_pass_ok: [0; 2],
            long_pass_att: [0; 2],
            depth_hist: [[0; DEPTH_BINS]; 2],
            stretch_run_max_s: [[0.0; 3]; 2],
            jitter: [ReversalCounter::default(); 2],
            jitter_ticks: 0,
            stretch_run: [[0; 3]; 2],
            poss_team: 255,
            long_pass_pending: false,
            long_pass_team: 0,
            finalized: false,
        }
    }

    /// Суммирует счётчики пакета матчей; максимумы берутся поэлементно.
    pub fn merge(&mut self, other: &Self) {
        merge::add1(&mut self.jitter_reversals, &other.jitter_reversals);
        merge::add1(&mut self.jitter_samples, &other.jitter_samples);
        self.swarm_sum = self.swarm_sum.saturating_add(other.swarm_sum);
        self.swarm_samples = self.swarm_samples.saturating_add(other.swarm_samples);
        merge::add1(&mut self.swarm_hist, &other.swarm_hist);
        self.swarm_max = self.swarm_max.max(other.swarm_max);
        merge::add1(&mut self.pingpong_hist, &other.pingpong_hist);
        self.max_pingpong = self.max_pingpong.max(other.max_pingpong);
        merge::add1(&mut self.stuck_hist, &other.stuck_hist);
        self.max_stuck_s = self.max_stuck_s.max(other.max_stuck_s);
        merge::add1(&mut self.empty_box_samples, &other.empty_box_samples);
        merge::add1(&mut self.empty_box_hits, &other.empty_box_hits);
        self.goals_without_shot = self
            .goals_without_shot
            .saturating_add(other.goals_without_shot);
        merge::add1(&mut self.keeper_far_samples, &other.keeper_far_samples);
        merge::add1(&mut self.keeper_samples, &other.keeper_samples);
        merge::add1(&mut self.long_pass_ok, &other.long_pass_ok);
        merge::add1(&mut self.long_pass_att, &other.long_pass_att);
        merge::add2(&mut self.depth_hist, &other.depth_hist);
        for (a, b) in self
            .stretch_run_max_s
            .iter_mut()
            .zip(other.stretch_run_max_s)
        {
            for (x, y) in a.iter_mut().zip(b) {
                *x = x.max(y);
            }
        }
    }

    /// Конец матча: дозакрывает текущие эпизоды и копирует максимумы детекторов.
    pub fn on_match_end(
        &mut self,
        stuck_s: f32,
        pingpong_len: u32,
        max_stuck_s: f32,
        max_pingpong: u32,
    ) {
        if self.finalized {
            return;
        }
        self.finalized = true;
        self.on_stuck_end(stuck_s);
        self.on_pingpong_end(pingpong_len);
        self.max_stuck_s = self.max_stuck_s.max(max_stuck_s);
        self.max_pingpong = self.max_pingpong.max(max_pingpong);
    }
}

impl Default for PathologyTelemetry {
    fn default() -> Self {
        Self::new()
    }
}
