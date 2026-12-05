//! Window/event loop wiring only (cloned from arkanoid's `main.rs`; see
//! docs/megablast.md Architecture). Owner: bootstrap -- fixed for the
//! whole build; no wave task edits this file.
//!
//! A thin binary over the `megablast` library crate (`src/lib.rs`), which
//! owns the simulation and renderer so the headless studio tools in
//! `src/bin/` drive exactly the same code (see docs/TOOLING.md).
//!
//! Live playtest flags (see `USAGE` and scripts/playtest-live.sh):
//! `--autoplay` lets the `playtest::Autopilot` bot drive input in the real
//! window loop (one bot decision per simulation tick, so a seeded autoplay
//! session plays exactly like `simbot` with the same seed and skill), and
//! `--exit-after` quits cleanly after N wall-clock seconds, printing the
//! frame rate achieved.

use std::collections::HashSet;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use megablast::audio::Audio;
use megablast::events;
use megablast::game::{Game, Input};
use megablast::playtest::{Autopilot, Skill};
use megablast::render::{RenderState, Renderer};
use megablast::splash;
use megablast::{FIXED_DT, TICKS_PER_SECOND};

const LOGICAL_WIDTH: u32 = 600;
const LOGICAL_HEIGHT: u32 = 800;

/// Cap on ticks run per frame -- avoids the "spiral of death" after a
/// long stall (window drag, debugger pause) by dropping the extra time
/// instead of trying to catch up indefinitely.
const MAX_TICKS_PER_FRAME: u32 = 10;

const USAGE: &str = "\
usage: megablast [--autoplay] [--seed N] [--skill novice|average|expert]
                 [--exit-after SECONDS] [--max-fps N]

  --autoplay          the autopilot bot plays (keyboard input is ignored)
  --seed N            seed the game (and bot) for a reproducible run
  --skill S           autopilot skill with --autoplay (default expert)
  --exit-after S      quit after S wall-clock seconds and print the fps
  --max-fps N         cap rendering at N frames/s (for displays without vsync,
                      e.g. Xvfb, where juice timing assumes ~60 fps; 0 = off)

environment: MEGABLAST_AUTOPLAY=0|1|novice|average|expert, MEGABLAST_SEED=N,
MEGABLAST_EXIT_AFTER=S, MEGABLAST_MAX_FPS=N (command-line flags win)";

/// Command-line / environment options for live playtests.
#[derive(Debug, Default, PartialEq)]
struct Options {
    autoplay: Option<Skill>,
    seed: Option<u64>,
    exit_after: Option<Duration>,
    /// `--max-fps` as the minimum time between frames (`None` = uncapped).
    frame_period: Option<Duration>,
}

impl Options {
    /// Parses `args` (without the program name) over the `MEGABLAST_*`
    /// variables `env` returns; flags win. `Err("")` means `--help`.
    fn parse(args: &[String], env: impl Fn(&str) -> Option<String>) -> Result<Options, String> {
        let mut o = Options::default();
        let env = |k: &str| env(k).filter(|v| !v.is_empty());
        if let Some(v) = env("MEGABLAST_AUTOPLAY") {
            o.autoplay = autoplay_env(&v)?;
        }
        if let Some(v) = env("MEGABLAST_SEED") {
            o.seed = Some(num(&v, "MEGABLAST_SEED")?);
        }
        if let Some(v) = env("MEGABLAST_EXIT_AFTER") {
            o.exit_after = Some(seconds(&v, "MEGABLAST_EXIT_AFTER")?);
        }
        if let Some(v) = env("MEGABLAST_MAX_FPS") {
            o.frame_period = frame_period(&v, "MEGABLAST_MAX_FPS")?;
        }
        let mut skill = None;
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            let mut value = |name: &str| {
                it.next()
                    .cloned()
                    .ok_or_else(|| format!("{name} needs a value"))
            };
            match arg.as_str() {
                "--autoplay" => o.autoplay = Some(o.autoplay.unwrap_or(Skill::Expert)),
                "--seed" => o.seed = Some(num(&value("--seed")?, "--seed")?),
                "--skill" => skill = Some(value("--skill")?.parse::<Skill>()?),
                "--max-fps" => o.frame_period = frame_period(&value("--max-fps")?, "--max-fps")?,
                "--exit-after" => {
                    o.exit_after = Some(seconds(&value("--exit-after")?, "--exit-after")?)
                }
                "-h" | "--help" => return Err(String::new()),
                other => return Err(format!("unknown argument '{other}'")),
            }
        }
        if let Some(s) = skill {
            if o.autoplay.is_none() {
                return Err("--skill only applies with --autoplay (or MEGABLAST_AUTOPLAY)".into());
            }
            o.autoplay = Some(s);
        }
        Ok(o)
    }
}

