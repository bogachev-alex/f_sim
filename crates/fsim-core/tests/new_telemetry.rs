//! Телеметрия матча (`REQ-M7-001`): корзины, согласованность со статистикой, физика,
//! детерминизм и неизменность поведения.

use fsim_core::context::MatchContext;
use fsim_core::embedded;
use fsim_core::live_match::{run_full_match, LiveMatch};
use fsim_core::positioning::team::TeamSetup;
use fsim_core::sink::NoopSink;
use fsim_core::telemetry::{
    distance_bin, minute_bucket, pass_len_bin, shot_zone_of, xg_bin, Telemetry,
};
use glam::Vec2;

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

#[test]
fn bucket_edges_are_stated() {
    // Минуты: нижняя граница входит в корзину; добавленное время уходит в крайние.
    assert_eq!(minute_bucket(0, 0.0), 0);
    assert_eq!(minute_bucket(0, 14.99), 0);
    assert_eq!(minute_bucket(0, 15.0), 1);
    assert_eq!(minute_bucket(0, 29.99), 1);
    assert_eq!(minute_bucket(0, 30.0), 2);
    assert_eq!(minute_bucket(0, 48.0), 2);
    assert_eq!(minute_bucket(1, 45.0), 3);
    assert_eq!(minute_bucket(1, 59.99), 3);
    assert_eq!(minute_bucket(1, 60.0), 4);
    assert_eq!(minute_bucket(1, 75.0), 5);
    assert_eq!(minute_bucket(1, 90.0), 6);
    assert_eq!(minute_bucket(1, 120.0), 6);

    // Дистанция удара: 3 м на корзину, граница — в старшую; последняя открытая.
    assert_eq!(distance_bin(0.0), 0);
    assert_eq!(distance_bin(2.999), 0);
    assert_eq!(distance_bin(3.0), 1);
    assert_eq!(distance_bin(33.0), 11);
    assert_eq!(distance_bin(80.0), 11);

    // xG: 0,05 на корзину, граница — в старшую; последняя открытая.
    assert_eq!(xg_bin(0.0), 0);
    assert_eq!(xg_bin(0.049), 0);
    assert_eq!(xg_bin(0.05), 1);
    assert_eq!(xg_bin(0.5), 9);
    assert_eq!(xg_bin(0.9), 9);

    // Длина паса: граница входит в старшую корзину.
    assert_eq!(pass_len_bin(0.0), 0);
    assert_eq!(pass_len_bin(4.999), 0);
    assert_eq!(pass_len_bin(5.0), 1);
    assert_eq!(pass_len_bin(9.99), 1);
    assert_eq!(pass_len_bin(10.0), 2);
    assert_eq!(pass_len_bin(20.0), 4);
    assert_eq!(pass_len_bin(30.0), 5);
    assert_eq!(pass_len_bin(40.0), 6);
    assert_eq!(pass_len_bin(50.0), 7);
    assert_eq!(pass_len_bin(80.0), 7);

    // Зоны удара в координатах атакующей команды.
    let len = 105.0;
    assert_eq!(shot_zone_of(0, Vec2::new(49.0, 0.0), len), 0);
    assert_eq!(shot_zone_of(0, Vec2::new(42.0, 0.0), len), 1);
    assert_eq!(shot_zone_of(0, Vec2::new(0.0, 0.0), len), 2);
    assert_eq!(shot_zone_of(1, Vec2::new(-49.0, 0.0), len), 0);
}

