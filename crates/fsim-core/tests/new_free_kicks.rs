//! Штрафные (`REQ-M6-006`): стенка, геометрия, исполнитель и удар поверх стенки.
use fsim_core::config::Config;
use fsim_core::decision::{self, Commit, Ctx, IntentBonus, Kind};
use fsim_core::embedded;
use fsim_core::positioning::team::TeamSetup;
use fsim_core::rules::RestartKind;
use fsim_core::setpieces::{self, PitchDims, SLOTS, WALL_DISTANCE_M};
use fsim_core::value::Xt;
use glam::Vec2;

fn cfg() -> Config {
    embedded::config().unwrap()
}

fn team(c: &Config, style: &str) -> TeamSetup {
    TeamSetup::uniform(c, "4-3-3", &c.styles[style], c.sandbox.uniform_attr).unwrap()
}

fn pitch(c: &Config) -> PitchDims {
    PitchDims {
        length_m: c.physics.pitch.length_m,
        width_m: c.physics.pitch.width_m,
    }
}

fn anchors(t: &TeamSetup) -> [Vec2; SLOTS] {
    core::array::from_fn(|i| Vec2::new(t.slots[i].x, t.slots[i].y))
}

#[test]
fn wall_size_follows_distance_table() {
    let c = cfg();
    let p = pitch(&c);
    let goal = Vec2::new(p.length_m, 0.0);
    let cases = [(20.0, 4), (25.0, 3), (32.0, 2), (40.0, 0)];
    for (d, n) in cases {
        let point = Vec2::new(goal.x - d, 0.0);
        assert_eq!(
            setpieces::wall_size(
                &c.setpieces.free_kick,
                RestartKind::DirectFreeKick,
                point,
                p
            ),
            n,
            "дистанция {d}"
        );
    }
    let in_box = Vec2::new(goal.x - 10.0, 6.0);
    assert_eq!(
        setpieces::wall_size(
            &c.setpieces.free_kick,
            RestartKind::IndirectFreeKick,
            in_box,
            p
        ),
        5
    );
    assert_eq!(
        setpieces::wall_size(
            &c.setpieces.free_kick,
            RestartKind::DirectFreeKick,
            in_box,
            p
        ),
        0
    );
}

fn layout_direct(c: &Config) -> setpieces::Layout {
    let p = pitch(c);
    let own = team(c, "wing_play");
    let opp = team(c, "low_block_counter");
    let point = Vec2::new(p.length_m - 27.0, 8.0);
    setpieces::layout(
        RestartKind::DirectFreeKick,
        &setpieces::LayoutInput {
            taker: 7,
            point,
            own: &anchors(&own),
            opp: &anchors(&opp),
            own_team: &own,
            opp_team: &opp,
            pitch: p,
            cfg: &c.setpieces,
        },
    )
}

#[test]
fn wall_geometry_and_restriction_zone() {
    let c = cfg();
    let p = pitch(&c);
    let l = layout_direct(&c);
    let point = Vec2::new(p.length_m - 27.0, 8.0);
    let goal = Vec2::new(p.length_m, 0.0);
    let dir = (goal - point).normalize();
    let perp = Vec2::new(-dir.y, dir.x);
    let fk = &c.setpieces.free_kick;
    let n = l.wall.count_ones() as usize;
    assert_eq!(
        n,
        setpieces::wall_size(fk, RestartKind::DirectFreeKick, point, p)
    );
    let mut wall: Vec<Vec2> = (1..SLOTS)
        .filter(|&i| l.wall & (1u16 << i) != 0)
        .map(|i| l.opp[i])
        .collect();
    for q in &wall {
        let rel = *q - point;
        let along = rel.dot(dir);
        assert!((along - WALL_DISTANCE_M).abs() <= 0.5, "вдоль {along}");
        assert!(rel.dot(perp).abs() <= 1.0, "поперёк");
    }
    wall.sort_by(|a, b| {
        (*a - point)
            .dot(perp)
            .partial_cmp(&(*b - point).dot(perp))
            .unwrap()
    });
    for pair in wall.windows(2) {
        let gap = (pair[1] - pair[0]).length();
        assert!((gap - fk.wall_spacing_m).abs() < 0.02, "шаг стенки {gap}");
    }
    for i in 1..SLOTS {
        if i == 7 || i == l.dummy {
            continue;
        }
        assert!(
            l.own[i].distance(point) >= WALL_DISTANCE_M - 1e-3,
            "атакующий {i} ближе 9,15 м"
        );
    }
    let side = point.y.signum();
    assert_eq!(l.opp[0].x, p.length_m - fk.keeper_depth_m);
    assert!(l.opp[0].y * side < 0.0, "вратарь не на дальней стороне");
    for i in 0..SLOTS {
        for q in [l.own[i], l.opp[i]] {
            assert!(q.x >= 0.0 && q.x <= p.length_m);
            assert!(q.y.abs() <= p.width_m * 0.5);
        }
    }
}

