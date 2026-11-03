//! Матч: мяч по физике, владение, решения владельца, пасы с перехватом, приём, ведение,
//! отбор, потеря мяча и выход за линии (`docs/09-milestones.md`, M4). Без ударов и вратарских
//! сейвов (M4b), стандартов, судьи и усталости (M6).

use crate::aerial::{self, Contender, MAX_CONTENDERS};
use crate::arrival::time_to_reach;
use crate::clock::{MatchClock, Phase};
use crate::coach::{style::StyleDelta, CoachMode, MAX_BENCH};
use crate::config::{
    AerialConfig, CoachConfig, Config, ContextConfig, DecisionConfig, DynamicsConfig, KeeperConfig,
    MatchConfig, OffsideConfig, PhysicsConfig, RefereeConfig, SetPiecesConfig, Style,
};
use crate::context::MatchContext;
use crate::decision::{self, Candidate, Commit, Ctx, Decision, IntentBonus, Kind, NO_SLOT};
use crate::defense::{DUTY_CHASE, DUTY_RECEIVE};
use crate::dynamics::Dynamics;
use crate::intent::{self, IntentInput, TeamIntent};
use crate::keeper::{self, distribution};
use crate::physics::ball::{BallEnv, BallModel};
use crate::pitch_control::ControlGrid;
use crate::positioning::lerp;
use crate::positioning::team::TeamSetup;
use crate::positioning::{team_to_world, vec_to_team, world_to_team};
use crate::referee::{self, CardEvent, CardKind, FoulEvent, FoulTerms};
use crate::rng::{MatchRng, Stream};
use crate::rules::{self, OffsideEvent, RestartKind};
use crate::runs::{self, RunsInput, TeamRuns};
use crate::setpieces::{
    self, Delivery, PitchDims, PENALTY_AREA_DEPTH_M, PENALTY_AREA_WIDTH_M, ZONE_COUNT,
};
use crate::sink::FrameSink;
use crate::team_play::{MoveMods, TeamPlay, SLOTS};
use crate::telemetry::Telemetry;
use crate::value::Xt;
use crate::world::{World, PLAYERS};
use glam::{Vec2, Vec3};

/// Как часто пересчитывается сетка контроля пространства, тиков (0,5 с при 20 Гц).
const CONTROL_PERIOD_TICKS: u32 = 10;
/// Реакция игроков в сетке контроля, с.
const CONTROL_REACT_S: f32 = 0.2;
/// Мягкость логистики контроля в сетке, с.
const CONTROL_SOFTNESS_S: f32 = 0.5;
/// Выше этой высоты контакт с мячом считается приёмом в воздухе, м.
const AIR_CONTACT_Z_M: f32 = 0.4;
/// Боковой перекос удара кулаком вратаря: ближе к бровке, чем к центру, доля от направления.
const PUNCH_WIDE_BIAS: f32 = 0.8;
/// Дольше секунды вратарь не бежит на навес: иначе оставляет ворота без стража.
const CROSS_COMMIT_MAX_S: f32 = 1.0;
/// Разброс удара кулаком, доля от `FRAC_PI_3`.
const PUNCH_SPREAD: f32 = 0.35;
/// Вратарь бросается за линию штанг не дальше этого запаса и встаёт чуть впереди линии ворот, м.
const SAVE_LATERAL_MARGIN_M: f32 = 0.8;
const SAVE_GOAL_LINE_OFFSET_M: f32 = 0.5;
/// Мяч ближе этого расстояния к боковой линии или линии ворот считается у границы, м.
const STUCK_EDGE_M: f32 = 3.0;
/// Высота стенки, поверх которой идёт удар со штрафного, м (модельная константа).
const FK_WALL_TOP_M: f32 = 2.0;
/// Игрок может зайти за боковую линию или линию ворот не дальше этого запаса, м.
const OUT_MARGIN_M: f32 = 0.5;
/// Точек прогноза траектории мяча для перехвата и погони.
const PREDICT_POINTS: usize = 16;
/// Длина прогноза, м.
const PREDICT_LENGTH_M: f32 = 45.0;
/// Мяч считается медленным и ничьим-стоящим ниже этой скорости, м/с.
const SLOW_BALL_MS: f32 = 0.6;
/// Первый пас с аута: только в ноги, в пространство или длинный бросок.
const THROW_IN_MASK: u16 =
    (1 << Kind::PassFeet as u8) | (1 << Kind::PassSpace as u8) | (1 << Kind::Long as u8);
