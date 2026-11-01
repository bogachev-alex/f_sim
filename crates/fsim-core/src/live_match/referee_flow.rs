use super::*;

impl<S: FrameSink> LiveMatch<S> {
    // ---------- судья ----------

    pub(super) fn foul_card(
        &self,
        team: usize,
        slot: usize,
        terms: &FoulTerms,
    ) -> Option<CardKind> {
        let n = team * SLOTS + slot;
        let severity = referee::card_severity(&self.referee_cfg, terms);
        referee::classify_card(
            &self.referee_cfg,
            severity,
            self.context().referee.strictness,
            self.yellows[n] > 0,
            slot == 0,
        )
    }

    pub(super) fn foul_called(&mut self, team: usize) -> bool {
        let p = referee::call_probability(
            &self.referee_cfg,
            self.context().referee.strictness,
            self.context().referee.home_bias,
            self.context().home,
            team,
        );
        self.rng.get(Stream::Referee).next_f32() < p
    }

    pub(super) fn start_advantage(
        &mut self,
        team: usize,
        slot: usize,
        spot: Vec2,
        card: Option<CardKind>,
    ) {
        let until = self.world.tick + self.secs_to_ticks(self.referee_cfg.advantage.duration_s);
        self.pending_foul = Some(PendingFoul {
            team: team as u8,
            slot: slot as u8,
            spot,
            card,
            until_tick: until,
        });
    }

    pub(super) fn stop_for_foul(&mut self, team: usize, slot: usize, spot: Vec2) {
        self.stats.fouls[team] += 1;
        let pitch = PitchDims {
            length_m: self.phys.pitch.length_m,
            width_m: self.phys.pitch.width_m,
        };
        let in_box = setpieces::in_penalty_area(spot, team, pitch);
        if in_box {
            self.log(|| format!("ФОЛ команда {team} слот {slot}, пенальти"));
        } else {
            self.log(|| format!("ФОЛ команда {team} слот {slot}, штрафной"));
        }
        let point = if in_box {
            self.penalty_mark(team)
        } else {
            spot
        };
        let kind = if in_box {
            RestartKind::Penalty
        } else {
            RestartKind::DirectFreeKick
        };
        self.start_dead(1 - team, point, false, kind);
        let ticks = self.secs_to_ticks(self.referee_cfg.restart_dead_s);
        if let BallState::Dead { ticks: t, .. } = &mut self.state {
            *t = ticks;
        }
    }

    /// Пенальти не завершился голом или сейвом: промах, штанга или подбор.
    pub(super) fn end_penalty_miss(&mut self) {
        if let Some(sh) = self.shot.filter(|sh| sh.penalty) {
            self.stats.penalty_missed[sh.team as usize] += 1;
        }
        self.penalty_shot_live = false;
    }

    /// Точка пенальти в ворота защищающейся команды `defending_team` в мировых координатах.
    pub(super) fn penalty_mark(&self, defending_team: usize) -> Vec2 {
        let half = self.phys.pitch.length_m * 0.5;
        let goal_x = if defending_team == 0 { -half } else { half };
        Vec2::new(goal_x - goal_x.signum() * setpieces::PENALTY_MARK_M, 0.0)
    }

    /// Фол: карточка, вызов судьи и преимущество. Невызванный фол и сыгранное преимущество
    /// игру не останавливают.
    pub(super) fn commit_foul(&mut self, team: usize, slot: usize, spot: Vec2, terms: &FoulTerms) {
        // Новый фол в окне преимущества останавливает игру по первому нарушению.
        if let Some(p) = self.pending_foul.take() {
            self.call_pending(p);
            return;
        }
        let tick = self.world.tick;
        let card = self.foul_card(team, slot, terms);
        let called = self.foul_called(team);
        if called {
            // Карточка показывается сразу, даже если судья даёт преимущество.
            if let Some(kind) = card {
                self.apply_card(team, slot, kind);
            }
        }
        let fouled = 1 - team;
        let keeps =
            matches!(self.state, BallState::Carried { team: t, .. } if t as usize == fouled);
        let pitch = PitchDims {
            length_m: self.phys.pitch.length_m,
            width_m: self.phys.pitch.width_m,
        };
        let in_box = setpieces::in_penalty_area(spot, team, pitch);
        let advantage = called
            && keeps
            && !in_box
            && referee::advantage_allowed(
                &self.referee_cfg,
                self.context().referee.advantage_tendency,
            );
        self.last_foul = Some(FoulEvent {
            tick,
            team: team as u8,
            slot: slot as u8,
            spot,
            called: called && !advantage,
            card,
        });
        if !called {
            return;
        }
        if advantage {
            self.start_advantage(team, slot, spot, card);
        } else {
            self.stop_for_foul(team, slot, spot);
        }
    }

