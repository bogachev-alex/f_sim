//! Штрафные в полных матчах (`REQ-M6-006`): частота, удары и детерминизм.

use fsim_core::config::Config;
use fsim_core::embedded;
use fsim_core::live_match::LiveMatch;
use fsim_core::positioning::team::TeamSetup;
use fsim_core::sink::NoopSink;

fn team(c: &Config, style: &str) -> TeamSetup {
    TeamSetup::uniform(c, "4-3-3", &c.styles[style], c.sandbox.uniform_attr).unwrap()
}

#[test]
fn seeded_matches_have_free_kicks_and_shots() {
    let c = embedded::config().unwrap();
    for seed in 1..=3u64 {
        let teams = [team(&c, "positional"), team(&c, "gegenpress")];
        let mut m = LiveMatch::new(seed, &c, teams, NoopSink);
        m.run_full();
        let s = &m.stats;
        let direct = s.free_kicks[0][0] + s.free_kicks[0][1];
        assert!(direct >= 5, "прямых штрафных seed {seed}: {direct}");
        let fk_shots = s.fk_shots[0] + s.fk_shots[1];
        assert!(fk_shots >= 1, "ударов со штрафных seed {seed}: {fk_shots}");
        if fk_shots > 0 {
            let goals = s.fk_goals[0] + s.fk_goals[1];
            assert!(
                goals as f32 / fk_shots as f32 <= 0.35,
                "голов со штрафных {goals} из {fk_shots}"
            );
        }
        let teams = [team(&c, "positional"), team(&c, "gegenpress")];
        let mut again = LiveMatch::new(seed, &c, teams, NoopSink);
        again.run_full();
        assert_eq!(m.state_hash(), again.state_hash(), "seed {seed}");
    }
}
