//! ИИ тренера (`REQ-M6-008`): чистые решения о замене, сдвиг стиля по счёту и анализ
//! метрик перерыва.

use fsim_core::coach::halftime::{self, HalftimeStats};
use fsim_core::coach::style::{self, StyleDelta};
use fsim_core::coach::subs::{self, BenchView, CoachView};
use fsim_core::coach::{line_of, Line};
use fsim_core::config::Config;
use fsim_core::data::Position;
use fsim_core::embedded;

fn cfg() -> Config {
    embedded::config().unwrap()
}

fn bench(pos: Position) -> BenchView {
    BenchView {
        pos,
        attack: 0.5,
        defend: 0.5,
    }
}

fn view(bench_positions: &[Position]) -> CoachView {
    let mut v = CoachView {
        minute: 70.0,
        ..CoachView::default()
    };
    v.slots[5].line = Some(Line::Mid);
    v.slots[9].line = Some(Line::Fwd);
    for (i, &p) in bench_positions.iter().enumerate() {
        v.bench[i] = Some(bench(p));
    }
    v
}

#[test]
fn shift_direction_and_ramp() {
    let c = cfg();
    let base = c.styles.get("positional").unwrap();
    let cc = &c.coach;
    let early = style::score_shift(50.0, -1, base, cc);
    assert_eq!(early, StyleDelta::default(), "до порога сдвига нет");
    let at_threshold = style::score_shift(cc.trail_minute, -1, base, cc);
    assert_eq!(
        at_threshold,
        StyleDelta::default(),
        "разгон начинается с нуля"
    );
    let mid = style::score_shift(67.5, -1, base, cc);
    let trail = style::score_shift(75.0, -1, base, cc);
    assert!(trail.directness >= mid.directness, "разгон монотонный");
    assert!(trail.directness > 0.0 && trail.width_in > 0.0);
    assert!(trail.press_intensity > 0.0);
    assert!(trail.block_height.abs() <= cc.shift.block_height + 1e-6);
    let lead = style::score_shift(85.0, 2, base, cc);
    assert!(lead.block_height < 0.0 && lead.line_height < 0.0 && lead.tempo < 0.0);
    assert!(lead.directness.abs() <= 1e-6, "лидер не добавляет прямоту");
    // Сдвиг не выходит за предел и не уводит стиль из 0–1.
    let applied = (base.directness + trail.directness).clamp(0.0, 1.0);
    assert!((applied - base.directness).abs() <= cc.shift.directness + 1e-6);
}

#[test]
fn fatigue_picks_line_match_and_never_keeper() {
    let c = cfg();
    let cc = &c.coach;
    let mut v = view(&[Position::CB, Position::ST, Position::CM]);
    v.slots[5].fatigue = 0.9;
    let sub = subs::choose(&v, cc).expect("уставший полузащитник меняется");
    assert_eq!(sub.slot, 5);
    assert_eq!(sub.bench_idx, 2, "в своей линии — полузащитник");
    // Вратарь не меняется даже при усталости.
    let mut v = view(&[Position::GK]);
    v.slots[5].fatigue = 0.0;
    v.slots[0].line = None;
    v.slots[0].fatigue = 1.0;
    assert_eq!(subs::choose(&v, cc), None);
    // Удалённый игрок не возвращается даже при усталости.
    let mut v = view(&[Position::CM]);
    v.slots[5].fatigue = 0.9;
    v.slots[5].sent_off = true;
    assert_eq!(subs::choose(&v, cc), None);
    // Одна замена за оценку: два уставших — возвращается ровно одна.
    let mut v = view(&[Position::CB, Position::CM]);
    v.slots[5].fatigue = 0.9;
    v.slots[3].fatigue = 0.9;
    v.slots[3].line = Some(Line::Def);
    assert!(subs::choose(&v, cc).is_some());
}

