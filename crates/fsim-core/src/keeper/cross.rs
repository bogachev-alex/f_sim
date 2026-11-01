//! Игра вратаря на навесах (`docs/06-match-rules.md` §1): выход на точку приземления, если
//! вратарь успевает раньше ближайшего удара головой.

use crate::config::KeeperCross;

/// Выход на навес: запас по времени и Bernoulli на `gk_command`.
pub fn should_commit(
    t_gk: f32,
    t_head: f32,
    gk_command: f32,
    roll: f32,
    cfg: &KeeperCross,
) -> bool {
    if t_gk + cfg.commit_margin_s >= t_head {
        return false;
    }
    let p = (cfg.commit_base + cfg.commit_gain * gk_command.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    roll < p
}

/// Мяч ещё в воздухе и может быть снят с навеса.
pub fn is_cross(airborne: bool, t_land: f32, cfg: &KeeperCross) -> bool {
    airborne && t_land <= cfg.head_horizon_s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::KeeperConfig;

    fn cfg() -> KeeperCross {
        KeeperConfig::from_json(include_str!("../../../../config/keeper.json"))
            .unwrap()
            .cross
    }

    #[test]
    fn commit_needs_time_advantage() {
        let c = cfg();
        assert!(!should_commit(1.0, 0.9, 0.9, 0.0, &c));
        assert!(should_commit(0.5, 1.0, 0.9, 0.0, &c));
    }

    #[test]
    fn better_command_commits_more() {
        let c = cfg();
        let n = |s: f32| {
            (0..1000)
                .filter(|i| should_commit(0.4, 1.0, s, (*i as f32 + 0.5) / 1000.0, &c))
                .count()
        };
        assert!(n(0.9) > n(0.1));
    }
}
