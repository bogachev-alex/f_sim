//! Верховая борьба (`REQ-M6-006`, `docs/03-decisions.md` §7): досягаемость по росту и прыжку,
//! веса единоборства с блоками и вратарём. Чистые функции без аллокаций.

use crate::config::{AerialConfig, ContestConfig, CornerConfig};
use crate::rng::Rng;

/// Максимум претендентов на верховой мяч: все игроки обеих команд.
pub const MAX_CONTENDERS: usize = 22;

/// Досягаемость головы: рост плюс прыжок от `aerial`, м.
pub fn header_reach_m(height_m: f32, aerial_skill: f32, cfg: &AerialConfig) -> f32 {
    height_m + cfg.jump_gain_m * aerial_skill.clamp(0.0, 1.0)
}

/// Досягаемость вратаря в штрафной: база сейва плюс бонус за игру на навесах.
pub fn keeper_reach_m(save_reach_height_m: f32, aerial_skill: f32, cfg: &AerialConfig) -> f32 {
    save_reach_height_m + cfg.keeper_reach_bonus * aerial_skill.clamp(0.0, 1.0)
}

/// Участник борьбы за верховой мяч.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Contender {
    /// Досягаемость головы (вратаря — с бонусом), м.
    pub reach_m: f32,
    /// Эффективный навык верховой игры 0–1.
    pub aerial: f32,
    /// Оценка времени прибытия к точке, с.
    pub arrival_s: f32,
    /// Соперников в радиусе блока вокруг претендента.
    pub blockers: u32,
    /// Вратарь в своей штрафной.
    pub is_keeper: bool,
}

/// Веса претендентов; ранний приход считается относительно самого раннего.
pub fn contest_weights(contenders: &[Contender], cfg: &ContestConfig) -> [f32; MAX_CONTENDERS] {
    let mut out = [0.0f32; MAX_CONTENDERS];
    let earliest = contenders
        .iter()
        .map(|c| c.arrival_s)
        .fold(f32::MAX, f32::min);
    for (w, c) in out.iter_mut().zip(contenders) {
        let earlier = if earliest == f32::MAX {
            0.0
        } else {
            (earliest - c.arrival_s).max(-3.0)
        };
        let logit = cfg.k_skill * c.aerial
            + cfg.k_height * (c.reach_m - cfg.height_ref_m)
            + cfg.k_arrival * earlier
            - cfg.k_crowd * c.blockers as f32
            + if c.is_keeper { cfg.k_keeper } else { 0.0 };
        *w = libm::expf(logit.clamp(-60.0, 60.0));
    }
    out
}

/// Победитель борьбы: выбор по весам из потока `rng`. `None` — претендентов нет.
pub fn contest_winner(
    contenders: &[Contender],
    cfg: &ContestConfig,
    rng: &mut Rng,
) -> Option<usize> {
    if contenders.is_empty() {
        return None;
    }
    let weights = contest_weights(contenders, cfg);
    let total: f32 = weights[..contenders.len()].iter().sum();
    if total <= 0.0 {
        return Some(0);
    }
    let mut pick = rng.next_f32() * total;
    for (i, w) in weights[..contenders.len()].iter().enumerate() {
        if pick < *w {
            return Some(i);
        }
        pick -= *w;
    }
    Some(contenders.len() - 1)
}

/// Вероятность ловли на выходе по навыку вратаря (та же логистика, что у сейва).
pub fn claim_probability(gk_skill: f32, cfg: &AerialConfig) -> f32 {
    1.0 / (1.0 + libm::expf(-(cfg.keeper_claim_base + cfg.keeper_claim_gain * gk_skill)))
}

/// Счёт зоны подачи: преимущество своих в воздухе минус лучший соперник и вратарь, с поправкой
/// на точность подачи.
pub fn delivery_score(
    attack_reach: f32,
    defend_reach: f32,
    keeper_reach: f32,
    cross_skill: f32,
    corner: &CornerConfig,
) -> f32 {
    let adv = (attack_reach - defend_reach).max(-1.0);
    let acc = 0.5 + cross_skill * corner.delivery_accuracy_gain;
    (1.25 + adv) * acc - corner.delivery_keeper_cost * (keeper_reach - 2.0).max(0.0)
}
