//! Скалярные диапазоны §2 (`docs/07-validation.md`, `REQ-M7-004`).

use super::RangeRow;
use crate::record::MatchRecord;
use crate::targets::{status, Targets};
use fsim_core::data::Position;
use fsim_core::telemetry::Telemetry;
use fsim_core::world::PLAYERS;

/// Индексы зон удара: вратарская, остальная штрафная, вне штрафной.
const SIX_YARD: usize = 0;
const BOX: usize = 1;

/// Строки диапазонов в порядке целей.
pub(super) fn rows(recs: &[MatchRecord], targets: &Targets, tel: &Telemetry) -> Vec<RangeRow> {
    targets
        .ranges
        .iter()
        .map(|t| {
            let value = value(&t.id, recs, tel);
            RangeRow {
                id: t.id.clone(),
                label: t.label.clone(),
                lo: t.lo,
                hi: t.hi,
                value,
                status: value.map(|v| status(t.lo, t.hi, v)),
            }
        })
        .collect()
}

fn value(id: &str, recs: &[MatchRecord], tel: &Telemetry) -> Option<f64> {
    match id {
        "shots_in_box_share" => {
            let (in_box, total) = shot_zones(tel);
            (total > 0.0).then(|| in_box / total)
        }
        "shots_six_yard_share" => {
            let (_, total) = shot_zones(tel);
            let six = team_sum(&tel.shot_zone, SIX_YARD);
            (total > 0.0).then(|| six / total)
        }
        "possession_shot_end_share" => possession_shot_share(tel),
        "field_distance_km" => {
            let (dist, _, _, count) = player_sums(recs, tel, false);
            (count > 0 && !recs.is_empty())
                .then(|| dist / count as f64 / recs.len() as f64 / 1000.0)
        }
        "gk_distance_km" => {
            let (dist, _, _, count) = player_sums(recs, tel, true);
            (count > 0 && !recs.is_empty())
                .then(|| dist / count as f64 / recs.len() as f64 / 1000.0)
        }
        "field_sprints" => {
            let (_, sprints, _, count) = player_sums(recs, tel, false);
            (count > 0 && !recs.is_empty()).then(|| sprints / count as f64 / recs.len() as f64)
        }
        "field_max_speed_ms" => {
            let (_, _, speed, count) = player_sums(recs, tel, false);
            (count > 0).then(|| speed / count as f64)
        }
        _ => None,
    }
}

fn team_sum(hist: &[[u32; 3]; 2], zone: usize) -> f64 {
    hist.iter().map(|t| t[zone] as f64).sum()
}

fn shot_zones(tel: &Telemetry) -> (f64, f64) {
    let total: f64 = tel
        .shot_zone
        .iter()
        .flat_map(|t| t.iter())
        .map(|&v| v as f64)
        .sum();
    let in_box = team_sum(&tel.shot_zone, SIX_YARD) + team_sum(&tel.shot_zone, BOX);
    (in_box, total)
}

fn possession_shot_share(tel: &Telemetry) -> Option<f64> {
    let ends: f64 = tel.poss_shot_end.iter().map(|&v| v as f64).sum();
    let passes: f64 = tel
        .poss_passes_hist
        .iter()
        .flat_map(|t| t.iter())
        .map(|&v| v as f64)
        .sum();
    let total = ends + passes;
    (total > 0.0).then(|| ends / total)
}

/// Суммы дистанции, спринтов и максимумов скорости; `gk` выбирает группу.
fn player_sums(recs: &[MatchRecord], tel: &Telemetry, gk: bool) -> (f64, f64, f64, usize) {
    let pos = recs.first().map_or([0; PLAYERS], |r| r.pos);
    let mut out = (0.0, 0.0, 0.0, 0);
    for (i, &p) in pos.iter().enumerate() {
        let Some(p) = Position::ALL.get(p as usize) else {
            continue;
        };
        if (*p == Position::GK) != gk {
            continue;
        }
        out.0 += tel.dist_m[i] as f64;
        out.1 += tel.sprints[i] as f64;
        out.2 += tel.max_speed_ms[i] as f64;
        out.3 += 1;
    }
    out
}
