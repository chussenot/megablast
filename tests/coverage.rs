//! §15 step 14: event coverage and determinism over a full seeded run.
//!
//! One session: the Title menus, the attract demo, then a full Expert
//! autopilot run through all three sectors to Victory (kept alive by
//! topping its lives up, so every sector and boss is reached), with a
//! pause and a shop sell on the way, a game over and QUIT. Every
//! `GameEvent` variant must appear.

use std::collections::BTreeSet;

use megablast::events::{GameEvent, EVENT_NAMES};
use megablast::game::flow::ATTRACT_IDLE_TICKS;
use megablast::game::{Game, GameState, Input, Item, PickupKind};
use megablast::playtest::{Autopilot, Skill};
use megablast::FIXED_DT;

const IDLE: Input = Input {
    up: false,
    down: false,
    left: false,
    right: false,
    fire: false,
    focus: false,
    megablast: false,
    pause: false,
    confirm: false,
    back: false,
};

struct Session {
    g: Game,
    names: BTreeSet<&'static str>,
}

impl Session {
    fn tick(&mut self, i: Input) {
        self.g.tick(&i, FIXED_DT);
        self.names.extend(self.g.events.drain(..).map(|e| e.name()));
    }

    fn press(&mut self, f: fn(&mut Input)) {
        let mut i = IDLE;
        f(&mut i);
        self.tick(i);
        self.tick(IDLE);
    }

    fn idle(&mut self, n: u32) {
        for _ in 0..n {
            self.tick(IDLE);
        }
    }
}

/// The full bot run: returns the session and the run's state hash.
fn session(seed: u64, bot_seed: u64) -> (Session, u64) {
    let mut s = Session {
        g: Game::with_seed(seed),
        names: BTreeSet::new(),
    };
    s.g.high_score = 1;
    s.idle(1);
    // Title: volume, effects, back; then the attract demo and a key.
    s.press(|i| i.down = true);
    s.press(|i| i.right = true);
    s.press(|i| i.down = true);
    s.press(|i| i.right = true);
    s.press(|i| i.back = true);
    s.press(|i| i.up = true);
    s.press(|i| i.up = true);
    s.idle(ATTRACT_IDLE_TICKS + 600);
    assert!(s.g.attract);
    s.g.end_attract();
    s.idle(1);

    let mut bot = Autopilot::new(bot_seed, Skill::Expert);
    let (mut paused, mut sold, mut ticks) = (false, false, 0u32);
    while s.g.state != GameState::Victory {
        ticks += 1;
        assert!(ticks < 40 * 60 * 120, "stuck in {:?}", s.g.state);
        if s.g.state.is_playing() {
            s.g.lives = s.g.lives.max(2);
        }
        if !paused && s.g.state.is_playing() && s.g.world_ticks > 600 {
            paused = true;
            s.press(|i| i.pause = true);
            s.press(|i| i.pause = true);
            s.idle(60);
            continue;
        }
        if s.g.state == GameState::Shop && !sold {
            sold = true;
            let credits = s.g.credits;
            s.g.credits = 0;
            let _ = s.g.shop_buy(Item::MainCannon);
            s.g.credits = credits + 600;
            s.g.shop_buy(Item::MainCannon).unwrap();
            s.g.shop_sell(Item::MainCannon);
            // A drone lost in S1 comes back at the S2 intro.
            s.g.credits += 400;
            s.g.shop_buy(Item::Drone).unwrap();
            s.g.drones[0].wrecked = true;
        }
        let mut i = bot.input(&s.g);
        // Hold fire through the S2 Sentinel: it escapes (BossTimeout).
        if s.g.sector == 2 && s.g.boss.as_ref().is_some_and(|b| b.kind.is_midboss()) {
            i.fire = false;
        }
        s.tick(i);
    }
    let hash = s.g.state_hash();
    // Victory → Title → a run left alone until its game over → QUIT.
    while s.g.state != GameState::Title {
        s.press(|i| i.confirm = true);
    }
    s.press(|i| i.confirm = true);
    let afk = Input {
        fire: true,
        focus: true,
        ..IDLE
    };
    // At T3 a death drops a Power Core; steer onto the first one and leave
    // later ones to expire. A focused drone shields the ship.
    s.g.loadout.cannon_tier = 3;
    s.g.credits += 400;
    s.g.shop_buy(Item::Drone).unwrap();
    while s.g.state != GameState::GameOver {
        let core =
            s.g.pickups
                .iter()
                .find(|p| p.kind == PickupKind::PowerCore)
                .map(|p| (p.x, p.y));
        let mut i = afk;
        let recovered = s.names.contains("PowerCoreRecovered");
        if let (Some((x, y)), true, false) = (core, s.g.player.alive, recovered) {
            let (px, py) = (s.g.player.x, s.g.player.y);
            (i.left, i.right) = (x < px - 4.0, x > px + 4.0);
            (i.up, i.down) = (y < py - 4.0, y > py + 4.0);
        }
        s.tick(i);
    }
    s.idle(300);
    s.press(|i| i.down = true);
    s.press(|i| i.confirm = true);
    assert_eq!(s.g.state, GameState::Title);
    s.press(|i| i.up = true);
    s.press(|i| i.confirm = true);
    (s, hash)
}

/// Three full sessions take ~2 minutes unoptimised, so the default
/// `cargo test` skips this; CI runs it in release with
/// `MEGABLAST_FULL_TESTS=1 cargo test --release --test coverage`.
#[test]
fn a_full_seeded_run_emits_every_event_and_replays_identically() {
    if !std::env::var("MEGABLAST_FULL_TESTS").is_ok_and(|v| !v.is_empty() && v != "0") {
        eprintln!("skipped: set MEGABLAST_FULL_TESTS=1 to play the full session");
        return;
    }
    let (a, hash_a) = session(7, 7);
    let missing: Vec<&str> = EVENT_NAMES
        .iter()
        .copied()
        .filter(|n| !a.names.contains(n))
        .collect();
    assert!(missing.is_empty(), "never emitted: {missing:?}");
    let (_, hash_b) = session(7, 7);
    assert_eq!(hash_a, hash_b, "same seed and input → same state hash");
    let (_, hash_c) = session(7, 8);
    assert_ne!(hash_a, hash_c, "two BotConfig seeds diverge");
}

#[test]
fn every_event_name_is_unique() {
    let set: BTreeSet<&str> = EVENT_NAMES.iter().copied().collect();
    assert_eq!(set.len(), EVENT_NAMES.len());
    let e = GameEvent::Paused;
    assert!(set.contains(e.name()));
}
