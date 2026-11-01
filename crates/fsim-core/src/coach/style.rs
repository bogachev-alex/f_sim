//! Сдвиг стиля по счёту (`REQ-M6-008`): ведущая команда опускает блок и темп,
//! проигрывающая повышает прямоту, ширину и прессинг. Линейный разгон без ступенек.

use crate::config::{CoachConfig, Style};

/// Сдвиг параметров стиля; значения в тех же единицах, что и `Style`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StyleDelta {
    pub directness: f32,
    pub width_in: f32,
    pub press_intensity: f32,
    pub block_height: f32,
    pub line_height: f32,
    pub tempo: f32,
    pub compactness: f32,
}

impl StyleDelta {
    /// Ненулевой сдвиг хотя бы по одному параметру.
    pub fn is_zero(self) -> bool {
        self == StyleDelta::default()
    }

    /// Сумма двух сдвигов покомпонентно.
    pub fn combined(self, other: StyleDelta) -> StyleDelta {
        StyleDelta {
            directness: self.directness + other.directness,
            width_in: self.width_in + other.width_in,
            press_intensity: self.press_intensity + other.press_intensity,
            block_height: self.block_height + other.block_height,
            line_height: self.line_height + other.line_height,
            tempo: self.tempo + other.tempo,
            compactness: self.compactness + other.compactness,
        }
    }
}

/// Сдвиг параметра с учётом базы и предела: результат остаётся в 0–1.
fn shifted(base: f32, delta: f32, max: f32) -> f32 {
    (base + delta.clamp(-max, max)).clamp(0.0, 1.0) - base
}

/// Доля полного сдвига от разницы счёта.
fn score_scale(diff: i32, cfg: &CoachConfig) -> f32 {
    let ref_diff = cfg.score_diff_ref.max(1) as i32;
    diff.abs().min(ref_diff) as f32 / ref_diff as f32
}

/// Линейный разгон после пороговой минуты: 0 до неё, 1 через `ramp_minutes`.
fn ramp(minute: f32, threshold: f32, cfg: &CoachConfig) -> f32 {
    ((minute - threshold) / cfg.ramp_minutes.max(1e-3)).clamp(0.0, 1.0)
}

/// Сдвиг стиля по минуте и разнице счёта; до пороговой минуты — нули.
pub fn score_shift(minute: f32, diff: i32, base: &Style, cfg: &CoachConfig) -> StyleDelta {
    let mut d = StyleDelta::default();
    if diff < 0 && minute >= cfg.trail_minute {
        let r = ramp(minute, cfg.trail_minute, cfg) * score_scale(diff, cfg);
        d.directness = cfg.shift.directness * r;
        d.width_in = cfg.shift.width_in * r;
        d.press_intensity = cfg.shift.press_intensity * r;
    } else if diff > 0 && minute >= cfg.lead_minute {
        let r = ramp(minute, cfg.lead_minute, cfg) * score_scale(diff, cfg);
        d.block_height = -cfg.shift.block_height * r;
        d.line_height = -cfg.shift.line_height * r;
        d.tempo = -cfg.shift.tempo * r;
    }
    d.directness = shifted(base.directness, d.directness, cfg.shift.directness);
    d.width_in = shifted(base.width_in, d.width_in, cfg.shift.width_in);
    d.press_intensity = shifted(
        base.press_intensity,
        d.press_intensity,
        cfg.shift.press_intensity,
    );
    d.block_height = shifted(base.block_height, d.block_height, cfg.shift.block_height);
    d.line_height = shifted(base.line_height, d.line_height, cfg.shift.line_height);
    d.tempo = shifted(base.tempo, d.tempo, cfg.shift.tempo);
    d.compactness = shifted(base.compactness, d.compactness, cfg.shift.compactness);
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embedded;

    #[test]
    fn no_shift_before_threshold_and_ramp_is_monotone() {
        let c = embedded::config().unwrap();
        let base = c.styles.get("positional").unwrap();
        let cc = &c.coach;
        assert!(score_shift(50.0, -1, base, cc).is_zero());
        let a = score_shift(70.0, -1, base, cc).directness;
        let b = score_shift(75.0, -1, base, cc).directness;
        assert!(a > 0.0 && b > a, "разгон {a} -> {b}");
    }
}