#[test]
fn histograms_match_match_stats() {
    for seed in 1..=3u64 {
        let m = full(seed);
        let t = m.telemetry();
        let s = &m.stats;
        for k in 0..2 {
            assert_eq!(
                t.goals_by_bucket[k].iter().sum::<u32>(),
                s.goals[k],
                "seed {seed} команда {k}: голы по корзинам"
            );
            assert_eq!(
                t.shot_zone[k].iter().sum::<u32>(),
                s.shots[k],
                "seed {seed} команда {k}: зоны ударов"
            );
            assert_eq!(
                t.goal_zone[k].iter().sum::<u32>(),
                s.goals[k],
                "seed {seed} команда {k}: зоны голов (включая пенальти)"
            );
            assert_eq!(
                t.pass_len_hist[k].iter().sum::<u32>(),
                s.passes[k],
                "seed {seed} команда {k}: длины пасов"
            );
            assert_eq!(
                t.pass_len_ok_hist[k].iter().sum::<u32>(),
                s.passes_ok[k],
                "seed {seed} команда {k}: длины принятых пасов"
            );
            assert_eq!(
                t.shot_xg_hist[k].iter().sum::<u32>(),
                s.shots[k],
                "seed {seed} команда {k}: xG ударов"
            );
            assert!(
                t.poss_shot_end[k] <= s.possessions[k],
                "seed {seed} команда {k}: владений с ударом больше владений"
            );
        }
    }
}

#[test]
fn physics_by_player_are_sane() {
    let cfg = embedded::config().unwrap();
    let q = cfg.sandbox.uniform_attr;
    let base = |style: &str| {
        TeamSetup::uniform(&cfg, "4-3-3", &cfg.styles[style], q)
            .unwrap()
            .body
    };
    let bases = [base("positional"), base("gegenpress")];
    for seed in 1..=3u64 {
        let m = full(seed);
        let t = m.telemetry();
        let slots = t.dist_m.len() / 2;
        let mut keeper_sum = 0.0f32;
        let mut outfield_sum = 0.0f32;
        for (k, base) in bases.iter().enumerate() {
            keeper_sum += t.dist_m[k * slots];
            for (i, body) in base.iter().enumerate().skip(1) {
                let n = k * slots + i;
                let km = t.dist_m[n] / 1000.0;
                assert!(
                    (3.0..=20.0).contains(&km),
                    "seed {seed} игрок {n}: дистанция {km:.1} км"
                );
                let limit = body.max_speed * 1.05;
                assert!(
                    t.max_speed_ms[n] <= limit,
                    "seed {seed} игрок {n}: скорость {} выше {}",
                    t.max_speed_ms[n],
                    limit
                );
                outfield_sum += t.dist_m[n];
            }
        }
        assert!(
            t.sprints.iter().sum::<u32>() > 0,
            "seed {seed}: спринтов нет"
        );
        let mean_outfield = outfield_sum / (2 * (slots - 1)) as f32;
        assert!(
            keeper_sum / 2.0 < mean_outfield,
            "seed {seed}: вратари набегали не меньше полевых"
        );
    }
}

#[test]
fn same_seed_same_telemetry_and_merge_sums() {
    let a = full(5);
    let b = full(5);
    assert_eq!(a.telemetry(), b.telemetry(), "телеметрия недетерминирована");

    let c = full(6);
    let (t1, t2) = (*a.telemetry(), *c.telemetry());
    let mut merged = t1;
    merged.merge(&t2);
    for k in 0..2 {
        assert_eq!(
            merged.goals_by_bucket[k],
            core::array::from_fn(|i| t1.goals_by_bucket[k][i] + t2.goals_by_bucket[k][i])
        );
        assert_eq!(
            merged.pass_len_hist[k],
            core::array::from_fn(|i| t1.pass_len_hist[k][i] + t2.pass_len_hist[k][i])
        );
        assert_eq!(merged.poss_ticks[k], t1.poss_ticks[k] + t2.poss_ticks[k]);
    }
    let max_ok = (0..t1.max_speed_ms.len())
        .all(|i| merged.max_speed_ms[i] == t1.max_speed_ms[i].max(t2.max_speed_ms[i]));
    assert!(max_ok, "merge не берёт максимум скорости");
}

#[test]
fn result_hash_unchanged() {
    // Хэши сняты до добавления телеметрии (throwaway run, seeds 1..=3).
    const BEFORE: [u64; 3] = [
        0xfadc_287b_23a0_caa8,
        0xadd8_2f97_6f1c_7fe8,
        0x1df2_f2e6_ae76_1ce0,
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

#[test]
fn telemetry_defaults_are_zero() {
    let t = Telemetry::new();
    assert_eq!(t.live_ticks, 0);
    assert_eq!(t.sprints.iter().sum::<u32>(), 0);
    assert_eq!(t.shape_samples, [0; 2]);
}
