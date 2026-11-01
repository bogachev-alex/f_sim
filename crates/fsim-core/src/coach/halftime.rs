//! Анализ метрик матча в перерыве (`REQ-M6-008`): фланговая концентрация атак
//! соперника, отдача прессинга и бесплодное владение. Все пороги и шаги — в конфиге.

use super::style::StyleDelta;
use crate::config::CoachConfig;

/// Метрики команды к перерыву; всё уже есть в `MatchStats` кроме флангов ударов.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HalftimeStats {
    pub opp_shots_left: u32,
    pub opp_shots_right: u32,
    pub our_tackles_won: u32,
    pub our_interceptions: u32,
    pub opp_passes: u32,
    pub our_passes: u32,
    pub our_shots: u32,
}

/// Сдвиг стиля на второй тайм: компактность, прессинг и прямота.
pub fn analyze(s: &HalftimeStats, cfg: &CoachConfig) -> StyleDelta {
    let h = &cfg.halftime;
    let mut d = StyleDelta::default();
    let (left, right) = (s.opp_shots_left as f32, s.opp_shots_right as f32);
    let shots = left + right;
    if shots > 0.0 && left.max(right) / shots > h.flank_share_threshold {
        d.compactness = h.compactness_step;
    }
    let wins = (s.our_tackles_won + s.our_interceptions) as f32;
    if s.opp_passes > 0 && wins / (s.opp_passes as f32) < h.press_yield_threshold {
        d.press_intensity = -h.press_intensity_step;
    }
    let passes = (s.our_passes + s.opp_passes).max(1) as f32;
    let possession = s.our_passes as f32 / passes;
    let shots_per_pass = s.our_shots as f32 / s.our_passes.max(1) as f32;
    if s.our_passes > 0
        && possession > h.possession_threshold
        && shots_per_pass < h.shots_per_pass_threshold
    {
        d.directness = h.directness_step;
    }
    d.compactness = d
        .compactness
        .clamp(-cfg.shift.compactness, cfg.shift.compactness);
    d.press_intensity = d
        .press_intensity
        .clamp(-cfg.shift.press_intensity, cfg.shift.press_intensity);
    d.directness = d
        .directness
        .clamp(-cfg.shift.directness, cfg.shift.directness);
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embedded;

    #[test]
    fn neutral_metrics_keep_style() {
        let c = embedded::config().unwrap();
        let neutral = HalftimeStats {
            opp_shots_left: 5,
            opp_shots_right: 5,
            our_tackles_won: 50,
            our_interceptions: 50,
            opp_passes: 400,
            our_passes: 400,
            our_shots: 100,
        };
        assert!(analyze(&neutral, &c.coach).is_zero());
    }
}