fn num<T: std::str::FromStr>(s: &str, name: &str) -> Result<T, String> {
    s.parse()
        .map_err(|_| format!("{name}: '{s}' is not a valid number"))
}

/// `MEGABLAST_AUTOPLAY`: off (`0`/`false`/`no`/`off`), on at the default
/// skill (`1`/`true`/`yes`/`on`), or a skill name. Anything else is an
/// error rather than silently turning the bot on.
fn autoplay_env(v: &str) -> Result<Option<Skill>, String> {
    match v.to_ascii_lowercase().as_str() {
        "0" | "false" | "no" | "off" => Ok(None),
        "1" | "true" | "yes" | "on" => Ok(Some(Skill::Expert)),
        other => other
            .parse()
            .map(Some)
            .map_err(|e| format!("MEGABLAST_AUTOPLAY: {e}")),
    }
}

/// A non-negative, finite number of seconds (`Duration` panics otherwise).
fn seconds(s: &str, name: &str) -> Result<Duration, String> {
    Duration::try_from_secs_f64(num(s, name)?)
        .map_err(|_| format!("{name}: '{s}' is not a valid number of seconds"))
}

/// `--max-fps N` as a frame period; `N <= 0` means uncapped (the live
/// script's `-f 0`).
fn frame_period(s: &str, name: &str) -> Result<Option<Duration>, String> {
    let fps: f64 = num(s, name)?;
    if fps.is_nan() || fps <= 0.0 {
        return Ok(None);
    }
    Duration::try_from_secs_f64(1.0 / fps)
        .map(Some)
        .map_err(|_| format!("{name}: '{s}' is not a usable frame rate"))
}

/// Frame-rate bookkeeping for `--exit-after` / autoplay reports.
struct Stats {
    started: Instant,
    frames: u64,
    ticks: u64,
}

struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    /// Why the window/renderer could not be created (reported by `main`).
    startup_error: Option<String>,
    game: Game,
    input: Input,
    /// Keys currently held.
    held: HashSet<KeyCode>,
    accumulator: f32,
    last_update: Instant,
    render_prev: RenderState,
    render_alpha: f32,
    /// Events from every tick run this frame, for the renderer's juice
    /// (Wave 5) -- cleared after each `RedrawRequested`, unlike arkanoid
    /// (which has no visual event consumer yet).
    /// Each stamped with `Game.world_ticks` (§14.2 #1).
    frame_events: Vec<(u64, events::GameEvent)>,
    /// Where the high score and settings persist; `None` for autoplay
    /// runs, which must not touch the player's records.
    save_path: Option<PathBuf>,
    /// `--autoplay`: the bot replaces keyboard input, one decision per
    /// tick.
    autopilot: Option<Autopilot>,
    /// The attract demo's player (Expert, fixed seed; §12), while
    /// `Game.attract` is set.
    attract_bot: Option<Autopilot>,
    exit_after: Option<Duration>,
    /// `--max-fps`: minimum time between frames, and when the next is due.
    frame_period: Option<Duration>,
    next_frame: Instant,
    stats: Stats,
    /// Soundtrack and effects (docs/AUDIO.md); silent for autoplay runs.
    audio: Audio,
    /// The Bash Games splash while it plays, before the title
    /// (docs/SPLASH.md); `None` once it is over or skipped.
    splash: Option<SplashRun>,
}

