use super::*;

impl<S: FrameSink> LiveMatch<S> {
    /// Подача с углового: выбор зоны по преимуществу в воздухе и точности, затем верховая
    /// передача (или короткий пас в ноги). Исполнитель выбран по `cross` заранее.
    #[inline(never)]
    pub(super) fn execute_corner(&mut self, k: usize, slot: usize) {
        let half = self.phys.pitch.length_m * 0.5;
        let corner = self.setpieces_cfg.corner.clone();
        let point = world_to_team(k, self.dead_point, half);
        let side = if point.y >= 0.0 { 1.0 } else { -1.0 };
        let pitch = PitchDims {
            length_m: self.phys.pitch.length_m,
            width_m: self.phys.pitch.width_m,
        };
        let snap = self.snapshot_for(k);
        let cross = self.play.teams[k].skills[slot].cross;
        let opp = &self.play.teams[1 - k];
        let keeper_reach = aerial::keeper_reach_m(
            self.dec.shot.save.reach_height_m,
            opp.skills[0].aerial,
            &self.aerial_cfg,
        );
        let mut scores = [0.0f32; ZONE_COUNT];
        let short_zp = setpieces::zone_point(Delivery::Short, side, point, pitch, &corner);
        for zone in Delivery::ALL {
            let zp = setpieces::zone_point(zone, side, point, pitch, &corner);
            let att = self.best_aerial_reach(k, zp, &snap.mates_pos);
            let def = self.best_aerial_reach(1 - k, zp, &snap.opp_pos);
            let sc = if zone == Delivery::Short {
                let opt = self.nearest_mate(k, slot, short_zp, &snap.mates_pos);
                let control = opt.map_or(0.5, |i| self.play.teams[k].skills[i].control);
                0.4 * (0.5 + cross + control)
                    + corner.delivery_short_bonus * self.play.teams[k].style.buildup_short
            } else {
                aerial::delivery_score(att, def, keeper_reach, cross, &corner)
            };
            scores[zone.index()] = sc;
        }
        let temperature = self.corner_temperature(k, slot);
        let delivery = {
            let rng = self.rng.get(Stream::SetPieces);
            setpieces::choose_delivery(&scores, temperature, rng)
        };
        self.stats.corners[k] += 1;
        self.stats.corner_deliveries[k][delivery.index()] += 1;
        self.last_corner = Some((self.world.tick, k));
        let mut cand = Candidate {
            kind: Kind::Long,
            slot: NO_SLOT,
            dir: 0,
            point: setpieces::zone_point(delivery, side, point, pitch, &corner),
            h: 0.0,
            p: 0.5,
            v: 0.0,
            c: 0.0,
            u: 0.0,
        };
        if delivery == Delivery::Short {
            let zp = setpieces::zone_point(Delivery::Short, side, point, pitch, &corner);
            if let Some(i) = self.nearest_mate(k, slot, zp, &snap.mates_pos) {
                cand.kind = Kind::PassFeet;
                cand.slot = i as u8;
                cand.point = snap.mates_pos[i];
            }
        }
        self.execute_pass(
            k,
            slot,
            &cand,
            0.0,
            &snap,
            PassMode {
                restart: Some(RestartKind::Corner),
                skill: Some(cross),
                keeper_action: None,
            },
        );
    }

    /// Ближайший партнёр, кроме исполнителя и вратаря.
    pub(super) fn nearest_mate(
        &self,
        k: usize,
        taker: usize,
        p: Vec2,
        pos: &[Vec2; SLOTS],
    ) -> Option<usize> {
        let mut best = (f32::MAX, usize::MAX);
        for (i, ppos) in pos.iter().enumerate() {
            if i == taker || i == 0 || self.sent_off[k * SLOTS + i] {
                continue;
            }
            let d = ppos.distance(p);
            if d < best.0 {
                best = (d, i);
            }
        }
        (best.1 != usize::MAX).then_some(best.1)
    }

    /// Лучшая досягаемость команды в точке зоны с поправкой на расстояние.
    pub(super) fn best_aerial_reach(&self, team: usize, p: Vec2, pos: &[Vec2; SLOTS]) -> f32 {
        let mut best = f32::MIN;
        let t = &self.play.teams[team];
        for (i, ppos) in pos.iter().enumerate().skip(1) {
            if self.sent_off[team * SLOTS + i] {
                continue;
            }
            let reach = aerial::header_reach_m(t.height_m[i], t.skills[i].aerial, &self.aerial_cfg);
            best = best.max(reach - 0.05 * ppos.distance(p));
        }
        best
    }

    /// Температура softmax подачи: та же формула, что у решения владельца.
    pub(super) fn corner_temperature(&self, k: usize, slot: usize) -> f32 {
        let s = &self.dec.softmax;
        let mental = self.play.teams[k].mental[slot];
        let morale = self.dynamics.morale[k];
        let fatigue = self.dynamics.fatigue[k * SLOTS + slot];
        (s.base
            + s.k_decisions * (1.0 - mental.decisions)
            + s.k_morale * (0.5 - morale)
            + s.k_fatigue * fatigue)
            .max(s.base * 0.25)
    }