/// Короткий ввод вратаря: в ноги или в пространство.
const KEEPER_SHORT_MASK: u16 = (1 << Kind::PassFeet as u8) | (1 << Kind::PassSpace as u8);
/// Длинный ввод вратаря: верхом или вынос.
const KEEPER_LONG_MASK: u16 = (1 << Kind::Long as u8) | (1 << Kind::Clearance as u8);
/// Первый розыгрыш штрафного: пас в ноги, в пространство или верховая подача.
const FREE_KICK_MASK: u16 =
    (1 << Kind::PassFeet as u8) | (1 << Kind::PassSpace as u8) | (1 << Kind::Long as u8);
/// Прямой штрафной в пределах дальности удара: добавляется удар.
const FREE_KICK_SHOT_MASK: u16 = FREE_KICK_MASK | (1 << Kind::Shot as u8);
/// Первый розыгрыш пенальти: только удар.
const PENALTY_SHOT_MASK: u16 = 1 << Kind::Shot as u8;
/// Длина журнала замен команды (`MatchStats.sub_log`).
const SUB_LOG_LEN: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BallState {
    /// Мяч у ног игрока.
    Carried { team: u8, slot: u8 },
    /// Мяч летит после паса: пасующий (общий индекс) и получатель, если он задан.
    Flight {
        team: u8,
        kicker: u8,
        receiver: Option<u8>,
    },
    /// Ничей мяч.
    Loose { last_team: u8 },
    /// Мяч вне игры, ждёт розыгрыша: команда, точка, исполнитель, оставшиеся тики.
    Dead { team: u8, taker: u8, ticks: u32 },
}

/// Отложенный фол: судья ждёт развития преимущества.
#[derive(Clone, Copy, Debug)]
struct PendingFoul {
    /// Команда-нарушитель.
    team: u8,
    slot: u8,
    spot: Vec2,
    card: Option<CardKind>,
    until_tick: u32,
}

/// Бросок вратаря на пенальти: мировой индекс, цель у линии ворот и тик старта.
#[derive(Clone, Copy, Debug)]
struct PenaltyDive {
    gk: usize,
    target: Vec2,
    start_tick: u32,
}

