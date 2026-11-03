use super::*;

impl<S: FrameSink> LiveMatch<S> {
    // ---------- выход за линии и гол ----------

    #[inline(never)]
    pub(super) fn check_out_of_play(&mut self) {
        let (hl, hw) = (
            self.phys.pitch.length_m * 0.5,
            self.phys.pitch.width_m * 0.5,
        );
        let b = self.world.ball_pos;
        let r = self.phys.ball.radius_m;
        let touch = self.last_touch_team;
        if b.y.abs() > hw + r {
            // Аут: розыгрыш у боковой линии за соперника последнего касавшегося.
            let point = Vec2::new(b.x.clamp(-hl + 1.0, hl - 1.0), b.y.signum() * (hw - 0.4));
            self.start_dead(1 - touch, point, false, RestartKind::ThrowIn);
        } else if b.x.abs() > hl + r {
            let side = b.x.signum();
            let in_mouth =
                b.y.abs() < self.phys.goal.width_m * 0.5 && b.z < self.phys.goal.height_m;
            if in_mouth {
                // Гол в ворота `side`: забила команда, атакующая эти ворота.
                let scorer = if side > 0.0 { 0 } else { 1 };
                self.stats.goals[scorer] += 1;
                if touch == scorer && !self.telemetry.possession_had_shot(scorer) {
                    self.telemetry.pathology.goals_without_shot += 1;
                }
                let half = self.clock.half();
                let minute = self
                    .telemetry
                    .match_minute(self.world.tick, self.hz, half == 1);
                let from_shot = self.shot.is_some_and(|sh| sh.team as usize == scorer);
                let ball = self.ball2();
                self.telemetry.on_goal(
                    scorer,
                    half,
                    minute,
                    ball,
                    self.phys.pitch.length_m,
                    from_shot,
                );
                self.log(|| format!("ГОЛ команда {scorer}"));
                if self.shot.is_some_and(|sh| sh.team as usize == scorer) {
                    self.stats.shots_on_target[scorer] += 1;
                }
                if self.shot.is_some_and(|sh| sh.free_kick) {
                    self.stats.fk_goals[scorer] += 1;
                }
                if self.shot.is_some_and(|sh| sh.penalty) {
                    self.stats.penalty_goals[scorer] += 1;
                    self.penalty_shot_live = false;
                }
                let scorer_slot = self.shot.map(|sh| sh.slot as usize);
                let window = self.setpieces_cfg.corner.goal_window_s;
                if let Some((tick, team)) = self.last_corner {
                    if team == scorer && (self.world.tick - tick) as f32 / self.hz as f32 <= window
                    {
                        self.stats.goals_from_corners[scorer] += 1;
                    }
                }
                self.dynamics.on_goal(scorer, scorer_slot, &self.dyn_cfg);
                self.dynamics.on_conceded(1 - scorer, &self.dyn_cfg);
                self.refresh_team(0);
                self.refresh_team(1);
                self.shot = None;
                self.kickoff(1 - scorer, false);
                return;
            }
            // Мяч за линией ворот: атаковавшая команда коснулась последней — удар от ворот,
            // иначе угловой.
            let attacked_by = if side > 0.0 { 0 } else { 1 };
            if self.penalty_shot_live {
                self.end_penalty_miss();
            }
            if touch == attacked_by {
                self.start_dead(
                    1 - attacked_by,
                    Vec2::new(side * (hl - 5.5), 0.0),
                    true,
                    RestartKind::GoalKick,
                );
            } else {
                self.start_dead(
                    1 - touch,
                    Vec2::new(side * (hl - 0.4), b.y.signum() * (hw - 0.4)),
                    false,
                    RestartKind::Corner,
                );
            }
        }
    }

    /// Исполнитель углового: лучший `cross` среди партнёров не дальше `taker_search_m`.
    pub(super) fn corner_taker(&self, team: usize, point: Vec2) -> usize {
        let cfg = &self.setpieces_cfg.corner;
        let mut best: Option<(f32, usize)> = None;
        for i in 1..SLOTS {
            let n = team * SLOTS + i;
            if self.sent_off[n] || self.pos(n).distance(point) > cfg.taker_search_m {
                continue;
            }
            let cross = self.play.teams[team].skills[i].cross;
            if best.is_none_or(|(b, _)| cross > b) {
                best = Some((cross, i));
            }
        }
        best.map_or_else(
            || self.nearest_outfield(team, point),
            |(_, i)| team * SLOTS + i,
        )
    }

