use super::*;

impl<S: FrameSink> LiveMatch<S> {
    /// Сейв: вратарь успевает к мячу удара; ловит или отбивает, иначе мяч летит дальше.
    /// Заблокированный удар отскакивает за свою линию ворот на угловой.
    pub(super) fn block_shot(&mut self, n: usize) {
        let team = n / SLOTS;
        let half = self.phys.pitch.length_m * 0.5;
        let (side, mag) = {
            let r = self.rng.get(Stream::Duels);
            (r.range_f32(-1.0, 1.0), r.range_f32(0.6, 1.0))
        };
        let own = if team == 0 { -1.0 } else { 1.0 };
        let target = Vec2::new(
            own * (half + 2.0),
            if side >= 0.0 { 1.0 } else { -1.0 } * (self.phys.goal.width_m * 0.5 + 1.0),
        );
        let dir = (target - self.ball2()).normalize_or_zero();
        let v = dir * self.dec.shot.block_deflect_speed_ms * mag;
        self.world.ball_vel = Vec3::new(v.x, v.y, 0.0);
        self.world.ball_pos.z = self.phys.ball.radius_m;
        self.last_touch_team = n / SLOTS;
        if self.penalty_shot_live {
            self.end_penalty_miss();
        }
        self.shot = None;
        self.state = BallState::Loose {
            last_team: (n / SLOTS) as u8,
        };
        self.lockout[n] = self.secs_to_ticks(self.dec.control.lockout_s);
    }

    pub(super) fn resolve_save(&mut self, gk: usize) {
        let sv = self.dec.shot.save.clone();
        let team = gk / SLOTS;
        let skill = self.play.teams[team].skills[0].gk_shot_stop;
        let speed = self.world.ball_vel.length();
        let p = sigmoid(sv.base + sv.gain * skill - sv.speed_cost * speed);
        let (roll, catch_roll, spread, behind_roll) = {
            let r = self.rng.get(Stream::Duels);
            (
                r.next_f32(),
                r.next_f32(),
                r.range_f32(-1.0, 1.0),
                r.next_f32(),
            )
        };
        self.lockout[gk] = self.secs_to_ticks(sv.lockout_s);
        if roll >= p {
            return; // вратарь не достал: мяч летит дальше к воротам
        }
        let (shooter, shooter_slot) = self
            .shot
            .map_or((0, 0), |sh| (sh.team as usize, sh.slot as usize));
        self.stats.saves[team] += 1;
        if self.shot.is_some_and(|sh| sh.penalty) {
            self.stats.penalty_saved[team] += 1;
            self.penalty_shot_live = false;
        }
        self.log(|| format!("СЕЙВ вратарь команды {team}"));
        self.stats.shots_on_target[shooter] += 1;
        self.dynamics
            .on_shot_on_target(shooter, shooter_slot, &self.dyn_cfg);
        self.refresh_actor(shooter, shooter_slot);
        if catch_roll < sv.catch_share {
            self.acquire(gk);
        } else {
            // Отбив: доля уходит за линию ворот на угловой, остальные — в поле под углом.
            let out = if team == 0 { 1.0 } else { -1.0 };
            let v = if behind_roll < sv.parry_behind_share {
                let half = self.phys.pitch.length_m * 0.5;
                let side = if spread >= 0.0 { 1.0 } else { -1.0 };
                let target = Vec2::new(
                    -out * (half + 2.0),
                    side * (self.phys.goal.width_m * 0.5 + 1.0),
                );
                let dir = (target - self.pos(gk)).normalize_or_zero();
                dir * sv.parry_speed_ms
            } else {
                let ang = spread * core::f32::consts::FRAC_PI_3;
                Vec2::new(out * libm::cosf(ang), libm::sinf(ang)) * sv.parry_speed_ms
            };
            self.world.ball_vel = Vec3::new(v.x, v.y, 0.0);
            self.world.ball_pos.z = self.phys.ball.radius_m;
            self.last_touch_team = team;
            self.shot = None;
            self.state = BallState::Loose {
                last_team: team as u8,
            };
        }
    }

