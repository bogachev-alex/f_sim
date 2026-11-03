//! Вердикты детекторов патологий §9 (`REQ-M7-004`).

use super::{PathRow, PathStatus};
use crate::record::MatchRecord;
use crate::targets::Targets;
use fsim_core::telemetry::Telemetry;

/// Строки патологий в порядке целей; красный строго выше `max`.
pub(super) fn rows(recs: &[MatchRecord], targets: &Targets, tel: &Telemetry) -> Vec<PathRow> {
    targets
        .pathologies
        .iter()
        .map(|t| {
            let value = value(&t.id, recs, tel);
            PathRow {
                id: t.id.clone(),
                label: t.label.clone(),
                value,
                max: t.max,
                status: if value > t.max {
                    PathStatus::Red
                } else {
                    PathStatus::Ok
                },
            }
        })
        .collect()
}

fn value(id: &str, recs: &[MatchRecord], tel: &Telemetry) -> f64 {
    let p = &tel.pathology;
    match id {
        "jitter_rate" => ratio(sum(&p.jitter_reversals), sum(&p.jitter_samples)),
        "swarm_mean" => ratio(p.swarm_sum as f64, p.swarm_samples as f64),
        "pingpong_max" => p.max_pingpong as f64,
        "stuck_max_s" => p.max_stuck_s as f64,
        "empty_box_share" => ratio(sum(&p.empty_box_hits), sum(&p.empty_box_samples)),
        "goals_without_shot_share" => {
            let goals: f64 = recs.iter().map(|r| (r.goals[0] + r.goals[1]) as f64).sum();
            ratio(p.goals_without_shot as f64, goals)
        }
        "keeper_far_share" => ratio(sum(&p.keeper_far_samples), sum(&p.keeper_samples)),
        "long_pass_ok_share" => ratio(sum(&p.long_pass_ok), sum(&p.long_pass_att)),
        "stretch_40m_run_s" => p
            .stretch_run_max_s
            .iter()
            .flatten()
            .fold(0.0f32, |m, &v| m.max(v)) as f64,
        _ => 0.0,
    }
}

fn sum<const N: usize>(xs: &[u32; N]) -> f64 {
    xs.iter().map(|&v| v as f64).sum()
}

fn ratio(num: f64, den: f64) -> f64 {
    if den > 0.0 {
        num / den
    } else {
        0.0
    }
}
