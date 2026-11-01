//! Позиция вратаря на биссектрисе угла мяч–штанги (`docs/06-match-rules.md` §1).

use crate::config::KeeperPosition;
use crate::positioning::lerp;
use glam::Vec2;

/// Защита от деления на ноль.
const TINY: f32 = 1e-4;

/// Угроза 0–1: 1 у штрафной, 0 дальше `threat_range_m` от ворот.
pub fn threat(ball: Vec2, cfg: &KeeperPosition) -> f32 {
    let d = ball.length();
    ((cfg.threat_range_m - d) / (cfg.threat_range_m - cfg.threat_near_m).max(TINY)).clamp(0.0, 1.0)
}

/// Глубина от линии ворот по угрозе, стилю (высокая линия) и `gk_positioning`.
pub fn depth(ball: Vec2, line_height: f32, gk_positioning: f32, cfg: &KeeperPosition) -> f32 {
    let base = lerp(cfg.depth_min_m, cfg.depth_max_m, threat(ball, cfg));
    let sweeper = 1.0 + cfg.sweeper_gain * line_height.clamp(0.0, 1.0);
    let skill = 1.0 + cfg.skill_gain * (gk_positioning.clamp(0.0, 1.0) - 0.5);
    (base * sweeper * skill).clamp(cfg.depth_min_m, cfg.depth_max_m)
}

/// Якорь вратаря в системе своей команды: `x` — глубина, `y` — биссектриса, ограниченная
/// створом плюс запас.
pub fn anchor(
    ball: Vec2,
    goal_width_m: f32,
    line_height: f32,
    gk_positioning: f32,
    cfg: &KeeperPosition,
) -> Vec2 {
    let d = depth(ball, line_height, gk_positioning, cfg);
    // Точка на луче «мяч → центр ворот» на глубине `d`; у самой линии — по оси.
    let lateral = ball.y * (1.0 - d / ball.x.max(d + TINY)).clamp(0.0, 1.0);
    let limit = goal_width_m * 0.5 + cfg.lateral_margin_m;
    Vec2::new(d, lateral.clamp(-limit, limit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::KeeperConfig;

    fn cfg() -> KeeperPosition {
        KeeperConfig::from_json(include_str!("../../../../config/keeper.json"))
            .unwrap()
            .position
    }

    #[test]
    fn central_ball_keeps_keeper_on_axis() {
        let c = cfg();
        let p = anchor(Vec2::new(25.0, 0.0), 7.32, 0.5, 0.5, &c);
        assert!(p.y.abs() < 1e-4);
        assert!(p.x > 0.0);
    }

    #[test]
    fn depth_grows_with_threat_and_line() {
        let c = cfg();
        let far = depth(Vec2::new(35.0, 0.0), 0.0, 0.5, &c);
        let near = depth(Vec2::new(8.0, 0.0), 0.0, 0.5, &c);
        assert!(near > far);
        let low = depth(Vec2::new(25.0, 0.0), 0.0, 0.5, &c);
        let high = depth(Vec2::new(25.0, 0.0), 1.0, 0.5, &c);
        assert!(high > low);
    }

    #[test]
    fn touchline_ball_shifts_toward_near_post_inside_margin() {
        let c = cfg();
        let p = anchor(Vec2::new(30.0, 30.0), 7.32, 0.5, 0.5, &c);
        assert!(p.y > 0.0 && p.y < 30.0);
        assert!(p.y <= 7.32 * 0.5 + c.lateral_margin_m + 1e-4);
    }

    #[test]
    fn anchor_is_deterministic() {
        let c = cfg();
        let a = anchor(Vec2::new(22.0, -7.0), 7.32, 0.7, 0.6, &c);
        let b = anchor(Vec2::new(22.0, -7.0), 7.32, 0.7, 0.6, &c);
        assert_eq!(a, b);
    }
}
