//! Один ход вперёд: порог качества выключает предвидение, стенка ценнее паса в тупик.

use fsim_core::config::Config;
use fsim_core::decision::{explain, Candidate, Ctx, Kind};
use fsim_core::embedded;
use fsim_core::positioning::team::TeamSetup;
use fsim_core::value::Xt;
use glam::Vec2;

const ME: usize = 6;
/// Ближний партнёр со свободным продолжением вперёд.
const RELAY: usize = 8;
/// Свободный партнёр впереди за защитником, перекрывающим прямой коридор A->C.
const TARGET: usize = 9;
/// Партнёр у линии ворот: любое продолжение только назад, прироста xT нет.
const DEAD_END: usize = 10;

#[derive(Clone, Copy)]
enum Mode {
    Off,
    On,
    Threshold,
}

fn config(mode: Mode) -> Config {
    let mut c = embedded::config().unwrap();
    c.decision.candidates.stage1_keep = 40;
    // Тест про предвидение, а не про офсайд: убираем штраф за положение получателя.
    c.decision.offside.enabled = false;
    match mode {
        Mode::Off => {
            c.decision.lookahead.gamma_min = 0.0;
            c.decision.lookahead.gamma_max = 0.0;
        }
        Mode::On => c.decision.lookahead.min_quality = 0.0,
        Mode::Threshold => c.decision.lookahead.min_quality = 1.0,
    }
    c
}

fn mates() -> [Vec2; 11] {
    let mut p = [Vec2::ZERO; 11];
    // Остальные партнёры тесно у пасующего: их пасы на этапе 0 не строятся.
    for (j, v) in p.iter_mut().enumerate() {
        *v = Vec2::new(50.0 + 0.1 * j as f32, 0.2);
    }
    p[ME] = Vec2::new(50.0, 0.0);
    p[RELAY] = Vec2::new(56.0, 14.0);
    p[TARGET] = Vec2::new(84.0, 10.0);
    p[DEAD_END] = Vec2::new(104.0, 0.0);
    p
}

fn opps() -> [Vec2; 11] {
    let mut o = [Vec2::ZERO; 11];
    for (j, v) in o.iter_mut().enumerate() {
        *v = Vec2::new(20.0 + 0.1 * j as f32, -30.0);
    }
    // Ровно на линии A->C, но вне коридора B->C.
    o[0] = Vec2::new(67.0, 5.0);
    o
}

fn evaluated(mode: Mode) -> Vec<Candidate> {
    let c = config(mode);
    let style = &c.styles["balanced"];
    let team = TeamSetup::uniform(&c, "4-3-3", style, c.sandbox.uniform_attr).unwrap();
    let opp = TeamSetup::uniform(&c, "4-3-3", style, c.sandbox.uniform_attr).unwrap();
    let xt = Xt::new(
        c.xt.clone(),
        c.physics.pitch.length_m,
        c.physics.pitch.width_m,
    );
    let (pos, opp_pos, zero) = (mates(), opps(), [Vec2::ZERO; 11]);
    let ctx = Ctx {
        cfg: &c.decision,
        phys: &c.physics,
        xt: &xt,
        me: ME,
        mates_pos: &pos,
        mates_vel: &zero,
        opp_pos: &opp_pos,
        opp_vel: &zero,
        team: &team,
        opp: &opp,
        held_s: 0.0,
    };
    explain(&ctx).into_iter().map(|(c, _)| c).collect()
}

fn pass_to(cands: &[Candidate], slot: usize) -> f32 {
    cands
        .iter()
        .find(|c| c.slot as usize == slot && c.kind == Kind::PassFeet)
        .expect("пас в ноги партнёру не построен")
        .u
}

#[test]
fn threshold_above_quality_matches_no_lookahead() {
    let off = evaluated(Mode::Off);
    let threshold = evaluated(Mode::Threshold);
    assert_eq!(off.len(), threshold.len());
    for (a, b) in off.iter().zip(&threshold) {
        assert_eq!(a.u, b.u, "ниже порога полезность должна не меняться");
    }
}

#[test]
fn wall_pass_is_more_valuable_than_dead_end_pass() {
    let off = evaluated(Mode::Off);
    let on = evaluated(Mode::On);
    let relay_off = pass_to(&off, RELAY);
    let relay_on = pass_to(&on, RELAY);
    assert!(
        relay_on > relay_off + 1e-4,
        "стенка не усилилась: {relay_on} против {relay_off}"
    );
    let dead_on = pass_to(&on, DEAD_END);
    assert!(
        relay_on > dead_on,
        "пас на B {relay_on} не лучше паса в тупик {dead_on}"
    );
    assert!(
        (dead_on - pass_to(&off, DEAD_END)).abs() < 1e-6,
        "у паса в тупик не должно быть продолжения"
    );
}
