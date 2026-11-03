use super::*;

impl<S: FrameSink> LiveMatch<S> {
    // ---------- розыгрыш с центра ----------

    /// Расстановка по схемам и мяч в центре; право розыгрыша у команды `team`.
    pub(super) fn kickoff(&mut self, team: usize, first: bool) {
        self.shot = None;
        self.penalty_dive = None;
        self.restart_kind = RestartKind::Kickoff;
        self.restart_restrict = None;
        self.restart_pass_live = None;
        self.fk_wall_mask = 0;
        self.offside_mask = 0;
        self.offside_exempt = false;
        // Гол или перерыв закрывают окно преимущества.
        self.pending_foul = None;
        let rng = self.rng.get(Stream::Dynamics);
        self.play.update_phase(&mut self.world, team, rng, true);
        self.play.update_anchors(&mut self.world);
        let p = &mut self.world.players;
        for n in 0..PLAYERS {
            p.pos_x[n] = p.anchor_x[n];
            p.pos_y[n] = p.anchor_y[n];
            p.target_x[n] = p.anchor_x[n];
            p.target_y[n] = p.anchor_y[n];
            p.vel_x[n] = 0.0;
            p.vel_y[n] = 0.0;
            p.facing[n] = if n < SLOTS {
                0.0
            } else {
                core::f32::consts::PI
            };
        }
        self.lockout = [0; PLAYERS];
        self.stumble = [0; PLAYERS];
        self.duel_cd = [0; PLAYERS];
        self.world.ball_pos = Vec3::new(0.0, 0.0, self.phys.ball.radius_m);
        self.world.ball_vel = Vec3::ZERO;
        self.prev_ball = self.world.ball_pos;
        self.dead_point = Vec2::ZERO;
        self.last_touch_team = team;
        self.last_completed = None;
        // Розыгрыш с центра: ближайший к мячу полевой игрок команды.
        let taker = self.nearest_outfield(team, Vec2::ZERO);
        let wait = if first {
            0.5
        } else {
            self.dec.restart.goal_dead_s
        };
        self.state = BallState::Dead {
            team: team as u8,
            taker: taker as u8,
            ticks: self.secs_to_ticks(wait),
        };
        self.park_sent_off();
        self.play.update_team_state(&mut self.world);
    }

    pub(super) fn acquire(&mut self, n: usize) {
        let team = n / SLOTS;
        let slot = n % SLOTS;
        self.offside_mask = 0;
        self.offside_exempt = false;
        self.state = BallState::Carried {
            team: team as u8,
            slot: slot as u8,
        };
        if self
            .last_completed
            .is_some_and(|cp| cp.team as usize != team)
        {
            self.last_completed = None;
        }
        if self.penalty_shot_live {
            self.end_penalty_miss();
        }
        self.shot = None;
        self.last_touch_team = team;
        let window = self.secs_to_ticks(self.dec.runs.recent_receive_s);
        if self.runs[team].received(slot as u8, self.world.tick, window) {
            self.stats.runs_received[team] += 1;
        }
        let awareness = self.play.teams[team].skills[slot].awareness;
        let react = lerp(self.dec.reaction.max_s, self.dec.reaction.min_s, awareness);
        self.next_decision = self.world.tick + self.secs_to_ticks(react);
        self.commit = Commit::default();
        self.carry_since = self.world.tick;
        self.dribble_target = self.pos(n);
        self.stats.possessions[team] += 1;
        self.telemetry.on_acquire(team);
        if slot == 0 {
            self.stats.keeper_claims[team] += 1;
            if let Some(c) = self.keeper_cross[team] {
                if self.world.tick <= c.until_tick {
                    self.keeper_cross[team] = None;
                }
            }
            if let Some(r) = self.keeper_rush[team] {
                if self.world.tick <= r.until_tick {
                    self.stats.keeper_rush_wins[team] += 1;
                }
            }
            self.keeper_rush[team] = None;
            self.keeper_cross[team] = None;
            self.keeper_one_on_one[team] = None;
            let pressure = self.pressure_around(team, self.pos(n));
            self.keeper_hold_until = self.world.tick
                + distribution::hold_ticks(pressure, self.hz, &self.keeper_cfg.distribution);
        }
    }

    // ---------- шаг ----------

