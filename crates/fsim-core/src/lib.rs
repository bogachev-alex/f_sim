//! Ядро движка: мир, физика, восприятие, позиционирование, решения, правила.
//! На M0 здесь каркас: конфиги, потоки PRNG, SoA-мир, `FrameSink`, заглушка матча.

pub mod aerial;
pub mod arrival;
pub mod attrs;
pub mod clock;
pub mod coach;
pub mod config;
pub mod context;
pub mod curves;
pub mod data;
pub mod decision;
pub mod defense;
pub mod dynamics;
pub mod embedded;
pub mod intent;
pub mod keeper;
pub mod live_match;
pub mod match_loop;
pub mod metrics;
pub mod physics;
pub mod pitch_control;
pub mod positioning;
pub mod referee;
pub mod rng;
pub mod rules;
pub mod runs;
pub mod scenario_sim;
pub mod setpieces;
pub mod sink;
pub mod skills;
pub mod team_play;
pub mod telemetry;
pub mod value;
pub mod world;

pub use runs::{Run, RunKind, TeamRuns};