    pub(super) fn call_pending(&mut self, p: PendingFoul) {
        self.pending_foul = None;
        self.last_foul = Some(FoulEvent {
            tick: self.world.tick,
            team: p.team,
            slot: p.slot,
            spot: p.spot,
            called: true,
            card: p.card,
        });
        self.stop_for_foul(p.team as usize, p.slot as usize, p.spot);
    }

    /// Отложенный фол: преимущество сыграно, если владеющая команда удержала мяч; иначе
    /// судья возвращает штрафной с исходной точки.
    pub(super) fn update_pending_foul(&mut self) {
        let Some(p) = self.pending_foul else {
            return;
        };
        let fouled = 1 - p.team as usize;
        let lost = match self.state {
            BallState::Dead { .. } => true,
            _ => self.possession_team() != fouled,
        };
        if lost {
            self.call_pending(p);
        } else if self.world.tick >= p.until_tick {
            self.pending_foul = None;
            self.stats.advantages[fouled] += 1;
        }
    }

    pub(super) fn apply_card(&mut self, team: usize, slot: usize, kind: CardKind) {
        let n = team * SLOTS + slot;
        if self.sent_off[n] {
            return;
        }
        self.last_card = Some(CardEvent {
            tick: self.world.tick,
            team: team as u8,
            slot: slot as u8,
            kind,
        });
        match kind {
            CardKind::Yellow => {
                self.stats.yellows[team] += 1;
                self.yellows[n] = 1;
            }
            CardKind::SecondYellow => {
                self.stats.yellows[team] += 1;
                self.stats.reds[team] += 1;
                self.yellows[n] = 2;
                self.send_off(team, slot);
            }
            CardKind::RedDirect => {
                self.stats.reds[team] += 1;
                self.send_off(team, slot);
            }
        }
        let (morale, confidence) = (
            self.referee_cfg.card.morale_loss,
            self.referee_cfg.card.confidence_loss,
        );
        self.dynamics
            .on_card(team, slot, morale, confidence, &self.dyn_cfg);
        self.log(|| format!("КАРТОЧКА команда {team} слот {slot}: {kind:?}"));
    }

    /// Удаление: игрок уходит за боковую линию своей скамейки и больше не участвует в игре.
    pub(super) fn vacate_slot(&mut self, team: usize, slot: usize) {
        let n = team * SLOTS + slot;
        let park = rules::parked_point(team);
        let p = &mut self.world.players;
        p.pos_x[n] = park.x;
        p.pos_y[n] = park.y;
        p.vel_x[n] = 0.0;
        p.vel_y[n] = 0.0;
        p.target_x[n] = park.x;
        p.target_y[n] = park.y;
        p.anchor_x[n] = park.x;
        p.anchor_y[n] = park.y;
        p.speed_cap[n] = 0.0;
        p.duty[n] = 0;
        p.duty_ref[n] = crate::defense::NO_REF;
        self.lockout[n] = u32::MAX;
        self.stumble[n] = 0;
        self.duel_cd[n] = 0;
    }