    /// Один физический тик.
    pub fn step(&mut self) {
        if self.is_finished() {
            return;
        }
        if matches!(self.state, BallState::Dead { .. }) {
            self.clock.accumulate(1);
        }
        self.prev_ball = self.world.ball_pos;
        if self.shot.is_none() {
            self.penalty_dive = None;
        }
        let paused = matches!(self.state, BallState::Dead { .. });
        self.dynamics
            .update(&self.world, paused, &self.dyn_cfg, self.dt);
        self.dynamics.decay(&self.dyn_cfg, self.dt);
        self.dynamics.refresh_due(
            self.world.tick,
            &mut self.play.teams,
            &mut self.world.body,
            &self.dyn_cfg,
        );
        match self.state {
            BallState::Carried { .. } | BallState::Dead { .. } => {}
            _ => {
                let w = &mut self.world;
                self.ball_model
                    .step(&mut w.ball_pos, &mut w.ball_vel, &self.env, self.dt);
            }
        }
        self.track_stuck();
        for v in self
            .lockout
            .iter_mut()
            .chain(self.stumble.iter_mut())
            .chain(self.duel_cd.iter_mut())
        {
            *v = v.saturating_sub(1);
        }

        if matches!(
            self.state,
            BallState::Flight { .. } | BallState::Loose { .. }
        ) {
            self.check_out_of_play();
        }
        if matches!(
            self.state,
            BallState::Flight { .. } | BallState::Loose { .. }
        ) {
            self.resolve_contact();
        }
        if matches!(self.state, BallState::Carried { .. }) {
            self.resolve_duels();
        }
        self.update_pending_foul();
        self.update_runs();
        self.update_intents();
        if matches!(self.state, BallState::Carried { .. }) {
            self.maybe_decide();
        }
        self.update_dead();

        let owner_team = self.possession_team();
        self.telemetry.pathology.on_possession(owner_team);
        let rng = self.rng.get(Stream::Dynamics);
        self.play
            .update_phase(&mut self.world, owner_team, rng, false);
        self.play.update_anchors(&mut self.world);
        self.apply_restart_layout();
        let mut mods = MoveMods::default();
        match self.state {
            BallState::Carried { team, slot } => {
                self.play
                    .apply_defense(&mut self.world, team as usize, Some(slot as usize));
                self.steer_carrier(team as usize, slot as usize, &mut mods);
            }
            _ => {
                self.play.clear_duties(&mut self.world);
                self.assign_chasers(&mut mods);
            }
        }
        self.apply_runs(owner_team, &mut mods);
        self.keeper_reactions(&mut mods);
        self.apply_penalty_dive(&mut mods);
        for n in 0..PLAYERS {
            if self.stumble[n] > 0 {
                mods.cap_scale[n] *= 0.3;
                mods.urgent[n] = false;
            }
        }
        // Цели игроков не выходят за пределы поля дальше небольшого запаса (погоня за мячом
        // у линии).
        let (hl, hw) = (
            self.phys.pitch.length_m * 0.5,
            self.phys.pitch.width_m * 0.5,
        );
        let p = &mut self.world.players;
        for n in 0..PLAYERS {
            p.anchor_x[n] = p.anchor_x[n].clamp(-hl - OUT_MARGIN_M, hl + OUT_MARGIN_M);
            p.anchor_y[n] = p.anchor_y[n].clamp(-hw - OUT_MARGIN_M, hw + OUT_MARGIN_M);
        }
        let look = self.ball2();
        self.play.move_players(&mut self.world, look, &mods);
        self.park_sent_off();
        self.play.update_team_state(&mut self.world);

        // Мяч у ног следует за владельцем.
        if let BallState::Carried { team, slot } = self.state {
            self.place_carried_ball(team as usize * SLOTS + slot as usize);
        }
        if self.control_grid_enabled && self.world.tick.is_multiple_of(CONTROL_PERIOD_TICKS) {
            self.ctrl.update(
                &self.world.players,
                &self.world.body,
                CONTROL_REACT_S,
                CONTROL_SOFTNESS_S,
            );
        }
        let live = !matches!(self.state, BallState::Dead { .. });
        let owner = match self.state {
            BallState::Carried { team, .. } | BallState::Flight { team, .. } => Some(team as usize),
            _ => None,
        };
        self.telemetry
            .on_live_tick(&self.world.players, live, self.dt, self.hz, owner);
        self.telemetry
            .pathology
            .on_live_tick(&self.world, live, self.hz);
        if live && self.world.tick.is_multiple_of(self.hz) {
            let def = 1 - self.possession_team();
            let shape = crate::metrics::shape_metrics(
                &self.world,
                &self.play.teams[def],
                def,
                self.phys.pitch.length_m * 0.5,
            );
            self.telemetry.on_shape(def, &shape);
            self.telemetry
                .pathology
                .sample_depth(def, shape.depth, self.hz);
            self.sample_pathology_seconds();
        }
        self.world.tick += 1;
        self.sync_ball_flags();
        self.sink.frame(self.world.tick, &self.world);
        self.update_clock();
        self.coach_tick();
    }

    /// Секундные отсчёты патологий: рой, пустая штрафная, вратарь у ворот.
    fn sample_pathology_seconds(&mut self) {
        let len = self.phys.pitch.length_m;
        self.telemetry.pathology.sample_swarm(&self.world);
        for k in 0..2 {
            let taker = matches!(
                self.state,
                BallState::Dead { team, taker, .. } if team as usize == k && taker == 0
            );
            self.telemetry
                .pathology
                .sample_keeper(&self.world, k, len, taker);
        }
        let attacking = match self.state {
            BallState::Carried { team, .. } | BallState::Flight { team, .. } => Some(team as usize),
            _ => None,
        };
        if let Some(att) = attacking {
            self.telemetry
                .pathology
                .sample_empty_box(&self.world, att, len);
        }
    }

