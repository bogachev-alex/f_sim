use super::*;

impl<S: FrameSink> LiveMatch<S> {
    /// Вратарские хуки (`REQ-M6-007`): навесы, выходы, один-на-один. Не перекрывают
    /// реакцию на удар — там вратарь уже бросается к линии ворот.
    #[inline(never)]
    pub(super) fn keeper_reactions(&mut self, mods: &mut MoveMods) {
        if self.shot.is_some() || matches!(self.state, BallState::Dead { .. }) {
            return;
        }
        let flying = matches!(
            self.state,
            BallState::Flight { .. } | BallState::Loose { .. }
        );
        let period = self
            .secs_to_ticks(self.keeper_cfg.rush.eval_period_s)
            .max(1);
        let eval = self.world.tick.is_multiple_of(period);
        let active = self.keeper_rush.iter().any(Option::is_some)
            || self.keeper_cross.iter().any(Option::is_some)
            || self.keeper_one_on_one.iter().any(Option::is_some);
        if !eval && !active {
            return;
        }
        let half = self.phys.pitch.length_m * 0.5;
        let mut points = [Vec2::ZERO; PREDICT_POINTS];
        let mut times = [0.0f32; PREDICT_POINTS];
        let mut m = 0;
        if flying {
            m = self.predict_ball(&mut points, &mut times);
        }
        let airborne = self.world.ball_pos.z > self.phys.ball.radius_m + AIR_CONTACT_Z_M;
        let point = if airborne && flying {
            self.cross_target(&points, &times, m)
        } else {
            points[0]
        };
        let view = KeeperView {
            eval,
            flying,
            airborne,
            m,
            point,
            half,
        };
        for team in 0..2 {
            self.keeper_team(team, view, mods);
        }
    }

    /// Активный выход или навес удерживает цель вратаря между пересмотрами решения.
    pub(super) fn reapply_keeper_target(
        &mut self,
        team: usize,
        gk: usize,
        mods: &mut MoveMods,
    ) -> bool {
        let tick = self.world.tick;
        if let Some(state) = self.keeper_rush[team].or(self.keeper_cross[team]) {
            if tick <= state.until_tick {
                self.set_keeper_target(gk, state.target, mods);
                return true;
            }
            self.keeper_rush[team] = None;
            self.keeper_cross[team] = None;
        }
        let Some(duel) = self.keeper_one_on_one[team] else {
            return false;
        };
        if tick > duel.until_tick {
            self.keeper_one_on_one[team] = None;
            return false;
        }
        self.set_keeper_target(gk, duel.target, mods);
        true
    }

    /// Решение вратаря одной команды на текущем пересмотре.
    pub(super) fn keeper_team(&mut self, team: usize, v: KeeperView, mods: &mut MoveMods) {
        let gk = team * SLOTS;
        if self.sent_off[gk] || world_to_team(team, self.ball2(), v.half).x > v.half {
            return;
        }
        if self.reapply_keeper_target(team, gk, mods) || !v.eval {
            return;
        }
        if v.flying && v.airborne && v.m > 0 && self.keeper_cross(team, gk, v.point, v.half, mods) {
            return;
        }
        if !v.flying && self.keeper_one_on_one(team, gk, mods) {
            return;
        }
        if v.flying && v.m > 0 {
            self.keeper_rush(team, gk, v.point, v.half, mods);
        }
    }

    /// Точка приземления верхового мяча: первая на нисходящей ветви на высоте головы.
    pub(super) fn cross_target(
        &self,
        points: &[Vec2; PREDICT_POINTS],
        times: &[f32; PREDICT_POINTS],
        m: usize,
    ) -> Vec2 {
        let b = self.world.ball_pos;
        let g = self.phys.ball.gravity_ms2;
        let h = self.aerial_cfg.default_height_m;
        for k in 0..m {
            let t = times[k];
            let z = b.z + self.world.ball_vel.z * t - 0.5 * g * t * t;
            if z <= h {
                return points[k];
            }
        }
        points[m.saturating_sub(1)]
    }

