//! §12 / §15 step 13: the attract demo starts after 20 s idle on the
//! Title, is played by the Expert autopilot, leaves no score records and
//! replays identically.

use megablast::events::GameEvent;
use megablast::game::flow::{ATTRACT_IDLE_TICKS, ATTRACT_SEED};
use megablast::game::{Game, GameState, Input};
use megablast::playtest::{Autopilot, Skill};

/// Idles on the Title until the demo starts, then lets the attract bot
/// play until the demo returns to the Title. Returns the hash of the
/// last demo tick and every event.
fn demo(seed: u64) -> (u64, Vec<GameEvent>) {
    let mut g = Game::with_seed(seed);
    g.high_score = 1;
    let mut events = Vec::new();
    for _ in 0..ATTRACT_IDLE_TICKS + 1 {
        g.tick(&Input::default(), megablast::FIXED_DT);
    }
    assert!(g.attract && g.state == GameState::SectorIntro);
    let mut bot = Autopilot::new(ATTRACT_SEED, Skill::Expert);
    let mut hash = 0;
    while g.attract {
        hash = g.state_hash();
        let input = bot.input(&g);
        g.tick(&input, megablast::FIXED_DT);
        events.append(&mut g.events);
    }
    assert_eq!(g.state, GameState::Title);
    assert_eq!(g.high_score, 1, "attract never touches the high score");
    (hash, events)
}

#[test]
fn the_attract_demo_replays_identically_and_keeps_no_records() {
    let (a, events) = demo(3);
    let (b, _) = demo(99);
    assert_eq!(a, b, "the demo depends only on its own seed");
    let has = |f: fn(&GameEvent) -> bool| events.iter().any(f);
    assert!(has(|e| matches!(e, GameEvent::AttractEnded)));
    assert!(has(|e| matches!(e, GameEvent::EnemyDied { .. })));
    assert!(!has(|e| matches!(
        e,
        GameEvent::NewHighScore { .. } | GameEvent::RunEnded { .. } | GameEvent::HintShown { .. }
    )));
}

#[test]
fn a_real_key_ends_the_demo_and_input_keeps_the_title_awake() {
    let mut g = Game::with_seed(1);
    let nudge = Input {
        down: true,
        ..Input::default()
    };
    for t in 0..ATTRACT_IDLE_TICKS * 2 {
        let i = if t % 600 == 0 {
            nudge
        } else {
            Input::default()
        };
        g.tick(&i, megablast::FIXED_DT);
    }
    assert!(!g.attract, "input resets the idle clock");
    for _ in 0..ATTRACT_IDLE_TICKS {
        g.tick(&Input::default(), megablast::FIXED_DT);
    }
    assert!(g.attract);
    for _ in 0..300 {
        g.tick(&Input::default(), megablast::FIXED_DT);
    }
    g.end_attract();
    assert_eq!(g.state, GameState::Title);
}