    /// Состояние мяча для кадра визуализатора.
    pub(super) fn sync_ball_flags(&mut self) {
        let (mode, actor) = match self.state {
            BallState::Carried { team, slot } => (1, team * SLOTS as u8 + slot),
            BallState::Flight { kicker, .. } => (2, kicker),
            BallState::Loose { .. } => (3, 255),
            BallState::Dead { taker, .. } => (4, taker),
        };
        self.world.ball_mode = mode;
        self.world.ball_actor = actor;
    }

    /// Рывки заканчиваются по времени, достижению цели или потере мяча командой.
    pub(super) fn update_runs(&mut self) {
        let owner = self.possession_team();
        let half = self.phys.pitch.length_m * 0.5;
        let tick = self.world.tick;
        let reach = self.dec.runs.reach_m;
        for k in 0..2 {
            if owner != k {
                self.runs[k].clear();
                continue;
            }
            for i in 0..runs::MAX_RUNS {
                let Some(run) = self.runs[k].active[i] else {
                    continue;
                };
                let n = k * SLOTS + run.slot as usize;
                let p = world_to_team(k, self.pos(n), half);
                if p.distance(run.target) <= reach || tick >= run.end_tick {
                    self.runs[k].finish(i, tick);
                }
            }
        }
    }

    /// Цель рывка заменяет якорь бегущего и включает спринт. Рывок за спину не выходит за
    /// линию офсайда дальше `behind_overshoot_m` (настоящее правило — M6).
    pub(super) fn apply_runs(&mut self, team: usize, mods: &mut MoveMods) {
        let half = self.phys.pitch.length_m * 0.5;
        let opp_line = world_to_team(
            team,
            Vec2::new(self.world.teams[1 - team].offside_x, 0.0),
            half,
        )
        .x;
        for run in self.runs[team].active.iter().flatten() {
            let mut target = run.target;
            if run.kind == crate::runs::RunKind::Behind {
                target.x = target.x.min(opp_line + self.dec.runs.behind_overshoot_m);
            }
            let n = team * SLOTS + run.slot as usize;
            let w = team_to_world(team, target, half);
            self.world.players.anchor_x[n] = w.x;
            self.world.players.anchor_y[n] = w.y;
            mods.urgent[n] = true;
        }
    }

    /// Пересчёт намерений команд, когда истёк `intent.period_s`; смена запускает решение
    /// владельца этой команды немедленно.
    pub(super) fn update_intents(&mut self) {
        let half = self.phys.pitch.length_m * 0.5;
        for k in 0..2 {
            if self.world.tick < self.next_intent[k] {
                continue;
            }
            let ball = world_to_team(k, self.ball2(), half);
            let mut opp = [Vec2::ZERO; SLOTS];
            for (i, o) in opp.iter_mut().enumerate() {
                *o = world_to_team(k, self.pos((1 - k) * SLOTS + i), half);
            }
            let next = {
                let input = IntentInput {
                    cfg: &self.dec.intent,
                    xt: &self.xt,
                    style: &self.play.teams[k].style,
                    ball,
                    opp_pos: &opp,
                    length: self.phys.pitch.length_m,
                    width: self.phys.pitch.width_m,
                    score_diff: self.stats.goals[k] as f32 - self.stats.goals[1 - k] as f32,
                    minute: self.world.tick as f32 / self.hz as f32 / 60.0,
                    tick: self.world.tick,
                    hz: self.hz,
                };
                intent::update(&self.intents[k], &input)
            };
            self.next_intent[k] = self.world.tick + self.secs_to_ticks(self.dec.intent.period_s);
            if next.changed {
                self.stats.intent_changes[k] += 1;
                if matches!(self.state, BallState::Carried { team, .. } if team as usize == k) {
                    self.next_decision = self.world.tick;
                }
            }
            self.intents[k] = next;
        }
    }

    /// Мяч у ног: перед игроком по ходу движения (или по взгляду, если стоит).
    pub(super) fn place_carried_ball(&mut self, n: usize) {
        let (v, f) = (self.vel(n), self.world.players.facing[n]);
        let dir = if v.length_squared() > 0.25 {
            v.normalize()
        } else {
            Vec2::new(libm::cosf(f), libm::sinf(f))
        };
        let p = self.pos(n) + dir * self.dec.control.carry_offset_m;
        self.world.ball_pos = Vec3::new(p.x, p.y, self.phys.ball.radius_m);
        self.world.ball_vel = Vec3::new(v.x, v.y, 0.0);
    }
}