    /// Выход на навес в свою штрафную: если вратарь успевает раньше удара головой.
    pub(super) fn keeper_cross(
        &mut self,
        team: usize,
        gk: usize,
        point: Vec2,
        half: f32,
        mods: &mut MoveMods,
    ) -> bool {
        let land = world_to_team(team, point, half);
        if land.x > PENALTY_AREA_DEPTH_M || land.y.abs() > PENALTY_AREA_WIDTH_M * 0.5 {
            return false;
        }
        let t_gk = time_to_reach(
            self.pos(gk),
            self.vel(gk),
            &self.world.body[gk],
            CONTROL_REACT_S,
            point,
        );
        let t_head = self.nearest_header_time(team, point);
        if t_gk > CROSS_COMMIT_MAX_S || !keeper::cross::is_cross(true, t_gk, &self.keeper_cfg.cross)
        {
            return false;
        }
        let roll = self.rng.get(Stream::Duels).next_f32();
        let skill = self.play.teams[team].skills[0].gk_command;
        if !keeper::cross::should_commit(t_gk, t_head, skill, roll, &self.keeper_cfg.cross) {
            return false;
        }
        let period = self
            .secs_to_ticks(self.keeper_cfg.rush.eval_period_s)
            .max(1);
        self.keeper_cross[team] = Some(KeeperRushState {
            until_tick: self.world.tick + period.saturating_mul(2),
            target: point,
        });
        self.set_keeper_target(gk, point, mods);
        true
    }

    /// Ближайшее время соперника к точке навеса.
    pub(super) fn nearest_header_time(&self, team: usize, point: Vec2) -> f32 {
        let mut best = f32::MAX;
        for i in 1..SLOTS {
            let n = (1 - team) * SLOTS + i;
            if !self.sent_off[n] {
                best = best.min(time_to_reach(
                    self.pos(n),
                    self.vel(n),
                    &self.world.body[n],
                    CONTROL_REACT_S,
                    point,
                ));
            }
        }
        best
    }

    /// Один-на-один: вратарь сближается по линии мяч–ворота; бросок-подкат на `gk_rush`.
    pub(super) fn keeper_one_on_one(
        &mut self,
        team: usize,
        gk: usize,
        mods: &mut MoveMods,
    ) -> bool {
        let BallState::Carried { team: at, slot } = self.state else {
            return false;
        };
        if at as usize == team {
            return false;
        }
        let half = self.phys.pitch.length_m * 0.5;
        let att = world_to_team(team, self.pos(at as usize * SLOTS + slot as usize), half);
        if att.x > self.keeper_cfg.rush.one_on_one_range_m
            || att.x <= self.deepest_defender(team, half)
        {
            return false;
        }
        let ball = self.ball2();
        let goal = Vec2::new(if team == 0 { -half } else { half }, 0.0);
        let target = ball + (goal - ball).normalize_or_zero() * self.keeper_cfg.rush.dive_reach_m;
        let att_n = at as usize * SLOTS + slot as usize;
        let closing = (self.vel(gk) - self.vel(att_n)).length();
        let until = self.world.tick
            + self
                .secs_to_ticks(self.keeper_cfg.rush.eval_period_s)
                .max(1);
        self.keeper_one_on_one[team] = Some(KeeperOneOnOne {
            until_tick: until,
            closing_speed: closing,
            target,
        });
        self.set_keeper_target(gk, target, mods);
        if self.pos(gk).distance(ball) > self.keeper_cfg.rush.dive_reach_m {
            return true;
        }
        self.keeper_duel(team, gk);
        true
    }

    /// Бросок вратаря в ноги при один-на-один.
    pub(super) fn keeper_duel(&mut self, team: usize, gk: usize) {
        let roll = self.rng.get(Stream::Duels).next_f32();
        let skill = self.play.teams[team].skills[0].gk_rush;
        self.keeper_one_on_one[team] = None;
        self.keeper_rush[team] = None;
        if keeper::rush::one_on_one_win(skill, roll, &self.keeper_cfg.rush) {
            self.stats.keeper_rush_wins[team] += 1;
            self.acquire(gk);
        }
    }

    /// Насколько глубоко (в командных координатах) опустились полевые защитники.
    pub(super) fn deepest_defender(&self, team: usize, half: f32) -> f32 {
        let mut deepest = f32::MIN;
        for i in 1..SLOTS {
            let n = team * SLOTS + i;
            if !self.sent_off[n] {
                deepest = deepest.max(world_to_team(team, self.pos(n), half).x);
            }
        }
        deepest
    }