/// A splash under way, and when its first frame was drawn: the clock, and
/// the sting, start there so the two keep time.
struct SplashRun {
    splash: splash::Splash<'static>,
    started: Option<Instant>,
}

/// The splash to start with: none for autoplay runs, with
/// `MEGABLAST_SPLASH=off`, or when its pack cannot be read (the game then
/// simply starts at its title).
fn start_splash(options: &Options, reduced_motion: bool) -> Option<SplashRun> {
    if options.autoplay.is_some() || !splash::enabled() {
        return None;
    }
    match splash::Pack::parse(splash::PACK) {
        Ok(pack) => Some(SplashRun {
            splash: splash::Splash::new(pack, reduced_motion),
            started: None,
        }),
        Err(err) => {
            eprintln!("megablast: splash: {err}; starting at the title");
            None
        }
    }
}

impl App {
    fn new(options: &Options) -> Self {
        let mut game = options.seed.map_or_else(Game::new, Game::with_seed);
        let save_path = options.autoplay.is_none().then(save_path).flatten();
        if let Some(save) = save_path.as_deref().and_then(Save::load) {
            (game.high_score, game.volume, game.effects_reduced) =
                (save.high_score, save.volume, save.effects_reduced);
        }
        let autopilot = options
            .autoplay
            .map(|skill| Autopilot::new(options.seed.unwrap_or(1), skill));
        Self {
            window: None,
            renderer: None,
            startup_error: None,
            render_prev: RenderState::from(&game),
            game,
            input: Input::default(),
            held: HashSet::new(),
            accumulator: 0.0,
            last_update: Instant::now(),
            render_alpha: 0.0,
            frame_events: Vec::new(),
            save_path,
            autopilot,
            attract_bot: None,
            exit_after: options.exit_after,
            frame_period: options.frame_period,
            next_frame: Instant::now(),
            stats: Stats {
                started: Instant::now(),
                frames: 0,
                ticks: 0,
            },
            audio: Audio::open(options.autoplay.is_none()),
            splash: None,
        }
    }

