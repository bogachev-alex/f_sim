use clap::{Parser, Subcommand};
use fsim_core::coach::CoachMode;
use fsim_core::config::Config;
use fsim_core::live_match::LiveMatch;
use fsim_core::match_loop::run_sandbox;
use fsim_core::metrics::shape_metrics;
use fsim_core::positioning::team::TeamSetup;
use fsim_core::scenario_sim::{run_scenario, ScenarioSim};
use fsim_core::sink::NoopSink;
use fsim_gen::{generate_equal_pair, GenConfig};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "fsim", about = "Симулятор футбольного матча")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Загрузить и проверить все конфиги.
    CheckConfig {
        #[arg(long, default_value = "config")]
        dir: PathBuf,
    },
    /// Хэш состояния песочницы: для сверки нативной сборки и WASM.
    Determinism {
        #[arg(long, default_value_t = 42)]
        seed: u64,
        #[arg(long, default_value_t = 2000)]
        ticks: u32,
        /// Сценарий вместо песочницы.
        #[arg(long)]
        scenario: Option<String>,
        /// Матч positional против gegenpress (4-3-3) вместо песочницы.
        #[arg(long)]
        game: bool,
        /// Полный матч с запасными, контекстом и тренером вместо песочницы.
        #[arg(long)]
        full: bool,
        /// Домашняя команда для `--full`: 0 или 1; без флага — нейтрально.
        #[arg(long, value_parser = clap::value_parser!(u8).range(0..=1))]
        home: Option<u8>,
        /// Дождь 0–1 для `--full`.
        #[arg(long)]
        rain: Option<f32>,
        /// Включить ИИ тренера для `--full`.
        #[arg(long)]
        coach: bool,
        #[arg(long, default_value = "positional")]
        style_a: String,
        #[arg(long, default_value = "gegenpress")]
        style_b: String,
        #[arg(long, default_value = "config")]
        dir: PathBuf,
    },
    /// Форма команд в сценарии: линия, глубина и ширина блока по фазам.
    Shape {
        #[arg(long, default_value = "shape_hold")]
        scenario: String,
        #[arg(long)]
        style_a: Option<String>,
        #[arg(long)]
        style_b: Option<String>,
        #[arg(long)]
        formation_a: Option<String>,
        #[arg(long)]
        formation_b: Option<String>,
        /// Через сколько секунд снимать метрики (по умолчанию конец сценария).
        #[arg(long)]
        at: Option<f32>,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long, default_value = "config")]
        dir: PathBuf,
    },
    /// Сыграть матч (M4: без ударов) и вывести статистику владения и передач.
    Match {
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long, default_value = "positional")]
        style_a: String,
        #[arg(long, default_value = "gegenpress")]
        style_b: String,
        #[arg(long, default_value = "4-3-3")]
        formation_a: String,
        #[arg(long, default_value = "4-3-3")]
        formation_b: String,
        /// Минут матча; без флага — полный матч таймами с перерывом.
        #[arg(long)]
        minutes: Option<f32>,
        /// Дождь 0–1; без флага — из `context.json`.
        #[arg(long)]
        rain: Option<f32>,
        /// Ветер вдоль поля, м/с.
        #[arg(long)]
        wind_x: Option<f32>,
        /// Ветер поперёк поля, м/с.
        #[arg(long)]
        wind_y: Option<f32>,
        /// Температура, °C.
        #[arg(long)]
        temp: Option<f32>,
        /// Качество поля 0–1.
        #[arg(long)]
        pitch_quality: Option<f32>,
        /// Домашняя команда: A или B.
        #[arg(long, value_parser = ["A", "B"])]
        home: Option<String>,
        /// Заполненность трибун 0–1.
        #[arg(long)]
        crowd: Option<f32>,
        /// Ставки матча 0–1.
        #[arg(long)]
        stakes: Option<f32>,
        /// Включить ИИ тренера (`REQ-M6-008`); по умолчанию выключен.
        #[arg(long)]
        coach: bool,
        /// Проверка бюджета времени: три полных матча, минимум времени и ненулевой выход
        /// при превышении `perf.match_budget_s`.
        #[arg(long)]
        check_budget: bool,
        #[arg(long, default_value = "config")]
        dir: PathBuf,
    },
    /// Пакет полных матчей: агрегаты §1 `docs/07-validation.md` против целей.
    Batch {
        /// Число матчей; по умолчанию 200, с `--check-budget` — 48.
        #[arg(long)]
        n: Option<usize>,
        /// Число потоков; по умолчанию — доступные ядра.
        #[arg(long)]
        threads: Option<usize>,
        /// Посев первого матча; матч i играет на `seed + i`.
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long, default_value = "positional")]
        style_a: String,
        #[arg(long, default_value = "gegenpress")]
        style_b: String,
        #[arg(long, default_value = "4-3-3")]
        formation_a: String,
        #[arg(long, default_value = "4-3-3")]
        formation_b: String,
        /// Общее качество составов 0–1; по умолчанию из `generator.json`.
        #[arg(long)]
        quality: Option<f32>,
        #[arg(long, default_value = "alternate", value_parser = ["none", "alternate", "A", "B"])]
        home: String,
        #[arg(long)]
        coach: bool,
        /// Записать записи матчей, агрегаты и статусы в JSON.
        #[arg(long)]
        json: Option<PathBuf>,
        /// Записать сырые записи матчей (без телеметрии) в JSON для внешнего анализа.
        #[arg(long)]
        records: Option<PathBuf>,
        /// Записать HTML-отчёт; без значения — `data/reports/validate.html`.
        #[arg(long, num_args = 0..=1, default_missing_value = "data/reports/validate.html", value_name = "PATH")]
        report: Option<PathBuf>,
        /// Проверка бюджета пакета: лучший из двух прогонов и проекция на `batch_cores`.
        #[arg(long)]
        check_budget: bool,
        #[arg(long, default_value = "config")]
        dir: PathBuf,
    },
    /// Бюджеты производительности: базовая линия в `data/perf/baseline.json`.
    Perf {
        /// Перезаписать базовую линию текущими замерами.
        #[arg(long)]
        update: bool,
        #[arg(long, default_value = "config")]
        dir: PathBuf,
    },
    /// Проверить пакет и записать HTML-отчёт; `--strict` — код 1 при красной патологии.
    Validate {
        #[arg(long, default_value_t = 200)]
        n: usize,
        /// Число потоков; по умолчанию — доступные ядра.
        #[arg(long)]
        threads: Option<usize>,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long, default_value = "positional")]
        style_a: String,
        #[arg(long, default_value = "gegenpress")]
        style_b: String,
        #[arg(long, default_value = "4-3-3")]
        formation_a: String,
        #[arg(long, default_value = "4-3-3")]
        formation_b: String,
        /// Общее качество составов 0–1; по умолчанию из `generator.json`.
        #[arg(long)]
        quality: Option<f32>,
        #[arg(long, default_value = "alternate", value_parser = ["none", "alternate", "A", "B"])]
        home: String,
        #[arg(long)]
        coach: bool,
        #[arg(long, default_value = "data/reports/validate.html")]
        out: PathBuf,
        /// Выход с кодом 1, если есть красная строка патологии.
        #[arg(long)]
        strict: bool,
        #[arg(long, default_value = "config")]
        dir: PathBuf,
    },
    /// Чувствительность исходов к одному фактору (`docs/07-validation.md` §8).
    Sensitivity {
        /// home, rain, fatigue, cohesion, familiarity или attr:<name>.
        #[arg(long, conflicts_with = "all")]
        factor: Option<String>,
        /// Все факторы и все атрибуты; компактная сводка и HTML.
        #[arg(long)]
        all: bool,
        /// Нижнее плечо; по умолчанию из `config/sensitivity.json`.
        #[arg(long)]
        low: Option<f64>,
        /// Верхнее плечо; по умолчанию из `config/sensitivity.json`.
        #[arg(long)]
        high: Option<f64>,
        /// Матчей на плечо; по умолчанию 300 для одного фактора и 100 для `--all`.
        #[arg(long)]
        n: Option<usize>,
        /// Число потоков; по умолчанию — доступные ядра.
        #[arg(long)]
        threads: Option<usize>,
        /// Стиль обеих команд (зеркальный матч: без разницы стилей в оценке эффекта).
        #[arg(long, default_value = "balanced")]
        style: String,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// HTML-страница `--all`; по умолчанию `data/reports/sensitivity.html`.
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long, default_value = "config")]
        dir: PathBuf,
    },
    /// Калибровка коэффициентов CMA-ES (`docs/07-validation.md` §11).
    Calibrate {
        /// Файл параметров поиска.
        #[arg(long, default_value = "config/calibration.json")]
        config: PathBuf,
        #[arg(long, default_value = "config")]
        dir: PathBuf,
        /// Каталог чекпоинтов, `best.json` и `history.csv`.
        #[arg(long, default_value = "data/calibration")]
        out: PathBuf,
        /// Без поиска: цель текущего конфига на обучении и holdout.
        #[arg(long)]
        eval: bool,
        /// Предел поколений; по умолчанию из `calibration.json`.
        #[arg(long)]
        generations: Option<usize>,
        /// Продолжить с `state.json`.
        #[arg(long)]
        resume: bool,
        /// Число потоков на пакет; по умолчанию — доступные ядра.
        #[arg(long)]
        threads: Option<usize>,
    },
    /// Сгенерировать пару одинаковых составов (A и B) в `data/squads/`.
    GenSquads {
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long, default_value = "4-3-3")]
        formation: String,
        /// Общее качество 0–1; по умолчанию из `generator.json`.
        #[arg(long)]
        quality: Option<f32>,
        #[arg(long, default_value = "config")]
        dir: PathBuf,
        #[arg(long, default_value = "data/squads")]
        out: PathBuf,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ошибка: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    match cli.cmd {
        Cmd::CheckConfig { dir } => {
            let c = Config::load_dir(&dir)?;
            println!(
                "конфиги в порядке: {} атрибутов, {} композитов",
                c.attributes.all().count(),
                c.composites.0.len()
            );
        }
        Cmd::Determinism {
            seed,
            ticks,
            scenario,
            game,
            full,
            home,
            rain,
            coach,
            style_a,
            style_b,
            dir,
        } => {
            let cfg = Config::load_dir(&dir)?;
            let h = if full {
                let ctx = fsim_core::context::MatchContext {
                    home,
                    rain: rain.unwrap_or(cfg.context.default.rain),
                    ..cfg.context.default
                };
                fsim_core::live_match::run_full_match(
                    seed,
                    &cfg,
                    [&style_a, &style_b],
                    ["4-3-3", "4-3-3"],
                    ctx,
                    coach,
                )?
            } else if game {
                fsim_core::live_match::run_match(
                    seed,
                    ticks,
                    &cfg,
                    ["positional", "gegenpress"],
                    ["4-3-3", "4-3-3"],
                )?
            } else {
                match scenario {
                    Some(name) => run_scenario(seed, ticks, &cfg, &name)?,
                    None => run_sandbox(seed, ticks, &cfg),
                }
            };
            println!("{h:016x}");
        }
        Cmd::Shape {
            scenario,
            style_a,
            style_b,
            formation_a,
            formation_b,
            at,
            seed,
            dir,
        } => {
            let cfg = Config::load_dir(&dir)?;
            let sc = cfg.scenarios.get(&scenario).ok_or("сценарий не найден")?;
            let styles = [
                style_a.unwrap_or(sc.styles[0].clone()),
                style_b.unwrap_or(sc.styles[1].clone()),
            ];
            let forms = [
                formation_a.unwrap_or(sc.formations[0].clone()),
                formation_b.unwrap_or(sc.formations[1].clone()),
            ];
            let mut setups = Vec::new();
            for k in 0..2 {
                let style = cfg.styles.get(&styles[k]).ok_or("стиль не найден")?;
                setups.push(TeamSetup::uniform(
                    &cfg,
                    &forms[k],
                    style,
                    cfg.sandbox.uniform_attr,
                )?);
            }
            let [a, b]: [TeamSetup; 2] = setups.try_into().map_err(|_| "две команды")?;
            let mut sim = ScenarioSim::new(seed, &cfg, sc, [a, b], NoopSink);
            let secs = at.unwrap_or(sc.duration_s).min(sc.duration_s);
            sim.run((secs * cfg.physics.time.tick_hz as f32) as u32);
            let half = cfg.physics.pitch.length_m * 0.5;
            println!("сценарий {scenario}, t = {secs:.0} с");
            for k in 0..2 {
                let m = shape_metrics(&sim.world, sim.team(k), k, half);
                let w = sim.world.teams[k].attack_w;
                println!(
                    "{} {:<17} {:<7} фаза атаки {:.2} | линия {:5.1} м, перед {:5.1} м, глубина {:5.1} м, длина {:5.1} м, ширина {:5.1} м",
                    ["A", "B"][k], styles[k], forms[k], w, m.back_x, m.front_x, m.depth, m.length, m.width
                );
            }
        }
        Cmd::Match {
            seed,
            style_a,
            style_b,
            formation_a,
            formation_b,
            minutes,
            rain,
            wind_x,
            wind_y,
            temp,
            pitch_quality,
            home,
            crowd,
            stakes,
            coach,
            check_budget,
            dir,
        } => {
            let cfg = Config::load_dir(&dir)?;
            let mut ctx = cfg.context.default;
            if let Some(v) = rain {
                ctx.rain = v;
            }
            if let Some(v) = wind_x {
                ctx.wind_x_ms = v;
            }
            if let Some(v) = wind_y {
                ctx.wind_y_ms = v;
            }
            if let Some(v) = temp {
                ctx.temperature_c = v;
            }
            if let Some(v) = pitch_quality {
                ctx.pitch_quality = v;
            }
            if let Some(h) = home {
                ctx.home = Some(if h == "A" { 0 } else { 1 });
            }
            if let Some(v) = crowd {
                ctx.crowd_fill = v;
            }
            if let Some(v) = stakes {
                ctx.stakes = v;
            }
            let mut teams = Vec::new();
            for (st, fm) in [(&style_a, &formation_a), (&style_b, &formation_b)] {
                let style = cfg.styles.get(st).ok_or("стиль не найден")?;
                teams.push(TeamSetup::uniform(
                    &cfg,
                    fm,
                    style,
                    cfg.sandbox.uniform_attr,
                )?);
            }
            let [a, b]: [TeamSetup; 2] = teams.try_into().map_err(|_| "две команды")?;
            if check_budget {
                let mut best = f64::INFINITY;
                for _ in 0..3 {
                    let mut m =
                        LiveMatch::with_context(seed, &cfg, [a.clone(), b.clone()], ctx, NoopSink);
                    if coach {
                        m.set_coach(CoachMode::On);
                    }
                    let start = std::time::Instant::now();
                    m.run_full();
                    best = best.min(start.elapsed().as_secs_f64());
                }
                let limit = cfg.perf.match_budget_s;
                println!("бюджет полного матча: минимум {best:.3} с при лимите {limit:.3} с");
                if best > limit {
                    return Err(
                        format!("полный матч {best:.3} с дольше бюджета {limit:.3} с").into(),
                    );
                }
                return Ok(());
            }
            let mut m = LiveMatch::with_context(seed, &cfg, [a, b], ctx, NoopSink);
            if coach {
                m.set_coach(CoachMode::On);
            }
            let hz = cfg.physics.time.tick_hz as f32;
            let (len, full) = match minutes {
                Some(min) => {
                    m.run((min * 60.0 * hz) as u32);
                    (format!("{min} мин"), false)
                }
                None => {
                    m.run_full();
                    ("полный матч".to_string(), true)
                }
            };
            let s = m.stats;
            println!(
                "матч {style_a} {formation_a} против {style_b} {formation_b}, {len}, seed {seed}"
            );
            if full {
                println!("тайм 1: добавлено {} мин", s.added_time_s[0] / 60);
                println!("тайм 2: добавлено {} мин", s.added_time_s[1] / 60);
                println!("конец матча: {:.1} мин", m.world.tick as f32 / hz / 60.0);
            }
            for k in 0..2 {
                let acc = if s.passes[k] > 0 {
                    100.0 * s.passes_ok[k] as f32 / s.passes[k] as f32
                } else {
                    0.0
                };
                println!(
                    "{}: передач {} (точных {:.0}%), перехватов {}, отборов {} (неудачных {}), владений {}, офсайдов {}",
                    ["A", "B"][k], s.passes[k], acc, s.interceptions[k], s.tackles_won[k], s.tackles_failed[k], s.possessions[k], s.offsides[k]
                );
                println!(
                    "комбинации {}: цепочек {}, стенок {}, вперёд {}",
                    ["A", "B"][k],
                    s.chains[k],
                    s.walls[k],
                    s.forward_chains[k]
                );
                println!(
                    "судья {}: фолов {}, ЖК {}, КК {}, преимуществ {}",
                    ["A", "B"][k],
                    s.fouls[k],
                    s.yellows[k],
                    s.reds[k],
                    s.advantages[k]
                );
                if coach {
                    let log: Vec<String> = s.sub_log[k]
                        .iter()
                        .take(s.subs[k] as usize)
                        .map(|&(minute, slot, bench)| format!("{minute}:{slot}/{bench}"))
                        .collect();
                    println!(
                        "замены {}: {} ({})",
                        ["A", "B"][k],
                        s.subs[k],
                        log.join(", ")
                    );
                    println!(
                        "тренер {}: сдвиг стиля {} раз",
                        ["A", "B"][k],
                        s.style_shifts[k]
                    );
                    println!(
                        "перерыв {}: {}",
                        ["A", "B"][k],
                        if s.halftime_applied[k] {
                            "анализ выполнен"
                        } else {
                            "без анализа"
                        }
                    );
                }
                let r = s.runs_started[k];
                println!(
                    "рывки {}: за спину {}, наложение {}, открывание {}, получено {}",
                    ["A", "B"][k],
                    r[0],
                    r[1],
                    r[2],
                    s.runs_received[k]
                );
                println!(
                    "стандарты {}: ауты {} (успешных {}), от ворот {} (коротких {}, длинных {})",
                    ["A", "B"][k],
                    s.restarts[2][k],
                    s.restart_first_pass_ok[2][k],
                    s.restarts[1][k],
                    s.goal_kicks_short[k],
                    s.goal_kicks_long[k]
                );
                let cd = s.corner_deliveries[k];
                println!(
                    "угловые {}: {} (ближняя {}, дальняя {}, пенальти-спот {}, короткие {}, откат {}), верховые выиграно {}, удары головой {}, голов с углового {}",
                    ["A", "B"][k],
                    s.corners[k],
                    cd[0],
                    cd[1],
                    cd[2],
                    cd[3],
                    cd[4],
                    s.aerial_duels[k],
                    s.header_shots[k],
                    s.goals_from_corners[k]
                );
                println!(
                    "штрафные {}: прямых {} (ударов {}, голов {}), непрямых {}",
                    ["A", "B"][k],
                    s.free_kicks[0][k],
                    s.fk_shots[k],
                    s.fk_goals[k],
                    s.free_kicks[1][k]
                );
                println!(
                    "пенальти {}: назначено {} (голов {}, сейвов {}, мимо {})",
                    ["A", "B"][k],
                    s.penalties[k],
                    s.penalty_goals[k],
                    s.penalty_saved[1 - k],
                    s.penalty_missed[k]
                );
            }
            let tel = *m.telemetry();
            let ratio = |a: u64, b: u64| if b == 0 { 0.0 } else { a as f32 / b as f32 };
            let p = &tel.pathology;
            for k in 0..2 {
                println!(
                    "патологии {}: дрожание {:.2}, рой {:.2}, макс пинг-понг {}, макс залипание {:.1} с, пустая штрафная {:.0}%, голов без удара {}, вратарь далеко {:.0}%, длинные пасы {:.0}%, растяжение 40 м {:.1} с",
                    ["A", "B"][k],
                    ratio(
                        p.jitter_reversals[k] as u64,
                        p.jitter_samples[k] as u64
                    ),
                    ratio(p.swarm_sum, p.swarm_samples as u64),
                    p.max_pingpong,
                    p.max_stuck_s,
                    100.0 * ratio(p.empty_box_hits[k] as u64, p.empty_box_samples[k] as u64),
                    p.goals_without_shot,
                    100.0 * ratio(p.keeper_far_samples[k] as u64, p.keeper_samples[k] as u64),
                    100.0 * ratio(p.long_pass_ok[k] as u64, p.long_pass_att[k] as u64),
                    p.stretch_run_max_s[k][1]
                );
            }
            let slots = fsim_core::team_play::SLOTS;
            for k in 0..2 {
                let base = k * slots;
                let (mut sum_m, mut max_ms) = (0.0f32, 0.0f32);
                for i in 1..slots {
                    sum_m += tel.dist_m[base + i];
                    max_ms = max_ms.max(tel.max_speed_ms[base + i]);
                }
                let mean_km = sum_m / (slots - 1) as f32 / 1000.0;
                println!(
                    "телеметрия {}: голы по 15-мин {:?}, зоны ударов {:?}, средняя дистанция полевых {mean_km:.1} км, макс скорость {max_ms:.1} м/с",
                    ["A", "B"][k], tel.goals_by_bucket[k], tel.shot_zone[k]
                );
            }
            println!(
                "выходов мяча за линии {}, голов {}:{}",
                s.out_of_play, s.goals[0], s.goals[1]
            );
            for k in 0..2 {
                println!(
                    "{}: ударов {} (в створ {}, блок {}, сейвов вратаря {}), xG {:.2}",
                    ["A", "B"][k],
                    s.shots[k],
                    s.shots_on_target[k],
                    s.blocks[1 - k],
                    s.saves[k],
                    s.xg[k]
                );
                println!(
                    "{}: вратарь — выходов {} (выиграно {}), ловли {}, отбивы {}, ввод: руки {} / низом {} / дальний {}",
                    ["A", "B"][k],
                    s.keeper_rushes[k],
                    s.keeper_rush_wins[k],
                    s.keeper_claims[k],
                    s.keeper_punches[k],
                    s.keeper_throws[k],
                    s.keeper_short[k],
                    s.keeper_long[k]
                );
            }
            let cal: Vec<String> = s
                .pass_calibration
                .iter()
                .enumerate()
                .filter(|(_, c)| c[0] > 0)
                .map(|(i, c)| {
                    format!(
                        "{}–{}%: {}/{} ({:.0}%)",
                        i * 10,
                        i * 10 + 10,
                        c[1],
                        c[0],
                        100.0 * c[1] as f32 / c[0] as f32
                    )
                })
                .collect();
            println!(
                "калибровка паса (ожидание: принято/попыток): {}",
                cal.join(", ")
            );
            let d = s.decisions;
            println!(
                "решения: пас в ноги {}, в пространство {}, за спину {}, длинный {}, ведение {}, укрывание {}, вынос {}, удар {}",
                d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]
            );
            for (i, name) in [
                "в ноги",
                "в пространство",
                "за спину",
                "длинный",
                "",
                "",
                "вынос",
            ]
            .iter()
            .enumerate()
            {
                if s.pass_attempts[i] > 0 {
                    println!(
                        "  {name}: попыток {}, принято {} ({:.0}%), ожидалось {:.0}%",
                        s.pass_attempts[i],
                        s.pass_completed[i],
                        100.0 * s.pass_completed[i] as f32 / s.pass_attempts[i] as f32,
                        100.0 * s.pass_expected[i] / s.pass_attempts[i] as f32
                    );
                    let f = s.pass_fail[i];
                    println!("    провалы: перехват {}, плохой приём партнёра {}, плохой приём соперника {}, за линию {}", f[0], f[1], f[2], f[3]);
                }
            }
            let dyn_state = m.dynamics();
            for k in 0..2 {
                println!(
                    "динамика {}: усталость сред. {:.2}, мораль {:.2}, уверенность {:.2}",
                    ["A", "B"][k],
                    dyn_state.mean_outfield_fatigue(k),
                    dyn_state.morale[k],
                    dyn_state.mean_confidence(k)
                );
            }
        }
        Cmd::Batch {
            n,
            threads,
            seed,
            style_a,
            style_b,
            formation_a,
            formation_b,
            quality,
            home,
            coach,
            json,
            records: records_path,
            report,
            check_budget,
            dir,
        } => {
            let cfg = Config::load_dir(&dir)?;
            let gen = GenConfig::from_json(&std::fs::read_to_string(dir.join("generator.json"))?)?;
            let home = match home.as_str() {
                "none" => fsim_analysis::runner::HomeMode::None,
                "alternate" => fsim_analysis::runner::HomeMode::Alternate,
                "A" => fsim_analysis::runner::HomeMode::A,
                _ => fsim_analysis::runner::HomeMode::B,
            };
            if check_budget {
                let n = n.unwrap_or(48);
                let threads = threads.unwrap_or_else(|| {
                    fsim_analysis::budget::available_threads(cfg.perf.batch_cores)
                });
                let spec = fsim_analysis::runner::BatchSpec {
                    n,
                    seed0: seed,
                    style_a,
                    style_b,
                    formation_a,
                    formation_b,
                    quality,
                    home,
                    coach,
                    tweak: fsim_analysis::runner::Tweak::default(),
                };
                let timing = fsim_analysis::budget::measure_batch(
                    &spec,
                    &cfg,
                    &gen,
                    &cfg.formations,
                    threads,
                )?;
                let projected = timing.projected_min(cfg.perf.batch_matches, cfg.perf.batch_cores);
                println!(
                    "бюджет пакета: {} матчей за {:.2} с (потоков {}), {:.4} с/матч/ядро; проекция {:.2} мин при бюджете {:.2} мин",
                    timing.n,
                    timing.elapsed_s,
                    timing.threads,
                    timing.per_core_s(),
                    projected,
                    cfg.perf.batch_budget_min
                );
                if projected > cfg.perf.batch_budget_min {
                    return Err(format!(
                        "проекция пакета {projected:.2} мин дольше бюджета {:.2} мин",
                        cfg.perf.batch_budget_min
                    )
                    .into());
                }
                return Ok(());
            }
            let n = n.unwrap_or(200);
            let threads = threads.unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map(|v| v.get())
                    .unwrap_or(1)
            });
            let spec = fsim_analysis::runner::BatchSpec {
                n,
                seed0: seed,
                style_a,
                style_b,
                formation_a,
                formation_b,
                quality,
                home,
                coach,
                tweak: fsim_analysis::runner::Tweak::default(),
            };
            let targets = fsim_analysis::targets::Targets::embedded()?;
            let start = std::time::Instant::now();
            let records =
                fsim_analysis::runner::run_batch(&spec, &cfg, &gen, &cfg.formations, threads)?;
            if let Some(path) = &records_path {
                let rows: Vec<serde_json::Value> = records
                    .iter()
                    .map(|r| {
                        serde_json::json!({
                            "seed": r.seed, "goals": r.goals, "shots": r.shots,
                            "sot": r.shots_on_target, "xg": r.xg, "passes": r.passes,
                            "passes_ok": r.passes_ok, "fouls": r.fouls, "yellows": r.yellows,
                            "reds": r.reds, "offsides": r.offsides, "corners": r.corners,
                            "home": r.home,
                        })
                    })
                    .collect();
                std::fs::write(path, serde_json::to_string(&rows)?)?;
            }
            let elapsed = start.elapsed().as_secs_f64();
            let per_s = if elapsed > 0.0 {
                records.len() as f64 / elapsed
            } else {
                0.0
            };
            println!(
                "пакет: {} матчей за {:.2} с ({per_s:.1} матчей/с, потоков {threads})",
                records.len(),
                elapsed
            );
            let v = fsim_analysis::validation::validate(&records, &targets);
            println!(
                "{:<30} {:>14} {:>10} {:>10} {:>8}",
                "метрика", "цель", "факт", "95% CI", "статус"
            );
            for a in &v.aggregates {
                match (a.value, a.ci, a.status) {
                    (Some(value), Some(ci), Some(st)) => println!(
                        "{:<30} {:>14} {:>10.3} {:>10.3} {:>8}",
                        a.label,
                        format!("{:.2}–{:.2}", a.lo, a.hi),
                        value,
                        ci,
                        st.label()
                    ),
                    _ => println!(
                        "{:<30} {:>14} {:>10} {:>10} {:>8}",
                        a.label,
                        format!("{:.2}–{:.2}", a.lo, a.hi),
                        "—",
                        "—",
                        "н/д"
                    ),
                }
            }
            println!("\nраспределения");
            println!("{:<24} {:>8} {:>8} {:>8}", "id", "KS", "W1", "статус");
            for d in &v.distributions {
                println!(
                    "{:<24} {:>8.3} {:>8.3} {:>8}",
                    d.id,
                    d.ks,
                    d.w1,
                    d.status.label()
                );
            }
            println!("\nдиапазоны");
            println!("{:<28} {:>10} {:>14} {:>8}", "id", "факт", "цель", "статус");
            for r in &v.ranges {
                let fact = r.value.map_or("—".to_string(), |x| format!("{x:.3}"));
                let st = r.status.map_or("н/д", |s| s.label());
                println!(
                    "{:<28} {:>10} {:>14} {:>8}",
                    r.id,
                    fact,
                    format!("{:.2}–{:.2}", r.lo, r.hi),
                    st
                );
            }
            println!("\nфизика по позициям");
            println!(
                "{:<12} {:>12} {:>10} {:>12}",
                "группа", "дистанция,км", "спринты", "макс.,м/с"
            );
            for p in &v.physics {
                println!(
                    "{:<12} {:>12.2} {:>10.1} {:>12.2}",
                    p.group, p.dist_km, p.sprints, p.max_speed_ms
                );
            }
            println!("\nпорядки");
            for o in &v.orderings {
                println!("{:<42} {:>6}", o.label, if o.ok { "ok" } else { "нет" });
            }
            println!("\nпатологии");
            for p in &v.pathologies {
                let mark = if p.status == fsim_analysis::validation::PathStatus::Red {
                    "!"
                } else {
                    " "
                };
                println!(
                    "{mark} {:<32} {:>8.3} {:>8.3} {:>6}",
                    p.label,
                    p.value,
                    p.max,
                    p.status.label()
                );
            }
            println!(
                "не измерено: Фаворит не выигрывает — нужны неравные по качеству составы (вне m7-004)"
            );
            println!("\nотклонений: {}", v.deviations.len());
            if let Some(path) = json {
                std::fs::write(path, serde_json::to_string_pretty(&v)?)?;
            }
            if let Some(path) = report {
                let meta = report_meta(&spec, threads, elapsed);
                fsim_analysis::report::write_report(&path, &meta, &v)?;
                println!("отчёт: {}", path.display());
            }
        }
        Cmd::Perf { update, dir } => {
            let cfg = Config::load_dir(&dir)?;
            let gen = GenConfig::from_json(&std::fs::read_to_string(dir.join("generator.json"))?)?;
            let path = std::path::Path::new("data/perf/baseline.json");
            let current = measure_perf(&cfg, &gen)?;
            if update {
                fsim_analysis::budget::write_baseline(path, &current)?;
                println!(
                    "базовая линия записана: полный матч {:.4} с, пакет/ядро {:.4} с",
                    current.full_match_s, current.batch_core_s
                );
                return Ok(());
            }
            let Some(baseline) = fsim_analysis::budget::read_baseline(path)? else {
                fsim_analysis::budget::write_baseline(path, &current)?;
                println!("baseline created: {}", path.display());
                println!(
                    "полный матч {:.4} с, пакет/ядро {:.4} с",
                    current.full_match_s, current.batch_core_s
                );
                return Ok(());
            };
            let limit = cfg.perf.full_match_regression_pct;
            let mut best = current;
            let mut ds = fsim_analysis::budget::regressions(&baseline, &best, limit);
            for _ in 0..2 {
                if ds.iter().all(|d| !d.failed) {
                    break;
                }
                let again = measure_perf(&cfg, &gen)?;
                best = fsim_analysis::budget::best_baseline(&best, &again);
                ds = fsim_analysis::budget::regressions(&baseline, &best, limit);
            }
            print_delta("полный матч", &ds[0]);
            print_delta("пакет/ядро", &ds[1]);
            if ds.iter().any(|d| d.failed) {
                return Err(format!("регрессия выше порога {limit:.1}%").into());
            }
            println!("регрессии нет");
        }
        Cmd::Validate {
            n,
            threads,
            seed,
            style_a,
            style_b,
            formation_a,
            formation_b,
            quality,
            home,
            coach,
            out,
            strict,
            dir,
        } => {
            let cfg = Config::load_dir(&dir)?;
            let gen = GenConfig::from_json(&std::fs::read_to_string(dir.join("generator.json"))?)?;
            let home = match home.as_str() {
                "none" => fsim_analysis::runner::HomeMode::None,
                "alternate" => fsim_analysis::runner::HomeMode::Alternate,
                "A" => fsim_analysis::runner::HomeMode::A,
                _ => fsim_analysis::runner::HomeMode::B,
            };
            let threads = threads.unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map(|v| v.get())
                    .unwrap_or(1)
            });
            let spec = fsim_analysis::runner::BatchSpec {
                n,
                seed0: seed,
                style_a,
                style_b,
                formation_a,
                formation_b,
                quality,
                home,
                coach,
                tweak: fsim_analysis::runner::Tweak::default(),
            };
            let targets = fsim_analysis::targets::Targets::embedded()?;
            let start = std::time::Instant::now();
            let records =
                fsim_analysis::runner::run_batch(&spec, &cfg, &gen, &cfg.formations, threads)?;
            let elapsed = start.elapsed().as_secs_f64();
            let v = fsim_analysis::validation::validate(&records, &targets);
            let per_s = if elapsed > 0.0 {
                records.len() as f64 / elapsed
            } else {
                0.0
            };
            let red = v
                .pathologies
                .iter()
                .filter(|p| p.status == fsim_analysis::validation::PathStatus::Red)
                .count();
            let meta = report_meta(&spec, threads, elapsed);
            fsim_analysis::report::write_report(&out, &meta, &v)?;
            println!(
                "валидация: {} матчей за {:.2} с ({per_s:.1} матчей/с, потоков {threads})",
                records.len(),
                elapsed
            );
            println!(
                "отклонений: {}, красных патологий: {red}",
                v.deviations.len()
            );
            println!("отчёт: {}", out.display());
            if strict && red > 0 {
                return Err(format!("--strict: красных патологий {red}").into());
            }
        }
        Cmd::Sensitivity {
            factor,
            all,
            low,
            high,
            n,
            threads,
            style,
            seed,
            out,
            dir,
        } => {
            let cfg = Config::load_dir(&dir)?;
            let gen = GenConfig::from_json(&std::fs::read_to_string(dir.join("generator.json"))?)?;
            let sens = fsim_analysis::sensitivity::Sensitivity::embedded()?;
            let threads = threads.unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map(|v| v.get())
                    .unwrap_or(1)
            });
            let base = fsim_analysis::runner::BatchSpec {
                n: n.unwrap_or(if all { 100 } else { 300 }),
                seed0: seed,
                style_a: style.clone(),
                style_b: style,
                ..fsim_analysis::runner::BatchSpec::default()
            };
            let ctx = fsim_analysis::sensitivity::run::RunCtx {
                cfg: &cfg,
                gen_cfg: &gen,
                formations: &cfg.formations,
                sens: &sens,
                threads,
            };
            let start = std::time::Instant::now();
            if all {
                let runs = fsim_analysis::sensitivity::run_all(&base, &ctx)?;
                fsim_analysis::sensitivity::text::print_summary(&runs);
                let path = out.unwrap_or_else(|| PathBuf::from("data/reports/sensitivity.html"));
                let meta = fsim_analysis::sensitivity::html::SensitivityMeta {
                    n: base.n,
                    seed0: seed,
                    threads,
                    elapsed_s: start.elapsed().as_secs_f64(),
                };
                fsim_analysis::sensitivity::html::write_report(&path, &runs, &meta)?;
                println!("отчёт: {}", path.display());
            } else {
                let Some(name) = factor else {
                    return Err("нужен --factor <f> или --all".into());
                };
                let factor = fsim_analysis::sensitivity::Factor::parse(&name)?;
                let (lo, hi) = sens.defaults(&factor);
                let low = low.unwrap_or(lo);
                let high = high.unwrap_or(hi);
                let run = fsim_analysis::sensitivity::run_factor(&factor, low, high, &base, &ctx)?;
                fsim_analysis::sensitivity::text::print_factor(&run);
                if let Some(path) = out {
                    let meta = fsim_analysis::sensitivity::html::SensitivityMeta {
                        n: base.n,
                        seed0: seed,
                        threads,
                        elapsed_s: start.elapsed().as_secs_f64(),
                    };
                    fsim_analysis::sensitivity::html::write_report(&path, &[run], &meta)?;
                    println!("отчёт: {}", path.display());
                }
            }
        }
        Cmd::Calibrate {
            config,
            dir,
            out,
            eval,
            generations,
            resume,
            threads,
        } => {
            use fsim_analysis::calibrate as cal;
            let calib = cal::Calibration::from_file(&config)?;
            let threads = threads.unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map(|v| v.get())
                    .unwrap_or(1)
            });
            if eval {
                let values = cal::initial_norm(&calib, &dir)?;
                let evaluator = cal::Evaluator::new(&calib, &dir, threads)?;
                let (v_train, b_train) = evaluator.evaluate_validation(
                    &values,
                    calib.eval.seed0,
                    calib.eval.matches_per_pair,
                    calib.eval.seed_stride,
                )?;
                println!("обучение (поколение 0):");
                cal::print_eval(&v_train, &b_train, &calib.weights);
                let (v_hold, b_hold) = evaluator.evaluate_validation(
                    &values,
                    calib.holdout.seed0,
                    calib.holdout.matches_per_pair,
                    calib.eval.seed_stride,
                )?;
                println!("holdout:");
                cal::print_eval(&v_hold, &b_hold, &calib.weights);
            } else {
                let limit = generations.unwrap_or(calib.cmaes.max_generations);
                if limit == 0 {
                    return Err("--generations: нужно больше нуля".into());
                }
                let report = cal::run_search(&calib, &dir, &out, limit, resume, threads)?;
                print_calibration(&calib, &report);
            }
        }
        Cmd::GenSquads {
            seed,
            formation,
            quality,
            dir,
            out,
        } => {
            let cfg = Config::load_dir(&dir)?;
            let gen = GenConfig::from_json(&std::fs::read_to_string(dir.join("generator.json"))?)?;
            let (a, b) = generate_equal_pair(&gen, &cfg.formations, seed, &formation, quality)?;
            std::fs::create_dir_all(&out)?;
            for squad in [&a, &b] {
                let path = out.join(format!("{}_{}_{}.json", squad.name, formation, seed));
                std::fs::write(&path, serde_json::to_string_pretty(squad)?)?;
                println!("{}", path.display());
            }
        }
    }
    Ok(())
}

