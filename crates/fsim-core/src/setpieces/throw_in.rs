//! Аут (`REQ-M6-006`): бросающий на точке, три варианта вдоль линии, опека ближайшими.

use super::util::{clear_of, inside_pitch};
use super::{Layout, PitchDims, SLOTS, THROW_IN_MARK_DISTANCE_M};
use crate::config::SetPiecesConfig;
use crate::positioning::team::{Group, TeamSetup};
use glam::Vec2;

pub(super) fn apply(
    point: Vec2,
    taker: usize,
    own_team: &TeamSetup,
    pitch: PitchDims,
    cfg: &SetPiecesConfig,
    l: &mut Layout,
) {
    let t = &cfg.throw_in;
    l.own[taker] = point;
    let outlets = nearest_outlets(point, taker, own_team, &l.own);
    l.outlets = outlets;
    let inside_dir = if point.y >= 0.0 { -1.0 } else { 1.0 };
    let variants = [&t.short, &t.medium, &t.long];
    for (k, slot) in outlets.iter().enumerate() {
        if *slot == usize::MAX {
            continue;
        }
        let o = variants[k];
        l.own[*slot] = inside_pitch(
            Vec2::new(point.x + o.ahead_m, point.y + inside_dir * o.inside_m),
            pitch,
        );
    }
    mark_outlets(point, &outlets, pitch, cfg, l);
}

/// Три ближайших полевых партнёра к точке аута: короткий, средний и длинный варианты.
fn nearest_outlets(
    point: Vec2,
    taker: usize,
    own_team: &TeamSetup,
    anchors: &[Vec2; SLOTS],
) -> [usize; 3] {
    let mut best = [(f32::MAX, usize::MAX); 3];
    for (i, anchor) in anchors.iter().enumerate() {
        if i == taker
            || own_team
                .slots
                .get(i)
                .is_some_and(|s| s.group == Group::Keeper)
        {
            continue;
        }
        insert_nearest(&mut best, point.distance(*anchor), i);
    }
    [best[0].1, best[1].1, best[2].1]
}

fn insert_nearest(best: &mut [(f32, usize); 3], d: f32, slot: usize) {
    for k in 0..best.len() {
        if d < best[k].0 {
            for j in (k + 1..best.len()).rev() {
                best[j] = best[j - 1];
            }
            best[k] = (d, slot);
            return;
        }
    }
}

/// Опека вариантов: ближайший свободный соперник встаёт между вариантом и чужими воротами.
fn mark_outlets(
    point: Vec2,
    outlets: &[usize; 3],
    pitch: PitchDims,
    cfg: &SetPiecesConfig,
    l: &mut Layout,
) {
    let mut used = [false; SLOTS];
    for outlet in outlets.iter().take(cfg.throw_in.markers as usize) {
        if *outlet == usize::MAX {
            break;
        }
        let target = l.own[*outlet];
        let Some(j) = nearest_opp(target, &l.opp, &used) else {
            break;
        };
        used[j] = true;
        l.markers += 1;
        let p = target + Vec2::new(cfg.throw_in.marker_depth_m, 0.0);
        l.opp[j] = inside_pitch(clear_of(p, point, THROW_IN_MARK_DISTANCE_M), pitch);
    }
    for (i, is_used) in used.iter().enumerate().skip(1) {
        if !*is_used {
            l.opp[i] = inside_pitch(clear_of(l.opp[i], point, THROW_IN_MARK_DISTANCE_M), pitch);
        }
    }
}

fn nearest_opp(target: Vec2, opp: &[Vec2; SLOTS], used: &[bool; SLOTS]) -> Option<usize> {
    (1..SLOTS)
        .filter(|&i| !used[i])
        .map(|i| (target.distance(opp[i]), i))
        .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
        .map(|(_, i)| i)
}