    /// One-line summary printed on exit for live playtests.
    fn report(&self) -> String {
        let secs = self.stats.started.elapsed().as_secs_f64();
        let fps = self.stats.frames as f64 / secs.max(f64::EPSILON);
        let adapter = self
            .renderer
            .as_ref()
            .map_or("none".to_string(), |r| r.adapter_info().name.clone());
        let state = format!("{:?}", self.game.state).to_lowercase();
        format!(
            "megablast: {} frames in {secs:.1} s = {fps:.1} fps; {} ticks ({:.1} sim s); \
             state={state} sector={} score={} lives={}; adapter=\"{adapter}\"",
            self.stats.frames,
            self.stats.ticks,
            self.stats.ticks as f64 / TICKS_PER_SECOND as f64,
            self.game.sector,
            self.game.score,
            self.game.lives,
        )
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // resumed can fire more than once (e.g. suspend/resume on some
        // platforms); only create the window/renderer the first time.
        if self.window.is_some() {
            return;
        }

        let attributes = Window::default_attributes()
            .with_title("megablast")
            .with_inner_size(LogicalSize::new(LOGICAL_WIDTH, LOGICAL_HEIGHT))
            // ART_DIRECTION §7.7: scale 0.75 keeps LABEL text >= 8.25 px.
            .with_min_inner_size(LogicalSize::new(450.0, 600.0))
            .with_resizable(true);
        // No display / no usable GPU: report and quit instead of panicking.
        let started = event_loop
            .create_window(attributes)
            .map_err(|e| format!("failed to create window: {e}"))
            .map(Arc::new)
            .and_then(|window| Renderer::try_new(Arc::clone(&window)).map(|r| (window, r)));
        let (window, renderer) = match started {
            Ok(started) => started,
            Err(e) => {
                self.startup_error = Some(e);
                event_loop.exit();
                return;
            }
        };

        self.renderer = Some(renderer);
        self.window = Some(window);
        self.last_update = Instant::now();
        self.stats.started = Instant::now();

        // Poll (not Wait): the loop must keep ticking/rendering on its
        // own schedule rather than only reacting to OS input events.
        event_loop.set_control_flow(ControlFlow::Poll);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(window) = &self.window else {
            return;
        };
        if window.id() != window_id {
            return;
        }

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(size);
                }
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key,
                        state,
                        ..
                    },
                is_synthetic: false,
                ..
            } => {
                // While the splash plays, a key press skips it and does
                // nothing else.
                if self.splash.is_some() {
                    if state == ElementState::Pressed {
                        self.end_splash(true);
                    }
                    return;
                }
                self.set_input_key(physical_key, state);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            } if self.splash.is_some() => self.end_splash(true),
            WindowEvent::RedrawRequested if self.splash.is_some() => self.draw_splash(),
            WindowEvent::RedrawRequested => {
                self.stats.frames += 1;
                if let Some(renderer) = &mut self.renderer {
                    renderer.render(
                        &self.render_prev,
                        &self.game,
                        self.render_alpha,
                        &self.frame_events,
                    );
                }
                self.frame_events.clear();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(window) = &self.window else {
            return;
        };
        if self
            .exit_after
            .is_some_and(|limit| self.stats.started.elapsed() >= limit)
        {
            event_loop.exit();
            return;
        }
        if let Some(period) = self.frame_period {
            // Frame cap: sleep until the next frame is due instead of
            // polling (the accumulator below catches the sim up).
            let now = Instant::now();
            if now < self.next_frame {
                event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
                return;
            }
            self.next_frame = (self.next_frame + period).max(now);
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
        }

        let now = Instant::now();
        // The game waits behind the splash: no ticks, so the title and its
        // music start when the splash is over.
        if self.splash.is_some() {
            self.last_update = now;
            window.request_redraw();
            return;
        }
        self.accumulator += now.duration_since(self.last_update).as_secs_f32();
        self.last_update = now;

        // Anchor for this frame's interpolation: state as of before any
        // of this frame's ticks run.
        self.render_prev = RenderState::from(&self.game);

        let mut ticks = 0;
        while self.accumulator >= FIXED_DT && ticks < MAX_TICKS_PER_FRAME {
            if let Some(bot) = &mut self.autopilot {
                self.input = bot.input(&self.game);
            }
            let input = if self.game.attract {
                let bot = self.attract_bot.get_or_insert_with(|| {
                    Autopilot::new(megablast::game::flow::ATTRACT_SEED, Skill::Expert)
                });
                bot.input(&self.game)
            } else {
                self.attract_bot = None;
                self.input
            };
            self.game.tick(&input, FIXED_DT);
            self.stats.ticks += 1;
            // Accumulate rather than clear-and-drop: Wave 5 `juice-fx`
            // reads `frame_events` at render time (see the doc comment
            // on this struct's field).
            let stamp = self.game.world_ticks;
            let mut quit = false;
            let mut persist = false;
            let first = self.frame_events.len();
            for e in self.game.events.drain(..) {
                use events::GameEvent::*;
                quit |= matches!(e, QuitRequested);
                persist |= matches!(
                    e,
                    RunEnded { .. } | VolumeChanged { .. } | EffectsChanged { .. }
                );
                self.frame_events.push((stamp, e));
            }
            self.audio.update(&self.game, &self.frame_events[first..]);
            if persist {
                self.persist();
            }
            if quit {
                event_loop.exit();
                return;
            }
            self.accumulator -= FIXED_DT;
            ticks += 1;
        }
        if ticks == MAX_TICKS_PER_FRAME {
            self.accumulator = 0.0;
        }
        self.render_alpha = (self.accumulator / FIXED_DT).clamp(0.0, 1.0);

        // One render per redraw regardless of how many ticks ran above --
        // this is what decouples the 120 Hz sim from the display's vsync.
        window.request_redraw();
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if self.startup_error.is_none() && (self.autopilot.is_some() || self.exit_after.is_some()) {
            eprintln!("{}", self.report());
        }
    }
}