#[derive(Clone, Copy, Debug)]
struct CompletedPass {
    team: u8,
    from: u8,
    to: u8,
    tick: u32,
    /// Цель принятого паса в координатах команды.
    target: Vec2,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct MatchStats {
    pub passes: [u32; 2],
    pub passes_ok: [u32; 2],
    pub interceptions: [u32; 2],
    pub tackles_won: [u32; 2],
    pub tackles_failed: [u32; 2],
    /// Новые владения (получение мяча после ничьего, перехвата или отбора).
    pub possessions: [u32; 2],
    /// Комбинации (`REQ-M5-002`): пас-в-пас (цепочки), стенки (give and go), цепочки с
    /// выигрышем вперёд не меньше `combo.min_gain_m`.
    pub chains: [u32; 2],
    pub walls: [u32; 2],
    pub forward_chains: [u32; 2],
    pub out_of_play: u32,
    pub goals: [u32; 2],
    /// Добавленное время таймов, с (`REQ-M6-002`); фиксируется на конце тайма.
    pub added_time_s: [u32; 2],
    /// Смены командного намерения (`REQ-M5-004`) по командам.
    pub intent_changes: [u32; 2],
    /// Принятые решения по видам `decision::Kind` (по порядку объявления).
    pub decisions: [u32; 8],
    /// Передачи по видам: попыток, принятых партнёром, сумма оценённых вероятностей успеха.
    pub pass_attempts: [u32; 7],
    pub pass_completed: [u32; 7],
    pub pass_expected: [f32; 7],
    /// Причины неудачи паса по видам: перехват соперником, плохой приём партнёром, плохой
    /// приём соперником, мяч вне игры.
    pub pass_fail: [[u32; 4]; 7],
    /// Удары, удары в створ (гол или сейв), сейвы вратаря, блоки полевыми игроками и сумма xG.
    pub shots: [u32; 2],
    pub shots_on_target: [u32; 2],
    pub saves: [u32; 2],
    pub blocks: [u32; 2],
    pub xg: [f32; 2],
    /// Детекторы патологий (`docs/07-validation.md` §9): самая длинная цепочка передач между
    /// одной парой туда-обратно и самое долгое время мяча у границы поля, с.
    /// Калибровка оценок паса: по десятой доле ожидаемой вероятности попыток и принятых.
    pub pass_calibration: [[u32; 2]; 10],
    pub max_pingpong: u32,
    pub max_stuck_s: f32,
    /// Рывки без мяча (`REQ-M5-003`): начатые по командам и видам [за спину, наложение,
    /// открывание] и принятые бегунком мячи.
    pub runs_started: [[u32; 3]; 2],
    pub runs_received: [u32; 2],
    /// Офсайды, совершённые командами (`REQ-M6-004`).
    pub offsides: [u32; 2],
    /// Зафиксированные фолы (`REQ-M6-005`): совершены командой; невызванные не считаются.
    pub fouls: [u32; 2],
    pub yellows: [u32; 2],
    /// Удаления: вторая жёлтая и прямая красная.
    pub reds: [u32; 2],
    /// Сыгранные преимущества (фол не останавливал игру), по командам, которым он выгоден.
    pub advantages: [u32; 2],
    /// Розыгрыши с остановки по видам (`setpieces::restart_index`) и командам.
    pub restarts: [[u32; 2]; 6],
    /// Первый пас после розыгрыша дошёл до партнёра: по видам и командам.
    pub restart_first_pass_ok: [[u32; 2]; 6],
    /// Удары от ворот: короткие (в ноги/в пространство) и длинные (верх/вынос).
    pub goal_kicks_short: [u32; 2],
    pub goal_kicks_long: [u32; 2],
    /// Угловые (`REQ-M6-006`): поданные командой и по зонам.
    pub corners: [u32; 2],
    pub corner_deliveries: [[u32; 5]; 2],
    /// Верховая борьба: единоборства, выигранные командой; удары головой; голы с угловых.
    pub aerial_duels: [u32; 2],
    pub header_shots: [u32; 2],
    pub goals_from_corners: [u32; 2],
    /// Штрафные (`REQ-M6-006`): прямые и непрямые по командам.
    pub free_kicks: [[u32; 2]; 2],
    /// Удары с прямых штрафных по командам.
    pub fk_shots: [u32; 2],
    /// Голы после прямых штрафных.
    pub fk_goals: [u32; 2],
    /// Удары со штрафных, заблокированные игроком стенки (в пользу обороняющейся команды).
    pub wall_blocks: [u32; 2],
    /// Пенальти (`REQ-M6-006`): назначенные команде, забитые, сейвы вратаря обороняющейся
    /// команды и удары мимо (в том числе в штангу).
    pub penalties: [u32; 2],
    pub penalty_goals: [u32; 2],
    pub penalty_saved: [u32; 2],
    pub penalty_missed: [u32; 2],
    /// Вратарь (`REQ-M6-007`): выходы, выигранные выходы (мяч или срыв удара), ловли,
    /// отбивы кулаком и ввод мяча (руки / низом / дальний).
    pub keeper_rushes: [u32; 2],
    pub keeper_rush_wins: [u32; 2],
    pub keeper_claims: [u32; 2],
    pub keeper_punches: [u32; 2],
    pub keeper_throws: [u32; 2],
    pub keeper_short: [u32; 2],
    pub keeper_long: [u32; 2],
    /// Тренер (`REQ-M6-008`): замены, журнал (минута, слот, запасной), сдвиги стиля и
    /// анализ перерыва.
    pub subs: [u8; 2],
    pub sub_log: [[(u16, u8, u8); SUB_LOG_LEN]; 2],
    pub style_shifts: [u32; 2],
    pub halftime_applied: [bool; 2],
    /// Удары по флангам в координатах атакующей команды: вход в анализ перерыва.
    pub shots_left: [u32; 2],
    pub shots_right: [u32; 2],
}

/// Активный выход вратаря: до какого тика и в какую точку.
#[derive(Clone, Copy, Debug)]
struct KeeperRushState {
    until_tick: u32,
    target: Vec2,
}

/// Активный один-на-один: до какого тика и скорость сближения.
#[derive(Clone, Copy, Debug)]
struct KeeperOneOnOne {
    until_tick: u32,
    closing_speed: f32,
    target: Vec2,
}

/// Общий контекст пересмотра вратарского решения на тике.
#[derive(Clone, Copy)]
struct KeeperView {
    eval: bool,
    flying: bool,
    airborne: bool,
    m: usize,
    point: Vec2,
    half: f32,
}

/// Удар в полёте: бьющая команда и оценённая вероятность гола.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShotInfo {
    pub team: u8,
    /// Слот бьющего в команде.
    pub slot: u8,
    pub xg: f32,
    /// Удар со штрафного (`REQ-M6-006`).
    pub free_kick: bool,
    /// Удар с пенальти.
    pub penalty: bool,
    /// Маска слотов обороняющейся команды в стенке.
    pub wall_mask: u16,
}