    /// Удар; `header` — головой, `free_kick` — со штрафного поверх стенки, `penalty` — с точки.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn execute_shot_mode(
        &mut self,
        k: usize,
        slot: usize,
        c: &Candidate,
        pressure: f32,
        header: bool,
        free_kick: bool,
        penalty: bool,
    ) {
        let sh = self.dec.shot.clone();
        let half = self.phys.pitch.length_m * 0.5;
        let n = k * SLOTS + slot;
        let from = self.pos(n);
        let goal_x = if k == 0 { half } else { -half };
        let gk = self.pos((1 - k) * SLOTS);
        let corner = self.phys.goal.width_m * 0.5 - sh.aim_inset_m;
        let far_side = if gk.y >= 0.0 { -1.0 } else { 1.0 };
        let sk = self.play.teams[k].skills[slot];
        let far_shot = from.distance(Vec2::new(goal_x, 0.0)) >= decision::LONG_SHOT_FROM_M;
        let pen = self.setpieces_cfg.penalty;
        let skill = if penalty {
            sk.penalty
        } else if header {
            sk.aerial * self.aerial_cfg.header_finish_penalty
        } else if free_kick {
            sk.free_kick
        } else if far_shot {
            sk.long_shot
        } else {
            sk.finish
        };
        let composure = self.play.teams[k].mental[slot].composure;
        let (pick, ea, ev, es) = {
            let r = self.rng.get(Stream::Execution);
            (
                r.next_f32(),
                r.next_normal(),
                r.next_normal(),
                r.next_normal(),
            )
        };
        let mut z_aim = sh.aim_height_m;
        let y_aim = if penalty {
            let r = self.rng.get(Stream::Referee);
            let (side_roll, high_roll) = (r.next_f32(), r.next_f32());
            z_aim = if high_roll < pen.high_share {
                pen.aim_height_high_m
            } else {
                pen.aim_height_low_m
            };
            let side = if side_roll < pen.left_share {
                -1.0
            } else {
                1.0
            };
            side * (self.phys.goal.width_m * 0.5 - pen.aim_inset_m)
        } else if pick < sh.far_corner_share {
            far_side * corner
        } else {
            0.0
        };
        let mut sigma = if penalty {
            lerp(pen.angle_sigma_worst_deg, pen.angle_sigma_best_deg, skill)
        } else {
            lerp(sh.angle_sigma_worst_deg, sh.angle_sigma_best_deg, skill)
                * (1.0 + sh.pressure_gain * pressure * (1.0 - composure))
        };
        if header {
            sigma += self.aerial_cfg.header_sigma_extra_deg;
        }
        if let Some(o) = self.keeper_one_on_one[1 - k] {
            if self.world.tick <= o.until_tick {
                sigma += keeper::rush::closing_sigma(o.closing_speed, &self.keeper_cfg.rush)
                    .to_degrees();
                self.stats.keeper_rush_wins[1 - k] += 1;
                self.keeper_one_on_one[1 - k] = None;
            }
        }
        let sigma = sigma.to_radians();
        let to = Vec2::new(goal_x, y_aim);
        let dist = from.distance(to).max(1.0);
        let dir = (to - from) / dist;
        let (ca, sa) = (libm::cosf(ea * sigma), libm::sinf(ea * sigma));
        let dir = Vec2::new(dir.x * ca - dir.y * sa, dir.x * sa + dir.y * ca);
        let power = if header {
            self.aerial_cfg.header_power_scale
        } else {
            1.0
        };
        let (speed_lo, speed_hi, power) = if penalty {
            (pen.speed_min_ms, pen.speed_max_ms, 1.0)
        } else {
            (sh.speed_min_ms, sh.speed_max_ms, power)
        };
        let speed = (lerp(speed_lo, speed_hi, skill) * power * (1.0 + 0.03 * es))
            .clamp(speed_lo * 0.7, self.phys.ball.shot_speed_max_ms);
        // Вертикальная составляющая: мяч приходит на высоту прицела с учётом падения и ошибки.
        let t = dist / speed;
        let z_target = if free_kick {
            let fk = &self.setpieces_cfg.free_kick;
            FK_WALL_TOP_M
                + fk.loft_margin_m
                + dist * libm::tanf(ev * sigma)
                + es * fk.vertical_sigma_m * (1.0 - skill)
        } else {
            z_aim + dist * libm::tanf(ev * sigma)
        };
        let vz = (z_target - self.phys.ball.radius_m) / t + 0.5 * self.phys.ball.gravity_ms2 * t;
        self.world.ball_vel = Vec3::new(dir.x * speed, dir.y * speed, vz);
        self.world.ball_pos.z = self.phys.ball.radius_m;
        self.state = BallState::Flight {
            team: k as u8,
            kicker: n as u8,
            receiver: None,
        };
        self.offside_mask = 0;
        self.offside_exempt = false;
        self.shot = Some(ShotInfo {
            team: k as u8,
            slot: slot as u8,
            xg: c.p,
            free_kick,
            penalty,
            wall_mask: if free_kick { self.fk_wall_mask } else { 0 },
        });
        self.lockout[n] = self.secs_to_ticks(self.dec.control.lockout_s);
        self.stats.shots[k] += 1;
        // Фланг удара в координатах атакующей команды — вход анализа перерыва.
        let flank_y = if k == 0 { from.y } else { -from.y };
        if flank_y < 0.0 {
            self.stats.shots_left[k] += 1;
        } else {
            self.stats.shots_right[k] += 1;
        }
        if header {
            self.stats.header_shots[k] += 1;
        }
        if free_kick {
            self.stats.fk_shots[k] += 1;
        }
        self.stats.xg[k] += c.p;
        let dist_goal = from.distance(Vec2::new(goal_x, 0.0));
        self.telemetry
            .on_shot(k, from, dist_goal, c.p, self.phys.pitch.length_m);
        self.log(|| {
            format!(
                "УДАР команда {} игрок {} xG {:.2} дистанция {:.1} м давление {:.2}",
                k, slot, c.p, dist_goal, pressure
            )
        });
        self.last_touch_team = k;
        if penalty {
            self.penalty_shot_live = true;
            self.start_penalty_dive(k, slot, y_aim.signum());
        }
    }
}