impl App {
    /// One frame of the splash. Its first frame starts its clock and its
    /// sting; past its length, or on a frame that cannot be decoded, it is
    /// over.
    fn draw_splash(&mut self) {
        let (Some(run), Some(renderer)) = (&mut self.splash, &mut self.renderer) else {
            return;
        };
        let started = *run.started.get_or_insert_with(|| {
            self.audio.logo();
            Instant::now()
        });
        let elapsed = started.elapsed().as_secs_f32();
        let ended = run.splash.timeline.over(elapsed) || {
            let size = run.splash.size();
            match run.splash.frame(elapsed) {
                Ok(frame) => {
                    renderer.render_splash(frame, size);
                    false
                }
                Err(err) => {
                    eprintln!("megablast: splash: {err}; on to the title");
                    true
                }
            }
        };
        if ended {
            self.end_splash(false);
        }
    }

    /// The splash is over. Skipped, its sting is cut; played through, it
    /// has already ended with the picture.
    fn end_splash(&mut self, skipped: bool) {
        self.splash = None;
        if let Some(renderer) = &mut self.renderer {
            renderer.end_splash();
        }
        if skipped {
            self.audio.cut_logo();
        }
        self.last_update = Instant::now();
    }

    /// Tracks held keys (matched on `PhysicalKey`, so bindings survive
    /// non-QWERTY layouts) and derives the sim's `Input` from them
    /// (GAMEPLAY_DESIGN.md §1). Several keys share buttons, so the button
    /// is held while any of its keys is.
    /// Writes the high score and settings; a failure is reported, not
    /// fatal.
    fn persist(&self) {
        let Some(path) = &self.save_path else { return };
        let save = Save {
            high_score: self.game.high_score,
            volume: self.game.volume,
            effects_reduced: self.game.effects_reduced,
        };
        if let Err(e) = save.store(path) {
            eprintln!("megablast: could not save {}: {e}", path.display());
        }
    }

    fn set_input_key(&mut self, physical_key: PhysicalKey, state: ElementState) {
        let PhysicalKey::Code(code) = physical_key else {
            return;
        };
        if state == ElementState::Pressed {
            // Any real key ends the attract demo (§12).
            if self.autopilot.is_none() {
                self.game.end_attract();
            }
            self.held.insert(code);
        } else {
            self.held.remove(&code);
        }
        self.input = input_from_keys(&self.held);
    }
}

/// The §1 key map.
fn input_from_keys(held: &HashSet<KeyCode>) -> Input {
    use KeyCode::*;
    let any = |keys: &[KeyCode]| keys.iter().any(|k| held.contains(k));
    Input {
        up: any(&[ArrowUp, KeyW]),
        down: any(&[ArrowDown, KeyS]),
        left: any(&[ArrowLeft, KeyA]),
        right: any(&[ArrowRight, KeyD]),
        fire: any(&[Space, KeyZ, KeyJ]),
        focus: any(&[ShiftLeft, ShiftRight, KeyL]),
        megablast: any(&[KeyX, KeyK]),
        pause: any(&[Escape, KeyP]),
        confirm: any(&[Enter, NumpadEnter, Space, KeyZ, KeyJ]),
        back: any(&[Backspace, KeyX, KeyK]),
    }
}

/// The persisted records (§11): high score, volume and effects, one
/// decimal per line.
struct Save {
    high_score: u32,
    volume: u8,
    effects_reduced: bool,
}

impl Save {
    fn load(path: &std::path::Path) -> Option<Save> {
        let text = std::fs::read_to_string(path).ok()?;
        let mut lines = text.lines().map(str::trim);
        let high_score = lines.next()?.parse().ok()?;
        let volume = lines
            .next()
            .and_then(|l| l.parse::<u8>().ok())
            .map_or(megablast::game::DEFAULT_VOLUME, |v| v.min(10));
        let effects_reduced = lines.next() == Some("1");
        Some(Save {
            high_score,
            volume,
            effects_reduced,
        })
    }

