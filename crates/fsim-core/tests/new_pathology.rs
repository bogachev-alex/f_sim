//! Счётчики патологий (`REQ-M7-002`): согласованность, синтетика, детерминизм и
//! неизменность поведения.

use fsim_core::context::MatchContext;
use fsim_core::embedded;
use fsim_core::live_match::{run_full_match, LiveMatch};
use fsim_core::physics::body::BodyParams;
use fsim_core::positioning::team::TeamSetup;
use fsim_core::sink::NoopSink;
use fsim_core::telemetry::pathology::{depth_bin, pingpong_bin, stuck_bin};
use fsim_core::telemetry::PathologyTelemetry;
use fsim_core::world::{World, PLAYERS};

/// Полный матч positional против gegenpress на конфиге из `embedded`.
fn full(seed: u64) -> LiveMatch<NoopSink> {
    let cfg = embedded::config().unwrap();
    let q = cfg.sandbox.uniform_attr;
    let team = |style: &str| TeamSetup::uniform(&cfg, "4-3-3", &cfg.styles[style], q).unwrap();
    let mut m = LiveMatch::new(
        seed,
        &cfg,
        [team("positional"), team("gegenpress")],
        NoopSink,
    );
    m.run_full();
    m
}

fn far_world() -> World {
    let body = BodyParams {
        max_speed: 7.0,
        accel: 3.0,
        decel: 3.0,
        lat_accel: 3.0,
    };
    let mut w = World::new([body; PLAYERS]);
    for n in 0..PLAYERS {
        w.players.pos_x[n] = 0.0;
        w.players.pos_y[n] = 30.0;
    }
    w
}

fn last_nonzero(hist: &[u32]) -> usize {
    hist.iter().rposition(|&c| c > 0).unwrap_or(0)
}

#[test]
fn bin_edges_are_stated() {
    assert_eq!(stuck_bin(0.0), 0);
    assert_eq!(stuck_bin(2.99), 0);
    assert_eq!(stuck_bin(3.0), 1);
    assert_eq!(stuck_bin(6.0), 2);
    assert_eq!(stuck_bin(10.0), 3);
    assert_eq!(stuck_bin(20.0), 4);
    assert_eq!(pingpong_bin(0), 0);
    assert_eq!(pingpong_bin(10), 10);
    assert_eq!(pingpong_bin(11), 11);
    assert_eq!(pingpong_bin(50), 11);
    assert_eq!(depth_bin(0.0), 0);
    assert_eq!(depth_bin(4.99), 0);
    assert_eq!(depth_bin(5.0), 1);
    assert_eq!(depth_bin(45.0), 9);
    assert_eq!(depth_bin(80.0), 9);
}

#[test]
fn counters_are_consistent() {
    for seed in 1..=3u64 {
        let m = full(seed);
        let t = m.telemetry();
        let p = &t.pathology;
        assert_eq!(
            p.swarm_hist.iter().sum::<u32>(),
            p.swarm_samples,
            "seed {seed}: гистограмма роя"
        );
        assert_eq!(
            last_nonzero(&p.pingpong_hist),
            pingpong_bin(p.max_pingpong),
            "seed {seed}: гистограмма пинг-понга"
        );
        assert_eq!(
            last_nonzero(&p.stuck_hist),
            stuck_bin(p.max_stuck_s),
            "seed {seed}: гистограмма залипания"
        );
        let depth: u32 = p.depth_hist.iter().flatten().sum();
        assert_eq!(
            depth,
            t.shape_samples.iter().sum::<u32>(),
            "seed {seed}: глубина обороны"
        );
        for k in 0..2 {
            assert!(p.empty_box_hits[k] <= p.empty_box_samples[k]);
            assert!(p.long_pass_ok[k] <= p.long_pass_att[k]);
        }
    }
}

/// Голы без зарегистрированного удара во владении (добивания после сейва, рикошеты) редки:
/// не больше десятой доли голов. Точный порог детектора задаёт `targets.json` (m7-004).
#[test]
fn goals_without_shot_is_rare() {
    let (mut gws, mut goals) = (0u32, 0u32);
    for seed in 1..=6u64 {
        let m = full(seed);
        gws += m.telemetry().pathology.goals_without_shot;
        goals += m.stats.goals[0] + m.stats.goals[1];
    }
    assert!(
        gws as f32 <= 0.1 * goals as f32,
        "голов без удара {gws} из {goals}"
    );
}

#[test]
fn synthetic_samplers_count_events() {
    let mut w = far_world();
    for n in 0..PLAYERS {
        w.players.vel_x[n] = 2.0;
    }
    let mut p = PathologyTelemetry::new();
    p.sample_jitter(&w);
    for n in 0..PLAYERS {
        w.players.vel_x[n] = -2.0;
    }
    p.sample_jitter(&w);
    assert!(p.jitter_reversals[0] > 0 && p.jitter_samples[0] > 0);

    let mut swarm = far_world();
    for slot in 1..=7 {
        swarm.players.pos_x[slot] = 1.0;
        swarm.players.pos_y[slot] = slot as f32 * 0.5;
    }
    let mut p = PathologyTelemetry::new();
    p.sample_swarm(&swarm);
    assert_eq!((p.swarm_sum, p.swarm_samples, p.swarm_max), (7, 1, 7));
    assert_eq!(p.swarm_hist[7], 1);

    let mut empty = far_world();
    empty.ball_pos.x = 40.0;
    let mut p = PathologyTelemetry::new();
    p.sample_empty_box(&empty, 0, 105.0);
    empty.players.pos_x[11 + 5] = 45.0;
    empty.players.pos_y[11 + 5] = 0.0;
    p.sample_empty_box(&empty, 0, 105.0);
    assert_eq!(p.empty_box_samples, [0, 2]);
    assert_eq!(p.empty_box_hits, [0, 1]);
}

#[test]
fn same_seed_same_telemetry_and_merge_sums() {
    let a = full(5);
    let b = full(5);
    assert_eq!(a.telemetry(), b.telemetry(), "телеметрия недетерминирована");

    let c = full(6);
    let (t1, t2) = (*a.telemetry(), *c.telemetry());
    let (p1, p2) = (t1.pathology, t2.pathology);
    let mut merged = t1;
    merged.merge(&t2);
    assert_eq!(merged.pathology.swarm_sum, p1.swarm_sum + p2.swarm_sum);
    assert_eq!(
        merged.pathology.goals_without_shot,
        p1.goals_without_shot + p2.goals_without_shot
    );
    assert_eq!(
        merged.pathology.stuck_hist,
        core::array::from_fn(|i| p1.stuck_hist[i] + p2.stuck_hist[i])
    );
    assert_eq!(
        merged.pathology.max_pingpong,
        p1.max_pingpong.max(p2.max_pingpong)
    );
}

#[test]
fn result_hash_unchanged() {
    // Хэши m7-001 (seed 1..=3) до добавления счётчиков патологий.
    const BEFORE: [u64; 3] = [
        0x539d_1321_33e4_8377,
        0xc4bc_a0fa_3301_5171,
        0x6a3c_f705_2d5a_b5cf,
    ];
    let cfg = embedded::config().unwrap();
    for (i, want) in BEFORE.iter().enumerate() {
        let seed = i as u64 + 1;
        let h = run_full_match(
            seed,
            &cfg,
            ["positional", "gegenpress"],
            ["4-3-3", "4-3-3"],
            MatchContext::default(),
            false,
        )
        .unwrap();
        assert_eq!(h, *want, "seed {seed}: хэш результата изменился");
    }
}
