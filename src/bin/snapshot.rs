//! `snapshot`: renders the REAL renderer offscreen (no window) and writes
//! PNGs of the game at chosen ticks, driven by the Autopilot bot.
//!
//! ```text
//! snapshot [--seed N] [--skill S] [--scenario NAME] [--ticks 600,1800,4200]
//!          [--out DIR] [--scale K] [--frames N] [--ticks-per-frame T]
//!          [--search-minutes M] [--cash C] [--fallback-adapter]
//! ```
//!
//! The simulation runs exactly like the live loop: each display frame is
//! `--ticks-per-frame` ticks (2 = 60 fps), and every frame's GameEvents
//! reach the renderer's juice state (death bursts, shake, flashes) even
//! for frames that aren't written. A capture forces a frame boundary at
//! its tick. Files: `<scenario>_<tick>.png`, or with `--frames N > 1`
//! `<scenario>_<tick>_<NNN>.png` (N consecutive frames, for GIF/MP4 --
//! see docs/TOOLING.md). Scenarios are documented in
//! `megablast::playtest::scenario`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use megablast::events::GameEvent;
use megablast::game::{GameState, PLAYFIELD_HEIGHT, PLAYFIELD_WIDTH};
use megablast::playtest::png;
use megablast::playtest::scenario::{Director, Scenario};
use megablast::playtest::Skill;
use megablast::render::frame::{FrameInput, PrevFrame};
use megablast::render::offscreen::OffscreenTarget;
use megablast::render::scene::{SceneEvent, SceneView};
use megablast::render::{scenes, HeadlessOptions, Renderer};
use megablast::TICKS_PER_SECOND;

const USAGE: &str = "\
usage: snapshot [--seed N] [--skill S] [--scenario NAME] [--ticks T1,T2,...]
                [--out DIR] [--scale K] [--frames N] [--ticks-per-frame T]
                [--search-minutes M] [--cash C] [--fallback-adapter]

  --seed N            game + bot seed (default 1)
  --skill S           novice, average or expert (default expert)
  --scenario NAME     run (default), title, pause, shop, boss, gameover, victory
  --ticks LIST        capture ticks, comma-separated. Absolute ticks (120/s)
                      for run/title/pause; offsets from the scenario's moment
                      for shop/boss/gameover/victory. Default per scenario:
                      run 600,1800,4200; title 0; pause 1800; shop 0,30;
                      boss 0,240,480,720; gameover 0; victory 0
  --out DIR           output directory (default: snapshots), created if needed
  --scale K           integer resolution multiplier of 600x800 (default 1)
  --frames N          consecutive frames to write per capture (default 1)
  --ticks-per-frame T simulation ticks per display frame (default 2 = 60 fps)
  --search-minutes M  simulated minutes to play looking for the scenario's
                      moment before constructing it (default 15)
  --cash C            set the player's cash to C when the scenario's moment
                      is reached (e.g. --scenario shop --cash 1500)
  --fallback-adapter  force a software adapter (lavapipe) even if a GPU exists

Hand-built render scenes (ART_DIRECTION §8; no simulation):
  --scene LIST        comma-separated scene names, or `all`; writes
                      <scene>.png and prints instances, coverage, drops and
                      CPU/wall ms per frame
  --size WxH          target size for --scene (default 600x800 x --scale)
  --bench N           render each scene N times and average the timings";

