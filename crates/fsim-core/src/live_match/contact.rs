use super::*;

impl<S: FrameSink> LiveMatch<S> {
    /// Верховой мяч: претенденты по досягаемости, вес борьбы и исход (удар головой, скидка,
    /// вынос или игра вратаря). `false` — борьбы не было, обычный путь приёма.
    #[inline(never)]
    pub(super) fn resolve_aerial_contact(&mut self) -> bool {
        let control = self.dec.control.clone();
        let save = self.dec.shot.save.clone();
        let b = self.world.ball_pos;
        if b.z <= control.reach_height_m {
            return false;
        }
        let (a2, b2) = (
            Vec2::new(self.prev_ball.x, self.prev_ball.y),
            Vec2::new(b.x, b.y),
        );
        let half = self.phys.pitch.length_m * 0.5;
        let mut contenders = [Contender::default(); MAX_CONTENDERS];
        let mut nodes = [0usize; MAX_CONTENDERS];
        let mut count = 0usize;
        for n in 0..PLAYERS {
            if self.lockout[n] > 0 || self.sent_off[n] {
                continue;
            }
            let team = n / SLOTS;
            let slot = n % SLOTS;
            let skill = self.play.teams[team].skills[slot].aerial;
            let p = self.pos(n);
            let reach = if slot == 0 {
                let t = world_to_team(team, b2, half);
                if t.x > PENALTY_AREA_DEPTH_M || t.y.abs() > PENALTY_AREA_WIDTH_M * 0.5 {
                    continue;
                }
                aerial::keeper_reach_m(save.reach_height_m, skill, &self.aerial_cfg)
            } else {
                aerial::header_reach_m(
                    self.play.teams[team].height_m[slot],
                    skill,
                    &self.aerial_cfg,
                )
            };
            if b.z > reach || decision_dist_segment(p, a2, b2) > self.aerial_cfg.header_radius_m {
                continue;
            }
            let arrival = time_to_reach(p, self.vel(n), &self.world.body[n], 0.0, b2);
            contenders[count] = Contender {
                reach_m: reach,
                aerial: skill,
                arrival_s: arrival,
                blockers: self.blockers_around(team, p),
                is_keeper: slot == 0,
            };
            nodes[count] = n;
            count += 1;
        }
        if count == 0 {
            return false;
        }
        let winner = {
            let rng = self.rng.get(Stream::Duels);
            aerial::contest_winner(&contenders[..count], &self.aerial_cfg.contest, rng).unwrap_or(0)
        };
        for &node in &nodes[..count] {
            let f = (self.dynamics.fatigue[node] + self.aerial_cfg.jump_fatigue).clamp(0.0, 1.0);
            self.dynamics.fatigue[node] = f;
        }
        let n = nodes[winner];
        self.aerial_outcome(n)
    }

    /// Соперники в радиусе блока вокруг точки (щиты при опеке).
    pub(super) fn blockers_around(&self, team: usize, p: Vec2) -> u32 {
        let r = self.aerial_cfg.contest.block_radius_m;
        (0..SLOTS)
            .filter(|&i| !self.sent_off[(1 - team) * SLOTS + i])
            .filter(|&i| self.pos((1 - team) * SLOTS + i).distance(p) <= r)
            .count() as u32
    }