    fn store(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let body = format!(
            "{}\n{}\n{}\n",
            self.high_score, self.volume, self.effects_reduced as u8
        );
        std::fs::write(path, body)
    }
}

/// The platform data directory's `megablast/save.txt`.
fn save_path() -> Option<PathBuf> {
    let env = |k| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let dir = if cfg!(windows) {
        env("APPDATA")?
    } else if cfg!(target_os = "macos") {
        env("HOME")?.join("Library/Application Support")
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share")))?
    };
    Some(dir.join("megablast").join("save.txt"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = match Options::parse(&args, |k| std::env::var(k).ok()) {
        Ok(o) => o,
        Err(e) if e.is_empty() => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("megablast: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(e) => {
            eprintln!("megablast: failed to create event loop (no display?): {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut app = App::new(&options);
    let reduced = app.game.effects_reduced
        || megablast::render::scene::EffectsLevel::from_env()
            == megablast::render::scene::EffectsLevel::Reduced;
    app.splash = start_splash(&options, reduced);
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("megablast: event loop terminated with an error: {e}");
        return ExitCode::FAILURE;
    }
    match app.startup_error {
        Some(e) => {
            eprintln!("megablast: {e}");
            ExitCode::FAILURE
        }
        None => ExitCode::SUCCESS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str], env: &[(&str, &str)]) -> Result<Options, String> {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        Options::parse(&args, |k| {
            env.iter()
                .find(|(name, _)| *name == k)
                .map(|(_, v)| v.to_string())
        })
    }

    #[test]
    fn no_flags_and_no_environment_is_the_plain_game() {
        assert_eq!(parse(&[], &[]), Ok(Options::default()));
    }

    #[test]
    fn autoplay_flags_parse() {
        let o = parse(
            &[
                "--skill",
                "novice",
                "--autoplay",
                "--seed",
                "7",
                "--exit-after",
                "2.5",
                "--max-fps",
                "60",
            ],
            &[],
        )
        .unwrap();
        assert_eq!(o.autoplay, Some(Skill::Novice));
        assert_eq!(o.seed, Some(7));
        assert_eq!(o.exit_after, Some(Duration::from_millis(2500)));
        assert_eq!(o.frame_period, Some(Duration::from_secs_f64(1.0 / 60.0)));
        assert_eq!(
            parse(&["--autoplay", "--max-fps", "0"], &[])
                .unwrap()
                .frame_period,
            None,
            "0 = uncapped (playtest-live.sh -f 0)"
        );
    }

    #[test]
    fn out_of_range_numbers_are_usage_errors_not_panics() {
        for args in [
            &["--exit-after", "-1"][..],
            &["--exit-after", "nan"],
            &["--exit-after", "inf"],
            &["--max-fps", "1e-320"],
        ] {
            assert!(parse(args, &[]).is_err(), "{args:?}");
        }
        assert!(parse(&[], &[("MEGABLAST_EXIT_AFTER", "-3")]).is_err());
    }

    #[test]
    fn autoplay_environment_values() {
        for off in ["0", "false", "No", "off", ""] {
            assert_eq!(
                parse(&[], &[("MEGABLAST_AUTOPLAY", off)]).unwrap().autoplay,
                None,
                "{off:?}"
            );
        }
        for (v, skill) in [
            ("1", Skill::Expert),
            ("true", Skill::Expert),
            ("average", Skill::Average),
        ] {
            assert_eq!(
                parse(&[], &[("MEGABLAST_AUTOPLAY", v)]).unwrap().autoplay,
                Some(skill),
                "{v:?}"
            );
        }
        assert!(parse(&[], &[("MEGABLAST_AUTOPLAY", "godlike")]).is_err());
        // Flags win over the environment.
        let o = parse(&["--skill", "novice"], &[("MEGABLAST_AUTOPLAY", "expert")]).unwrap();
        assert_eq!(o.autoplay, Some(Skill::Novice));
    }

    #[test]
    fn skill_without_autoplay_is_rejected() {
        assert!(parse(&["--skill", "expert"], &[]).is_err());
    }
}
