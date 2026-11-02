# Покрытие правил M6 тестами

Каждая строка — правило из `tasks/m6-009/brief.md` §A и тест, который его проверяет.
Пути указаны от корня репозитория; тесты в `src/` — модульные, остальные — интеграционные.

| Правило | Тест |
|---|---|
| Структура: начало с центра | `crates/fsim-core/tests/new_rules_gaps.rs::kickoff_places_ball_at_centre_for_first_team` |
| Структура: начало с центра после гола пропустившей команды | `crates/fsim-core/tests/new_penalties.rs::penalty_goal_scores_once_and_kickoff_to_other_team` |
| Структура: таймы и перерыв, второй тайм начинает другая команда | `crates/fsim-core/tests/new_match_structure.rs::second_half_kicks_off_opposite_and_goals_never_drop` |
| Структура: добавленное время по остановкам | `crates/fsim-core/tests/new_match_structure.rs::added_time_is_clamped_stoppage_minutes` |
| Структура: матч кончается только на мёртвом/свободном мяче | `crates/fsim-core/tests/new_match_structure.rs::half_waits_for_dead_or_loose_but_not_past_hard_stop` |
| Структура: направление атаки во втором тайме не меняется (намеренно) | `crates/fsim-core/tests/new_rules_gaps.rs::second_half_keeps_attack_direction` |
| Офсайд: фиксируется в момент паса | `crates/fsim-core/tests/new_offside.rs::matches_have_some_offsides_and_restart_is_indirect_free_kick` |
| Офсайд: первый пас после удара от ворот / аута / углового вне игры | `crates/fsim-core/tests/new_rules_gaps.rs::restart_first_pass_is_onside` |
| Офсайд: не в своей половине и не на линии | `crates/fsim-core/tests/new_offside.rs::flagged_only_beyond_line_and_margin_and_never_in_own_half` |
| Офсайд: рывок за спину ограничен линией | `crates/fsim-core/tests/new_runs.rs::behind_run_starts_onside_and_stays_within_overshoot` |
| Судья: фол как исход единоборства | `crates/fsim-core/tests/new_referee.rs::foul_probability_rises_with_risk_factors_and_falls_with_skill` |
| Судья: преимущество играется | `crates/fsim-core/tests/new_referee_match.rs::advantage_tendency_controls_played_advantages` |
| Судья: преимущество возвращается, если владение потеряно | `crates/fsim-core/tests/new_rules_gaps.rs::advantage_is_called_back_when_play_is_lost` |
| Судья: жёлтая карточка | `crates/fsim-core/tests/new_referee.rs::cards_follow_severity_strictness_and_second_yellow` |
| Судья: вторая жёлтая — удаление | `crates/fsim-core/tests/new_referee.rs::cards_follow_severity_strictness_and_second_yellow` |
| Судья: прямая красная | `crates/fsim-core/tests/new_referee.rs::cards_follow_severity_strictness_and_second_yellow` |
| Судья: удалённый игрок уходит и не действует | `crates/fsim-core/tests/new_referee_match.rs::sent_off_player_leaves_pitch_for_good` |
| Судья: строгость повышает число фолов/карточек | `crates/fsim-core/tests/new_rules_gaps.rs::strictness_raises_called_fouls_and_cards` |
| Судья: домашний сдвиг повышает фолы против гостей | `crates/fsim-core/tests/new_referee_match.rs::home_bias_shifts_called_fouls_against_away_team` |
| Стандарты: аут (исполнитель, схема, 2 м) | `crates/fsim-core/tests/new_setpieces.rs::throw_in_layout_puts_outlets_inside_and_clears_thrower` |
| Стандарты: удар от ворот, короткий и длинный | `crates/fsim-core/tests/new_setpieces.rs::goal_kick_layout_keeps_opponents_out_and_spreads_centre_backs` |
| Стандарты: удар от ворот по стилю и детерминизм | `crates/fsim-core/tests/new_keeper_more.rs::goal_kick_style_spread_is_deterministic` |
| Стандарты: угловой, ближняя/дальняя подача | `crates/fsim-core/tests/new_corners.rs::corner_layout_fills_box_and_keeps_rest_back` |
| Стандарты: вратарь участвует в угловом в своей штрафной | `crates/fsim-core/tests/new_corners.rs::keeper_in_his_box_wins_more_than_outfielder` |
| Стандарты: прямой штрафной со стенкой | `crates/fsim-core/tests/new_free_kicks.rs::wall_geometry_and_restriction_zone` |
| Стандарты: размер стенки по дистанции и непрямой без удара | `crates/fsim-core/tests/new_free_kicks.rs::wall_size_follows_distance_table`, `crates/fsim-core/tests/new_free_kicks.rs::indirect_free_kick_never_shoots` |
| Стандарты: пенальти (исполнитель, вратарь, геометрия) | `crates/fsim-core/tests/new_penalties.rs::layout_taker_best_penalty_and_others_clear`, `crates/fsim-core/tests/new_penalties.rs::forced_penalties_convert_and_skill_matters` |
| Стандарты: фол атакующего в чужой штрафной — обычный штрафной | `crates/fsim-core/tests/new_penalties.rs::foul_in_box_is_penalty_otherwise_free_kick` |
| Вратарь: позиция на биссектрисе | `crates/fsim-core/tests/new_keeper.rs::keeper_stands_on_ball_posts_bisector` |
| Вратарь: выход один на один | `crates/fsim-core/tests/new_keeper_more.rs::rush_decision_is_monotone_and_respects_closer_defender` |
| Вратарь: игра на навесах и ловля только в штрафной | `crates/fsim-core/tests/new_keeper.rs::higher_command_claims_more_crosses`, `crates/fsim-core/tests/new_keeper_more.rs::keeper_holds_ball_inside_own_penalty_area` |
| Вратарь: ввод мяча (руки/короткий/длинный, давление) | `crates/fsim-core/src/keeper/distribution.rs::direct_style_longs_more_than_patient`, `crates/fsim-core/src/keeper/distribution.rs::pressure_raises_long_share_and_shortens_hold` |
| Динамика: усталость снижает эффективные навыки | `crates/fsim-core/tests/new_rules_gaps.rs::fatigue_lowers_effective_skills_and_pause_recovers` |
| Динамика: восстановление в паузах и перерыве | `crates/fsim-core/tests/new_match_structure.rs::halftime_recovers_and_resets_formation` |
| Динамика: уверенность растёт и падает | `crates/fsim-core/tests/new_rules_gaps.rs::confidence_rises_and_falls_and_card_hurts_morale`, `crates/fsim-core/tests/new_dynamics.rs::low_pressure_handling_swings_more` |
| Динамика: мораль после голов и карточек, лидерство сглаживает | `crates/fsim-core/tests/new_dynamics.rs::conceding_drops_morale_and_leadership_smooths`, `crates/fsim-core/tests/new_rules_gaps.rs::confidence_rises_and_falls_and_card_hurts_morale` |
| Динамика: разброс формы дня по consistency | `crates/fsim-core/tests/new_dynamics.rs::form_mean_and_spread_by_consistency` |
| Контекст: дождь | `crates/fsim-core/tests/new_context.rs::rain_lowers_control_long_pass_and_cross_only` |
| Контекст: ветер | `crates/fsim-core/tests/new_context.rs::wind_carries_the_ball_downwind` |
| Контекст: температура | `crates/fsim-core/tests/new_context.rs::heat_adds_fatigue` |
| Контекст: качество поля | `crates/fsim-core/tests/new_rules_gaps.rs::pitch_quality_and_stakes_move_intended_quantities`, `crates/fsim-core/tests/new_context.rs::bad_weather_lowers_pass_accuracy` |
| Контекст: домашний матч и трибуны | `crates/fsim-core/tests/new_context.rs::home_crowd_shifts_morale_and_confidence` |
| Контекст: ставки | `crates/fsim-core/tests/new_rules_gaps.rs::pitch_quality_and_stakes_move_intended_quantities` |
| Контекст: профиль судьи (строгость/преимущество/дом) | `crates/fsim-core/tests/new_rules_gaps.rs::strictness_raises_called_fouls_and_cards`, `crates/fsim-core/tests/new_referee_match.rs::advantage_tendency_controls_played_advantages`, `crates/fsim-core/tests/new_referee_match.rs::home_bias_shifts_called_fouls_against_away_team` |
| Контекст: нейтральное значение равно прежнему `new` | `crates/fsim-core/tests/new_context.rs::neutral_default_matches_new` |
| Тренер: по умолчанию выключен, хэш совпадает | `crates/fsim-core/tests/new_coach_match.rs::coach_off_is_bit_identical_and_benched_bench_is_inert` |
| Тренер: замены на остановке и в перерыве | `crates/fsim-core/tests/new_coach_match.rs::subs_happen_only_on_dead_ball`, `crates/fsim-core/tests/new_coach_match.rs::full_match_with_coach_gets_legal_subs` |
| Тренер: сдвиг стиля по счёту и метрикам | `crates/fsim-core/tests/new_coach.rs::shift_direction_and_ramp`, `crates/fsim-core/tests/new_coach_match.rs::trailing_team_gets_forward_and_more_directness` |