    /// Исход верховой борьбы для победителя: вратарь ловит/отбивает, полевой бьёт головой из
    /// зоны удара, иначе скидывает партнёру или выносит к бровке.
    pub(super) fn aerial_outcome(&mut self, n: usize) -> bool {
        let (team, slot) = (n / SLOTS, n % SLOTS);
        self.stats.aerial_duels[team] += 1;
        self.lockout[n] = self.secs_to_ticks(self.dec.control.lockout_s);
        self.offside_mask = 0;
        if let Some((rt, ri)) = self.restart_pass_live.take() {
            if rt as usize == team {
                self.stats.restart_first_pass_ok[ri][team] += 1;
            }
        }
        if slot == 0 {
            return self.keeper_claim(team, n);
        }
        let half = self.phys.pitch.length_m * 0.5;
        let length = self.phys.pitch.length_m;
        let p_team = world_to_team(team, self.pos(n), half);
        let dist = length - p_team.x;
        let angle = decision::goal_angle(p_team, length, self.phys.goal.width_m);
        if dist <= self.aerial_cfg.header_shot_max_m
            && angle >= self.aerial_cfg.header_shot_min_angle_rad
        {
            let pressure = self.pressure_around(team, self.pos(n));
            let finish =
                self.play.teams[team].skills[slot].aerial * self.aerial_cfg.header_finish_penalty;
            let snap = self.snapshot_for(team);
            let ctx = Ctx {
                cfg: &self.dec,
                phys: &self.phys,
                xt: &self.xt,
                me: slot,
                mates_pos: &snap.mates_pos,
                mates_vel: &snap.mates_vel,
                opp_pos: &snap.opp_pos,
                opp_vel: &snap.opp_vel,
                team: &self.play.teams[team],
                opp: &self.play.teams[1 - team],
                held_s: self.held_seconds(),
            };
            let cand = Candidate {
                kind: Kind::Shot,
                slot: slot as u8,
                dir: 0,
                point: p_team,
                h: 0.0,
                p: decision::xg(&ctx, p_team, pressure, finish),
                v: 0.0,
                c: 0.0,
                u: 0.0,
            };
            self.execute_shot_mode(team, slot, &cand, pressure, true, false, false);
            return true;
        }
        self.header_pass(team, slot, p_team)
    }

    /// Вратарь в своей штрафной: ловля по навыку или отбив кулаком в поле.
    pub(super) fn keeper_claim(&mut self, team: usize, gk: usize) -> bool {
        let half = self.phys.pitch.length_m * 0.5;
        let b = world_to_team(team, self.ball2(), half);
        if b.x > PENALTY_AREA_DEPTH_M || b.y.abs() > PENALTY_AREA_WIDTH_M * 0.5 {
            return self.header_pass(team, gk, b);
        }
        let skill = self.play.teams[team].skills[0].gk_command;
        let p = aerial::claim_probability(skill, &self.aerial_cfg);
        let (roll, spread) = {
            let r = self.rng.get(Stream::Duels);
            (r.next_f32(), r.range_f32(-1.0, 1.0))
        };
        self.lockout[gk] = self.secs_to_ticks(self.dec.control.lockout_s);
        if roll < p {
            self.acquire(gk);
        } else {
            self.stats.keeper_punches[team] += 1;
            let out = if team == 0 { 1.0 } else { -1.0 };
            let wide = if self.ball2().y >= 0.0 { 1.0 } else { -1.0 };
            let dir = Vec2::new(out, wide * PUNCH_WIDE_BIAS).normalize_or_zero();
            let ang = spread * PUNCH_SPREAD * core::f32::consts::FRAC_PI_3;
            let (ca, sa) = (libm::cosf(ang), libm::sinf(ang));
            let dir = Vec2::new(dir.x * ca - dir.y * sa, dir.x * sa + dir.y * ca);
            let v = dir * self.aerial_cfg.keeper_punch_speed_ms;
            self.world.ball_vel = Vec3::new(v.x, v.y, 0.0);
            self.world.ball_pos.z = self.phys.ball.radius_m;
            self.last_touch_team = team;
            self.shot = None;
            self.state = BallState::Loose {
                last_team: team as u8,
            };
        }
        true
    }

    /// Скидка ближайшему партнёру (своя команда) или вынос к ближайшей бровке (соперник).
    pub(super) fn header_pass(&mut self, team: usize, slot: usize, p_team: Vec2) -> bool {
        let hw = self.phys.pitch.width_m * 0.5;
        let defending = team != self.last_touch_team;
        let snap = self.snapshot_for(team);
        let mut best = (f32::MAX, usize::MAX);
        // Не возвращаем мяч автору предыдущей передачи: иначе пара зацикливается.
        let prev = self
            .last_completed
            .filter(|c| c.team as usize == team && self.world.tick - c.tick < self.hz)
            .map(|c| c.from as usize);
        let launcher = match self.state {
            BallState::Flight { kicker, .. }
                if kicker as usize / SLOTS == team
                    && kicker as usize / SLOTS == self.last_touch_team =>
            {
                Some(kicker as usize % SLOTS)
            }
            _ => None,
        };
        if !defending {
            for i in 0..SLOTS {
                if i == slot
                    || Some(i) == prev
                    || Some(i) == launcher
                    || self.sent_off[team * SLOTS + i]
                {
                    continue;
                }
                let d = snap.mates_pos[i].distance(p_team);
                if d < best.0 {
                    best = (d, i);
                }
            }
        }
        let (kind, target, mate) = if best.1 != usize::MAX {
            (Kind::PassFeet, snap.mates_pos[best.1], best.1 as u8)
        } else {
            let y = if p_team.y >= 0.0 { hw - 1.0 } else { -hw + 1.0 };
            (Kind::Clearance, Vec2::new(p_team.x, y), NO_SLOT)
        };
        let cand = Candidate {
            kind,
            slot: mate,
            dir: 0,
            point: target,
            h: 0.0,
            p: 0.5,
            v: 0.0,
            c: 0.0,
            u: 0.0,
        };
        let pressure = 0.0;
        let skill = self.play.teams[team].skills[slot].aerial;
        self.execute_pass(
            team,
            slot,
            &cand,
            pressure,
            &snap,
            PassMode {
                restart: None,
                skill: Some(skill),
                keeper_action: None,
            },
        );
        true
    }

