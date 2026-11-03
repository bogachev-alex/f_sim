//! Начальное состояние телеметрии (`REQ-M7-001`).

use super::PathologyTelemetry;
use super::{
    Telemetry, GOAL_BUCKET_COUNT, PASS_LEN_BINS, POSS_PASS_BINS, SHAPE_FIELDS, SHOT_DIST_BINS,
    SHOT_XG_BINS, SHOT_ZONE_COUNT,
};
use crate::world::PLAYERS;

impl Telemetry {
    pub fn new() -> Self {
        Telemetry {
            goals_by_bucket: [[0; GOAL_BUCKET_COUNT]; 2],
            shot_zone: [[0; SHOT_ZONE_COUNT]; 2],
            goal_zone: [[0; SHOT_ZONE_COUNT]; 2],
            shot_dist_hist: [[0; SHOT_DIST_BINS]; 2],
            shot_xg_hist: [[0; SHOT_XG_BINS]; 2],
            shot_xg_goal_hist: [[0; SHOT_XG_BINS]; 2],
            pass_len_hist: [[0; PASS_LEN_BINS]; 2],
            pass_len_ok_hist: [[0; PASS_LEN_BINS]; 2],
            poss_passes_hist: [[0; POSS_PASS_BINS]; 2],
            poss_shot_end: [0; 2],
            poss_ticks: [0; 2],
            dist_m: [0.0; PLAYERS],
            sprints: [0; PLAYERS],
            max_speed_ms: [0.0; PLAYERS],
            live_ticks: 0,
            shape_samples: [0; 2],
            shape_sum: [[0.0; SHAPE_FIELDS]; 2],
            pathology: PathologyTelemetry::new(),
            half_start_tick: 0,
            sprint_run: [0; PLAYERS],
            sprint_counted: [false; PLAYERS],
            poss_open: false,
            poss_team: 0,
            poss_passes: 0,
            poss_shot: false,
            pass_len_bin: 0,
            last_shot_zone: [0; 2],
            last_shot_xg_bin: [0; 2],
        }
    }
}

impl Default for Telemetry {
    fn default() -> Self {
        Self::new()
    }
}