fn print_calibration(
    calib: &fsim_analysis::calibrate::Calibration,
    r: &fsim_analysis::calibrate::SearchReport,
) {
    use fsim_analysis::calibrate::absolute;
    println!("базовая линия -> лучшее (поколений {}):", r.generations);
    println!("{:<12}{:>14}{:>14}", "", "базовая", "лучшая");
    println!(
        "{:<12}{:>14.6}{:>14.6}",
        "обучение", r.baseline_train, r.best_train
    );
    println!(
        "{:<12}{:>14.6}{:>14.6}",
        "holdout", r.baseline_holdout, r.best_holdout
    );
    println!("параметры (старое -> новое):");
    let old = absolute(calib, &r.initial);
    let new = absolute(calib, &r.best);
    for ((p, a), b) in calib.params.iter().zip(old).zip(new) {
        println!("  {}.{}: {a:.4} -> {b:.4}", p.file, p.path);
    }
}

fn home_label(home: fsim_analysis::runner::HomeMode) -> &'static str {
    use fsim_analysis::runner::HomeMode;
    match home {
        HomeMode::None => "нет",
        HomeMode::Alternate => "по очереди",
        HomeMode::A => "A",
        HomeMode::B => "B",
    }
}

fn report_meta(
    spec: &fsim_analysis::runner::BatchSpec,
    threads: usize,
    elapsed_s: f64,
) -> fsim_analysis::report::ReportMeta {
    fsim_analysis::report::ReportMeta {
        title: format!("Валидация: {} против {}", spec.style_a, spec.style_b),
        n: spec.n,
        seed0: spec.seed0,
        style_a: spec.style_a.clone(),
        style_b: spec.style_b.clone(),
        formation_a: spec.formation_a.clone(),
        formation_b: spec.formation_b.clone(),
        home: home_label(spec.home).to_string(),
        coach: spec.coach,
        threads,
        elapsed_s,
    }
}