    /// Положения и скорости обеих команд в системе `k` для исполнения действия.
    pub(super) fn snapshot_for(&self, k: usize) -> CtxSnapshot {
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
        ctx_snapshot(&mates_pos, &mates_vel, &opp_pos, &opp_vel)
    }

    #[inline(never)]
    pub(super) fn resolve_contact(&mut self) {
        let c = self.dec.control.clone();
        if self.shot.is_none()
            && self.world.ball_pos.z > c.reach_height_m
            && (self.keeper_cross_claim() || self.resolve_aerial_contact())
        {
            return;
        }
        let (a, b) = (self.prev_ball, self.world.ball_pos);
        let (a2, b2) = (Vec2::new(a.x, a.y), Vec2::new(b.x, b.y));
        let mut best: Option<(f32, usize)> = None;
        let save = self.dec.shot.save.clone();
        // Вратарь, защищающий ворота от удара, дотягивается дальше и выше полевого игрока.
        let saver = self.shot.map(|sh| (1 - sh.team as usize) * SLOTS);
        for n in 0..PLAYERS {
            if self.lockout[n] > 0 || self.sent_off[n] {
                continue;
            }
            let (reach, height) = if Some(n) == saver {
                (save.reach_m, save.reach_height_m)
            } else {
                (c.reach_m, c.reach_height_m)
            };
            // Нырнувший вратарь достаёт мяч из точки броска, а не из текущей позы.
            let dive = self
                .penalty_dive
                .filter(|pd| Some(n) == saver && self.world.tick >= pd.start_tick)
                .map(|pd| pd.target);
            let from = dive.unwrap_or_else(|| self.pos(n));
            let d = decision_dist_segment(from, a2, b2);
            if d <= reach && b.z <= height && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, n));
            }
        }
        let Some((_, n)) = best else { return };
        let first_restart = self.restart_pass_live.take();
        let team = n / SLOTS;
        let slot = n % SLOTS;
        // Первое касание помеченного партнёра — нарушение; любое другое касание снимает маску.
        let offside = self.offside_mask != 0
            && team == self.offside_team as usize
            && self.offside_mask & (1u16 << slot) != 0;
        self.offside_mask = 0;
        if offside {
            self.commit_offside(team, slot);
            return;
        }
        if self.shot.is_some() && Some(n) == saver {
            self.resolve_save(n);
            return;
        }
        let (kicker_team, kicker) = match self.state {
            BallState::Flight { team, kicker, .. } => (Some(team as usize), Some(kicker as usize)),
            _ => (None, None),
        };
        let interceptor = kicker_team.is_some_and(|k| k != team);
        if let Some((rt, ri)) = first_restart {
            if !interceptor && rt as usize == team && self.shot.is_none() {
                self.stats.restart_first_pass_ok[ri][team] += 1;
            }
        }
        let mut rel =
            (Vec2::new(self.world.ball_vel.x, self.world.ball_vel.y) - self.vel(n)).length();
        // Мяч в воздухе гасят грудью или головой: относительная скорость приёма меньше.
        if self.world.ball_pos.z > AIR_CONTACT_Z_M {
            rel *= decision::LOFT_RECEIVE_SPEED_FACTOR;
        }
        let press = self.pressure_around(team, self.pos(n));
        let skill = self.play.teams[team].skills[slot].control;
        let bonus = if interceptor { c.intercept_bonus } else { 0.0 };
        let p = (sigmoid(
            c.base + c.skill_gain * skill - c.speed_cost * rel - c.pressure_cost * press + bonus,
        ) - self.pitch_noise)
            .clamp(0.0, 1.0);
        let roll = self.rng.get(Stream::Duels).next_f32();
        if roll < p {
            if let Some(k) = kicker_team.filter(|_| self.shot.is_none()) {
                if Some(n) != kicker {
                    if k == team {
                        self.stats.passes_ok[k] += 1;
                        self.telemetry.on_pass_ok(k);
                        self.stats.pass_completed[self.pass_kind as usize] += 1;
                        self.stats.pass_calibration[self.pass_bucket as usize][1] += 1;
                        self.track_pingpong(kicker.unwrap_or(0), n);
                        let ks = kicker.unwrap_or(0) % SLOTS;
                        self.dynamics.on_pass_completed(k, ks, slot, &self.dyn_cfg);
                        self.refresh_actor(k, ks);
                        self.refresh_actor(k, slot);
                        self.last_completed = Some(CompletedPass {
                            team: k as u8,
                            from: kicker.unwrap_or(0) as u8,
                            to: n as u8,
                            tick: self.world.tick,
                            target: self.pass_target,
                        });
                    } else {
                        self.stats.interceptions[team] += 1;
                        self.log(|| format!("перехват команда {team} игрок {slot}"));
                        self.stats.pass_fail[self.pass_kind as usize][0] += 1;
                        let ks = kicker.unwrap_or(0) % SLOTS;
                        self.dynamics.on_pass_lost(k, ks, &self.dyn_cfg);
                        self.refresh_actor(k, ks);
                        if self.trace_interceptions {
                            self.interception_log.push((
                                self.pass_kind,
                                self.ball2().distance(self.kick_pos),
                                (self.world.tick - self.kick_tick) as f32 / self.hz as f32,
                                self.world.ball_pos.z,
                            ));
                        }
                    }
                }
            }
            if self.shot.is_some_and(|sh| sh.team as usize != team) {
                self.stats.blocks[team] += 1;
                if self
                    .shot
                    .is_some_and(|sh| sh.wall_mask & (1u16 << slot) != 0)
                {
                    self.stats.wall_blocks[team] += 1;
                }
                let roll = self.rng.get(Stream::Duels).next_f32();
                if roll < self.dec.shot.block_deflect_p {
                    self.block_shot(n);
                    return;
                }
            }
            self.acquire(n);
        } else {
            if self.shot.is_some_and(|sh| sh.team as usize != team) {
                self.stats.blocks[team] += 1;
                if self
                    .shot
                    .is_some_and(|sh| sh.wall_mask & (1u16 << slot) != 0)
                {
                    self.stats.wall_blocks[team] += 1;
                }
            }
            if let Some(k) = kicker_team.filter(|_| self.shot.is_none()) {
                if Some(n) != kicker {
                    let reason = if k == team { 1 } else { 2 };
                    self.stats.pass_fail[self.pass_kind as usize][reason] += 1;
                    if k == team {
                        self.dynamics.on_bad_touch(team, slot, &self.dyn_cfg);
                        self.dynamics
                            .on_pass_lost(k, kicker.unwrap_or(0) % SLOTS, &self.dyn_cfg);
                        self.refresh_actor(team, slot);
                    }
                }
            }
            // Неудачный приём: мяч отскакивает в случайную сторону.
            let (angle, mag) = {
                let r = self.rng.get(Stream::Duels);
                (
                    r.range_f32(0.0, core::f32::consts::TAU),
                    r.range_f32(0.5, 1.0),
                )
            };
            let v = Vec2::new(self.world.ball_vel.x, self.world.ball_vel.y) * 0.35
                + Vec2::new(libm::cosf(angle), libm::sinf(angle)) * c.deflect_speed_ms * mag;
            self.world.ball_vel = Vec3::new(v.x, v.y, 0.0);
            self.world.ball_pos.z = self.phys.ball.radius_m;
            self.lockout[n] = self.secs_to_ticks(c.lockout_s);
            self.last_touch_team = team;
            if self.penalty_shot_live {
                self.end_penalty_miss();
            }
            self.shot = None;
            self.state = BallState::Loose {
                last_team: team as u8,
            };
        }
    }
}
