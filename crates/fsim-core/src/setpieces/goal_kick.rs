//! Удар от ворот (`REQ-M6-006`): вратарь на точке, защитники растянуты, соперники вне
//! штрафной; линия прессинга выводится из стиля соперника.

use super::util::outside_penalty;
use super::{Layout, PitchDims, PENALTY_AREA_DEPTH_M, PENALTY_AREA_WIDTH_M, SLOTS};
use crate::config::SetPiecesConfig;
use crate::data::Position;
use crate::positioning::team::{Group, TeamSetup};
use glam::Vec2;

pub(super) fn apply(
    taker: usize,
    own_team: &TeamSetup,
    opp_team: &TeamSetup,
    pitch: PitchDims,
    cfg: &SetPiecesConfig,
    l: &mut Layout,
) {
    let g = &cfg.goal_kick;
    spread_own(own_team, pitch, cfg, l);
    let edge = PENALTY_AREA_DEPTH_M + g.opp_edge_m;
    let half = PENALTY_AREA_WIDTH_M * 0.5 + g.opp_edge_m;
    // Чем агрессивнее прессинг и выше блок, тем ближе линия соперников к штрафной.
    let press = (opp_team.style.press_intensity * (0.5 + 0.5 * opp_team.style.block_height))
        .clamp(0.0, 1.0);
    let halfway = pitch.half_len();
    let press_line = edge + g.opp_line_inset_m;
    let line_x = halfway + (press_line - halfway) * press;
    for i in 1..SLOTS {
        let forward = opp_team
            .slots
            .get(i)
            .is_some_and(|s| s.group != Group::Keeper && s.depth > 0.55);
        if forward {
            l.opp[i].x = line_x;
            l.opp[i].y = receiver_y(l.opp[i], taker, own_team, l);
        }
        l.opp[i] = outside_penalty(l.opp[i], edge, half);
    }
}

/// Свои: вратарь на точке, центральные защитники разведены, фланги у углов штрафной, опорник глубже.
fn spread_own(own_team: &TeamSetup, pitch: PitchDims, cfg: &SetPiecesConfig, l: &mut Layout) {
    let g = &cfg.goal_kick;
    let mut cb = 0usize;
    for i in 1..SLOTS {
        let Some(slot) = own_team.slots.get(i) else {
            continue;
        };
        match slot.pos {
            Position::CB => {
                let side = if cb == 0 { 1.0 } else { -1.0 };
                l.own[i] = Vec2::new(g.cb_x_m, side * g.cb_spread_m * 0.5);
                cb += 1;
            }
            Position::FB | Position::WB => {
                let side = if l.own[i].y >= 0.0 { 1.0 } else { -1.0 };
                let y = side * (PENALTY_AREA_WIDTH_M * 0.5 - g.fullback_inset_m);
                l.own[i] = Vec2::new(g.fullback_x_m, y);
            }
            Position::DM => {
                l.own[i] = Vec2::new(g.dm_x_m, l.own[i].y);
            }
            _ => {}
        }
        l.own[i] = Vec2::new(
            l.own[i].x.clamp(0.5, pitch.length_m - 0.5),
            l.own[i]
                .y
                .clamp(-pitch.half_wid() + 0.5, pitch.half_wid() - 0.5),
        );
    }
}

/// Ближайший по флангу вероятный получатель своей команды.
fn receiver_y(p: Vec2, taker: usize, own_team: &TeamSetup, l: &Layout) -> f32 {
    let mut best = (f32::MAX, p.y);
    for i in 1..SLOTS {
        if i == taker {
            continue;
        }
        let Some(slot) = own_team.slots.get(i) else {
            continue;
        };
        if matches!(slot.pos, Position::ST | Position::W | Position::AM) {
            continue;
        }
        let d = (l.own[i].y - p.y).abs();
        if d < best.0 {
            best = (d, l.own[i].y);
        }
    }
    best.1
}