pub struct LiveMatch<S: FrameSink> {
    pub world: World,
    pub state: BallState,
    /// Удар в полёте, пока мяч не остановил вратарь, игрок или он не покинул поле.
    pub shot: Option<ShotInfo>,
    pub stats: MatchStats,
    /// Телеметрия распределений и физики (`REQ-M7-001`), фиксированное, без аллокаций.
    pub telemetry: Telemetry,
    /// Последнее решение владельца мяча (для отладки и тестов).
    pub last_decision: Option<Decision>,
    /// Тик и команда последнего решения (для отладочного блока визуализатора).
    pub decision_tick: u32,
    pub decision_team: u8,
    /// Включает журнал перехватов (аллоцирует; только для отладки): вид паса, расстояние от
    /// точки удара, время полёта и высота мяча в момент перехвата.
    pub trace_interceptions: bool,
    /// Журнал событий матча для отладки (аллоцирует): время, текст.
    pub trace_events: bool,
    pub event_log: Vec<(f32, String)>,
    /// Считать сетку контроля пространства (нужна визуализатору; решения считают контроль
    /// в нужных точках сами), раз в 0,5 с.
    pub control_grid_enabled: bool,
    pub interception_log: Vec<(u8, f32, f32, f32)>,
    kick_pos: Vec2,
    kick_tick: u32,
    play: TeamPlay,
    xt: Xt,
    ctrl: ControlGrid,
    ball_model: BallModel,
    env: BallEnv,
    context: MatchContext,
    ctx_cfg: ContextConfig,
    /// Штраф вероятности приёма от качества поля.
    pitch_noise: f32,
    phys: PhysicsConfig,
    dec: DecisionConfig,
    dyn_cfg: DynamicsConfig,
    match_cfg: MatchConfig,
    clock: MatchClock,
    dynamics: Dynamics,
    rng: MatchRng,
    sink: S,
    dt: f32,
    hz: u32,
    lockout: [u32; PLAYERS],
    stumble: [u32; PLAYERS],
    duel_cd: [u32; PLAYERS],
    next_decision: u32,
    /// Командные намерения и тики следующего пересчёта.
    intents: [TeamIntent; 2],
    next_intent: [u32; 2],
    /// Активные и недавние рывки без мяча.
    runs: [TeamRuns; 2],
    /// Тик, с которого команде можно начинать новую порцию рывков.
    next_runs: [u32; 2],
    /// Тик получения мяча текущим владельцем.
    carry_since: u32,
    /// Вид последнего паса (для учёта завершённых передач по видам).
    pass_kind: u8,
    /// Корзина калибровки текущего паса.
    pass_bucket: u8,
    /// Последний принятый пас для статистики комбинаций.
    last_completed: Option<CompletedPass>,
    /// Цель текущего паса в координатах команды.
    pass_target: Vec2,
    /// Текущая цепочка передач одной пары: пара (кто, кому) и длина.
    pingpong: (u8, u8, u32),
    stuck_ticks: u32,
    commit: Commit,
    dribble_target: Vec2,
    last_touch_team: usize,
    prev_ball: Vec3,
    /// Точка, куда погашен последний вынос `Dead` (для розыгрыша).
    dead_point: Vec2,
    /// Правила офсайда из `rules.json`.
    offside_cfg: OffsideConfig,
    /// Вид текущего розыгрыша с остановки.
    restart_kind: RestartKind,
    /// Ограничение первого решения после аута или удара от ворот.
    restart_restrict: Option<(u8, RestartKind)>,
    /// Первый пас после розыгрыша ещё не дошёл до адресата.
    restart_pass_live: Option<(u8, usize)>,
    /// Битовая маска слотов партнёров в офсайде на момент текущего паса.
    offside_mask: u16,
    /// Позиции (мир) помеченных на момент паса.
    offside_pos: [Vec2; SLOTS],
    /// Команда, чьи партнёры помечены, и линия в её координатах.
    offside_team: u8,
    offside_line: f32,
    /// Первый пас после розыгрыша с остановки офсайдом не бывает.
    offside_exempt: bool,
    /// Последний зафиксированный офсайд (для тестов и отладки).
    pub last_offside: Option<OffsideEvent>,
    /// Последний фол и карточка (для тестов и отладки).
    pub last_foul: Option<FoulEvent>,
    pub last_card: Option<CardEvent>,
    referee_cfg: RefereeConfig,
    setpieces_cfg: SetPiecesConfig,
    aerial_cfg: AerialConfig,
    keeper_cfg: KeeperConfig,
    /// Активные выходы и один-на-один по защищающимся командам.
    keeper_rush: [Option<KeeperRushState>; 2],
    keeper_cross: [Option<KeeperRushState>; 2],
    keeper_one_on_one: [Option<KeeperOneOnOne>; 2],
    /// До какого тика вратарь держит мяч перед вводом и выбранный им ввод.
    keeper_hold_until: u32,
    keeper_action: Option<distribution::Action>,
    /// Угловой подан не был: исполнитель вот-вот сделает подачу.
    corner_pending: bool,
    /// Тик и команда последнего углового: гол в окне считается с углового.
    last_corner: Option<(u32, usize)>,
    /// Маска стенки текущего/последнего штрафного.
    fk_wall_mask: u16,
    /// Бросок вратаря на пенальти: цель и тик начала после задержки реакции.
    penalty_dive: Option<PenaltyDive>,
    /// Удар с пенальти ещё не завершился голом, сейвом или промахом.
    penalty_shot_live: bool,
    /// Удалённые игроки: не касаются мяча, стоят за полем и не получают обязанностей.
    sent_off: [bool; PLAYERS],
    /// Жёлтые карточки игрока в матче (вторая — красная).
    yellows: [u8; PLAYERS],
    pending_foul: Option<PendingFoul>,
    /// Тренер (`REQ-M6-008`): режим, коэффициенты, базовый стиль и его сдвиги.
    coach_mode: CoachMode,
    coach_cfg: CoachConfig,
    coach_base: [Style; 2],
    coach_half_delta: [StyleDelta; 2],
    coach_next_eval: u32,
    coach_windows: [u8; 2],
    coach_last_sub: [Option<f32>; 2],
    coach_bench_used: [[bool; MAX_BENCH]; 2],
}

