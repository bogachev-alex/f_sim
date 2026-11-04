//! Полный матч native == WASM (`REQ-M6-009`): эталонные хэши и повторяемость.
//!
//! Константы обновляются осознанно при изменении правил или генерации запаса; WASM обязан
//! дать те же значения в `just wasm-determinism`/`verify full`.

use fsim_core::context::MatchContext;
use fsim_core::embedded;
use fsim_core::live_match::run_full_match;

fn hash(seed: u64, style_a: &str, style_b: &str, home: Option<u8>, rain: f32, coach: bool) -> u64 {
    let cfg = embedded::config().unwrap();
    let ctx = MatchContext {
        home,
        rain,
        ..MatchContext::default()
    };
    run_full_match(
        seed,
        &cfg,
        [style_a, style_b],
        ["4-3-3", "4-3-3"],
        ctx,
        coach,
    )
    .unwrap()
}

#[test]
fn full_match_golden_hashes() {
    let cases = [
        (
            1u64,
            "positional",
            "gegenpress",
            None,
            0.0,
            false,
            0xfadc_287b_23a0_caa8u64,
        ),
        (
            7,
            "positional",
            "gegenpress",
            Some(0),
            0.6,
            false,
            0x7b82_6117_3eaa_bebb,
        ),
        (
            3,
            "direct_long_ball",
            "positional",
            Some(1),
            0.2,
            true,
            0x700a_b82b_8e9a_8c99,
        ),
    ];
    for (seed, a, b, home, rain, coach, want) in cases {
        assert_eq!(
            hash(seed, a, b, home, rain, coach),
            want,
            "seed {seed} {a}/{b} home {home:?} rain {rain} coach {coach}: \
             перегенерировать константу осознанно"
        );
    }
}

#[test]
fn full_match_is_repeatable_and_seed_dependent() {
    let a = hash(11, "positional", "gegenpress", Some(1), 0.0, true);
    let b = hash(11, "positional", "gegenpress", Some(1), 0.0, true);
    assert_eq!(a, b, "один seed даёт один хэш");
    assert_ne!(a, hash(12, "positional", "gegenpress", Some(1), 0.0, true));
}