struct Args {
    seed: u64,
    skill: Skill,
    scenario: Scenario,
    ticks: Option<Vec<u64>>,
    out: PathBuf,
    scale: u32,
    frames: u32,
    ticks_per_frame: u32,
    search_minutes: f64,
    cash: Option<u32>,
    fallback_adapter: bool,
    scenes: Option<Vec<String>>,
    size: Option<[u32; 2]>,
    bench: u32,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        seed: 1,
        skill: Skill::Expert,
        scenario: Scenario::Run,
        ticks: None,
        out: PathBuf::from("snapshots"),
        scale: 1,
        frames: 1,
        ticks_per_frame: 2,
        search_minutes: 15.0,
        cash: None,
        fallback_adapter: false,
        scenes: None,
        size: None,
        bench: 1,
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match arg.as_str() {
            "--seed" => a.seed = num(&value("--seed")?, "--seed")?,
            "--skill" => a.skill = value("--skill")?.parse()?,
            "--scenario" => a.scenario = value("--scenario")?.parse()?,
            "--ticks" => {
                let list = value("--ticks")?;
                let ticks = list
                    .split(',')
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| num::<u64>(s.trim(), "--ticks"))
                    .collect::<Result<Vec<_>, _>>()?;
                if ticks.is_empty() {
                    return Err("--ticks needs at least one tick".to_string());
                }
                a.ticks = Some(ticks);
            }
            "--out" => a.out = PathBuf::from(value("--out")?),
            "--scale" => a.scale = num(&value("--scale")?, "--scale")?,
            "--frames" => a.frames = num(&value("--frames")?, "--frames")?,
            "--ticks-per-frame" => {
                a.ticks_per_frame = num(&value("--ticks-per-frame")?, "--ticks-per-frame")?
            }
            "--search-minutes" => {
                a.search_minutes = num(&value("--search-minutes")?, "--search-minutes")?
            }
            "--cash" => a.cash = Some(num(&value("--cash")?, "--cash")?),
            "--fallback-adapter" => a.fallback_adapter = true,
            "--scene" => {
                let list = value("--scene")?;
                a.scenes = Some(if list == "all" {
                    scenes::NAMES.iter().map(|s| s.to_string()).collect()
                } else {
                    list.split(',').map(|s| s.trim().to_string()).collect()
                });
            }
            "--size" => {
                let v = value("--size")?;
                let (w, h) = v
                    .split_once('x')
                    .ok_or_else(|| format!("--size: '{v}' is not WxH"))?;
                let (w, h): (u32, u32) = (num(w, "--size")?, num(h, "--size")?);
                if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
                    return Err("--size must be within 1..=8192 on both axes".to_string());
                }
                a.size = Some([w, h]);
            }
            "--bench" => a.bench = num(&value("--bench")?, "--bench")?,
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    if !(1..=8).contains(&a.scale) {
        return Err("--scale must be 1..=8".to_string());
    }
    if a.frames == 0 || a.ticks_per_frame == 0 {
        return Err("--frames and --ticks-per-frame must be at least 1".to_string());
    }
    if !a.search_minutes.is_finite() || a.search_minutes <= 0.0 {
        return Err("--search-minutes must be > 0".to_string());
    }
    Ok(a)
}

fn num<T: std::str::FromStr>(s: &str, name: &str) -> Result<T, String> {
    s.parse()
        .map_err(|_| format!("{name}: '{s}' is not a valid number"))
}

/// The renderer side of the live loop: frame-sized batches of events.
struct Frames {
    renderer: Renderer,
    target: OffscreenTarget,
    events: Vec<GameEvent>,
    ticks_in_frame: u32,
    /// World ticks the v1 sim has played (v1 has no counter of its own).
    world_ticks: u64,
    prev: PrevFrame,
}

impl Frames {
    fn scene(&self, director: &Director) -> SceneView {
        let mut scene = SceneView::from_game(&director.game);
        scene.world_ticks = self.world_ticks;
        scene
    }

    /// One simulation tick; ends a display frame every `per_frame` ticks.
    fn step(&mut self, director: &mut Director, per_frame: u32) {
        if self.ticks_in_frame == 0 {
            self.prev = PrevFrame::of(&self.scene(director));
        }
        self.events.extend(director.step());
        if director.game.state == GameState::Playing {
            self.world_ticks += 1;
        }
        self.ticks_in_frame += 1;
        if self.ticks_in_frame >= per_frame {
            let scene = self.scene(director);
            let events = SceneView::events_from_game(&self.events, self.world_ticks);
            let input = self.input(&scene, &events, per_frame);
            self.renderer.advance(&input);
            self.end_frame();
        }
    }