fn print_delta(name: &str, d: &fsim_analysis::budget::Delta) {
    println!(
        "{name}: базовая линия {:.4} с, текущая {:.4} с, {:+.1}%",
        d.baseline, d.current, d.pct
    );
}

/// Замеры базовой линии: полный матч seed 1 и пакет/ядро при n = 24.
fn measure_perf(
    cfg: &Config,
    gen: &GenConfig,
) -> Result<fsim_analysis::budget::Baseline, Box<dyn std::error::Error>> {
    let full_match_s = measure_full_match(cfg)?;
    let threads = fsim_analysis::budget::available_threads(cfg.perf.batch_cores);
    let spec = fsim_analysis::runner::BatchSpec {
        n: 24,
        ..Default::default()
    };
    let timing = fsim_analysis::budget::measure_batch(&spec, cfg, gen, &cfg.formations, threads)?;
    Ok(fsim_analysis::budget::Baseline {
        full_match_s,
        batch_core_s: timing.per_core_s(),
    })
}

/// Минимум из пяти полных матчей seed 1 после прогрева.
fn measure_full_match(cfg: &Config) -> Result<f64, Box<dyn std::error::Error>> {
    let style_a = cfg
        .styles
        .get("positional")
        .ok_or("стиль `positional` не найден")?;
    let style_b = cfg
        .styles
        .get("gegenpress")
        .ok_or("стиль `gegenpress` не найден")?;
    let a = TeamSetup::uniform(cfg, "4-3-3", style_a, cfg.sandbox.uniform_attr)?;
    let b = TeamSetup::uniform(cfg, "4-3-3", style_b, cfg.sandbox.uniform_attr)?;
    full_match_once(cfg, &a, &b)?;
    let mut best = f64::INFINITY;
    for _ in 0..5 {
        best = best.min(full_match_once(cfg, &a, &b)?);
    }
    Ok(best)
}

fn full_match_once(
    cfg: &Config,
    a: &TeamSetup,
    b: &TeamSetup,
) -> Result<f64, Box<dyn std::error::Error>> {
    let mut m = LiveMatch::with_context(
        1,
        cfg,
        [a.clone(), b.clone()],
        cfg.context.default,
        NoopSink,
    );
    let start = std::time::Instant::now();
    m.run_full();
    Ok(start.elapsed().as_secs_f64())
}
