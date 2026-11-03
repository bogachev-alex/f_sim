use super::*;

impl<S: FrameSink> LiveMatch<S> {
    // ---------- решение владельца ----------

    /// Положения игроков в системе команды `k` для решений.
    /// Сколько секунд текущий владелец держит мяч.
    pub(super) fn held_seconds(&self) -> f32 {
        (self.world.tick.saturating_sub(self.carry_since)) as f32 / self.hz as f32
    }

    pub(super) fn snapshot(&self, k: usize) -> CtxSnapshot {
        let half = self.phys.pitch.length_m * 0.5;
        let mut s = CtxSnapshot {
            mates_pos: [Vec2::ZERO; SLOTS],
            mates_vel: [Vec2::ZERO; SLOTS],
            opp_pos: [Vec2::ZERO; SLOTS],
            opp_vel: [Vec2::ZERO; SLOTS],
        };
        for i in 0..SLOTS {
            s.mates_pos[i] = world_to_team(k, self.pos(k * SLOTS + i), half);
            s.mates_vel[i] = vec_to_team(k, self.vel(k * SLOTS + i));
            s.opp_pos[i] = world_to_team(k, self.pos((1 - k) * SLOTS + i), half);
            s.opp_vel[i] = vec_to_team(k, self.vel((1 - k) * SLOTS + i));
        }
        s
    }

    /// Пересчитать эффективные навыки одного игрока после события динамики.
    pub(super) fn refresh_actor(&mut self, team: usize, slot: usize) {
        self.dynamics.refresh_player(
            team,
            slot,
            &mut self.play.teams[team],
            &mut self.world.body,
            &self.dyn_cfg,
        );
    }

    /// Пересчитать эффективные навыки всей команды после командного события.
    pub(super) fn refresh_team(&mut self, team: usize) {
        self.dynamics.apply_effective(
            team,
            &mut self.play.teams[team],
            &mut self.world.body,
            &self.dyn_cfg,
        );
    }

    /// Ввод вратаря: в своей штрафной выбирает длинный/короткий/бросок по стилю и давлению.
    pub(super) fn keeper_choice(
        &mut self,
        k: usize,
        slot: usize,
        restart: Option<RestartKind>,
        half: f32,
    ) -> Option<distribution::Action> {
        if slot != 0 {
            return None;
        }
        let b = world_to_team(k, self.ball2(), half);
        let in_area = b.x <= PENALTY_AREA_DEPTH_M && b.y.abs() <= PENALTY_AREA_WIDTH_M * 0.5;
        if !in_area && restart != Some(RestartKind::GoalKick) {
            return None;
        }
        let pressure = self.pressure_around(k, self.ball2());
        let (long_roll, short_roll) = {
            let r = self.rng.get(Stream::Duels);
            (r.next_f32(), r.next_f32())
        };
        Some(distribution::action(
            &self.play.teams[k].style,
            pressure,
            long_roll,
            short_roll,
            &self.keeper_cfg.distribution,
        ))
    }