    /// Вратарь на выходе под навес: ловит или отбивает кулаком без общей верховой борьбы.
    pub(super) fn keeper_cross_claim(&mut self) -> bool {
        if self.restart_restrict.is_some() && self.restart_kind == RestartKind::ThrowIn {
            return false;
        }
        let half = self.phys.pitch.length_m * 0.5;
        for team in 0..2 {
            let b = world_to_team(team, self.ball2(), half);
            if b.x > PENALTY_AREA_DEPTH_M || b.y.abs() > PENALTY_AREA_WIDTH_M * 0.5 {
                continue;
            }
            let gk = team * SLOTS;
            let reach = aerial::keeper_reach_m(
                self.dec.shot.save.reach_height_m,
                self.play.teams[team].skills[0].gk_command,
                &self.aerial_cfg,
            );
            if self.world.ball_pos.z > reach + self.phys.ball.radius_m {
                continue;
            }
            let a = Vec2::new(self.prev_ball.x, self.prev_ball.y);
            let d = decision_dist_segment(self.pos(gk), a, self.ball2());
            if d > self.keeper_cfg.rush.dive_reach_m {
                continue;
            }
            self.keeper_cross[team] = None;
            if self.keeper_claim(team, gk) {
                return true;
            }
        }
        false
    }

    /// Выполнение паса: идеальный запуск плюс ошибка по навыку и давлению, дальше физика.
    pub(super) fn execute_pass(
        &mut self,
        k: usize,
        slot: usize,
        c: &Candidate,
        pressure: f32,
        snap: &CtxSnapshot,
        mode: PassMode,
    ) {
        let half = self.phys.pitch.length_m * 0.5;
        let n = k * SLOTS + slot;
        let from = self.pos(n);
        let to = team_to_world(k, c.point, half);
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
        let launch = decision::pass_launch(&ctx, c.kind, snap.mates_pos[slot], c.point);
        let keeper_skill = mode.keeper_action.map(|a| match a {
            distribution::Action::Throw => self.play.teams[k].skills[slot].throwing,
            distribution::Action::Long => self.play.teams[k].skills[slot].kicking,
            distribution::Action::Short => self.play.teams[k].skills[slot].gk_distribution,
        });
        let skill = mode.skill.or(keeper_skill).unwrap_or_else(|| match c.kind {
            Kind::PassFeet | Kind::PassSpace => self.play.teams[k].skills[slot].short_pass,
            Kind::Through => {
                0.5 * (self.play.teams[k].skills[slot].short_pass
                    + self.play.teams[k].skills[slot].long_pass)
            }
            _ => self.play.teams[k].skills[slot].long_pass,
        });
        let mut sig_a = decision_angle_sigma(&ctx, skill, pressure);
        let mut sig_scale = 1.0;
        if slot == 0 && mode.keeper_action.is_some() {
            sig_scale = distribution::sigma_scale(
                self.play.teams[k].skills[0].gk_distribution,
                &self.keeper_cfg.distribution,
            );
        }
        let mut speed_cap = f32::INFINITY;
        if mode.restart == Some(RestartKind::ThrowIn) {
            let t = &self.setpieces_cfg.throw_in;
            sig_a += t.angle_sigma_extra_deg.to_radians();
            speed_cap = t.speed_max_ms;
        }
        let sig_v = decision_speed_sigma(&ctx, skill, pressure);
        sig_a *= sig_scale;
        let (ea, ev) = {
            let r = self.rng.get(Stream::Execution);
            (r.next_normal() * sig_a, r.next_normal() * sig_v * sig_scale)
        };
        let dir = (to - from).normalize_or_zero();
        let (ca, sa) = (libm::cosf(ea), libm::sinf(ea));
        let dir = Vec2::new(dir.x * ca - dir.y * sa, dir.x * sa + dir.y * ca);
        let speed = (launch.speed_h * (1.0 + ev).max(0.3)).min(speed_cap);
        self.world.ball_vel = Vec3::new(dir.x * speed, dir.y * speed, launch.vz);
        self.world.ball_pos.z = self.phys.ball.radius_m;
        let receiver = (c.slot != NO_SLOT).then_some((k * SLOTS + c.slot as usize) as u8);
        self.tally_combo(k, n as u8, receiver, c.point);
        self.state = BallState::Flight {
            team: k as u8,
            kicker: n as u8,
            receiver,
        };
        self.mark_offside(k, slot);
        self.offside_exempt = false;
        self.lockout[n] = self.secs_to_ticks(self.dec.control.lockout_s);
        self.stats.passes[k] += 1;
        self.telemetry.on_pass(k, from, to);
        self.log(|| {
            format!(
                "пас {:?} команда {} слот {} -> {} p={:.2}",
                c.kind, k, slot, c.slot, c.p
            )
        });
        self.stats.pass_attempts[c.kind as usize] += 1;
        self.stats.pass_expected[c.kind as usize] += c.p;
        if let Some(kind) = mode.restart {
            let ri = setpieces::restart_index(kind);
            self.stats.restarts[ri][k] += 1;
            self.restart_pass_live = Some((k as u8, ri));
            if kind == RestartKind::GoalKick {
                match c.kind {
                    Kind::PassFeet | Kind::PassSpace => self.stats.goal_kicks_short[k] += 1,
                    Kind::Long | Kind::Clearance => self.stats.goal_kicks_long[k] += 1,
                    _ => {}
                }
            }
        }
        if slot == 0 {
            if let Some(a) = mode.keeper_action {
                match a {
                    distribution::Action::Throw => self.stats.keeper_throws[k] += 1,
                    distribution::Action::Short => self.stats.keeper_short[k] += 1,
                    distribution::Action::Long => self.stats.keeper_long[k] += 1,
                }
            }
        }
        self.pass_kind = c.kind as u8;
        self.pass_target = c.point;
        self.pass_bucket = ((c.p * 10.0) as usize).min(9) as u8;
        self.stats.pass_calibration[self.pass_bucket as usize][0] += 1;
        self.kick_pos = from;
        self.kick_tick = self.world.tick;
        self.last_touch_team = k;
    }
}