#[test]
fn limits_windows_and_gap() {
    let c = cfg();
    let cc = &c.coach;
    let mut v = view(&[Position::CM]);
    v.slots[5].fatigue = 0.9;
    assert!(subs::choose(&v, cc).is_some());
    v.subs_used = cc.max_subs;
    assert_eq!(subs::choose(&v, cc), None, "лимит замен");
    v.subs_used = 0;
    v.windows_used = cc.max_windows;
    assert_eq!(subs::choose(&v, cc), None, "лимит окон");
    v.windows_used = 0;
    v.last_sub_minute = Some(v.minute - cc.min_gap_s / 120.0);
    assert_eq!(subs::choose(&v, cc), None, "минимальный интервал");
    v.last_sub_minute = Some(v.minute - cc.min_gap_s / 30.0);
    assert!(subs::choose(&v, cc).is_some(), "интервал выдержан");
    v.windows_used = cc.max_windows;
    v.halftime = true;
    assert!(subs::choose(&v, cc).is_some(), "перерыв — бесплатное окно");
}

#[test]
fn scoring_rules_pick_forward_and_defender() {
    let c = cfg();
    let cc = &c.coach;
    let mut v = view(&[Position::CB, Position::CM, Position::ST]);
    v.score_diff = -1;
    v.minute = 75.0;
    let sub = subs::choose(&v, cc).expect("отстающая команда меняет защитника на форварда");
    assert_eq!(sub.slot, 5, "слабейший по атаке из опорных");
    assert_eq!(sub.bench_idx, 2, "выходит нападающий");
    let mut v = view(&[Position::CB, Position::CM, Position::ST]);
    v.score_diff = 1;
    v.minute = 80.0;
    let sub = subs::choose(&v, cc).expect("лидер меняет форварда на защитника");
    assert_eq!(sub.slot, 9);
    assert_eq!(sub.bench_idx, 0, "выходит защитник");
}

#[test]
fn yellow_defender_after_sixty() {
    let c = cfg();
    let cc = &c.coach;
    let mut v = view(&[Position::CB]);
    v.slots[3].line = Some(Line::Def);
    v.slots[3].yellow = true;
    v.minute = 61.0;
    v.score_diff = 0;
    v.opp_attack = 0.0;
    assert_eq!(subs::choose(&v, cc), None, "риска нет — замены нет");
    v.opp_attack = 1.0;
    let sub = subs::choose(&v, cc).expect("сильная атака соперника — замена защитника");
    assert_eq!(sub.slot, 3);
    assert_eq!(
        line_of(v.bench[sub.bench_idx].unwrap().pos),
        Some(Line::Def)
    );
}

#[test]
fn halftime_analysis_rules() {
    let c = cfg();
    let cc = &c.coach;
    let flank = HalftimeStats {
        opp_shots_left: 8,
        opp_shots_right: 2,
        our_tackles_won: 10,
        our_interceptions: 10,
        opp_passes: 500,
        our_passes: 500,
        our_shots: 60,
    };
    assert!(halftime::analyze(&flank, cc).compactness > 0.0);
    let even = HalftimeStats {
        opp_shots_left: 5,
        opp_shots_right: 5,
        ..flank
    };
    assert_eq!(halftime::analyze(&even, cc).compactness, 0.0);
    let weak_press = HalftimeStats {
        our_tackles_won: 0,
        our_interceptions: 1,
        ..even
    };
    assert!(halftime::analyze(&weak_press, cc).press_intensity < 0.0);
    let strong_press = HalftimeStats {
        our_tackles_won: 60,
        our_interceptions: 40,
        ..even
    };
    assert_eq!(halftime::analyze(&strong_press, cc).press_intensity, 0.0);
    let sterile = HalftimeStats {
        our_passes: 700,
        opp_passes: 300,
        our_shots: 10,
        ..even
    };
    assert!(halftime::analyze(&sterile, cc).directness > 0.0);
    let sharp = HalftimeStats {
        our_shots: 200,
        ..sterile
    };
    assert_eq!(halftime::analyze(&sharp, cc).directness, 0.0);
}
