use super::*;

impl<S: FrameSink> LiveMatch<S> {
    // ---------- единоборства ----------

    #[inline(never)]
    pub(super) fn resolve_duels(&mut self) {
        let BallState::Carried { team, slot } = self.state else {
            return;
        };
        let (team, c) = (team as usize, team as usize * SLOTS + slot as usize);
        if self.sent_off[c] {
            return;
        }
        let cp = self.pos(c);
        let facing = self.world.players.facing[c];
        let duel = self.dec.duel.clone();
        let carrier_sk = self.play.teams[team].skills[slot as usize];
        for j in 0..SLOTS {
            let n = (1 - team) * SLOTS + j;
            if self.sent_off[n]
                || self.stumble[n] > 0
                || self.duel_cd[n] > 0
                || self.pos(n).distance(cp) > duel.range_m
            {
                continue;
            }
            let mental = self.play.teams[1 - team].mental[j];
            let rate = duel.attempt_rate_hz
                * self.dt
                * (1.0 + duel.aggression_gain * (mental.aggression - 0.5));
            if self.rng.get(Stream::Duels).next_f32() >= rate {
                continue;
            }
            let tackle = self.play.teams[1 - team].skills[j].tackle;
            let speed_diff = self.vel(n).length() - self.vel(c).length();
            let x = duel.skill_gain * (tackle - 0.5 * (carrier_sk.dribble + carrier_sk.shield))
                + duel.speed_gain * speed_diff;
            let won = self.rng.get(Stream::Duels).next_f32() < sigmoid(x);
            let terms = FoulTerms {
                aggression: mental.aggression,
                temperament: self.play.teams[1 - team].temperament[j],
                from_behind: referee::from_behind(
                    self.vel(c),
                    facing,
                    cp,
                    self.pos(n),
                    self.referee_cfg.behind_cone_deg,
                ),
                fatigue: self.dynamics.fatigue[n],
                lost: if won { 0.0 } else { 1.0 },
                tackle,
            };
            let p_foul = referee::foul_probability(&self.referee_cfg, &terms);
            if self.rng.get(Stream::Referee).next_f32() < p_foul {
                self.stumble[n] = self.secs_to_ticks(duel.stumble_s);
                self.duel_cd[n] = self.secs_to_ticks(duel.cooldown_s);
                self.commit_foul(1 - team, j, cp, &terms);
                return;
            }
            if won {
                self.stats.tackles_won[1 - team] += 1;
                self.dynamics.on_tackle_won(1 - team, j, &self.dyn_cfg);
                self.dynamics
                    .on_tackle_lost(team, slot as usize, &self.dyn_cfg);
                self.refresh_actor(1 - team, j);
                self.refresh_actor(team, slot as usize);
                let takes = self.rng.get(Stream::Duels).next_f32() < duel.win_possession_share;
                if takes {
                    self.acquire(n);
                } else {
                    let away = (cp - self.pos(n)).normalize_or_zero();
                    self.world.ball_vel =
                        Vec3::new(away.x * duel.push_ms, away.y * duel.push_ms, 0.0);
                    self.lockout[c] = self.secs_to_ticks(self.dec.control.lockout_s);
                    self.last_touch_team = 1 - team;
                    self.state = BallState::Loose {
                        last_team: (1 - team) as u8,
                    };
                }
            } else {
                self.stats.tackles_failed[1 - team] += 1;
                self.dynamics.on_tackle_lost(1 - team, j, &self.dyn_cfg);
                self.refresh_actor(1 - team, j);
                self.stumble[n] = self.secs_to_ticks(duel.stumble_s);
                self.duel_cd[n] = self.secs_to_ticks(duel.cooldown_s);
            }
            return; // не больше одной попытки за тик
        }
    }
}
