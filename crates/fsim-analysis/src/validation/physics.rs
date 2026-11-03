//! Физика по позициям и булевы порядки (`docs/07-validation.md` §2, `REQ-M7-004`).

use super::{OrderRow, PositionRow};
use crate::record::MatchRecord;
use crate::targets::Targets;
use fsim_core::data::Position;
use fsim_core::telemetry::Telemetry;
use fsim_core::world::PLAYERS;
use std::collections::BTreeMap;

/// Группы строк физики в порядке вывода.
const GROUPS: [&str; 6] = ["GK", "CB", "FB+WB", "DM+CM", "AM+W", "ST"];
/// Полевые группы для проверки «CB меньше всех».
const OUTFIELD: [&str; 5] = ["CB", "FB+WB", "DM+CM", "AM+W", "ST"];

/// Средние по позиционным группам: дистанция и спринты делятся на число матчей.
pub(super) fn rows(recs: &[MatchRecord], tel: &Telemetry) -> Vec<PositionRow> {
    let pos = slot_positions(recs);
    GROUPS
        .iter()
        .map(|g| {
            let (dist, sprints, speed, count) = accumulate(tel, &pos, g);
            let n = recs.len().max(1) as f64;
            PositionRow {
                group: (*g).into(),
                label: group_label(g).into(),
                dist_km: if count == 0 {
                    0.0
                } else {
                    dist / count as f64 / n / 1000.0
                },
                sprints: if count == 0 {
                    0.0
                } else {
                    sprints / count as f64 / n
                },
                max_speed_ms: if count == 0 {
                    0.0
                } else {
                    speed / count as f64
                },
            }
        })
        .collect()
}

/// Проверки `targets.orderings`; неизвестный id — не выполнено.
pub(super) fn ordering_rows(
    recs: &[MatchRecord],
    targets: &Targets,
    tel: &Telemetry,
) -> Vec<OrderRow> {
    let pos = slot_positions(recs);
    let mean = |g: &str| {
        let (dist, _, _, count) = accumulate(tel, &pos, g);
        if count == 0 || recs.is_empty() {
            0.0
        } else {
            dist / count as f64 / recs.len() as f64
        }
    };
    targets
        .orderings
        .iter()
        .map(|t| {
            let ok = match t.id.as_str() {
                "cm_more_than_cb" => mean("DM+CM") > mean("CB"),
                "cb_least" => {
                    let cb = mean("CB");
                    OUTFIELD
                        .iter()
                        .filter(|g| **g != "CB")
                        .all(|g| cb < mean(g))
                }
                "modal_scorelines" => modal_scorelines(recs),
                _ => false,
            };
            OrderRow {
                id: t.id.clone(),
                label: t.label.clone(),
                ok,
            }
        })
        .collect()
}

fn slot_positions(recs: &[MatchRecord]) -> [u8; PLAYERS] {
    recs.first().map_or([0; PLAYERS], |r| r.pos)
}

fn group_key(p: Position) -> &'static str {
    match p {
        Position::GK => "GK",
        Position::CB => "CB",
        Position::FB | Position::WB => "FB+WB",
        Position::DM | Position::CM => "DM+CM",
        Position::AM | Position::W => "AM+W",
        Position::ST => "ST",
    }
}

fn group_label(g: &str) -> &'static str {
    match g {
        "GK" => "вратари",
        "CB" => "центральные защитники",
        "FB+WB" => "фланговые защитники",
        "DM+CM" => "центральные полузащитники",
        "AM+W" => "атакующие полузащитники и вингеры",
        _ => "нападающие",
    }
}

/// Суммы дистанции, спринтов и максимумов скорости слотов группы.
fn accumulate(tel: &Telemetry, pos: &[u8; PLAYERS], group: &str) -> (f64, f64, f64, usize) {
    let mut out = (0.0, 0.0, 0.0, 0);
    for (i, &p) in pos.iter().enumerate() {
        let Some(p) = Position::ALL.get(p as usize) else {
            continue;
        };
        if group_key(*p) != group {
            continue;
        }
        out.0 += tel.dist_m[i] as f64;
        out.1 += tel.sprints[i] as f64;
        out.2 += tel.max_speed_ms[i] as f64;
        out.3 += 1;
    }
    out
}

/// Два самых частых точных счёта без ориентации; метка — больше:меньше.
fn modal_scorelines(recs: &[MatchRecord]) -> bool {
    let mut counts: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for r in recs {
        let (hi, lo) = (r.goals[0].max(r.goals[1]), r.goals[0].min(r.goals[1]));
        *counts.entry((hi, lo)).or_default() += 1;
    }
    let mut order: Vec<((u32, u32), u32)> = counts.into_iter().collect();
    order.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let top: Vec<String> = order
        .iter()
        .take(2)
        .map(|(k, _)| format!("{}:{}", k.0, k.1))
        .collect();
    top.len() == 2 && top.iter().any(|s| s == "1:0") && top.iter().any(|s| s == "1:1")
}