    fn input<'a>(
        &self,
        scene: &'a SceneView,
        events: &'a [(u64, SceneEvent)],
        ticks: u32,
    ) -> FrameInput<'a> {
        FrameInput {
            scene,
            prev: self.prev,
            alpha: 1.0,
            ui_dt: ticks as f32 / TICKS_PER_SECOND as f32,
            events,
            effects: self.renderer.effects(),
        }
    }

    fn end_frame(&mut self) {
        self.events.clear();
        self.ticks_in_frame = 0;
    }

    /// Ends the current frame here by drawing it, and writes the PNG.
    fn capture(&mut self, director: &Director, path: &Path) -> Result<(), String> {
        let scene = self.scene(director);
        let events = SceneView::events_from_game(&self.events, self.world_ticks);
        let input = self.input(&scene, &events, self.ticks_in_frame.max(1));
        self.renderer
            .render_to_view(&self.target.frame_target(), &input);
        self.end_frame();
        self.prev = PrevFrame::of(&scene);
        write_png(&self.renderer, &self.target, path)
    }
}

fn write_png(renderer: &Renderer, target: &OffscreenTarget, path: &Path) -> Result<(), String> {
    let rgba = target.read_rgba(renderer)?;
    let bytes = png::encode_rgba(target.width(), target.height(), &rgba);
    std::fs::write(path, bytes).map_err(|e| format!("writing {}: {e}", path.display()))
}

/// Process CPU time (user + system) in ms, from /proc (Linux only).
fn cpu_ms() -> Option<f64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let rest = &stat[stat.rfind(')')? + 2..];
    let f: Vec<&str> = rest.split_whitespace().collect();
    // Fields 14 and 15 of stat (utime, stime) are 11 and 12 after ") ".
    let ticks: f64 = f.get(11)?.parse::<f64>().ok()? + f.get(12)?.parse::<f64>().ok()?;
    // shortcut: assumes USER_HZ = 100, true on every mainstream Linux.
    Some(ticks * 10.0)
}

/// Renders hand-built scenes (`megablast::render::scenes`).
fn run_scenes(a: &Args, names: &[String]) -> Result<(), String> {
    std::fs::create_dir_all(&a.out).map_err(|e| format!("creating {}: {e}", a.out.display()))?;
    let mut renderer = Renderer::new_headless(HeadlessOptions {
        force_fallback_adapter: a.fallback_adapter,
    })?;
    let adapter = renderer.adapter_info().clone();
    println!(
        "snapshot: scenes={} adapter=\"{}\" ({:?})",
        names.join(","),
        adapter.name,
        adapter.backend
    );
    for name in names {
        let built = scenes::build(name).ok_or_else(|| {
            format!(
                "unknown scene '{name}' (known: {})",
                scenes::NAMES.join(", ")
            )
        })?;
        let [w, h] = a
            .size
            .unwrap_or([built.size[0] * a.scale, built.size[1] * a.scale]);
        let target = OffscreenTarget::new(&renderer, w, h);
        let data = built.frame_at([w, h]);
        let runs = a.bench.max(1);
        let cpu0 = cpu_ms();
        let t0 = std::time::Instant::now();
        for _ in 0..runs {
            renderer.render_data(&target.frame_target(), &data);
            renderer
                .device()
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(|e| format!("waiting for the GPU failed: {e}"))?;
        }
        let wall = t0.elapsed().as_secs_f64() * 1e3 / runs as f64;
        let cpu = cpu_ms().zip(cpu0).map(|(b, a)| (b - a) / runs as f64);
        let path = a.out.join(format!("{name}.png"));
        write_png(&renderer, &target, &path)?;
        let st = renderer.last_stats();
        let cpu = cpu.map_or("n/a".to_string(), |c| format!("{c:.1}"));
        let b0 = std::time::Instant::now();
        let _ = built.frame_at([w, h]);
        let build_ms = b0.elapsed().as_secs_f64() * 1e3;
        println!(
            "  wrote {}  {w}x{h} instances={} coverage={:.2}Mpx drops={} build={build_ms:.2}ms \
             frame={wall:.2}ms cpu={cpu}ms",
            path.display(),
            st.instances,
            st.coverage / 1e6,
            st.drops,
        );
    }
    Ok(())
}