#[inline]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + libm::expf(-x))
}

mod clock_flow;
mod coach_flow;
mod contact;
mod debug;
mod decision_flow;
mod duels;
mod helpers;
mod keeper_flow;
mod movement;
mod referee_flow;
mod restarts;
mod setpiece_flow;
mod shots;
mod step;

impl<S: FrameSink> LiveMatch<S> {
    /// Матч с нейтральным контекстом из `config/context.json`.
    pub fn new(seed: u64, cfg: &Config, teams: [TeamSetup; 2], sink: S) -> Self {
        Self::with_context(seed, cfg, teams, cfg.context.default, sink)
    }

    /// Матч с заданным контекстом: погода, поле, трибуны, ставки и судья.
    pub fn with_context(
        seed: u64,
        cfg: &Config,
        teams: [TeamSetup; 2],
        ctx: MatchContext,
        sink: S,
    ) -> Self {
        let mut play = TeamPlay::new(cfg, teams);
        play.offside_clamp = true;
        let hz = cfg.physics.time.tick_hz;
        let half_ticks = cfg
            .physics
            .time
            .half_minutes
            .saturating_mul(60)
            .saturating_mul(hz);
        let mut rng = MatchRng::new(seed);
        let dynamics = Dynamics::with_context(
            &play.teams,
            &cfg.dynamics,
            &ctx,
            &cfg.context,
            rng.get(Stream::Init),
            cfg.physics.time.tick_hz,
        );
        let mut m = LiveMatch {
            world: World::new(play.bodies()),
            state: BallState::Dead {
                team: 0,
                taker: 0,
                ticks: 0,
            },
            shot: None,
            stats: MatchStats::default(),
            telemetry: Telemetry::new(),
            last_decision: None,
            decision_tick: 0,
            decision_team: 0,
            trace_interceptions: false,
            trace_events: false,
            event_log: Vec::new(),
            control_grid_enabled: false,
            interception_log: Vec::new(),
            kick_pos: Vec2::ZERO,
            kick_tick: 0,
            xt: Xt::new(
                cfg.xt.clone(),
                cfg.physics.pitch.length_m,
                cfg.physics.pitch.width_m,
            ),
            ctrl: ControlGrid::new(cfg.physics.pitch.length_m, cfg.physics.pitch.width_m),
            ball_model: BallModel::new(&cfg.physics),
            env: BallEnv {
                wind: ctx.wind(),
                rain: ctx.rain,
                pitch_bounce: ctx.pitch_quality,
            },
            context: ctx,
            ctx_cfg: cfg.context.clone(),
            pitch_noise: ctx.reception_penalty(&cfg.context),
            phys: cfg.physics.clone(),
            dec: cfg.decision.clone(),
            dyn_cfg: cfg.dynamics.clone(),
            match_cfg: cfg.match_rules.clone(),
            clock: MatchClock::new(half_ticks),
            dynamics,
            rng,
            sink,
            dt: cfg.physics.dt(),
            hz,
            lockout: [0; PLAYERS],
            stumble: [0; PLAYERS],
            duel_cd: [0; PLAYERS],
            next_decision: 0,
            intents: [TeamIntent::INITIAL; 2],
            next_intent: [0; 2],
            runs: [TeamRuns::default(), TeamRuns::default()],
            next_runs: [0; 2],
            carry_since: 0,
            pass_kind: 0,
            pass_bucket: 0,
            last_completed: None,
            pass_target: Vec2::ZERO,
            pingpong: (255, 255, 0),
            stuck_ticks: 0,
            commit: Commit::default(),
            dribble_target: Vec2::ZERO,
            last_touch_team: 0,
            prev_ball: Vec3::ZERO,
            dead_point: Vec2::ZERO,
            offside_cfg: cfg.rules.offside.clone(),
            restart_kind: RestartKind::Kickoff,
            offside_mask: 0,
            offside_pos: [Vec2::ZERO; SLOTS],
            offside_team: 0,
            offside_line: 0.0,
            offside_exempt: false,
            last_offside: None,
            last_foul: None,
            last_card: None,
            referee_cfg: cfg.referee.clone(),
            setpieces_cfg: cfg.setpieces.clone(),
            aerial_cfg: cfg.aerial.clone(),
            keeper_cfg: cfg.keeper.clone(),
            keeper_rush: [None; 2],
            keeper_cross: [None; 2],
            keeper_one_on_one: [None; 2],
            keeper_hold_until: 0,
            keeper_action: None,
            corner_pending: false,
            last_corner: None,
            fk_wall_mask: 0,
            penalty_dive: None,
            penalty_shot_live: false,
            restart_restrict: None,
            restart_pass_live: None,
            sent_off: [false; PLAYERS],
            yellows: [0; PLAYERS],
            pending_foul: None,
            coach_mode: CoachMode::Off,
            coach_cfg: cfg.coach.clone(),
            coach_base: [play.teams[0].style.clone(), play.teams[1].style.clone()],
            coach_half_delta: [StyleDelta::default(); 2],
            coach_next_eval: 0,
            coach_windows: [0; 2],
            coach_last_sub: [None; 2],
            coach_bench_used: [[false; MAX_BENCH]; 2],
            play,
        };
        m.dynamics
            .refresh_due(0, &mut m.play.teams, &mut m.world.body, &m.dyn_cfg);
        m.kickoff(0, true);
        m.sync_ball_flags();
        let t = m.world.tick;
        m.sink.frame(t, &m.world);
        m
    }