    pub(super) fn release_ball_of(&mut self, team: usize, slot: usize) {
        match self.state {
            BallState::Carried { team: t, slot: sl }
                if t as usize == team && sl as usize == slot =>
            {
                self.state = BallState::Loose {
                    last_team: (1 - team) as u8,
                };
                self.last_touch_team = 1 - team;
            }
            BallState::Flight {
                team: t,
                kicker,
                receiver: Some(r),
            } if t as usize == team && r as usize == slot => {
                self.state = BallState::Flight {
                    team: t,
                    kicker,
                    receiver: None,
                };
            }
            BallState::Dead {
                team: t,
                taker,
                ticks,
            } if t as usize == team && taker as usize == slot => {
                let taker = self.nearest_outfield(team, self.dead_point);
                self.state = BallState::Dead {
                    team: t,
                    taker: taker as u8,
                    ticks,
                };
            }
            _ => {}
        }
    }

    pub(super) fn cancel_runs_of(&mut self, team: usize, slot: usize) {
        let tick = self.world.tick;
        for i in 0..crate::runs::MAX_RUNS {
            if self.runs[team].active[i].is_some_and(|r| r.slot as usize == slot) {
                self.runs[team].finish(i, tick);
            }
        }
    }

    /// Удаление: игрок уходит за боковую линию своей скамейки и больше не участвует в игре.
    pub(super) fn send_off(&mut self, team: usize, slot: usize) {
        let n = team * SLOTS + slot;
        if slot == 0 || self.sent_off[n] {
            return;
        }
        self.sent_off[n] = true;
        self.vacate_slot(team, slot);
        self.release_ball_of(team, slot);
        self.cancel_runs_of(team, slot);
        self.log(|| format!("УДАЛЕНИЕ команда {team} слот {slot}"));
    }

    /// Держит удалённых игроков на скамейке: позиция, якорь и нулевая скорость.
    pub(super) fn park_sent_off(&mut self) {
        for n in 0..PLAYERS {
            if !self.sent_off[n] {
                continue;
            }
            let park = rules::parked_point(n / SLOTS);
            let p = &mut self.world.players;
            p.pos_x[n] = park.x;
            p.pos_y[n] = park.y;
            p.vel_x[n] = 0.0;
            p.vel_y[n] = 0.0;
            p.target_x[n] = park.x;
            p.target_y[n] = park.y;
            p.anchor_x[n] = park.x;
            p.anchor_y[n] = park.y;
            p.speed_cap[n] = 0.0;
            p.duty[n] = 0;
            p.duty_ref[n] = crate::defense::NO_REF;
            self.lockout[n] = u32::MAX;
        }
    }

    /// Выбор стороны вратарём на пенальти и цель его броска у линии ворот.
    pub(super) fn start_penalty_dive(&mut self, k: usize, slot: usize, aim_side: f32) {
        let pen = self.setpieces_cfg.penalty;
        let gk_team = 1 - k;
        let gk_skill = self.play.teams[gk_team].skills[0].gk_shot_stop;
        let taker_skill = self.play.teams[k].skills[slot].penalty;
        let p_correct = setpieces::keeper_correct_p(gk_skill, taker_skill, &pen);
        let (roll, wrong_roll) = {
            let r = self.rng.get(Stream::Duels);
            (r.next_f32(), r.next_f32())
        };
        let side = if roll < p_correct {
            aim_side
        } else if wrong_roll < pen.keeper_wrong_share {
            -aim_side
        } else {
            0.0
        };
        let goal_x = if k == 0 {
            self.phys.pitch.length_m * 0.5
        } else {
            -self.phys.pitch.length_m * 0.5
        };
        let target = Vec2::new(goal_x - goal_x.signum() * 0.2, side * pen.dive_m);
        self.penalty_dive = Some(PenaltyDive {
            gk: gk_team * SLOTS,
            target,
            start_tick: self.world.tick + self.secs_to_ticks(pen.gk_reaction_s),
        });
    }

    /// Вратарь на пенальти после задержки реакции бежит к точке броска.
    pub(super) fn apply_penalty_dive(&mut self, mods: &mut MoveMods) {
        let Some(d) = self.penalty_dive else {
            return;
        };
        if self.world.tick < d.start_tick {
            return;
        }
        let p = &mut self.world.players;
        p.anchor_x[d.gk] = d.target.x;
        p.anchor_y[d.gk] = d.target.y;
        mods.urgent[d.gk] = true;
        mods.cap_scale[d.gk] = 1.0;
    }
}