fn describe(d: &Director) -> String {
    let g = &d.game;
    let state = match g.state {
        GameState::Menu => "menu",
        GameState::Playing => "playing",
        GameState::Paused => "paused",
        GameState::Shop => "shop",
        GameState::GameOver => "game_over",
        GameState::Victory => "victory",
    };
    format!(
        "tick={} state={state} level={} score={} lives={} hp={:.0} cash={} enemies={} enemy_bullets={}",
        d.tick(),
        g.level,
        g.score,
        g.player.lives,
        g.player.hp,
        g.shop.cash,
        g.enemies.len(),
        g.enemy_bullets.len()
    )
}

fn run(a: Args) -> Result<(), String> {
    std::fs::create_dir_all(&a.out).map_err(|e| format!("creating {}: {e}", a.out.display()))?;
    let renderer = Renderer::new_headless(HeadlessOptions {
        force_fallback_adapter: a.fallback_adapter,
    })?;
    let width = PLAYFIELD_WIDTH as u32 * a.scale;
    let height = PLAYFIELD_HEIGHT as u32 * a.scale;
    let target = OffscreenTarget::new(&renderer, width, height);

    let search_ticks = (a.search_minutes * 60.0 * TICKS_PER_SECOND as f64) as u64;
    let mut director = Director::new(a.scenario, a.seed, a.skill, search_ticks);
    director.set_anchor_cash(a.cash);
    let mut frames = Frames {
        renderer,
        target,
        events: Vec::new(),
        ticks_in_frame: 0,
        world_ticks: 0,
        prev: PrevFrame::default(),
    };

    let mut ticks = a
        .ticks
        .clone()
        .unwrap_or_else(|| a.scenario.default_ticks().to_vec());
    ticks.sort_unstable();
    ticks.dedup();

    let adapter = frames.renderer.adapter_info();
    println!(
        "snapshot: scenario={} seed={} skill={} size={width}x{height} frames={} \
         ticks-per-frame={} adapter=\"{}\" ({:?})",
        a.scenario, a.seed, a.skill, a.frames, a.ticks_per_frame, adapter.name, adapter.backend
    );
    let mut announced = false;
    for &want in &ticks {
        // Play until the scenario clock reaches `want` (anchored
        // scenarios first play until their moment happens).
        while director.scenario_tick().is_none_or(|t| t < want) {
            frames.step(&mut director, a.ticks_per_frame);
        }
        if !announced {
            if let Some(anchor) = director.anchor().filter(|_| a.scenario.is_anchored()) {
                println!("  anchor: tick {anchor} ({})", director.provenance());
            }
            announced = true;
        }
        if a.scenario == Scenario::Pause {
            director.press_pause();
            frames.step(&mut director, u32::MAX);
        }
        for f in 0..a.frames {
            if f > 0 {
                for _ in 0..a.ticks_per_frame {
                    frames.step(&mut director, u32::MAX);
                }
            }
            let name = if a.frames == 1 {
                format!("{}_{want}.png", a.scenario)
            } else {
                format!("{}_{want}_{f:03}.png", a.scenario)
            };
            let path = a.out.join(name);
            frames.capture(&director, &path)?;
            println!("  wrote {}  {}", path.display(), describe(&director));
        }
        if a.scenario == Scenario::Pause {
            director.resume();
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a = match parse(&args) {
        Ok(a) => a,
        Err(e) if e.is_empty() => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("snapshot: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let result = match a.scenes.clone() {
        Some(names) => run_scenes(&a, &names),
        None => run(a),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("snapshot: {e}");
            ExitCode::FAILURE
        }
    }
}
