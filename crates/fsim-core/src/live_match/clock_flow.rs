use super::*;

impl<S: FrameSink> LiveMatch<S> {
    pub(super) fn half_ticks(&self) -> u32 {
        self.phys
            .time
            .half_minutes
            .saturating_mul(60)
            .saturating_mul(self.hz)
    }

    /// Фиксирует добавленное время и закрывает тайм или матч по часам.
    pub(super) fn update_clock(&mut self) {
        let half = self.clock.half();
        if !self.clock.added_fixed[half] && self.world.tick >= self.clock.half_end_tick {
            let added = self.clock.fix_added(&self.match_cfg, self.hz);
            self.stats.added_time_s[half] = added;
            let extra = self.clock.added_s[half].saturating_mul(self.hz);
            self.clock.half_end_tick = self.clock.half_end_tick.saturating_add(extra);
        }
        let loose = matches!(self.state, BallState::Dead { .. } | BallState::Loose { .. });
        let hard = self.secs_to_ticks(self.match_cfg.hard_stop_s);
        if !self.clock.should_end_half(self.world.tick, loose, hard) {
            return;
        }
        match self.clock.phase {
            Phase::FirstHalf => self.halftime(),
            Phase::SecondHalf => {
                self.clock.phase = Phase::Finished;
                self.finalize_telemetry();
            }
            Phase::HalfTime | Phase::Finished => {}
        }
    }

    /// Закрывает текущие эпизоды патологий и копирует максимумы детекторов.
    pub(super) fn finalize_telemetry(&mut self) {
        let stuck = self.stuck_ticks as f32 / self.hz.max(1) as f32;
        let ping = self.pingpong.2;
        let max_stuck = self.stats.max_stuck_s;
        let max_ping = self.stats.max_pingpong;
        self.telemetry
            .pathology
            .on_match_end(stuck, ping, max_stuck, max_ping);
    }

    /// Перерыв: восстановление, расстановка и розыгрыш второй тайм другой командой.
    pub(super) fn halftime(&mut self) {
        self.clock.phase = Phase::HalfTime;
        self.telemetry.on_halftime(self.world.tick);
        self.recover(self.match_cfg.halftime_recovery_s);
        self.coach_halftime();
        let team = 1 - self.clock.kicked_off_first as usize;
        self.kickoff(team, true);
        self.intents = [TeamIntent::INITIAL; 2];
        self.next_intent = [0; 2];
        self.runs = [TeamRuns::default(), TeamRuns::default()];
        self.next_runs = [0; 2];
        self.clock.stoppage_ticks = 0;
        self.clock.half_end_tick = self.world.tick.saturating_add(self.half_ticks());
        self.clock.phase = Phase::SecondHalf;
    }
}