    #[inline(never)]
    pub(super) fn maybe_decide(&mut self) {
        let BallState::Carried { team, slot } = self.state else {
            return;
        };
        if self.world.tick < self.next_decision {
            return;
        }
        let (k, slot) = (team as usize, slot as usize);
        if slot == 0 && self.world.tick < self.keeper_hold_until {
            self.next_decision = self.keeper_hold_until;
            return;
        }
        if self.corner_pending && self.restart_kind == RestartKind::Corner {
            self.corner_pending = false;
            self.execute_corner(k, slot);
            return;
        }
        let half = self.phys.pitch.length_m * 0.5;
        let mut mates_pos = [Vec2::ZERO; SLOTS];
        let mut mates_vel = [Vec2::ZERO; SLOTS];
        let mut opp_pos = [Vec2::ZERO; SLOTS];
        let mut opp_vel = [Vec2::ZERO; SLOTS];
        for i in 0..SLOTS {
            mates_pos[i] = world_to_team(k, self.pos(k * SLOTS + i), half);
            mates_vel[i] = vec_to_team(k, self.vel(k * SLOTS + i));
            opp_pos[i] = world_to_team(k, self.pos((1 - k) * SLOTS + i), half);
            opp_vel[i] = vec_to_team(k, self.vel((1 - k) * SLOTS + i));
        }
        let restart = match self.restart_restrict.take() {
            Some((team, kind)) if team as usize == k => Some(kind),
            other => {
                self.restart_restrict = other;
                None
            }
        };
        self.keeper_action = self.keeper_choice(k, slot, restart, half);
        let ctx = Ctx {
            cfg: &self.dec,
            phys: &self.phys,
            xt: &self.xt,
            me: slot,
            mates_pos: &mates_pos,
            mates_vel: &mates_vel,
            opp_pos: &opp_pos,
            opp_vel: &opp_vel,
            team: &self.play.teams[k],
            opp: &self.play.teams[1 - k],
            held_s: self.held_seconds(),
        };
        let morale = self.dynamics.morale[k];
        let fatigue = self.dynamics.fatigue[k * SLOTS + slot];
        let rng = self.rng.get(Stream::Decision);
        let mut intent = IntentBonus::new(
            &self.dec.intent,
            &self.intents[k],
            self.phys.pitch.width_m,
            self.play.teams[k].style.overload_side,
            morale,
            fatigue,
        );
        if let Some(kind) = restart {
            match kind {
                RestartKind::ThrowIn => {
                    let t = &self.setpieces_cfg.throw_in;
                    let skill = self.play.teams[k].skills[slot].long_pass;
                    intent = intent
                        .restrict(THROW_IN_MASK, t.base_m + t.long_throw_gain_m * skill)
                        .offside_exempt()
                        .min_pass_p(t.min_pass_p);
                }
                RestartKind::GoalKick => {
                    let mask = if self.keeper_action == Some(distribution::Action::Long) {
                        KEEPER_LONG_MASK
                    } else {
                        KEEPER_SHORT_MASK
                    };
                    intent = intent.restrict(mask, f32::INFINITY).offside_exempt();
                }
                RestartKind::Penalty => {
                    intent = intent.restrict(PENALTY_SHOT_MASK, f32::INFINITY);
                }
                RestartKind::DirectFreeKick | RestartKind::IndirectFreeKick => {
                    let fk = &self.setpieces_cfg.free_kick;
                    let me = mates_pos[slot];
                    let skill = self.play.teams[k].skills[slot].free_kick;
                    let pitch = PitchDims {
                        length_m: self.phys.pitch.length_m,
                        width_m: self.phys.pitch.width_m,
                    };
                    let goal = Vec2::new(pitch.length_m, 0.0);
                    let shot =
                        kind == RestartKind::DirectFreeKick && goal.distance(me) <= fk.shot_max_m;
                    // Прямой штрафной в дальности — только удар.
                    let mask = if shot {
                        FREE_KICK_SHOT_MASK & (1 << Kind::Shot as u8)
                    } else {
                        FREE_KICK_MASK
                    };
                    let scale = setpieces::shot_scale(
                        fk,
                        skill,
                        me,
                        pitch,
                        self.phys.goal.width_m,
                        &opp_pos,
                        self.fk_wall_mask,
                    );
                    intent = intent.restrict(mask, f32::INFINITY).shot_scale(scale);
                }
                _ => {}
            }
        }
        if slot == 0 && restart != Some(RestartKind::GoalKick) {
            if let Some(a) = self.keeper_action {
                let (mask, max_m) = match a {
                    distribution::Action::Long => (KEEPER_LONG_MASK, f32::INFINITY),
                    distribution::Action::Throw => {
                        (KEEPER_SHORT_MASK, self.keeper_cfg.distribution.throw_max_m)
                    }
                    distribution::Action::Short => (KEEPER_SHORT_MASK, f32::INFINITY),
                };
                intent = intent.restrict(mask, max_m).offside_exempt();
            }
        }
        let d = decision::decide_with_intent(
            &ctx,
            &intent,
            rng,
            &mut self.commit,
            self.world.tick,
            self.hz,
        );
        let chosen = d.chosen;
        let pressure = d.pressure;
        self.stats.decisions[chosen.kind as usize] += 1;
        self.last_decision = Some(d);
        self.decision_tick = self.world.tick;
        self.decision_team = k as u8;
        self.next_decision = self.world.tick + self.secs_to_ticks(self.dec.period_s);
        let keeper_action = self.keeper_action.take();
        match chosen.kind {
            Kind::Dribble => {
                self.dribble_target = team_to_world(k, chosen.point, half);
            }
            Kind::Shield => {
                self.dribble_target = self.pos(k * SLOTS + slot);
            }
            Kind::Shot => {
                let free_kick = matches!(
                    restart,
                    Some(RestartKind::DirectFreeKick | RestartKind::IndirectFreeKick)
                );
                let penalty = restart == Some(RestartKind::Penalty);
                self.execute_shot_mode(k, slot, &chosen, pressure, false, free_kick, penalty);
            }
            _ => self.execute_pass(
                k,
                slot,
                &chosen,
                pressure,
                &ctx_snapshot(&mates_pos, &mates_vel, &opp_pos, &opp_vel),
                PassMode {
                    restart,
                    skill: None,
                    keeper_action,
                },
            ),
        }
        if !matches!(chosen.kind, Kind::Shot | Kind::Clearance)
            && self.world.tick >= self.next_runs[k]
        {
            let opp_line =
                world_to_team(k, Vec2::new(self.world.teams[1 - k].offside_x, 0.0), half).x;
            let inp = RunsInput {
                cfg: &self.dec.runs,
                team: &self.play.teams[k],
                carrier: slot,
                mates: &mates_pos,
                opp: &opp_pos,
                opp_offside_x: opp_line,
                width_m: self.phys.pitch.width_m,
                intent: self.intents[k].attack,
                tick: self.world.tick,
                hz: self.hz,
            };
            let started = runs::consider(&mut self.runs[k], &inp);
            for (i, n) in started.iter().enumerate() {
                self.stats.runs_started[k][i] += *n;
            }
            self.next_runs[k] = self.world.tick + self.secs_to_ticks(self.dec.runs.min_interval_s);
        }
    }