    pub fn run(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.step();
        }
    }

    /// Тестовая ручка (`REQ-M6-007`): прострел за спину обороне — нападающий `slot` команды
    /// `attacking` у штрафной, мяч катится к воротам, вратарь на биссектрисе.
    #[doc(hidden)]
    pub fn debug_place_through_ball(
        &mut self,
        attacking: usize,
        slot: usize,
        attacker_pos: Vec2,
        ball_pos: Vec2,
        ball_vel: Vec2,
    ) {
        let attacking = attacking.min(1);
        let defending = 1 - attacking;
        let slot = slot.min(SLOTS - 1);
        self.debug_keeper_anchor(defending, ball_pos);
        let n = attacking * SLOTS + slot;
        self.world.players.pos_x[n] = attacker_pos.x;
        self.world.players.pos_y[n] = attacker_pos.y;
        self.world.players.vel_x[n] = 0.0;
        self.world.players.vel_y[n] = 0.0;
        self.world.ball_pos = Vec3::new(ball_pos.x, ball_pos.y, self.phys.ball.radius_m);
        self.world.ball_vel = Vec3::new(ball_vel.x, ball_vel.y, 0.0);
        self.prev_ball = self.world.ball_pos;
        self.shot = None;
        self.keeper_rush = [None; 2];
        self.keeper_cross = [None; 2];
        self.keeper_one_on_one = [None; 2];
        self.state = BallState::Loose {
            last_team: attacking as u8,
        };
    }

    fn debug_keeper_anchor(&mut self, defending: usize, ball_pos: Vec2) {
        let half = self.phys.pitch.length_m * 0.5;
        let point = world_to_team(defending, ball_pos, half);
        let gk = defending * SLOTS;
        let team = &self.play.teams[defending];
        let anchor = keeper::position::anchor(
            point,
            self.phys.goal.width_m,
            team.style.line_height,
            team.skills[0].gk_positioning,
            &self.keeper_cfg.position,
        );
        let gk_pos = team_to_world(defending, anchor, half);
        self.world.players.pos_x[gk] = gk_pos.x;
        self.world.players.pos_y[gk] = gk_pos.y;
        self.world.players.vel_x[gk] = 0.0;
        self.world.players.vel_y[gk] = 0.0;
    }

    pub fn sink_mut(&mut self) -> &mut S {
        &mut self.sink
    }

    pub fn team(&self, k: usize) -> &TeamSetup {
        &self.play.teams[k]
    }

    /// Неразрешённое ограничение первого решения после аута или удара от ворот.
    pub fn restart_restriction(&self) -> Option<(u8, RestartKind)> {
        self.restart_restrict
    }

    /// Текущее командное намерение (`REQ-M5-004`).
    pub fn intent(&self, team: usize) -> &TeamIntent {
        &self.intents[team]
    }

    /// Активные рывки команды (`REQ-M5-003`).
    pub fn runs(&self, team: usize) -> &TeamRuns {
        &self.runs[team]
    }

    pub fn control_grid(&self) -> &ControlGrid {
        &self.ctrl
    }

    /// Телеметрия распределений и физики (`REQ-M7-001`).
    pub fn telemetry(&self) -> &Telemetry {
        &self.telemetry
    }

    pub fn pressers(&self, team: usize) -> usize {
        self.play.pressers(team)
    }

    /// Вид текущего розыгрыша с остановки.
    pub fn restart_kind(&self) -> RestartKind {
        self.restart_kind
    }

    /// Контекст матча.
    pub fn context(&self) -> &MatchContext {
        &self.context
    }

    /// Коэффициенты влияния контекста.
    pub fn context_config(&self) -> &ContextConfig {
        &self.ctx_cfg
    }

    /// Текущая динамика матча (для CLI и отладки).
    pub fn dynamics(&self) -> &Dynamics {
        &self.dynamics
    }

    // ---------- часы матча ----------

    /// Часы матча.
    pub fn clock(&self) -> &MatchClock {
        &self.clock
    }

    /// Текущая фаза матча.
    pub fn phase(&self) -> Phase {
        self.clock.phase
    }

    /// Матч сыгран до конца: `step` больше ничего не делает.
    pub fn is_finished(&self) -> bool {
        matches!(self.clock.phase, Phase::Finished)
    }

    /// Сыграть полный матч: таймы, перерыв и добавленное время.
    pub fn run_full(&mut self) {
        let cap_min = self
            .phys
            .time
            .half_minutes
            .saturating_mul(2)
            .saturating_add(self.match_cfg.added_max_minutes.saturating_mul(2))
            .saturating_add(1);
        let cap = cap_min
            .saturating_mul(60)
            .saturating_mul(self.hz)
            .saturating_add(
                self.secs_to_ticks(self.match_cfg.hard_stop_s)
                    .saturating_mul(3),
            );
        let mut guard = 0;
        while !self.is_finished() && guard < cap {
            self.step();
            guard += 1;
        }
        if !self.is_finished() {
            self.clock.phase = Phase::Finished;
        }
        self.finalize_telemetry();
    }

    // ---------- хэш ----------

    /// FNV-1a по битам состояния игроков, мяча, владения и счёта.
    pub fn state_hash(&self) -> u64 {
        let mut h: u64 = 0xCBF2_9CE4_8422_2325;
        let mut mix = |x: f32| {
            for b in x.to_bits().to_le_bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x0000_0100_0000_01B3);
            }
        };
        let p = &self.world.players;
        for i in 0..PLAYERS {
            for v in [
                p.pos_x[i],
                p.pos_y[i],
                p.vel_x[i],
                p.vel_y[i],
                p.facing[i],
                p.anchor_x[i],
                p.anchor_y[i],
                f32::from(p.duty[i]),
            ] {
                mix(v);
            }
        }
        let w = &self.world;
        for v in [w.ball_pos, w.ball_vel] {
            mix(v.x);
            mix(v.y);
            mix(v.z);
        }
        let code = match self.state {
            BallState::Carried { team, slot } => 1.0 + team as f32 * 100.0 + slot as f32,
            BallState::Flight { team, kicker, .. } => 2000.0 + team as f32 * 100.0 + kicker as f32,
            BallState::Loose { last_team } => 3000.0 + last_team as f32,
            BallState::Dead { team, ticks, .. } => 4000.0 + team as f32 * 100.0 + ticks as f32,
        };
        mix(code);
        for g in self.stats.goals {
            mix(g as f32);
        }
        h
    }

    /// Хэш результата полного матча: состояние, счёт, карточки и замены. Общий для CLI и WASM.
    pub fn result_hash(&self) -> u64 {
        let mut h = self.state_hash();
        let mut mix = |x: u32| {
            for b in x.to_le_bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x0000_0100_0000_01B3);
            }
        };
        for v in self.stats.goals {
            mix(v);
        }
        for v in self.stats.yellows {
            mix(v);
        }
        for v in self.stats.reds {
            mix(v);
        }
        for v in self.stats.subs {
            mix(u32::from(v));
        }
        h
    }
}
/// Режим исполнения паса: вид розыгрыша с остановки и подмена навыка (подача по `cross`).
#[derive(Clone, Copy, Default)]
struct PassMode {
    restart: Option<RestartKind>,
    skill: Option<f32>,
    /// Ввод вратаря: бросок/короткий/длинный (`REQ-M6-007`).
    keeper_action: Option<distribution::Action>,
}

