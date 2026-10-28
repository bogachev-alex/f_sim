//! Статистика комбинаций (`REQ-M5-002`): пас-в-пас, стенки и выигрыш вперёд.

use fsim_core::embedded;
use fsim_core::live_match::{LiveMatch, MatchStats};
use fsim_core::positioning::team::TeamSetup;
use fsim_core::sink::NoopSink;

fn stats() -> MatchStats {
    let c = embedded::config().unwrap();
    let q = c.sandbox.uniform_attr;
    let team = |style: &str| TeamSetup::uniform(&c, "4-3-3", &c.styles[style], q).unwrap();
    let mut m = LiveMatch::new(11, &c, [team("positional"), team("gegenpress")], NoopSink);
    m.run(20 * 60 * c.physics.time.tick_hz);
    m.stats
}

#[test]
fn combo_stats_are_consistent_and_repeatable() {
    let s = stats();
    for k in 0..2 {
        assert!(s.walls[k] <= s.chains[k], "стенок больше цепочек: {s:?}");
        assert!(
            s.forward_chains[k] <= s.chains[k],
            "цепочек вперёд больше всех цепочек: {s:?}"
        );
        assert!(s.chains[k] <= s.passes[k], "цепочек больше передач: {s:?}");
    }
    assert_eq!(s, stats(), "статистика комбинаций недетерминирована");
}
