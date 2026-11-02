use super::*;

impl<S: FrameSink> LiveMatch<S> {
    /// Тестовая ручка: прямая красная и удаление.
    #[doc(hidden)]
    pub fn debug_send_off(&mut self, team: usize, slot: usize) {
        if slot > 0 && slot < SLOTS {
            self.apply_card(team, slot, CardKind::RedDirect);
            self.park_sent_off();
        }
    }

    /// Тестовая ручка (`REQ-M6-007`): положить мяч в мировую точку с мировой скоростью.
    #[doc(hidden)]
    pub fn debug_place_ball(&mut self, pos: Vec2, vel: Vec2) {
        self.world.ball_pos = Vec3::new(pos.x, pos.y, self.phys.ball.radius_m);
        self.world.ball_vel = Vec3::new(vel.x, vel.y, 0.0);
        self.prev_ball = self.world.ball_pos;
        self.shot = None;
        self.keeper_rush = [None; 2];
        self.keeper_cross = [None; 2];
        self.keeper_one_on_one = [None; 2];
        self.state = BallState::Loose { last_team: 1 };
    }

    /// Тестовая ручка (`REQ-M6-007`): положить летящий мяч в мировую точку с высотой.
    #[doc(hidden)]
    pub fn debug_place_ball_air(&mut self, pos: Vec2, vel: Vec3) {
        self.world.ball_pos = Vec3::new(pos.x, pos.y, vel.z.max(self.phys.ball.radius_m));
        self.world.ball_vel = Vec3::new(vel.x, vel.y, 0.0);
        self.prev_ball = self.world.ball_pos;
        self.shot = None;
        self.keeper_rush = [None; 2];
        self.keeper_cross = [None; 2];
        self.keeper_one_on_one = [None; 2];
        self.state = BallState::Flight {
            team: 1,
            kicker: (SLOTS + 7) as u8,
            receiver: None,
        };
    }

    /// Тестовая ручка (`REQ-M6-008`): счёт без розыгрыша.
    #[doc(hidden)]
    pub fn debug_set_score(&mut self, goals: [u32; 2]) {
        self.stats.goals = goals;
    }

    /// Тестовая ручка (`REQ-M6-008`): часы во втором тайме на заданной минуте.
    #[doc(hidden)]
    pub fn debug_set_minute(&mut self, minute: f32) {
        self.world.tick = (minute.max(0.0) * 60.0 * self.hz as f32) as u32;
        self.clock.phase = Phase::SecondHalf;
        self.clock.half_end_tick = self.world.tick.saturating_add(self.half_ticks());
        self.coach_next_eval = self.world.tick;
    }

    /// Тестовая ручка (`REQ-M6-008`): одна оценка тренера прямо сейчас.
    #[doc(hidden)]
    pub fn debug_coach_eval(&mut self) {
        self.coach_tick();
    }

    /// Тестовая ручка (`REQ-M6-007`): мировая позиция вратаря команды.
    #[doc(hidden)]
    pub fn debug_keeper_pos(&self, team: usize) -> Vec2 {
        self.pos(team.min(1) * SLOTS)
    }

    /// Прямо поставить матч на пенальти команде `team` (для тестов; `REQ-M6-006`).
    #[doc(hidden)]
    pub fn debug_award_penalty(&mut self, team: usize, taker: Option<usize>) {
        let team = team.min(1);
        let point = self.penalty_mark(1 - team);
        self.start_dead(team, point, false, RestartKind::Penalty);
        if let Some(t) = taker.filter(|&t| t > 0 && t < SLOTS) {
            if let BallState::Dead {
                team: dt, ticks, ..
            } = self.state
            {
                self.state = BallState::Dead {
                    team: dt,
                    taker: (team * SLOTS + t) as u8,
                    ticks,
                };
            }
        }
    }

    /// Тестовая ручка (`REQ-M6-004`): розыгрыш с остановки заданного вида.
    #[doc(hidden)]
    pub fn debug_start_dead(&mut self, team: usize, point: Vec2, kind: RestartKind) {
        self.start_dead(team.min(1), point, false, kind);
    }

    /// Тестовая ручка (`REQ-M6-004`): первый пас после остановки не проверяется на офсайд.
    #[doc(hidden)]
    pub fn debug_offside_exempt(&self) -> bool {
        self.offside_exempt
    }
}
