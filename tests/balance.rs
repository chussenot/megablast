//! §13 balance invariants that a single deterministic run can check.

use megablast::game::{Game, GameState, Input};

/// The AFK bot (holds fire, never moves) reaches game over in S1.
#[test]
fn afk_run_ends_in_game_over_in_sector_1() {
    let mut g = Game::with_seed(7);
    g.new_run(7);
    let fire = Input {
        fire: true,
        ..Input::default()
    };
    for _ in 0..120 * 300 {
        g.tick(&fire, megablast::FIXED_DT);
        if g.state == GameState::GameOver {
            break;
        }
    }
    assert_eq!((g.state, g.sector), (GameState::GameOver, 1));
}