    /// Учёт комбинаций при запуске паса (`REQ-M5-002`): пас-в-пас после приёма в окне.
    pub(super) fn tally_combo(&mut self, k: usize, from: u8, receiver: Option<u8>, point: Vec2) {
        let Some(cp) = self.last_completed else {
            return;
        };
        let dt = (self.world.tick - cp.tick) as f32 / self.hz as f32;
        if cp.team as usize != k || cp.to != from || dt > self.dec.combo.window_s {
            return;
        }
        self.stats.chains[k] += 1;
        if receiver == Some(cp.from) {
            self.stats.walls[k] += 1;
        }
        if point.x >= cp.target.x + self.dec.combo.min_gain_m {
            self.stats.forward_chains[k] += 1;
        }
    }

    /// Время подряд, которое мяч проводит у границы поля (детектор залипания).
    #[inline(never)]
    pub(super) fn track_stuck(&mut self) {
        let (hl, hw) = (
            self.phys.pitch.length_m * 0.5,
            self.phys.pitch.width_m * 0.5,
        );
        let b = self.world.ball_pos;
        let near_edge = b.y.abs() > hw - STUCK_EDGE_M || b.x.abs() > hl - STUCK_EDGE_M;
        if near_edge && !matches!(self.state, BallState::Dead { .. }) {
            self.stuck_ticks += 1;
            self.stats.max_stuck_s = self
                .stats
                .max_stuck_s
                .max(self.stuck_ticks as f32 / self.hz as f32);
        } else {
            if self.stuck_ticks > 0 {
                let s = self.stuck_ticks as f32 / self.hz as f32;
                self.telemetry.pathology.on_stuck_end(s);
            }
            self.stuck_ticks = 0;
        }
    }

    /// Цепочка передач туда-обратно между одной парой растёт, пока пара не меняется.
    pub(super) fn track_pingpong(&mut self, from: usize, to: usize) {
        let (a, b, len) = self.pingpong;
        let pair_continues =
            (a as usize == to && b as usize == from) || (a as usize == from && b as usize == to);
        if !pair_continues && len > 0 {
            self.telemetry.pathology.on_pingpong_end(len);
        }
        self.pingpong = if pair_continues {
            (from as u8, to as u8, len + 1)
        } else {
            (from as u8, to as u8, 1)
        };
        self.stats.max_pingpong = self.stats.max_pingpong.max(self.pingpong.2);
    }

    pub(super) fn log(&mut self, text: impl FnOnce() -> String) {
        if self.trace_events {
            let t = self.world.tick as f32 / self.hz as f32;
            let msg = text();
            self.event_log.push((t, msg));
        }
    }

    /// Разбор оценок текущего владельца: кандидаты после этапа 1 с составляющими вероятности
    /// паса. Для отладки и калибровки; аллоцирует.
    pub fn explain_decision(&self) -> Option<Vec<(Candidate, decision::PassTerms)>> {
        let BallState::Carried { team, slot } = self.state else {
            return None;
        };
        let (k, slot) = (team as usize, slot as usize);
        let snap = self.snapshot(k);
        let ctx = Ctx {
            cfg: &self.dec,
            phys: &self.phys,
            xt: &self.xt,
            me: slot,
            mates_pos: &snap.mates_pos,
            mates_vel: &snap.mates_vel,
            opp_pos: &snap.opp_pos,
            opp_vel: &snap.opp_vel,
            team: &self.play.teams[k],
            opp: &self.play.teams[1 - k],
            held_s: self.held_seconds(),
        };
        Some(decision::explain(&ctx))
    }

    /// Восстановление в перерыве/паузе: задел для m6-002.
    pub fn recover(&mut self, seconds: f32) {
        self.dynamics.recover(seconds, &self.dyn_cfg);
        self.refresh_team(0);
        self.refresh_team(1);
    }
}
