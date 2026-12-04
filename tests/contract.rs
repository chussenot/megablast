//! The sim → render/audio contract (docs/CONTRACT.md,
//! GAMEPLAY_DESIGN.md §14). These tests fail to compile, or fail, when a
//! consumer-visible type changes shape.

use megablast::events::{GameEvent, EVENT_NAMES};
use megablast::game::{Game, GameState, Input, PlayPhase};

/// Exhaustive on purpose (no `_` arm): adding or renaming a `GameEvent`
/// variant breaks this match, and the render and audio lanes with it.
fn audio_bucket(e: &GameEvent) -> u8 {
    use GameEvent::*;
    match e {
        ShotFired { .. } | FiringChanged { .. } => 0,
        EnemySpawned { .. }
        | EdgeWarning { .. }
        | EnemyTelegraph { .. }
        | EnemyFired { .. }
        | BulletBurst { .. }
        | BeamStarted { .. }
        | BeamEnded { .. }
        | EnemyDamaged { .. }
        | EnemyDied { .. }
        | EnemyEscaped { .. } => 1,
        PlayerHit { .. }
        | PlayerDied { .. }
        | PlayerRespawned { .. }
        | FocusChanged { .. }
        | Graze { .. } => 2,
        MegablastReady { .. }
        | MegablastFired { .. }
        | MegablastEnded
        | BulletsCancelled { .. }
        | ChainMilestone { .. }
        | ChainBroken { .. }
        | Hitstop { .. } => 3,
        DroneHit { .. }
        | DroneLost { .. }
        | DroneRebuilt { .. }
        | PowerCoreDropped { .. }
        | PowerCoreRecovered { .. }
        | PowerCoreExpired { .. } => 4,
        CreditCollected { .. } | CollectLineTriggered { .. } | Extend { .. } => 5,
        PaceChanged { .. } | HintShown { .. } => 6,
        BossWarning { .. }
        | BossEngaged { .. }
        | BossPattern { .. }
        | BossDamaged { .. }
        | BossPartDestroyed { .. }
        | BossPhaseChanged { .. }
        | Overload { .. }
        | BossExplosion { .. }
        | BossDefeated { .. }
        | BossTimeout { .. } => 7,
        SectorStarted { .. }
        | SectorCleared { .. }
        | TallyLine { .. }
        | TallyDone { .. }
        | StateChanged { .. } => 8,
        MenuMoved { .. }
        | MenuConfirmed { .. }
        | MenuBack { .. }
        | VolumeChanged { .. }
        | EffectsChanged { .. } => 9,
        ShopItemBought { .. } | ShopItemSold { .. } | ShopPurchaseFailed { .. } | ShopLaunched => {
            10
        }
        Paused | Resumed => 11,
        RunStarted { .. }
        | GameOver { .. }
        | Victory { .. }
        | NewHighScore { .. }
        | RunEnded { .. }
        | AttractStarted
        | AttractEnded
        | QuitRequested => 12,
    }
}

#[test]
fn every_event_has_a_unique_name() {
    let mut names = EVENT_NAMES.to_vec();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), EVENT_NAMES.len());
    assert_eq!(audio_bucket(&GameEvent::MegablastEnded), 3);
    assert_eq!(GameEvent::QuitRequested.name(), "QuitRequested");
}

#[test]
fn a_fresh_game_exposes_the_contract_fields() {
    let g = Game::with_seed(7);
    assert_eq!(g.state, GameState::Title);
    assert_eq!(g.world_ticks, 0);
    assert_eq!(g.seed, 7);
    assert_eq!(g.player.core_radius, 3.0);
    assert_eq!(g.player.max_hull, 4);
    assert!(g.menu.is_some());
    assert!(g.boss.is_none() && g.beams.is_empty() && g.edge_warnings.is_empty());
    assert!(g.tally.is_none() && g.shop.is_none() && g.hint.is_none());
    assert_eq!((g.megablast.stocks, g.megablast.capacity), (1, 1));
    assert_eq!(g.chain.window, 480);
    let _: (&str, f32, f32, f32, u8) = (
        g.sector_name,
        g.scroll_y,
        g.scroll_speed,
        g.bg_scroll_y,
        g.hitstop,
    );
}

#[test]
fn state_changes_are_announced() {
    let mut g = Game::with_seed(7);
    let press = Input {
        confirm: true,
        ..Input::default()
    };
    g.tick(&Input::default(), megablast::FIXED_DT);
    g.tick(&press, megablast::FIXED_DT);
    assert!(g.events.iter().any(|e| matches!(
        e,
        GameEvent::StateChanged {
            from: GameState::Title,
            ..
        }
    )));
    assert!(!matches!(g.state, GameState::Title));
    let _ = PlayPhase::Waves;
}
