//! Headless sanity checks of the autopilot through the public library API
//! -- the contract the studio tools (simbot, snapshot, --autoplay) rely on.
//! Fast in debug builds (a few seconds at most): no rendering, no GPU.

use megablast::game::{Game, GameState, Input};
use megablast::levels::EnemyKind;
use megablast::playtest::{Autopilot, Skill};
use megablast::FIXED_DT;

/// Level 1's boss wave triggers at scroll 3200 px at 40 px/s (80 s of
/// play); give the bot twice that before calling it stuck.
const LEVEL_1_BUDGET_TICKS: u32 = 160 * 120;

#[test]
fn expert_bot_reaches_the_level_1_boss() {
    let seed = 1;
    let mut game = Game::with_seed(seed);
    let mut bot = Autopilot::new(seed, Skill::Expert);
    let mut boss_seen_at = None;
    for tick in 0..LEVEL_1_BUDGET_TICKS {
        let input = bot.input(&game);
        game.tick(&input, FIXED_DT);
        game.events.clear();
        assert_ne!(game.state, GameState::GameOver, "expert died in level 1");
        if game
            .enemies
            .iter()
            .any(|e| e.kind == EnemyKind::Boss && e.y >= 0.0)
        {
            boss_seen_at = Some(tick);
            break;
        }
    }
    let tick = boss_seen_at.expect("expert bot never reached the level-1 boss");
    assert_eq!(game.level, 1);
    assert_eq!(game.state, GameState::Playing);
    assert!(game.score > 0, "it should have shot something on the way");
    assert!(
        game.player.lives >= 2,
        "expert should not bleed lives in level 1"
    );
    assert!(tick > 80 * 120, "the boss can't appear before scroll 3200");
}

#[test]
fn autopilot_input_sequence_is_reproducible_through_the_public_api() {
    fn record(seed: u64, skill: Skill) -> (Vec<Input>, u32) {
        let mut game = Game::with_seed(seed);
        let mut bot = Autopilot::new(seed, skill);
        let mut inputs = Vec::new();
        for _ in 0..5000 {
            let input = bot.input(&game);
            inputs.push(input);
            game.tick(&input, FIXED_DT);
            game.events.clear();
        }
        (inputs, game.score)
    }
    for skill in Skill::ALL {
        assert_eq!(record(9, skill), record(9, skill), "{skill}");
    }
}