    /// Выход на мяч за спину обороне: соперник ближе к точке, но вратарь успевает раньше.
    pub(super) fn keeper_rush(
        &mut self,
        team: usize,
        gk: usize,
        point: Vec2,
        half: f32,
        mods: &mut MoveMods,
    ) {
        if matches!(self.state, BallState::Flight { team: k, .. } if k as usize == team) {
            return;
        }
        let target = world_to_team(team, point, half);
        if target.x > half || target.length() > self.keeper_cfg.rush.range_m {
            return;
        }
        let (d_att, t_att) = self.nearest_attacker(team, point);
        if d_att > self.keeper_cfg.rush.attacker_near_m {
            return;
        }
        let t_gk = time_to_reach(
            self.pos(gk),
            self.vel(gk),
            &self.world.body[gk],
            CONTROL_REACT_S,
            point,
        );
        let roll = self.rng.get(Stream::Duels).next_f32();
        let skill = self.play.teams[team].skills[0].gk_rush;
        let input = keeper::rush::RushInput {
            t_gk,
            t_att,
            defender_closer: self.defender_closer(team, gk, point),
            gk_rush: skill,
            roll,
        };
        if !keeper::rush::should_rush(input, &self.keeper_cfg.rush) {
            return;
        }
        self.start_keeper_rush(team, gk, point, mods);
    }

    /// Запуск выхода вратаря и удержание цели на несколько периодов решения.
    pub(super) fn start_keeper_rush(
        &mut self,
        team: usize,
        gk: usize,
        point: Vec2,
        mods: &mut MoveMods,
    ) {
        if self.keeper_rush[team].is_none() {
            self.stats.keeper_rushes[team] += 1;
        }
        let period = self
            .secs_to_ticks(self.keeper_cfg.rush.eval_period_s)
            .max(1);
        self.keeper_rush[team] = Some(KeeperRushState {
            until_tick: self.world.tick + period.saturating_mul(3),
            target: point,
        });
        self.set_keeper_target(gk, point, mods);
    }

    /// Ближайший соперник к точке и его время до неё.
    pub(super) fn nearest_attacker(&self, team: usize, point: Vec2) -> (f32, f32) {
        let (mut d_best, mut t_best) = (f32::MAX, f32::MAX);
        for i in 1..SLOTS {
            let n = (1 - team) * SLOTS + i;
            if !self.sent_off[n] {
                d_best = d_best.min(self.pos(n).distance(point));
                t_best = t_best.min(time_to_reach(
                    self.pos(n),
                    self.vel(n),
                    &self.world.body[n],
                    CONTROL_REACT_S,
                    point,
                ));
            }
        }
        (d_best, t_best)
    }

    /// Есть ли свой полевой игрок ближе вратаря к точке выхода.
    pub(super) fn defender_closer(&self, team: usize, gk: usize, point: Vec2) -> bool {
        let d_gk = self.pos(gk).distance(point);
        (1..SLOTS).any(|i| {
            let n = team * SLOTS + i;
            !self.sent_off[n] && self.pos(n).distance(point) < d_gk
        })
    }

    pub(super) fn set_keeper_target(&mut self, gk: usize, point: Vec2, mods: &mut MoveMods) {
        let a = &mut self.world.players;
        a.anchor_x[gk] = point.x;
        a.anchor_y[gk] = point.y;
        a.duty[gk] = DUTY_CHASE;
        mods.urgent[gk] = true;
    }

    /// Вратарь бросается к точке, где мяч удара пересечёт линию ворот.
    pub(super) fn goalkeeper_reaction(&mut self, mods: &mut MoveMods) {
        let Some(sh) = self.shot else { return };
        let half = self.phys.pitch.length_m * 0.5;
        let goal_x = if sh.team == 0 { half } else { -half };
        let (b, v) = (self.world.ball_pos, self.world.ball_vel);
        if v.x * goal_x <= 0.0 {
            return;
        }
        let gk = (1 - sh.team as usize) * SLOTS;
        let reach = self.phys.goal.width_m * 0.5 + SAVE_LATERAL_MARGIN_M;
        let y = (b.y + v.y * (goal_x - b.x) / v.x).clamp(-reach, reach);
        let p = &mut self.world.players;
        p.anchor_x[gk] = goal_x - goal_x.signum() * SAVE_GOAL_LINE_OFFSET_M;
        p.anchor_y[gk] = y;
        p.duty[gk] = DUTY_CHASE;
        mods.urgent[gk] = true;
    }
}
