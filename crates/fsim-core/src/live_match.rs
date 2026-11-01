//! Матч: мяч по физике, владение, решения владельца, пасы с перехватом, приём, ведение,
//! отбор, потеря мяча и выход за линии (`docs/09-milestones.md`, M4). Без ударов и вратарских
//! сейвов (M4b), стандартов, судьи и усталости (M6).

use crate::aerial::{self, Contender, MAX_CONTENDERS};
use crate::arrival::time_to_reach;
use crate::clock::{MatchClock, Phase};
use crate::config::{
    AerialConfig, Config, ContextConfig, DecisionConfig, DynamicsConfig, KeeperConfig, MatchConfig,
    OffsideConfig, PhysicsConfig, RefereeConfig, SetPiecesConfig,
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
}

#[inline]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + libm::expf(-x))
}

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
            play,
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
        };
        m.dynamics
            .refresh_due(0, &mut m.play.teams, &mut m.world.body, &m.dyn_cfg);
        m.kickoff(0, true);
        m.sync_ball_flags();
        let t = m.world.tick;
        m.sink.frame(t, &m.world);
        m
    }

    fn secs_to_ticks(&self, s: f32) -> u32 {
        (s * self.hz as f32).ceil() as u32
    }

    // ---------- розыгрыш с центра ----------

    /// Расстановка по схемам и мяч в центре; право розыгрыша у команды `team`.
    fn kickoff(&mut self, team: usize, first: bool) {
        self.shot = None;
        self.penalty_dive = None;
        self.restart_kind = RestartKind::Kickoff;
        self.restart_restrict = None;
        self.restart_pass_live = None;
        self.fk_wall_mask = 0;
        self.offside_mask = 0;
        self.offside_exempt = false;
        // Гол или перерыв закрывают окно преимущества.
        self.pending_foul = None;
        let rng = self.rng.get(Stream::Dynamics);
        self.play.update_phase(&mut self.world, team, rng, true);
        self.play.update_anchors(&mut self.world);
        let p = &mut self.world.players;
        for n in 0..PLAYERS {
            p.pos_x[n] = p.anchor_x[n];
            p.pos_y[n] = p.anchor_y[n];
            p.target_x[n] = p.anchor_x[n];
            p.target_y[n] = p.anchor_y[n];
            p.vel_x[n] = 0.0;
            p.vel_y[n] = 0.0;
            p.facing[n] = if n < SLOTS {
                0.0
            } else {
                core::f32::consts::PI
            };
        }
        self.lockout = [0; PLAYERS];
        self.stumble = [0; PLAYERS];
        self.duel_cd = [0; PLAYERS];
        self.world.ball_pos = Vec3::new(0.0, 0.0, self.phys.ball.radius_m);
        self.world.ball_vel = Vec3::ZERO;
        self.prev_ball = self.world.ball_pos;
        self.dead_point = Vec2::ZERO;
        self.last_touch_team = team;
        self.last_completed = None;
        // Розыгрыш с центра: ближайший к мячу полевой игрок команды.
        let taker = self.nearest_outfield(team, Vec2::ZERO);
        let wait = if first {
            0.5
        } else {
            self.dec.restart.goal_dead_s
        };
        self.state = BallState::Dead {
            team: team as u8,
            taker: taker as u8,
            ticks: self.secs_to_ticks(wait),
        };
        self.park_sent_off();
        self.play.update_team_state(&mut self.world);
    }

    fn nearest_outfield(&self, team: usize, p: Vec2) -> usize {
        let pl = &self.world.players;
        (1..SLOTS)
            .map(|i| team * SLOTS + i)
            .filter(|&n| !self.sent_off[n])
            .min_by(|&a, &b| {
                let (da, db) = (
                    Vec2::new(pl.pos_x[a], pl.pos_y[a]).distance_squared(p),
                    Vec2::new(pl.pos_x[b], pl.pos_y[b]).distance_squared(p),
                );
                da.partial_cmp(&db).unwrap()
            })
            // Вратаря не удаляют: хотя бы один полевой игрок остаётся.
            .unwrap_or(team * SLOTS + 1)
    }

    // ---------- вспомогательное ----------

    fn pos(&self, n: usize) -> Vec2 {
        Vec2::new(self.world.players.pos_x[n], self.world.players.pos_y[n])
    }

    fn vel(&self, n: usize) -> Vec2 {
        Vec2::new(self.world.players.vel_x[n], self.world.players.vel_y[n])
    }

    fn ball2(&self) -> Vec2 {
        Vec2::new(self.world.ball_pos.x, self.world.ball_pos.y)
    }

    /// Команда, которой принадлежит фаза атаки.
    fn possession_team(&self) -> usize {
        match self.state {
            BallState::Carried { team, .. }
            | BallState::Flight { team, .. }
            | BallState::Dead { team, .. } => team as usize,
            BallState::Loose { last_team } => last_team as usize,
        }
    }

    /// Давление соперников около игрока: сумма `1 − d/R`, нормированная.
    fn pressure_around(&self, team: usize, p: Vec2) -> f32 {
        let r = self.dec.pressure.radius_m;
        let sum: f32 = (0..SLOTS)
            .filter(|&i| !self.sent_off[(1 - team) * SLOTS + i])
            .map(|i| (1.0 - self.pos((1 - team) * SLOTS + i).distance(p) / r).max(0.0))
            .sum();
        (sum / 1.5).min(1.0)
    }

    fn acquire(&mut self, n: usize) {
        let team = n / SLOTS;
        let slot = n % SLOTS;
        self.offside_mask = 0;
        self.offside_exempt = false;
        self.state = BallState::Carried {
            team: team as u8,
            slot: slot as u8,
        };
        if self
            .last_completed
            .is_some_and(|cp| cp.team as usize != team)
        {
            self.last_completed = None;
        }
        if self.penalty_shot_live {
            self.end_penalty_miss();
        }
        self.shot = None;
        self.last_touch_team = team;
        let window = self.secs_to_ticks(self.dec.runs.recent_receive_s);
        if self.runs[team].received(slot as u8, self.world.tick, window) {
            self.stats.runs_received[team] += 1;
        }
        let awareness = self.play.teams[team].skills[slot].awareness;
        let react = lerp(self.dec.reaction.max_s, self.dec.reaction.min_s, awareness);
        self.next_decision = self.world.tick + self.secs_to_ticks(react);
        self.commit = Commit::default();
        self.carry_since = self.world.tick;
        self.dribble_target = self.pos(n);
        self.stats.possessions[team] += 1;
        if slot == 0 {
            self.stats.keeper_claims[team] += 1;
            if let Some(c) = self.keeper_cross[team] {
                if self.world.tick <= c.until_tick {
                    self.keeper_cross[team] = None;
                }
            }
            if let Some(r) = self.keeper_rush[team] {
                if self.world.tick <= r.until_tick {
                    self.stats.keeper_rush_wins[team] += 1;
                }
            }
            self.keeper_rush[team] = None;
            self.keeper_cross[team] = None;
            self.keeper_one_on_one[team] = None;
            let pressure = self.pressure_around(team, self.pos(n));
            self.keeper_hold_until = self.world.tick
                + distribution::hold_ticks(pressure, self.hz, &self.keeper_cfg.distribution);
        }
    }

    // ---------- шаг ----------

    /// Один физический тик.
    pub fn step(&mut self) {
        if self.is_finished() {
            return;
        }
        if matches!(self.state, BallState::Dead { .. }) {
            self.clock.accumulate(1);
        }
        self.prev_ball = self.world.ball_pos;
        if self.shot.is_none() {
            self.penalty_dive = None;
        }
        let paused = matches!(self.state, BallState::Dead { .. });
        self.dynamics
            .update(&self.world, paused, &self.dyn_cfg, self.dt);
        self.dynamics.decay(&self.dyn_cfg, self.dt);
        self.dynamics.refresh_due(
            self.world.tick,
            &mut self.play.teams,
            &mut self.world.body,
            &self.dyn_cfg,
        );
        match self.state {
            BallState::Carried { .. } | BallState::Dead { .. } => {}
            _ => {
                let w = &mut self.world;
                self.ball_model
                    .step(&mut w.ball_pos, &mut w.ball_vel, &self.env, self.dt);
            }
        }
        self.track_stuck();
        for v in self
            .lockout
            .iter_mut()
            .chain(self.stumble.iter_mut())
            .chain(self.duel_cd.iter_mut())
        {
            *v = v.saturating_sub(1);
        }

        if matches!(
            self.state,
            BallState::Flight { .. } | BallState::Loose { .. }
        ) {
            self.check_out_of_play();
        }
        if matches!(
            self.state,
            BallState::Flight { .. } | BallState::Loose { .. }
        ) {
            self.resolve_contact();
        }
        if matches!(self.state, BallState::Carried { .. }) {
            self.resolve_duels();
        }
        self.update_pending_foul();
        self.update_runs();
        self.update_intents();
        if matches!(self.state, BallState::Carried { .. }) {
            self.maybe_decide();
        }
        self.update_dead();

        let owner_team = self.possession_team();
        let rng = self.rng.get(Stream::Dynamics);
        self.play
            .update_phase(&mut self.world, owner_team, rng, false);
        self.play.update_anchors(&mut self.world);
        self.apply_restart_layout();
        let mut mods = MoveMods::default();
        match self.state {
            BallState::Carried { team, slot } => {
                self.play
                    .apply_defense(&mut self.world, team as usize, Some(slot as usize));
                self.steer_carrier(team as usize, slot as usize, &mut mods);
            }
            _ => {
                self.play.clear_duties(&mut self.world);
                self.assign_chasers(&mut mods);
            }
        }
        self.apply_runs(owner_team, &mut mods);
        self.keeper_reactions(&mut mods);
        self.apply_penalty_dive(&mut mods);
        for n in 0..PLAYERS {
            if self.stumble[n] > 0 {
                mods.cap_scale[n] *= 0.3;
                mods.urgent[n] = false;
            }
        }
        // Цели игроков не выходят за пределы поля дальше небольшого запаса (погоня за мячом
        // у линии).
        let (hl, hw) = (
            self.phys.pitch.length_m * 0.5,
            self.phys.pitch.width_m * 0.5,
        );
        let p = &mut self.world.players;
        for n in 0..PLAYERS {
            p.anchor_x[n] = p.anchor_x[n].clamp(-hl - OUT_MARGIN_M, hl + OUT_MARGIN_M);
            p.anchor_y[n] = p.anchor_y[n].clamp(-hw - OUT_MARGIN_M, hw + OUT_MARGIN_M);
        }
        let look = self.ball2();
        self.play.move_players(&mut self.world, look, &mods);
        self.park_sent_off();
        self.play.update_team_state(&mut self.world);

        // Мяч у ног следует за владельцем.
        if let BallState::Carried { team, slot } = self.state {
            self.place_carried_ball(team as usize * SLOTS + slot as usize);
        }
        if self.control_grid_enabled && self.world.tick.is_multiple_of(CONTROL_PERIOD_TICKS) {
            self.ctrl.update(
                &self.world.players,
                &self.world.body,
                CONTROL_REACT_S,
                CONTROL_SOFTNESS_S,
            );
        }
        self.world.tick += 1;
        self.sync_ball_flags();
        self.sink.frame(self.world.tick, &self.world);
        self.update_clock();
    }

    /// Состояние мяча для кадра визуализатора.
    fn sync_ball_flags(&mut self) {
        let (mode, actor) = match self.state {
            BallState::Carried { team, slot } => (1, team * SLOTS as u8 + slot),
            BallState::Flight { kicker, .. } => (2, kicker),
            BallState::Loose { .. } => (3, 255),
            BallState::Dead { taker, .. } => (4, taker),
        };
        self.world.ball_mode = mode;
        self.world.ball_actor = actor;
    }

    pub fn run(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.step();
        }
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

    /// Половина длины поля, м: перевод координат команды в мировые для отладки.
    pub fn half_len(&self) -> f32 {
        self.phys.pitch.length_m * 0.5
    }

    /// Рывки заканчиваются по времени, достижению цели или потере мяча командой.
    fn update_runs(&mut self) {
        let owner = self.possession_team();
        let half = self.phys.pitch.length_m * 0.5;
        let tick = self.world.tick;
        let reach = self.dec.runs.reach_m;
        for k in 0..2 {
            if owner != k {
                self.runs[k].clear();
                continue;
            }
            for i in 0..runs::MAX_RUNS {
                let Some(run) = self.runs[k].active[i] else {
                    continue;
                };
                let n = k * SLOTS + run.slot as usize;
                let p = world_to_team(k, self.pos(n), half);
                if p.distance(run.target) <= reach || tick >= run.end_tick {
                    self.runs[k].finish(i, tick);
                }
            }
        }
    }

    /// Цель рывка заменяет якорь бегущего и включает спринт. Рывок за спину не выходит за
    /// линию офсайда дальше `behind_overshoot_m` (настоящее правило — M6).
    fn apply_runs(&mut self, team: usize, mods: &mut MoveMods) {
        let half = self.phys.pitch.length_m * 0.5;
        let opp_line = world_to_team(
            team,
            Vec2::new(self.world.teams[1 - team].offside_x, 0.0),
            half,
        )
        .x;
        for run in self.runs[team].active.iter().flatten() {
            let mut target = run.target;
            if run.kind == crate::runs::RunKind::Behind {
                target.x = target.x.min(opp_line + self.dec.runs.behind_overshoot_m);
            }
            let n = team * SLOTS + run.slot as usize;
            let w = team_to_world(team, target, half);
            self.world.players.anchor_x[n] = w.x;
            self.world.players.anchor_y[n] = w.y;
            mods.urgent[n] = true;
        }
    }

    /// Пересчёт намерений команд, когда истёк `intent.period_s`; смена запускает решение
    /// владельца этой команды немедленно.
    fn update_intents(&mut self) {
        let half = self.phys.pitch.length_m * 0.5;
        for k in 0..2 {
            if self.world.tick < self.next_intent[k] {
                continue;
            }
            let ball = world_to_team(k, self.ball2(), half);
            let mut opp = [Vec2::ZERO; SLOTS];
            for (i, o) in opp.iter_mut().enumerate() {
                *o = world_to_team(k, self.pos((1 - k) * SLOTS + i), half);
            }
            let next = {
                let input = IntentInput {
                    cfg: &self.dec.intent,
                    xt: &self.xt,
                    style: &self.play.teams[k].style,
                    ball,
                    opp_pos: &opp,
                    length: self.phys.pitch.length_m,
                    width: self.phys.pitch.width_m,
                    score_diff: self.stats.goals[k] as f32 - self.stats.goals[1 - k] as f32,
                    minute: self.world.tick as f32 / self.hz as f32 / 60.0,
                    tick: self.world.tick,
                    hz: self.hz,
                };
                intent::update(&self.intents[k], &input)
            };
            self.next_intent[k] = self.world.tick + self.secs_to_ticks(self.dec.intent.period_s);
            if next.changed {
                self.stats.intent_changes[k] += 1;
                if matches!(self.state, BallState::Carried { team, .. } if team as usize == k) {
                    self.next_decision = self.world.tick;
                }
            }
            self.intents[k] = next;
        }
    }

    pub fn control_grid(&self) -> &ControlGrid {
        &self.ctrl
    }

    pub fn pressers(&self, team: usize) -> usize {
        self.play.pressers(team)
    }

    /// Мяч у ног: перед игроком по ходу движения (или по взгляду, если стоит).
    fn place_carried_ball(&mut self, n: usize) {
        let (v, f) = (self.vel(n), self.world.players.facing[n]);
        let dir = if v.length_squared() > 0.25 {
            v.normalize()
        } else {
            Vec2::new(libm::cosf(f), libm::sinf(f))
        };
        let p = self.pos(n) + dir * self.dec.control.carry_offset_m;
        self.world.ball_pos = Vec3::new(p.x, p.y, self.phys.ball.radius_m);
        self.world.ball_vel = Vec3::new(v.x, v.y, 0.0);
    }

    // ---------- выход за линии и гол ----------

    #[inline(never)]
    fn check_out_of_play(&mut self) {
        let (hl, hw) = (
            self.phys.pitch.length_m * 0.5,
            self.phys.pitch.width_m * 0.5,
        );
        let b = self.world.ball_pos;
        let r = self.phys.ball.radius_m;
        let touch = self.last_touch_team;
        if b.y.abs() > hw + r {
            // Аут: розыгрыш у боковой линии за соперника последнего касавшегося.
            let point = Vec2::new(b.x.clamp(-hl + 1.0, hl - 1.0), b.y.signum() * (hw - 0.4));
            self.start_dead(1 - touch, point, false, RestartKind::ThrowIn);
        } else if b.x.abs() > hl + r {
            let side = b.x.signum();
            let in_mouth =
                b.y.abs() < self.phys.goal.width_m * 0.5 && b.z < self.phys.goal.height_m;
            if in_mouth {
                // Гол в ворота `side`: забила команда, атакующая эти ворота.
                let scorer = if side > 0.0 { 0 } else { 1 };
                self.stats.goals[scorer] += 1;
                self.log(|| format!("ГОЛ команда {scorer}"));
                if self.shot.is_some_and(|sh| sh.team as usize == scorer) {
                    self.stats.shots_on_target[scorer] += 1;
                }
                if self.shot.is_some_and(|sh| sh.free_kick) {
                    self.stats.fk_goals[scorer] += 1;
                }
                if self.shot.is_some_and(|sh| sh.penalty) {
                    self.stats.penalty_goals[scorer] += 1;
                    self.penalty_shot_live = false;
                }
                let scorer_slot = self.shot.map(|sh| sh.slot as usize);
                let window = self.setpieces_cfg.corner.goal_window_s;
                if let Some((tick, team)) = self.last_corner {
                    if team == scorer && (self.world.tick - tick) as f32 / self.hz as f32 <= window
                    {
                        self.stats.goals_from_corners[scorer] += 1;
                    }
                }
                self.dynamics.on_goal(scorer, scorer_slot, &self.dyn_cfg);
                self.dynamics.on_conceded(1 - scorer, &self.dyn_cfg);
                self.refresh_team(0);
                self.refresh_team(1);
                self.shot = None;
                self.kickoff(1 - scorer, false);
                return;
            }
            // Мяч за линией ворот: атаковавшая команда коснулась последней — удар от ворот,
            // иначе угловой.
            let attacked_by = if side > 0.0 { 0 } else { 1 };
            if self.penalty_shot_live {
                self.end_penalty_miss();
            }
            if touch == attacked_by {
                self.start_dead(
                    1 - attacked_by,
                    Vec2::new(side * (hl - 5.5), 0.0),
                    true,
                    RestartKind::GoalKick,
                );
            } else {
                self.start_dead(
                    1 - touch,
                    Vec2::new(side * (hl - 0.4), b.y.signum() * (hw - 0.4)),
                    false,
                    RestartKind::Corner,
                );
            }
        }
    }

    /// Исполнитель углового: лучший `cross` среди партнёров не дальше `taker_search_m`.
    fn corner_taker(&self, team: usize, point: Vec2) -> usize {
        let cfg = &self.setpieces_cfg.corner;
        let mut best: Option<(f32, usize)> = None;
        for i in 1..SLOTS {
            let n = team * SLOTS + i;
            if self.sent_off[n] || self.pos(n).distance(point) > cfg.taker_search_m {
                continue;
            }
            let cross = self.play.teams[team].skills[i].cross;
            if best.is_none_or(|(b, _)| cross > b) {
                best = Some((cross, i));
            }
        }
        best.map_or_else(
            || self.nearest_outfield(team, point),
            |(_, i)| team * SLOTS + i,
        )
    }

    /// Исполнитель штрафного: лучший `free_kick` в радиусе, иначе ближайший полевой.
    fn free_kick_taker(&self, team: usize, point: Vec2) -> usize {
        let mut pos = [Vec2::ZERO; SLOTS];
        for (i, p) in pos.iter_mut().enumerate() {
            *p = self.pos(team * SLOTS + i);
        }
        let slot = setpieces::choose_taker(
            &self.play.teams[team],
            &pos,
            &self.sent_off,
            team * SLOTS,
            point,
            self.setpieces_cfg.free_kick.taker_search_m,
        );
        team * SLOTS + slot
    }

    /// Вид текущего розыгрыша с остановки.
    pub fn restart_kind(&self) -> RestartKind {
        self.restart_kind
    }

    fn start_dead(&mut self, team: usize, point: Vec2, goalkeeper_takes: bool, kind: RestartKind) {
        if self.penalty_shot_live {
            self.end_penalty_miss();
        }
        self.stats.out_of_play += 1;
        self.restart_kind = kind;
        self.fk_wall_mask = 0;
        self.offside_mask = 0;
        self.offside_exempt = false;
        if matches!(self.state, BallState::Flight { .. }) && self.shot.is_none() {
            self.stats.pass_fail[self.pass_kind as usize][3] += 1;
        }
        self.shot = None;
        self.penalty_shot_live = false;
        self.world.ball_pos = Vec3::new(point.x, point.y, self.phys.ball.radius_m);
        self.world.ball_vel = Vec3::ZERO;
        self.dead_point = point;
        let taker = if goalkeeper_takes {
            team * SLOTS
        } else if kind == RestartKind::Corner {
            self.corner_taker(team, point)
        } else if matches!(
            kind,
            RestartKind::DirectFreeKick | RestartKind::IndirectFreeKick
        ) {
            self.free_kick_taker(team, point)
        } else if kind == RestartKind::Penalty {
            team * SLOTS
                + setpieces::choose_penalty_taker(
                    &self.play.teams[team],
                    &self.sent_off,
                    team * SLOTS,
                    None,
                )
        } else {
            self.nearest_outfield(team, point)
        };
        self.corner_pending = kind == RestartKind::Corner;
        let ticks = self.secs_to_ticks(self.dec.restart.dead_s);
        self.state = BallState::Dead {
            team: team as u8,
            taker: taker as u8,
            ticks,
        };
        self.last_touch_team = team;
        self.last_completed = None;
        self.restart_restrict = matches!(
            kind,
            RestartKind::ThrowIn
                | RestartKind::GoalKick
                | RestartKind::DirectFreeKick
                | RestartKind::IndirectFreeKick
                | RestartKind::Penalty
        )
        .then_some((team as u8, kind));
        self.restart_pass_live = None;
        if !matches!(kind, RestartKind::ThrowIn | RestartKind::GoalKick) {
            self.stats.restarts[setpieces::restart_index(kind)][team] += 1;
        }
        match kind {
            RestartKind::DirectFreeKick => self.stats.free_kicks[0][team] += 1,
            RestartKind::IndirectFreeKick => self.stats.free_kicks[1][team] += 1,
            RestartKind::Penalty => self.stats.penalties[team] += 1,
            _ => {}
        }
    }

    /// Перекрывает обычные якоря при ауте и ударе от ворот расстановкой стандарта.
    fn apply_restart_layout(&mut self) {
        let BallState::Dead { team, taker, .. } = self.state else {
            return;
        };
        let kind = self.restart_kind;
        if !matches!(
            kind,
            RestartKind::ThrowIn
                | RestartKind::GoalKick
                | RestartKind::Corner
                | RestartKind::DirectFreeKick
                | RestartKind::IndirectFreeKick
                | RestartKind::Penalty
        ) {
            return;
        }
        let (team, half) = (team as usize, self.phys.pitch.length_m * 0.5);
        let a = &self.world.players;
        let mut own = [Vec2::ZERO; SLOTS];
        let mut opp = [Vec2::ZERO; SLOTS];
        for i in 0..SLOTS {
            own[i] = world_to_team(
                team,
                Vec2::new(a.anchor_x[team * SLOTS + i], a.anchor_y[team * SLOTS + i]),
                half,
            );
            opp[i] = world_to_team(
                team,
                Vec2::new(
                    a.anchor_x[(1 - team) * SLOTS + i],
                    a.anchor_y[(1 - team) * SLOTS + i],
                ),
                half,
            );
        }
        let point = world_to_team(team, self.dead_point, half);
        let pitch = PitchDims {
            length_m: self.phys.pitch.length_m,
            width_m: self.phys.pitch.width_m,
        };
        let l = setpieces::layout(
            kind,
            &setpieces::LayoutInput {
                taker: taker as usize % SLOTS,
                point,
                own: &own,
                opp: &opp,
                own_team: &self.play.teams[team],
                opp_team: &self.play.teams[1 - team],
                pitch,
                cfg: &self.setpieces_cfg,
            },
        );
        self.fk_wall_mask = l.wall;
        let a = &mut self.world.players;
        for i in 0..SLOTS {
            let w = team_to_world(team, l.own[i], half);
            a.anchor_x[team * SLOTS + i] = w.x;
            a.anchor_y[team * SLOTS + i] = w.y;
            let w = team_to_world(team, l.opp[i], half);
            a.anchor_x[(1 - team) * SLOTS + i] = w.x;
            a.anchor_y[(1 - team) * SLOTS + i] = w.y;
        }
    }

    /// Исполнитель подбегает к мячу; по истечении паузы он берёт мяч.
    fn update_dead(&mut self) {
        let BallState::Dead { team, taker, ticks } = self.state else {
            return;
        };
        let ticks = ticks.saturating_sub(1);
        self.state = BallState::Dead { team, taker, ticks };
        let n = taker as usize;
        if ticks == 0 && self.pos(n).distance(self.dead_point) <= self.dec.restart.arrive_m {
            self.world.ball_vel = Vec3::ZERO;
            self.acquire(n);
            self.offside_exempt = true;
        }
    }

    // ---------- контакт с мячом ----------

    /// Отметить партнёров в офсайде на момент паса: линия, ошибка судьи и битовая маска слотов.
    fn mark_offside(&mut self, k: usize, slot: usize) {
        self.offside_mask = 0;
        if !self.offside_cfg.enabled || self.offside_exempt {
            return;
        }
        let half = self.phys.pitch.length_m * 0.5;
        let mut opp = [Vec2::ZERO; SLOTS];
        for (i, o) in opp.iter_mut().enumerate() {
            *o = world_to_team(k, self.pos((1 - k) * SLOTS + i), half);
        }
        let ball_x = world_to_team(k, self.ball2(), half).x;
        let line = rules::offside_line(&opp, ball_x, half);
        let (margin, error) = (self.offside_cfg.margin_m, self.offside_cfg.error_m);
        self.offside_team = k as u8;
        self.offside_line = line;
        let mut x_team = [0.0f32; SLOTS];
        for (s, x) in x_team.iter_mut().enumerate() {
            let n = k * SLOTS + s;
            let p = self.pos(n);
            *x = world_to_team(k, p, half).x;
            self.offside_pos[s] = p;
            // Удалённый игрок — маркер за полем: он не может быть в офсайде.
            if self.sent_off[n] {
                *x = -f32::MAX;
            }
        }
        let rng = self.rng.get(Stream::Referee);
        for (s, &x) in x_team.iter().enumerate() {
            // Из своей половины офсайда не бывает.
            if s == slot || x < half {
                continue;
            }
            let measured = rules::measured_x(x, line, error, rng);
            if rules::is_offside(measured, line, margin) {
                self.offside_mask |= 1u16 << s;
            }
        }
    }

    /// Офсайд: штраф соперникам непрямым свободным с точки помеченного на момент паса.
    fn commit_offside(&mut self, team: usize, slot: usize) {
        let pos = self.offside_pos[slot];
        self.stats.offsides[team] += 1;
        self.last_offside = Some(OffsideEvent {
            tick: self.world.tick,
            team: team as u8,
            slot: slot as u8,
            pos,
            line: self.offside_line,
        });
        self.log(|| format!("ОФСАЙД команда {team} слот {slot}"));
        self.start_dead(1 - team, pos, false, RestartKind::IndirectFreeKick);
    }

    /// Верховой мяч: претенденты по досягаемости, вес борьбы и исход (удар головой, скидка,
    /// вынос или игра вратаря). `false` — борьбы не было, обычный путь приёма.
    #[inline(never)]
    fn resolve_aerial_contact(&mut self) -> bool {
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
    fn blockers_around(&self, team: usize, p: Vec2) -> u32 {
        let r = self.aerial_cfg.contest.block_radius_m;
        (0..SLOTS)
            .filter(|&i| !self.sent_off[(1 - team) * SLOTS + i])
            .filter(|&i| self.pos((1 - team) * SLOTS + i).distance(p) <= r)
            .count() as u32
    }

    /// Исход верховой борьбы для победителя: вратарь ловит/отбивает, полевой бьёт головой из
    /// зоны удара, иначе скидывает партнёру или выносит к бровке.
    fn aerial_outcome(&mut self, n: usize) -> bool {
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
    fn keeper_claim(&mut self, team: usize, gk: usize) -> bool {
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
    fn header_pass(&mut self, team: usize, slot: usize, p_team: Vec2) -> bool {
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
    fn snapshot_for(&self, k: usize) -> CtxSnapshot {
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
    fn resolve_contact(&mut self) {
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

    // ---------- единоборства ----------

    #[inline(never)]
    fn resolve_duels(&mut self) {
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

    // ---------- судья ----------

    fn foul_card(&self, team: usize, slot: usize, terms: &FoulTerms) -> Option<CardKind> {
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

    fn foul_called(&mut self, team: usize) -> bool {
        let p = referee::call_probability(
            &self.referee_cfg,
            self.context().referee.strictness,
            self.context().referee.home_bias,
            self.context().home,
            team,
        );
        self.rng.get(Stream::Referee).next_f32() < p
    }

    fn start_advantage(&mut self, team: usize, slot: usize, spot: Vec2, card: Option<CardKind>) {
        let until = self.world.tick + self.secs_to_ticks(self.referee_cfg.advantage.duration_s);
        self.pending_foul = Some(PendingFoul {
            team: team as u8,
            slot: slot as u8,
            spot,
            card,
            until_tick: until,
        });
    }

    fn stop_for_foul(&mut self, team: usize, slot: usize, spot: Vec2) {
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
    fn end_penalty_miss(&mut self) {
        if let Some(sh) = self.shot.filter(|sh| sh.penalty) {
            self.stats.penalty_missed[sh.team as usize] += 1;
        }
        self.penalty_shot_live = false;
    }

    /// Точка пенальти в ворота защищающейся команды `defending_team` в мировых координатах.
    fn penalty_mark(&self, defending_team: usize) -> Vec2 {
        let half = self.phys.pitch.length_m * 0.5;
        let goal_x = if defending_team == 0 { -half } else { half };
        Vec2::new(goal_x - goal_x.signum() * setpieces::PENALTY_MARK_M, 0.0)
    }

    /// Фол: карточка, вызов судьи и преимущество. Невызванный фол и сыгранное преимущество
    /// игру не останавливают.
    fn commit_foul(&mut self, team: usize, slot: usize, spot: Vec2, terms: &FoulTerms) {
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

    fn call_pending(&mut self, p: PendingFoul) {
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
    fn update_pending_foul(&mut self) {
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

    fn apply_card(&mut self, team: usize, slot: usize, kind: CardKind) {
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
    fn vacate_slot(&mut self, team: usize, slot: usize) {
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

    fn release_ball_of(&mut self, team: usize, slot: usize) {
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

    fn cancel_runs_of(&mut self, team: usize, slot: usize) {
        let tick = self.world.tick;
        for i in 0..crate::runs::MAX_RUNS {
            if self.runs[team].active[i].is_some_and(|r| r.slot as usize == slot) {
                self.runs[team].finish(i, tick);
            }
        }
    }

    /// Удаление: игрок уходит за боковую линию своей скамейки и больше не участвует в игре.
    fn send_off(&mut self, team: usize, slot: usize) {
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
    fn park_sent_off(&mut self) {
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

    /// Выбор стороны вратарём на пенальти и цель его броска у линии ворот.
    fn start_penalty_dive(&mut self, k: usize, slot: usize, aim_side: f32) {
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
    fn apply_penalty_dive(&mut self, mods: &mut MoveMods) {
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

    // ---------- решение владельца ----------

    /// Положения игроков в системе команды `k` для решений.
    /// Сколько секунд текущий владелец держит мяч.
    fn held_seconds(&self) -> f32 {
        (self.world.tick.saturating_sub(self.carry_since)) as f32 / self.hz as f32
    }

    fn snapshot(&self, k: usize) -> CtxSnapshot {
        let half = self.phys.pitch.length_m * 0.5;
        let mut s = CtxSnapshot {
            mates_pos: [Vec2::ZERO; SLOTS],
            mates_vel: [Vec2::ZERO; SLOTS],
            opp_pos: [Vec2::ZERO; SLOTS],
            opp_vel: [Vec2::ZERO; SLOTS],
        };
        for i in 0..SLOTS {
            s.mates_pos[i] = world_to_team(k, self.pos(k * SLOTS + i), half);
            s.mates_vel[i] = vec_to_team(k, self.vel(k * SLOTS + i));
            s.opp_pos[i] = world_to_team(k, self.pos((1 - k) * SLOTS + i), half);
            s.opp_vel[i] = vec_to_team(k, self.vel((1 - k) * SLOTS + i));
        }
        s
    }

    /// Разбор оценок текущего владельца: кандидаты после этапа 1 с составляющими вероятности
    /// паса. Для отладки и калибровки; аллоцирует.
    pub fn explain_decision(&self) -> Option<Vec<(Candidate, decision::PassTerms)>> {
        let BallState::Carried { team, slot } = self.state else {
            return None;
        };
        let (k, slot) = (team as usize, slot as usize);
        let snap = self.snapshot(k);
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
        Some(decision::explain(&ctx))
    }

    /// Пересчитать эффективные навыки одного игрока после события динамики.
    fn refresh_actor(&mut self, team: usize, slot: usize) {
        self.dynamics.refresh_player(
            team,
            slot,
            &mut self.play.teams[team],
            &mut self.world.body,
            &self.dyn_cfg,
        );
    }

    /// Пересчитать эффективные навыки всей команды после командного события.
    fn refresh_team(&mut self, team: usize) {
        self.dynamics.apply_effective(
            team,
            &mut self.play.teams[team],
            &mut self.world.body,
            &self.dyn_cfg,
        );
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

    /// Восстановление в перерыве/паузе: задел для m6-002.
    pub fn recover(&mut self, seconds: f32) {
        self.dynamics.recover(seconds, &self.dyn_cfg);
        self.refresh_team(0);
        self.refresh_team(1);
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

    fn half_ticks(&self) -> u32 {
        self.phys
            .time
            .half_minutes
            .saturating_mul(60)
            .saturating_mul(self.hz)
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
    }

    /// Фиксирует добавленное время и закрывает тайм или матч по часам.
    fn update_clock(&mut self) {
        let half = self.clock.half();
        if !self.clock.added_fixed[half] && self.world.tick >= self.clock.half_end_tick {
            let added = self.clock.fix_added(&self.match_cfg, self.hz);
            self.stats.added_time_s[half] = added;
            let extra = self.clock.added_s[half].saturating_mul(self.hz);
            self.clock.half_end_tick = self.clock.half_end_tick.saturating_add(extra);
        }
        let loose = matches!(self.state, BallState::Dead { .. } | BallState::Loose { .. });
        let hard = self.secs_to_ticks(self.match_cfg.hard_stop_s);
        if !self.clock.should_end_half(self.world.tick, loose, hard) {
            return;
        }
        match self.clock.phase {
            Phase::FirstHalf => self.halftime(),
            Phase::SecondHalf => self.clock.phase = Phase::Finished,
            Phase::HalfTime | Phase::Finished => {}
        }
    }

    /// Перерыв: восстановление, расстановка и розыгрыш второй тайм другой командой.
    fn halftime(&mut self) {
        self.clock.phase = Phase::HalfTime;
        self.recover(self.match_cfg.halftime_recovery_s);
        let team = 1 - self.clock.kicked_off_first as usize;
        self.kickoff(team, true);
        self.intents = [TeamIntent::INITIAL; 2];
        self.next_intent = [0; 2];
        self.runs = [TeamRuns::default(), TeamRuns::default()];
        self.next_runs = [0; 2];
        self.clock.stoppage_ticks = 0;
        self.clock.half_end_tick = self.world.tick.saturating_add(self.half_ticks());
        self.clock.phase = Phase::SecondHalf;
    }

    /// Ввод вратаря: в своей штрафной выбирает длинный/короткий/бросок по стилю и давлению.
    fn keeper_choice(
        &mut self,
        k: usize,
        slot: usize,
        restart: Option<RestartKind>,
        half: f32,
    ) -> Option<distribution::Action> {
        if slot != 0 {
            return None;
        }
        let b = world_to_team(k, self.ball2(), half);
        let in_area = b.x <= PENALTY_AREA_DEPTH_M && b.y.abs() <= PENALTY_AREA_WIDTH_M * 0.5;
        if !in_area && restart != Some(RestartKind::GoalKick) {
            return None;
        }
        let pressure = self.pressure_around(k, self.ball2());
        let (long_roll, short_roll) = {
            let r = self.rng.get(Stream::Duels);
            (r.next_f32(), r.next_f32())
        };
        Some(distribution::action(
            &self.play.teams[k].style,
            pressure,
            long_roll,
            short_roll,
            &self.keeper_cfg.distribution,
        ))
    }

    #[inline(never)]
    fn maybe_decide(&mut self) {
        let BallState::Carried { team, slot } = self.state else {
            return;
        };
        if self.world.tick < self.next_decision {
            return;
        }
        let (k, slot) = (team as usize, slot as usize);
        if slot == 0 && self.world.tick < self.keeper_hold_until {
            self.next_decision = self.keeper_hold_until;
            return;
        }
        if self.corner_pending && self.restart_kind == RestartKind::Corner {
            self.corner_pending = false;
            self.execute_corner(k, slot);
            return;
        }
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
        let restart = match self.restart_restrict.take() {
            Some((team, kind)) if team as usize == k => Some(kind),
            other => {
                self.restart_restrict = other;
                None
            }
        };
        self.keeper_action = self.keeper_choice(k, slot, restart, half);
        let ctx = Ctx {
            cfg: &self.dec,
            phys: &self.phys,
            xt: &self.xt,
            me: slot,
            mates_pos: &mates_pos,
            mates_vel: &mates_vel,
            opp_pos: &opp_pos,
            opp_vel: &opp_vel,
            team: &self.play.teams[k],
            opp: &self.play.teams[1 - k],
            held_s: self.held_seconds(),
        };
        let morale = self.dynamics.morale[k];
        let fatigue = self.dynamics.fatigue[k * SLOTS + slot];
        let rng = self.rng.get(Stream::Decision);
        let mut intent = IntentBonus::new(
            &self.dec.intent,
            &self.intents[k],
            self.phys.pitch.width_m,
            self.play.teams[k].style.overload_side,
            morale,
            fatigue,
        );
        if let Some(kind) = restart {
            match kind {
                RestartKind::ThrowIn => {
                    let t = &self.setpieces_cfg.throw_in;
                    let skill = self.play.teams[k].skills[slot].long_pass;
                    intent = intent
                        .restrict(THROW_IN_MASK, t.base_m + t.long_throw_gain_m * skill)
                        .offside_exempt()
                        .min_pass_p(t.min_pass_p);
                }
                RestartKind::GoalKick => {
                    let mask = if self.keeper_action == Some(distribution::Action::Long) {
                        KEEPER_LONG_MASK
                    } else {
                        KEEPER_SHORT_MASK
                    };
                    intent = intent.restrict(mask, f32::INFINITY).offside_exempt();
                }
                RestartKind::Penalty => {
                    intent = intent.restrict(PENALTY_SHOT_MASK, f32::INFINITY);
                }
                RestartKind::DirectFreeKick | RestartKind::IndirectFreeKick => {
                    let fk = &self.setpieces_cfg.free_kick;
                    let me = mates_pos[slot];
                    let skill = self.play.teams[k].skills[slot].free_kick;
                    let pitch = PitchDims {
                        length_m: self.phys.pitch.length_m,
                        width_m: self.phys.pitch.width_m,
                    };
                    let goal = Vec2::new(pitch.length_m, 0.0);
                    let shot =
                        kind == RestartKind::DirectFreeKick && goal.distance(me) <= fk.shot_max_m;
                    // Прямой штрафной в дальности — только удар.
                    let mask = if shot {
                        FREE_KICK_SHOT_MASK & (1 << Kind::Shot as u8)
                    } else {
                        FREE_KICK_MASK
                    };
                    let scale = setpieces::shot_scale(
                        fk,
                        skill,
                        me,
                        pitch,
                        self.phys.goal.width_m,
                        &opp_pos,
                        self.fk_wall_mask,
                    );
                    intent = intent.restrict(mask, f32::INFINITY).shot_scale(scale);
                }
                _ => {}
            }
        }
        if slot == 0 && restart != Some(RestartKind::GoalKick) {
            if let Some(a) = self.keeper_action {
                let (mask, max_m) = match a {
                    distribution::Action::Long => (KEEPER_LONG_MASK, f32::INFINITY),
                    distribution::Action::Throw => {
                        (KEEPER_SHORT_MASK, self.keeper_cfg.distribution.throw_max_m)
                    }
                    distribution::Action::Short => (KEEPER_SHORT_MASK, f32::INFINITY),
                };
                intent = intent.restrict(mask, max_m).offside_exempt();
            }
        }
        let d = decision::decide_with_intent(
            &ctx,
            &intent,
            rng,
            &mut self.commit,
            self.world.tick,
            self.hz,
        );
        let chosen = d.chosen;
        let pressure = d.pressure;
        self.stats.decisions[chosen.kind as usize] += 1;
        self.last_decision = Some(d);
        self.decision_tick = self.world.tick;
        self.decision_team = k as u8;
        self.next_decision = self.world.tick + self.secs_to_ticks(self.dec.period_s);
        let keeper_action = self.keeper_action.take();
        match chosen.kind {
            Kind::Dribble => {
                self.dribble_target = team_to_world(k, chosen.point, half);
            }
            Kind::Shield => {
                self.dribble_target = self.pos(k * SLOTS + slot);
            }
            Kind::Shot => {
                let free_kick = matches!(
                    restart,
                    Some(RestartKind::DirectFreeKick | RestartKind::IndirectFreeKick)
                );
                let penalty = restart == Some(RestartKind::Penalty);
                self.execute_shot_mode(k, slot, &chosen, pressure, false, free_kick, penalty);
            }
            _ => self.execute_pass(
                k,
                slot,
                &chosen,
                pressure,
                &ctx_snapshot(&mates_pos, &mates_vel, &opp_pos, &opp_vel),
                PassMode {
                    restart,
                    skill: None,
                    keeper_action,
                },
            ),
        }
        if !matches!(chosen.kind, Kind::Shot | Kind::Clearance)
            && self.world.tick >= self.next_runs[k]
        {
            let opp_line =
                world_to_team(k, Vec2::new(self.world.teams[1 - k].offside_x, 0.0), half).x;
            let inp = RunsInput {
                cfg: &self.dec.runs,
                team: &self.play.teams[k],
                carrier: slot,
                mates: &mates_pos,
                opp: &opp_pos,
                opp_offside_x: opp_line,
                width_m: self.phys.pitch.width_m,
                intent: self.intents[k].attack,
                tick: self.world.tick,
                hz: self.hz,
            };
            let started = runs::consider(&mut self.runs[k], &inp);
            for (i, n) in started.iter().enumerate() {
                self.stats.runs_started[k][i] += *n;
            }
            self.next_runs[k] = self.world.tick + self.secs_to_ticks(self.dec.runs.min_interval_s);
        }
    }

    /// Сейв: вратарь успевает к мячу удара; ловит или отбивает, иначе мяч летит дальше.
    /// Заблокированный удар отскакивает за свою линию ворот на угловой.
    fn block_shot(&mut self, n: usize) {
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

    fn resolve_save(&mut self, gk: usize) {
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
    fn execute_shot_mode(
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
        if header {
            self.stats.header_shots[k] += 1;
        }
        if free_kick {
            self.stats.fk_shots[k] += 1;
        }
        self.stats.xg[k] += c.p;
        let dist_goal = from.distance(Vec2::new(goal_x, 0.0));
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

    /// Учёт комбинаций при запуске паса (`REQ-M5-002`): пас-в-пас после приёма в окне.
    fn tally_combo(&mut self, k: usize, from: u8, receiver: Option<u8>, point: Vec2) {
        let Some(cp) = self.last_completed else {
            return;
        };
        let dt = (self.world.tick - cp.tick) as f32 / self.hz as f32;
        if cp.team as usize != k || cp.to != from || dt > self.dec.combo.window_s {
            return;
        }
        self.stats.chains[k] += 1;
        if receiver == Some(cp.from) {
            self.stats.walls[k] += 1;
        }
        if point.x >= cp.target.x + self.dec.combo.min_gain_m {
            self.stats.forward_chains[k] += 1;
        }
    }

    /// Время подряд, которое мяч проводит у границы поля (детектор залипания).
    #[inline(never)]
    fn track_stuck(&mut self) {
        let (hl, hw) = (
            self.phys.pitch.length_m * 0.5,
            self.phys.pitch.width_m * 0.5,
        );
        let b = self.world.ball_pos;
        let near_edge = b.y.abs() > hw - STUCK_EDGE_M || b.x.abs() > hl - STUCK_EDGE_M;
        if near_edge && !matches!(self.state, BallState::Dead { .. }) {
            self.stuck_ticks += 1;
            self.stats.max_stuck_s = self
                .stats
                .max_stuck_s
                .max(self.stuck_ticks as f32 / self.hz as f32);
        } else {
            self.stuck_ticks = 0;
        }
    }

    /// Цепочка передач туда-обратно между одной парой растёт, пока пара не меняется.
    fn track_pingpong(&mut self, from: usize, to: usize) {
        let (a, b, len) = self.pingpong;
        let pair_continues =
            (a as usize == to && b as usize == from) || (a as usize == from && b as usize == to);
        self.pingpong = if pair_continues {
            (from as u8, to as u8, len + 1)
        } else {
            (from as u8, to as u8, 1)
        };
        self.stats.max_pingpong = self.stats.max_pingpong.max(self.pingpong.2);
    }

    fn log(&mut self, text: impl FnOnce() -> String) {
        if self.trace_events {
            let t = self.world.tick as f32 / self.hz as f32;
            let msg = text();
            self.event_log.push((t, msg));
        }
    }

    /// Подача с углового: выбор зоны по преимуществу в воздухе и точности, затем верховая
    /// передача (или короткий пас в ноги). Исполнитель выбран по `cross` заранее.
    #[inline(never)]
    fn execute_corner(&mut self, k: usize, slot: usize) {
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
    fn nearest_mate(&self, k: usize, taker: usize, p: Vec2, pos: &[Vec2; SLOTS]) -> Option<usize> {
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
    fn best_aerial_reach(&self, team: usize, p: Vec2, pos: &[Vec2; SLOTS]) -> f32 {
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
    fn corner_temperature(&self, k: usize, slot: usize) -> f32 {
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
    fn keeper_cross_claim(&mut self) -> bool {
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
    fn execute_pass(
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

    // ---------- движение с мячом, погоня и перехват ----------

    fn steer_carrier(&mut self, team: usize, slot: usize, mods: &mut MoveMods) {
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
    fn predict_ball(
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
    fn assign_chasers(&mut self, mods: &mut MoveMods) {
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

    /// Вратарские хуки (`REQ-M6-007`): навесы, выходы, один-на-один. Не перекрывают
    /// реакцию на удар — там вратарь уже бросается к линии ворот.
    #[inline(never)]
    fn keeper_reactions(&mut self, mods: &mut MoveMods) {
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
    fn reapply_keeper_target(&mut self, team: usize, gk: usize, mods: &mut MoveMods) -> bool {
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
    fn keeper_team(&mut self, team: usize, v: KeeperView, mods: &mut MoveMods) {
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
    fn cross_target(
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
    fn keeper_cross(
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
    fn nearest_header_time(&self, team: usize, point: Vec2) -> f32 {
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
    fn keeper_one_on_one(&mut self, team: usize, gk: usize, mods: &mut MoveMods) -> bool {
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
    fn keeper_duel(&mut self, team: usize, gk: usize) {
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
    fn deepest_defender(&self, team: usize, half: f32) -> f32 {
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
    fn keeper_rush(&mut self, team: usize, gk: usize, point: Vec2, half: f32, mods: &mut MoveMods) {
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
    fn start_keeper_rush(&mut self, team: usize, gk: usize, point: Vec2, mods: &mut MoveMods) {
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
    fn nearest_attacker(&self, team: usize, point: Vec2) -> (f32, f32) {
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
    fn defender_closer(&self, team: usize, gk: usize, point: Vec2) -> bool {
        let d_gk = self.pos(gk).distance(point);
        (1..SLOTS).any(|i| {
            let n = team * SLOTS + i;
            !self.sent_off[n] && self.pos(n).distance(point) < d_gk
        })
    }

    fn set_keeper_target(&mut self, gk: usize, point: Vec2, mods: &mut MoveMods) {
        let a = &mut self.world.players;
        a.anchor_x[gk] = point.x;
        a.anchor_y[gk] = point.y;
        a.duty[gk] = DUTY_CHASE;
        mods.urgent[gk] = true;
    }

    /// Вратарь бросается к точке, где мяч удара пересечёт линию ворот.
    fn goalkeeper_reaction(&mut self, mods: &mut MoveMods) {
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
