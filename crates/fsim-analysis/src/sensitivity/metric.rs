//! Метрики исхода одной команды и матча (`REQ-M7-006`).

use crate::record::MatchRecord;
use fsim_core::data::STARTERS;

/// Первая корзина последних 30 минут: корзины 4–6 покрывают 60–90+ мин.
const LAST30_FROM: usize = 4;
/// Последняя корзина последних 30 минут включительно.
const LAST30_TO: usize = 6;
/// Голы за победу, ничью и поражение.
const POINTS: [f64; 3] = [0.0, 1.0, 3.0];

/// Метрика эффекта.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metric {
    GoalDiff,
    XgDiff,
    Points,
    PassAccuracy,
    ConcededLast30,
    DistanceKm,
    GoalsPerMatch,
}

impl Metric {
    pub const ALL: [Metric; 7] = [
        Metric::GoalDiff,
        Metric::XgDiff,
        Metric::Points,
        Metric::PassAccuracy,
        Metric::ConcededLast30,
        Metric::DistanceKm,
        Metric::GoalsPerMatch,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Metric::GoalDiff => "goal_diff",
            Metric::XgDiff => "xg_diff",
            Metric::Points => "points",
            Metric::PassAccuracy => "pass_accuracy",
            Metric::ConcededLast30 => "conceded_last30",
            Metric::DistanceKm => "distance_km",
            Metric::GoalsPerMatch => "goals_per_match",
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.id() == s)
    }

    /// Значение метрики одного матча; команда A — индекс 0.
    pub fn value(self, m: &MatchRecord) -> f64 {
        let (ga, gb) = (m.goals[0] as f64, m.goals[1] as f64);
        match self {
            Metric::GoalDiff => ga - gb,
            Metric::XgDiff => m.xg[0] as f64 - m.xg[1] as f64,
            Metric::Points => match m.goals[0].cmp(&m.goals[1]) {
                std::cmp::Ordering::Greater => POINTS[2],
                std::cmp::Ordering::Equal => POINTS[1],
                std::cmp::Ordering::Less => POINTS[0],
            },
            Metric::PassAccuracy => {
                let passes = m.passes[0] as f64;
                if passes > 0.0 {
                    m.passes_ok[0] as f64 / passes
                } else {
                    0.0
                }
            }
            Metric::ConcededLast30 => m.telemetry.goals_by_bucket[1][LAST30_FROM..=LAST30_TO]
                .iter()
                .sum::<u32>() as f64,
            Metric::DistanceKm => {
                m.telemetry.dist_m[..STARTERS].iter().sum::<f32>() as f64 / 1000.0
            }
            Metric::GoalsPerMatch => ga + gb,
        }
    }

    /// Аргумент метрики — команда A или весь матч.
    pub fn both_teams(self) -> bool {
        matches!(self, Metric::GoalsPerMatch)
    }
}
