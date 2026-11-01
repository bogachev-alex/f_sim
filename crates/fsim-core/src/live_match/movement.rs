use super::*;

impl<S: FrameSink> LiveMatch<S> {
    // ---------- движение с мячом, погоня и перехват ----------

    pub(super) fn steer_carrier(&mut self, team: usize, slot: usize, mods: &mut MoveMods) {
        let n = team * SLOTS + slot;
        let sk = self.play.teams[team].skills[slot];
        let slowdown = lerp(
            self.phys.player.ball_slowdown_max,
            self.phys.player.ball_slowdown_min,
            sk.dribble,
        );
        mods.cap_scale[n] = 1.0 - slowdown;
        let p = &mut self.world.players;
        p.anchor_x[n] = self.dribble_target.x;
        p.anchor_y[n] = self.dribble_target.y;
        let dist = self.pos(n).distance(self.dribble_target);
        // Ведение идёт ровным бегом, у точки останавливается.
        mods.urgent[n] = dist > 1.5;
    }

    /// Прогноз пути мяча: точки и времена прихода; для верхового мяча одна точка приземления.
    #[inline(never)]
    pub(super) fn predict_ball(
        &self,
        points: &mut [Vec2; PREDICT_POINTS],
        times: &mut [f32; PREDICT_POINTS],
    ) -> usize {
        let b = self.world.ball_pos;
        let v = self.world.ball_vel;
        let vh = Vec2::new(v.x, v.y);
        let speed = vh.length();
        let airborne = v.z.abs() > 0.5 || b.z > self.phys.ball.radius_m + 0.3;
        if airborne {
            let g = self.phys.ball.gravity_ms2;
            let t_land = (v.z
                + libm::sqrtf((v.z * v.z + 2.0 * g * (b.z - self.phys.ball.radius_m)).max(0.0)))
                / g;
            let land = Vec2::new(b.x, b.y) + vh * t_land * 0.93;
            points[0] = land;
            times[0] = t_land;
            return 1;
        }
        if speed < SLOW_BALL_MS {
            points[0] = Vec2::new(b.x, b.y);
            times[0] = 0.0;
            return 1;
        }
        let dir = vh / speed;
        let prof = decision::ball_flight(&self.phys, speed, PREDICT_LENGTH_M, PREDICT_POINTS);
        let mut n = 0;
        for k in 0..PREDICT_POINTS {
            if prof.times[k] == f32::MAX {
                break;
            }
            points[k] = Vec2::new(b.x, b.y)
                + dir * (PREDICT_LENGTH_M * (k + 1) as f32 / PREDICT_POINTS as f32);
            times[k] = prof.times[k];
            n = k + 1;
        }
        if n == 0 {
            points[0] = Vec2::new(b.x, b.y);
            times[0] = 0.0;
            n = 1;
        }
        n
    }

    /// Мяч в полёте или ничей: получатель идёт на перехват своего паса, по одному ближайшему
    /// игроку каждой команды бегут к мячу.
    #[inline(never)]
    pub(super) fn assign_chasers(&mut self, mods: &mut MoveMods) {
        if let BallState::Dead { taker, .. } = self.state {
            let n = taker as usize;
            let p = &mut self.world.players;
            p.anchor_x[n] = self.dead_point.x;
            p.anchor_y[n] = self.dead_point.y;
            p.duty[n] = DUTY_CHASE;
            mods.urgent[n] = true;
            return;
        }
        let mut points = [Vec2::ZERO; PREDICT_POINTS];
        let mut times = [0.0f32; PREDICT_POINTS];
        let m = self.predict_ball(&mut points, &mut times);
        let receiver = match self.state {
            BallState::Flight { receiver, .. } => receiver.map(|r| r as usize),
            _ => None,
        };
        // Для каждого игрока: самая ранняя точка пути, куда он успевает не позже мяча.
        let mut best = [(f32::MAX, Vec2::ZERO, false); 2];
        let mut best_n = [usize::MAX; 2];
        let kicker = match self.state {
            BallState::Flight { kicker, .. } => Some(kicker as usize),
            _ => None,
        };
        for n in 0..PLAYERS {
            if n % SLOTS == 0 && Some(n) != receiver {
                // Вратари участвуют только как получатели и при близком мяче.
                let d = self.pos(n).distance(self.ball2());
                if d > 12.0 {
                    continue;
                }
            }
            if self.lockout[n] > 0 || Some(n) == kicker {
                continue;
            }
            let (pos, vel, body) = (self.pos(n), self.vel(n), &self.world.body[n]);
            let mut found = None;
            for k in 0..m {
                let t = time_to_reach(pos, vel, body, 0.2, points[k]);
                if t <= times[k] || k + 1 == m {
                    found = Some((times[k].max(t), points[k], t <= times[k]));
                    break;
                }
            }
            let Some((t, p, feasible)) = found else {
                continue;
            };
            if Some(n) == receiver {
                let a = &mut self.world.players;
                a.anchor_x[n] = p.x;
                a.anchor_y[n] = p.y;
                a.duty[n] = DUTY_RECEIVE;
                mods.urgent[n] = true;
                continue;
            }
            let team = n / SLOTS;
            // Не выполнимый «успеть» тоже допустим для ничьего мяча: бежим в точку остановки.
            let score = if feasible { t } else { t + 5.0 };
            if score < best[team].0 {
                best[team] = (score, p, feasible);
                best_n[team] = n;
            }
        }
        for team in 0..2 {
            let n = best_n[team];
            if n == usize::MAX {
                continue;
            }
            // Команда с мячом в полёте не гонится за собственным ничьим мячом, если есть получатель.
            if matches!(self.state, BallState::Flight { team: k, .. } if k as usize == team && receiver.is_some())
            {
                continue;
            }
            let a = &mut self.world.players;
            a.anchor_x[n] = best[team].1.x;
            a.anchor_y[n] = best[team].1.y;
            a.duty[n] = DUTY_CHASE;
            mods.urgent[n] = true;
        }
        self.goalkeeper_reaction(mods);
    }
}