    /// Исполнитель штрафного: лучший `free_kick` в радиусе, иначе ближайший полевой.
    pub(super) fn free_kick_taker(&self, team: usize, point: Vec2) -> usize {
        let mut pos = [Vec2::ZERO; SLOTS];
        for (i, p) in pos.iter_mut().enumerate() {
            *p = self.pos(team * SLOTS + i);
        }
        let slot = setpieces::choose_taker(
            &self.play.teams[team],
            &pos,
            &self.sent_off,
            team * SLOTS,
            point,
            self.setpieces_cfg.free_kick.taker_search_m,
        );
        team * SLOTS + slot
    }

    pub(super) fn start_dead(
        &mut self,
        team: usize,
        point: Vec2,
        goalkeeper_takes: bool,
        kind: RestartKind,
    ) {
        if self.penalty_shot_live {
            self.end_penalty_miss();
        }
        self.stats.out_of_play += 1;
        self.restart_kind = kind;
        self.fk_wall_mask = 0;
        self.offside_mask = 0;
        self.offside_exempt = false;
        if matches!(self.state, BallState::Flight { .. }) && self.shot.is_none() {
            self.stats.pass_fail[self.pass_kind as usize][3] += 1;
        }
        self.shot = None;
        self.penalty_shot_live = false;
        self.world.ball_pos = Vec3::new(point.x, point.y, self.phys.ball.radius_m);
        self.world.ball_vel = Vec3::ZERO;
        self.dead_point = point;
        let taker = if goalkeeper_takes {
            team * SLOTS
        } else if kind == RestartKind::Corner {
            self.corner_taker(team, point)
        } else if matches!(
            kind,
            RestartKind::DirectFreeKick | RestartKind::IndirectFreeKick
        ) {
            self.free_kick_taker(team, point)
        } else if kind == RestartKind::Penalty {
            team * SLOTS
                + setpieces::choose_penalty_taker(
                    &self.play.teams[team],
                    &self.sent_off,
                    team * SLOTS,
                    None,
                )
        } else {
            self.nearest_outfield(team, point)
        };
        self.corner_pending = kind == RestartKind::Corner;
        let ticks = self.secs_to_ticks(self.dec.restart.dead_s);
        self.state = BallState::Dead {
            team: team as u8,
            taker: taker as u8,
            ticks,
        };
        self.last_touch_team = team;
        self.last_completed = None;
        self.restart_restrict = matches!(
            kind,
            RestartKind::ThrowIn
                | RestartKind::GoalKick
                | RestartKind::DirectFreeKick
                | RestartKind::IndirectFreeKick
                | RestartKind::Penalty
        )
        .then_some((team as u8, kind));
        self.restart_pass_live = None;
        if !matches!(kind, RestartKind::ThrowIn | RestartKind::GoalKick) {
            self.stats.restarts[setpieces::restart_index(kind)][team] += 1;
        }
        match kind {
            RestartKind::DirectFreeKick => self.stats.free_kicks[0][team] += 1,
            RestartKind::IndirectFreeKick => self.stats.free_kicks[1][team] += 1,
            RestartKind::Penalty => self.stats.penalties[team] += 1,
            _ => {}
        }
    }

