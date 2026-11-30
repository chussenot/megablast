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

use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use megablast::events;
use megablast::game::{Game, GameState, Input};
use megablast::playtest::{Autopilot, Skill};
use megablast::render::{RenderState, Renderer, CLEAR_COLOR};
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
  --skill S           autopilot skill (default expert)
  --exit-after S      quit after S wall-clock seconds and print the fps
  --max-fps N         cap rendering at N frames/s (for displays without vsync,
                      e.g. Xvfb, where juice timing assumes ~60 fps)

environment: MEGABLAST_AUTOPLAY=1|novice|average|expert, MEGABLAST_SEED=N,
MEGABLAST_EXIT_AFTER=S, MEGABLAST_MAX_FPS=N (command-line flags win)";

/// Command-line / environment options for live playtests.
#[derive(Debug, Default)]
struct Options {
    autoplay: Option<Skill>,
    seed: Option<u64>,
    exit_after: Option<f64>,
    max_fps: Option<f64>,
}

impl Options {
    fn parse(args: &[String]) -> Result<Options, String> {
        let mut o = Options::default();
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        if let Some(v) = env("MEGABLAST_AUTOPLAY").filter(|v| v != "0") {
            o.autoplay = Some(v.parse().unwrap_or(Skill::Expert));
        }
        if let Some(v) = env("MEGABLAST_SEED") {
            o.seed = Some(num(&v, "MEGABLAST_SEED")?);
        }
        if let Some(v) = env("MEGABLAST_EXIT_AFTER") {
            o.exit_after = Some(num(&v, "MEGABLAST_EXIT_AFTER")?);
        }
        if let Some(v) = env("MEGABLAST_MAX_FPS") {
            let fps: f64 = num(&v, "MEGABLAST_MAX_FPS")?;
            o.max_fps = (fps > 0.0).then_some(fps);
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
                "--max-fps" => {
                    let fps: f64 = num(&value("--max-fps")?, "--max-fps")?;
                    o.max_fps = (fps > 0.0).then_some(fps);
                }
                "--exit-after" => {
                    o.exit_after = Some(num(&value("--exit-after")?, "--exit-after")?)
                }
                "-h" | "--help" => return Err(String::new()),
                other => return Err(format!("unknown argument '{other}'")),
            }
        }
        if let (Some(s), Some(_)) = (skill, o.autoplay) {
            o.autoplay = Some(s);
        }
        Ok(o)
    }
}

fn num<T: std::str::FromStr>(s: &str, name: &str) -> Result<T, String> {
    s.parse()
        .map_err(|_| format!("{name}: '{s}' is not a valid number"))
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
    game: Game,
    input: Input,
    accumulator: f32,
    last_update: Instant,
    render_prev: RenderState,
    render_alpha: f32,
    /// Events from every tick run this frame, for the renderer's juice
    /// (Wave 5) -- cleared after each `RedrawRequested`, unlike arkanoid
    /// (which has no visual event consumer yet).
    frame_events: Vec<events::GameEvent>,
    /// `--autoplay`: the bot replaces keyboard input, one decision per
    /// tick.
    autopilot: Option<Autopilot>,
    exit_after: Option<Duration>,
    /// `--max-fps`: minimum time between frames, and when the next is due.
    frame_period: Option<Duration>,
    next_frame: Instant,
    stats: Stats,
}

impl App {
    fn new(options: &Options) -> Self {
        let game = options.seed.map_or_else(Game::new, Game::with_seed);
        let autopilot = options
            .autoplay
            .map(|skill| Autopilot::new(options.seed.unwrap_or(1), skill));
        Self {
            window: None,
            renderer: None,
            render_prev: RenderState::from(&game),
            game,
            input: Input::default(),
            accumulator: 0.0,
            last_update: Instant::now(),
            render_alpha: 0.0,
            frame_events: Vec::new(),
            autopilot,
            exit_after: options.exit_after.map(Duration::from_secs_f64),
            frame_period: options
                .max_fps
                .map(|fps| Duration::from_secs_f64(1.0 / fps)),
            next_frame: Instant::now(),
            stats: Stats {
                started: Instant::now(),
                frames: 0,
                ticks: 0,
            },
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
        let state = match self.game.state {
            GameState::Menu => "menu",
            GameState::Playing => "playing",
            GameState::Paused => "paused",
            GameState::Shop => "shop",
            GameState::GameOver => "game_over",
            GameState::Victory => "victory",
        };
        format!(
            "megablast: {} frames in {secs:.1} s = {fps:.1} fps; {} ticks ({:.1} sim s); \
             state={state} level={} score={} lives={}; adapter=\"{adapter}\"",
            self.stats.frames,
            self.stats.ticks,
            self.stats.ticks as f64 / TICKS_PER_SECOND as f64,
            self.game.level,
            self.game.score,
            self.game.player.lives,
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
            .with_resizable(true);
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .expect("failed to create window"),
        );

        self.renderer = Some(Renderer::new(Arc::clone(&window)));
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
            } => self.set_input_key(physical_key, state),
            WindowEvent::RedrawRequested => {
                self.stats.frames += 1;
                if let Some(renderer) = &mut self.renderer {
                    renderer.render(
                        CLEAR_COLOR,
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
            self.game.tick(&self.input, FIXED_DT);
            self.stats.ticks += 1;
            // Accumulate rather than clear-and-drop: Wave 5 `juice-fx`
            // reads `frame_events` at render time (see the doc comment
            // on this struct's field).
            self.frame_events.append(&mut self.game.events);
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
        if self.autopilot.is_some() || self.exit_after.is_some() {
            eprintln!("{}", self.report());
        }
    }
}

impl App {
    /// 8-directional movement (Arrow keys + WASD) + Space to fire + P/Esc
    /// to pause, matched on `PhysicalKey` (key position) rather than the
    /// logical `Key` so the bindings keep working on non-QWERTY layouts.
    fn set_input_key(&mut self, physical_key: PhysicalKey, state: ElementState) {
        let pressed = state == ElementState::Pressed;
        let PhysicalKey::Code(code) = physical_key else {
            return;
        };
        match code {
            KeyCode::ArrowUp | KeyCode::KeyW => self.input.up = pressed,
            KeyCode::ArrowDown | KeyCode::KeyS => self.input.down = pressed,
            KeyCode::ArrowLeft | KeyCode::KeyA => self.input.left = pressed,
            KeyCode::ArrowRight | KeyCode::KeyD => self.input.right = pressed,
            KeyCode::Space => self.input.fire = pressed,
            KeyCode::KeyP | KeyCode::Escape => self.input.pause = pressed,
            _ => {}
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = match Options::parse(&args) {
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
    let event_loop = EventLoop::new().expect("failed to create event loop");
    let mut app = App::new(&options);
    event_loop
        .run_app(&mut app)
        .expect("event loop terminated with an error");
    ExitCode::SUCCESS
}