/// Снимок положений в системе команды для исполнения паса после решения.
struct CtxSnapshot {
    mates_pos: [Vec2; SLOTS],
    mates_vel: [Vec2; SLOTS],
    opp_pos: [Vec2; SLOTS],
    opp_vel: [Vec2; SLOTS],
}

fn ctx_snapshot(
    a: &[Vec2; SLOTS],
    b: &[Vec2; SLOTS],
    c: &[Vec2; SLOTS],
    d: &[Vec2; SLOTS],
) -> CtxSnapshot {
    CtxSnapshot {
        mates_pos: *a,
        mates_vel: *b,
        opp_pos: *c,
        opp_vel: *d,
    }
}

fn decision_dist_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

fn decision_angle_sigma(ctx: &Ctx, skill: f32, pressure: f32) -> f32 {
    decision::angle_sigma(ctx, skill, pressure)
}

fn decision_speed_sigma(ctx: &Ctx, skill: f32, pressure: f32) -> f32 {
    decision::speed_sigma(ctx, skill, pressure)
}

/// Прогон матча без визуализатора: команды из одинаковых игроков. Возвращает хэш состояния.
pub fn run_match(
    seed: u64,
    ticks: u32,
    cfg: &Config,
    styles: [&str; 2],
    formations: [&str; 2],
) -> Result<u64, String> {
    let mut teams = Vec::with_capacity(2);
    for k in 0..2 {
        let style = cfg.styles.get(styles[k]).ok_or("стиль не найден")?;
        teams.push(TeamSetup::uniform(
            cfg,
            formations[k],
            style,
            cfg.sandbox.uniform_attr,
        )?);
    }
    let [a, b]: [TeamSetup; 2] = teams.try_into().map_err(|_| "две команды")?;
    let mut m = LiveMatch::new(seed, cfg, [a, b], crate::sink::NoopSink);
    m.run(ticks);
    Ok(m.state_hash())
}

/// Запасных в полном матче для сверки native/WASM: синтетическая скамейка одинаковых команд.
const FULL_MATCH_BENCH: usize = 7;

/// Полный матч (таймы, перерыв, добавленное время) с контекстом и тренером.
/// Возвращает `result_hash`; одинаков на нативной сборке и в WASM.
pub fn run_full_match(
    seed: u64,
    cfg: &Config,
    styles: [&str; 2],
    formations: [&str; 2],
    ctx: MatchContext,
    coach: bool,
) -> Result<u64, String> {
    let mut teams = Vec::with_capacity(2);
    for k in 0..2 {
        let style = cfg.styles.get(styles[k]).ok_or("стиль не найден")?;
        teams.push(TeamSetup::uniform_with_bench(
            cfg,
            formations[k],
            style,
            cfg.sandbox.uniform_attr,
            FULL_MATCH_BENCH,
        )?);
    }
    let [a, b]: [TeamSetup; 2] = teams.try_into().map_err(|_| "две команды")?;
    let mut m = LiveMatch::with_context(seed, cfg, [a, b], ctx, crate::sink::NoopSink);
    if coach {
        m.set_coach(CoachMode::On);
    }
    m.run_full();
    Ok(m.result_hash())
}