    /// Перекрывает обычные якоря при ауте и ударе от ворот расстановкой стандарта.
    pub(super) fn apply_restart_layout(&mut self) {
        let BallState::Dead { team, taker, .. } = self.state else {
            return;
        };
        let kind = self.restart_kind;
        if !matches!(
            kind,
            RestartKind::ThrowIn
                | RestartKind::GoalKick
                | RestartKind::Corner
                | RestartKind::DirectFreeKick
                | RestartKind::IndirectFreeKick
                | RestartKind::Penalty
        ) {
            return;
        }
        let (team, half) = (team as usize, self.phys.pitch.length_m * 0.5);
        let a = &self.world.players;
        let mut own = [Vec2::ZERO; SLOTS];
        let mut opp = [Vec2::ZERO; SLOTS];
        for i in 0..SLOTS {
            own[i] = world_to_team(
                team,
                Vec2::new(a.anchor_x[team * SLOTS + i], a.anchor_y[team * SLOTS + i]),
                half,
            );
            opp[i] = world_to_team(
                team,
                Vec2::new(
                    a.anchor_x[(1 - team) * SLOTS + i],
                    a.anchor_y[(1 - team) * SLOTS + i],
                ),
                half,
            );
        }
        let point = world_to_team(team, self.dead_point, half);
        let pitch = PitchDims {
            length_m: self.phys.pitch.length_m,
            width_m: self.phys.pitch.width_m,
        };
        let l = setpieces::layout(
            kind,
            &setpieces::LayoutInput {
                taker: taker as usize % SLOTS,
                point,
                own: &own,
                opp: &opp,
                own_team: &self.play.teams[team],
                opp_team: &self.play.teams[1 - team],
                pitch,
                cfg: &self.setpieces_cfg,
            },
        );
        self.fk_wall_mask = l.wall;
        let a = &mut self.world.players;
        for i in 0..SLOTS {
            let w = team_to_world(team, l.own[i], half);
            a.anchor_x[team * SLOTS + i] = w.x;
            a.anchor_y[team * SLOTS + i] = w.y;
            let w = team_to_world(team, l.opp[i], half);
            a.anchor_x[(1 - team) * SLOTS + i] = w.x;
            a.anchor_y[(1 - team) * SLOTS + i] = w.y;
        }
    }

    /// Исполнитель подбегает к мячу; по истечении паузы он берёт мяч.
    pub(super) fn update_dead(&mut self) {
        let BallState::Dead { team, taker, ticks } = self.state else {
            return;
        };
        let ticks = ticks.saturating_sub(1);
        self.state = BallState::Dead { team, taker, ticks };
        let n = taker as usize;
        if ticks == 0 && self.pos(n).distance(self.dead_point) <= self.dec.restart.arrive_m {
            self.world.ball_vel = Vec3::ZERO;
            self.acquire(n);
            self.offside_exempt = true;
        }
    }

    // ---------- контакт с мячом ----------

    /// Отметить партнёров в офсайде на момент паса: линия, ошибка судьи и битовая маска слотов.
    pub(super) fn mark_offside(&mut self, k: usize, slot: usize) {
        self.offside_mask = 0;
        if !self.offside_cfg.enabled || self.offside_exempt {
            return;
        }
        let half = self.phys.pitch.length_m * 0.5;
        let mut opp = [Vec2::ZERO; SLOTS];
        for (i, o) in opp.iter_mut().enumerate() {
            *o = world_to_team(k, self.pos((1 - k) * SLOTS + i), half);
        }
        let ball_x = world_to_team(k, self.ball2(), half).x;
        let line = rules::offside_line(&opp, ball_x, half);
        let (margin, error) = (self.offside_cfg.margin_m, self.offside_cfg.error_m);
        self.offside_team = k as u8;
        self.offside_line = line;
        let mut x_team = [0.0f32; SLOTS];
        for (s, x) in x_team.iter_mut().enumerate() {
            let n = k * SLOTS + s;
            let p = self.pos(n);
            *x = world_to_team(k, p, half).x;
            self.offside_pos[s] = p;
            // Удалённый игрок — маркер за полем: он не может быть в офсайде.
            if self.sent_off[n] {
                *x = -f32::MAX;
            }
        }
        let rng = self.rng.get(Stream::Referee);
        for (s, &x) in x_team.iter().enumerate() {
            // Из своей половины офсайда не бывает.
            if s == slot || x < half {
                continue;
            }
            let measured = rules::measured_x(x, line, error, rng);
            if rules::is_offside(measured, line, margin) {
                self.offside_mask |= 1u16 << s;
            }
        }
    }

    /// Офсайд: штраф соперникам непрямым свободным с точки помеченного на момент паса.
    pub(super) fn commit_offside(&mut self, team: usize, slot: usize) {
        let pos = self.offside_pos[slot];
        self.stats.offsides[team] += 1;
        self.last_offside = Some(OffsideEvent {
            tick: self.world.tick,
            team: team as u8,
            slot: slot as u8,
            pos,
            line: self.offside_line,
        });
        self.log(|| format!("ОФСАЙД команда {team} слот {slot}"));
        self.start_dead(1 - team, pos, false, RestartKind::IndirectFreeKick);
    }
}