#[test]
fn taker_is_best_free_kick_within_range() {
    let c = cfg();
    let mut t = team(&c, "balanced");
    let point = Vec2::new(70.0, 4.0);
    let mut pos = [Vec2::new(80.0, 0.0); SLOTS];
    for (i, p) in pos.iter_mut().enumerate() {
        *p = point + Vec2::new(2.0 + i as f32, 1.0);
        t.skills[i].free_kick = 0.2;
    }
    t.skills[8].free_kick = 0.95;
    t.skills[9].free_kick = 0.90;
    let sent = [false; 22];
    assert_eq!(setpieces::choose_taker(&t, &pos, &sent, 0, point, 30.0), 8);
    // Вне радиуса — ближайший полевой.
    assert_eq!(setpieces::choose_taker(&t, &pos, &sent, 0, point, 0.5), 1);
}

fn shot_top(c: &Config, wall: f32, seed: u64) -> Option<f32> {
    let style = &c.styles["balanced"];
    let team = TeamSetup::uniform(c, "4-3-3", style, c.sandbox.uniform_attr).unwrap();
    let opp = TeamSetup::uniform(c, "4-3-3", style, c.sandbox.uniform_attr).unwrap();
    let xt = Xt::new(
        c.xt.clone(),
        c.physics.pitch.length_m,
        c.physics.pitch.width_m,
    );
    let mut pos = [Vec2::new(40.0 + 0.1, -20.0); SLOTS];
    for (i, p) in pos.iter_mut().enumerate() {
        *p = Vec2::new(40.0 + 0.1 * i as f32, -15.0);
    }
    pos[6] = Vec2::new(92.0, 0.0);
    let opp_pos = [Vec2::new(20.0, -30.0); SLOTS];
    let zero = [Vec2::ZERO; SLOTS];
    let ctx = Ctx {
        cfg: &c.decision,
        phys: &c.physics,
        xt: &xt,
        me: 6,
        mates_pos: &pos,
        mates_vel: &zero,
        opp_pos: &opp_pos,
        opp_vel: &zero,
        team: &team,
        opp: &opp,
        held_s: 0.0,
    };
    let intent = IntentBonus::NEUTRAL.shot_scale(wall);
    let mut rng = fsim_core::rng::Rng::new(seed, 1);
    let mut commit = Commit::default();
    let d = decision::decide_with_intent(&ctx, &intent, &mut rng, &mut commit, 0, 20);
    d.top[..d.n_top]
        .iter()
        .find(|x| x.kind == Kind::Shot)
        .map(|x| x.u)
}

#[test]
fn wall_lowers_shot_utility() {
    let c = cfg();
    let free = shot_top(&c, 1.0, 1).expect("удар без стенки не оценён");
    let walled = shot_top(&c, 0.5, 1).expect("удар со стенкой не оценён");
    assert!(
        walled < free,
        "стенка не снижает полезность: {walled} vs {free}"
    );
}

#[test]
fn indirect_free_kick_never_shoots() {
    let c = cfg();
    let style = &c.styles["balanced"];
    let team = TeamSetup::uniform(&c, "4-3-3", style, c.sandbox.uniform_attr).unwrap();
    let opp = TeamSetup::uniform(&c, "4-3-3", style, c.sandbox.uniform_attr).unwrap();
    let xt = Xt::new(
        c.xt.clone(),
        c.physics.pitch.length_m,
        c.physics.pitch.width_m,
    );
    let mut pos = [Vec2::new(40.0, -15.0); SLOTS];
    pos[6] = Vec2::new(92.0, 0.0);
    let opp_pos = [Vec2::new(20.0, -30.0); SLOTS];
    let zero = [Vec2::ZERO; SLOTS];
    let ctx = Ctx {
        cfg: &c.decision,
        phys: &c.physics,
        xt: &xt,
        me: 6,
        mates_pos: &pos,
        mates_vel: &zero,
        opp_pos: &opp_pos,
        opp_vel: &zero,
        team: &team,
        opp: &opp,
        held_s: 0.0,
    };
    let mask = (1 << Kind::PassFeet as u8) | (1 << Kind::PassSpace as u8) | (1 << Kind::Long as u8);
    let intent = IntentBonus::NEUTRAL.restrict(mask, f32::INFINITY);
    for seed in 0..200u64 {
        let mut rng = fsim_core::rng::Rng::new(seed + 1, 1);
        let mut commit = Commit::default();
        let d = decision::decide_with_intent(&ctx, &intent, &mut rng, &mut commit, 0, 20);
        assert_ne!(d.chosen.kind, Kind::Shot, "seed {seed}");
    }
}
