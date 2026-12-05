//! The pure half of the audio: game state and stamped events in, mixer
//! commands out. No device, no clock, so it is tested as is and the
//! offline capture (`audiocap`) runs exactly what the game runs.

use sonomorph::advanced::Command;

use super::{Cue, Mood};
use crate::events::GameEvent;
use crate::game::weapons::Weapon;
use crate::game::{Game, GameState, PlayPhase};
use crate::levels::EnemyKind;

/// Music level while paused (the bead's `MusicLevel(0.3)`).
pub const PAUSE_LEVEL: f32 = 0.3;

/// Turns the simulation into mixer commands, one call per tick.
pub struct Director {
    tick: u64,
    /// The loop last asked for.
    music: Option<Cue>,
    /// The `MusicLevel` last sent (NaN: none yet).
    level: f32,
    /// The `Volume` last sent (NaN: none yet).
    volume: f32,
    /// Tick each cue last played, for throttling.
    last_played: Vec<u64>,
    mood: Mood,
}

impl Default for Director {
    fn default() -> Self {
        Self {
            tick: 0,
            music: None,
            level: f32::NAN,
            volume: f32::NAN,
            last_played: vec![0; Cue::ALL.len()],
            mood: Mood::default(),
        }
    }
}

impl Director {
    /// One simulation tick: `events` are the ones that tick produced (as
    /// `main.rs` stamps them), `game` the state after it. Appends to `out`.
    pub fn update(
        &mut self,
        game: &Game,
        events: &[(u64, GameEvent)],
        out: &mut Vec<Command<Cue>>,
    ) {
        self.tick += 1;
        // VOLUME is the mixer's own level (Sonomorph's `Volume`, applied
        // before its soft limiter): sent once per change, it scales every
        // sound at once, the effects already sounding included.
        let volume = volume_gain(game.volume);
        if volume != self.volume {
            out.push(Command::Volume(volume));
            self.volume = volume;
        }
        for (_, e) in events {
            let Some((cue, gain, x)) = effect(e) else {
                continue;
            };
            let last = &mut self.last_played[cue as usize];
            if *last != 0 && self.tick - *last < min_gap(cue) {
                continue;
            }
            *last = self.tick;
            out.push(Command::Play {
                sound: cue,
                gain,
                pan: x.map_or(0.0, pan),
                pitch: 1.0,
                duck: 0.0,
            });
        }
        if let Some(next) = music_for(game.state, game.sector) {
            if next != self.music {
                // A stinger the player has moved past (clear, game over,
                // victory) must not hold the next loop; the warning does
                // hold the boss theme until the WARNING is over.
                if next.is_some_and(|c| c != Cue::Boss) {
                    out.push(Command::CutHeld);
                }
                out.push(Command::Music(next));
                self.music = next;
            }
        }
        let level = if game.state == GameState::Paused {
            PAUSE_LEVEL
        } else {
            1.0
        };
        if level != self.level {
            out.push(Command::MusicLevel(level));
            self.level = level;
        }
        if game.state != GameState::Paused {
            self.mood = next_mood(&self.mood, &mood_for(game));
        }
    }

    /// What the live themes should do now (docs/AUDIO.md, "Live music").
    pub fn mood(&self) -> Mood {
        self.mood
    }
}

/// The mood the game state asks for, before smoothing.
pub fn mood_for(game: &Game) -> Mood {
    // Calm (no bullets) closes the synth filters an octave; a full screen
    // opens them past the score.
    let density = (game.enemy_bullets.len() as f32 / 120.0).min(1.0);
    // The kit sits back until the chain builds, and pushes at x5.
    let drums_db = match game.chain.multiplier {
        0 | 1 => -8.0,
        2 => -4.0,
        3 => -1.5,
        4 => 0.0,
        _ => 1.5,
    };
    let danger = game.player.alive && game.player.hull == 1;
    // Each boss phase past the first lifts the band a semitone.
    let cents = game
        .boss
        .as_ref()
        .map_or(0.0, |b| 100.0 * f32::from(b.phase.clamp(1, 3) - 1));
    Mood {
        cutoff: -1.0 + 1.5 * density,
        drums_db,
        danger: if danger { 1.0 } else { 0.0 },
        cents,
    }
}

/// One tick of smoothing toward `target`, landing exactly once close so a
/// settled mood stops sending: the filter over ~1 s, the kit and danger
/// over ~0.25 s; the key change lands at once (the phase-change hit
/// covers it).
fn next_mood(now: &Mood, target: &Mood) -> Mood {
    let ease = |from: f32, to: f32, ticks: f32| {
        if (to - from).abs() <= 0.01 {
            to
        } else {
            from + (to - from) / ticks
        }
    };
    Mood {
        cutoff: ease(now.cutoff, target.cutoff, 60.0),
        drums_db: ease(now.drums_db, target.drums_db, 15.0),
        danger: ease(now.danger, target.danger, 15.0),
        cents: target.cents,
    }
}

/// The VOLUME setting (0..=10) as an amplitude: squared, so the steps
/// sound even rather than crowding at the top.
pub fn volume_gain(volume: u8) -> f32 {
    let v = f32::from(volume.min(10)) / 10.0;
    v * v
}

/// Playfield x (0..600) to a gentle stereo position.
fn pan(x: f32) -> f32 {
    ((x - 300.0) / 300.0).clamp(-1.0, 1.0) * 0.6
}

/// Minimum ticks between two plays of one cue. Every cue plays at most
/// once a tick; the rapid ones are thinned so they do not sum over the
/// music (MUSIC_PRODUCTION.md §4, mix note).
fn min_gap(cue: Cue) -> u64 {
    use Cue::*;
    match cue {
        ShotCannon | ShotWing | ShotTail | ShotDrone | EnemyDamaged | BossDamaged | DroneHit => 6,
        EnemyFired | Graze | CreditCollected => 4,
        _ => 1,
    }
}

/// The music a state plays; `None` leaves it as it is (a pause keeps the
/// loop, ducked), `Some(None)` is silence (a stinger has the floor).
pub fn music_for(state: GameState, sector: u8) -> Option<Option<Cue>> {
    use PlayPhase::*;
    let sector_theme = match sector {
        0 | 1 => Cue::Sector1,
        2 => Cue::Sector2,
        _ => Cue::Sector3,
    };
    Some(match state {
        GameState::Title | GameState::Attract => Some(Cue::Title),
        GameState::SectorIntro => Some(sector_theme),
        GameState::Playing(Waves | MidBossGate | BossGate) => Some(sector_theme),
        GameState::Playing(MidBossWarning | BossWarning | BossDefeated) => None,
        GameState::Playing(MidBoss | Boss) => Some(Cue::Boss),
        GameState::Shop => Some(Cue::Shop),
        GameState::SectorClear | GameState::GameOver | GameState::Victory => None,
        GameState::Paused => return None,
    })
}

/// The effect (or stinger) an event plays, its gain before VOLUME, and
/// its x for panning. Gains follow MUSIC_PRODUCTION.md §4: rapid events
/// ~0.3, deaths and pickups ~0.6, the big moments and stingers 1.0.
pub fn effect(e: &GameEvent) -> Option<(Cue, f32, Option<f32>)> {
    use GameEvent as E;
    const RAPID: f32 = 0.3;
    Some(match *e {
        E::ShotFired { weapon, x, .. } => {
            let cue = match weapon {
                Weapon::Cannon => Cue::ShotCannon,
                Weapon::Wing => Cue::ShotWing,
                Weapon::Tail => Cue::ShotTail,
                Weapon::Drone => Cue::ShotDrone,
            };
            (cue, RAPID, Some(x))
        }
        E::EnemyFired { x, .. } => (Cue::EnemyFired, RAPID, Some(x)),
        E::BulletBurst { x, .. } => (Cue::BulletBurst, 0.5, Some(x)),
        E::EdgeWarning { .. } => (Cue::EdgeWarning, 0.6, None),
        E::EnemyTelegraph { x, .. } => (Cue::EnemyTelegraph, 0.5, Some(x)),
        E::BeamStarted { x, .. } => (Cue::BeamStarted, 0.6, Some(x)),
        E::EnemyDamaged { x, .. } => (Cue::EnemyDamaged, RAPID, Some(x)),
        E::EnemyDied { kind, x, .. } => {
            use EnemyKind::*;
            let cue = match kind {
                Mote | Skiff => Cue::EnemyDiedSmall,
                Lancer | Riser | Loom | Bastion => Cue::EnemyDiedMedium,
                Bulwark => Cue::EnemyDiedLarge,
            };
            (cue, 0.6, Some(x))
        }
        E::PlayerHit { x, .. } => (Cue::PlayerHit, 0.8, Some(x)),
        E::PlayerDied { .. } => (Cue::PlayerDied, 1.0, None),
        E::PlayerRespawned { .. } => (Cue::PlayerRespawned, 0.7, None),
        E::FocusChanged { on: true } => (Cue::FocusOn, 0.5, None),
        E::FocusChanged { on: false } => (Cue::FocusOff, 0.5, None),
        E::Graze { x, .. } => (Cue::Graze, RAPID, Some(x)),
        E::DroneHit { .. } => (Cue::DroneHit, RAPID, None),
        E::DroneLost { x, .. } => (Cue::DroneLost, 0.6, Some(x)),
        E::MegablastReady { .. } => (Cue::MegablastReady, 0.8, None),
        E::MegablastFired { .. } => (Cue::MegablastFired, 1.0, None),
        E::BulletsCancelled { .. } => (Cue::BulletsCancelled, 0.7, None),
        E::ChainMilestone { .. } => (Cue::ChainMilestone, 0.7, None),
        E::ChainBroken { .. } => (Cue::ChainBroken, 0.6, None),
        E::PowerCoreDropped { x, .. } => (Cue::PowerCoreDropped, 0.7, Some(x)),
        E::PowerCoreRecovered { .. } => (Cue::PowerCoreRecovered, 0.7, None),
        E::CreditCollected { .. } => (Cue::CreditCollected, RAPID, None),
        E::CollectLineTriggered { .. } => (Cue::CollectLine, 0.6, None),
        E::Extend { .. } => (Cue::Extend, 0.9, None),
        E::HintShown { .. } => (Cue::HintShown, 0.6, None),
        E::BossWarning { .. } => (Cue::Warning, 1.0, None),
        E::BossPattern { .. } => (Cue::BossPattern, 0.6, None),
        E::BossDamaged { x, .. } => (Cue::BossDamaged, RAPID, Some(x)),
        E::BossPartDestroyed { x, .. } => (Cue::BossPartDestroyed, 0.8, Some(x)),
        E::BossPhaseChanged { .. } => (Cue::BossPhaseChanged, 1.0, None),
        E::Overload { .. } => (Cue::Overload, 0.9, None),
        E::BossExplosion { x, .. } => (Cue::BossExplosion, 0.6, Some(x)),
        E::BossDefeated { .. } => (Cue::BossDefeated, 1.0, None),
        E::SectorCleared { .. } => (Cue::Clear, 1.0, None),
        E::TallyLine { .. } => (Cue::TallyLine, 0.6, None),
        E::TallyDone { .. } => (Cue::TallyDone, 0.8, None),
        E::MenuMoved { .. } | E::VolumeChanged { .. } => (Cue::MenuMoved, 0.6, None),
        E::MenuConfirmed { .. } => (Cue::MenuConfirmed, 0.7, None),
        E::MenuBack { .. } => (Cue::MenuBack, 0.6, None),
        E::ShopItemBought { .. } => (Cue::ShopItemBought, 0.7, None),
        E::ShopItemSold { .. } => (Cue::ShopItemSold, 0.7, None),
        E::ShopPurchaseFailed { .. } => (Cue::ShopPurchaseFailed, 0.7, None),
        E::ShopLaunched => (Cue::ShopLaunched, 0.8, None),
        E::Paused => (Cue::Paused, 0.7, None),
        E::Resumed => (Cue::Resumed, 0.7, None),
        E::GameOver { .. } => (Cue::GameOver, 1.0, None),
        E::Victory { .. } => (Cue::Victory, 1.0, None),
        E::NewHighScore { .. } => (Cue::NewHighScore, 0.9, None),
        // Silent by design (§4), or carried by the music change.
        E::FiringChanged { .. }
        | E::EnemySpawned { .. }
        | E::BeamEnded { .. }
        | E::EnemyEscaped { .. }
        | E::MegablastEnded
        | E::Hitstop { .. }
        | E::DroneRebuilt { .. }
        | E::PowerCoreExpired { .. }
        | E::PaceChanged { .. }
        | E::BossEngaged { .. }
        | E::BossTimeout { .. }
        | E::SectorStarted { .. }
        | E::StateChanged { .. }
        | E::EffectsChanged { .. }
        | E::RunStarted { .. }
        | E::RunEnded { .. }
        | E::AttractStarted
        | E::AttractEnded
        | E::QuitRequested => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::DEFAULT_VOLUME;

    fn shot(x: f32) -> (u64, GameEvent) {
        let e = GameEvent::ShotFired {
            weapon: Weapon::Cannon,
            x,
            y: 700.0,
        };
        (0, e)
    }

    fn plays(out: &[Command<Cue>]) -> Vec<Cue> {
        out.iter()
            .filter_map(|c| match c {
                Command::Play { sound, .. } => Some(*sound),
                _ => None,
            })
            .collect()
    }

    fn musics(out: &[Command<Cue>]) -> Vec<Option<Cue>> {
        out.iter()
            .filter_map(|c| match c {
                Command::Music(m) => Some(*m),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn title_plays_the_title_theme_once() {
        let game = Game::with_seed(1);
        let mut d = Director::default();
        let mut out = Vec::new();
        d.update(&game, &[], &mut out);
        assert_eq!(musics(&out), [Some(Cue::Title)]);
        out.clear();
        d.update(&game, &[], &mut out);
        assert!(out.is_empty(), "nothing changes, nothing is sent: {out:?}");
    }

    #[test]
    fn state_machine_maps_every_state() {
        use PlayPhase::*;
        assert_eq!(
            music_for(GameState::SectorIntro, 2),
            Some(Some(Cue::Sector2))
        );
        assert_eq!(
            music_for(GameState::Playing(Waves), 3),
            Some(Some(Cue::Sector3))
        );
        assert_eq!(music_for(GameState::Playing(BossWarning), 1), Some(None));
        assert_eq!(
            music_for(GameState::Playing(MidBoss), 2),
            Some(Some(Cue::Boss))
        );
        assert_eq!(
            music_for(GameState::Playing(Boss), 1),
            Some(Some(Cue::Boss))
        );
        assert_eq!(music_for(GameState::Shop, 1), Some(Some(Cue::Shop)));
        assert_eq!(music_for(GameState::GameOver, 1), Some(None));
        assert_eq!(music_for(GameState::Paused, 1), None);
    }

    #[test]
    fn boss_waits_for_the_warning_but_other_loops_cut_stingers() {
        let mut game = Game::with_seed(1);
        let mut d = Director::default();
        let mut out = Vec::new();
        game.state = GameState::Playing(PlayPhase::Waves);
        d.update(&game, &[], &mut out);
        out.clear();

        game.state = GameState::Playing(PlayPhase::BossWarning);
        let warn = GameEvent::BossWarning {
            boss: crate::levels::BossKind::Warden,
        };
        d.update(&game, &[(0, warn)], &mut out);
        assert_eq!(plays(&out), [Cue::Warning]);
        assert_eq!(musics(&out), [None]);
        out.clear();

        game.state = GameState::Playing(PlayPhase::Boss);
        d.update(&game, &[], &mut out);
        assert_eq!(out, [Command::Music(Some(Cue::Boss))], "no CutHeld");
        out.clear();

        game.state = GameState::Shop;
        d.update(&game, &[], &mut out);
        assert_eq!(out, [Command::CutHeld, Command::Music(Some(Cue::Shop))]);
    }

    #[test]
    fn pause_ducks_the_music_and_volume_is_one_command() {
        let mut game = Game::with_seed(1);
        game.volume = 10;
        let mut d = Director::default();
        let mut out = Vec::new();
        game.state = GameState::Playing(PlayPhase::Waves);
        d.update(&game, &[], &mut out);
        assert_eq!(
            out[0],
            Command::Volume(1.0),
            "sent before anything: {out:?}"
        );
        assert!(out.contains(&Command::MusicLevel(1.0)));
        out.clear();

        game.state = GameState::Paused;
        d.update(&game, &[], &mut out);
        assert_eq!(out, [Command::MusicLevel(PAUSE_LEVEL)], "loop kept, ducked");
        out.clear();

        // VOLUME scales everything at the mixer: the effect keeps its own
        // gain and the music level stays the pause's.
        game.volume = 5;
        d.update(&game, &[(0, GameEvent::Resumed)], &mut out);
        assert_eq!(
            out,
            [
                Command::Volume(0.25),
                Command::Play {
                    sound: Cue::Resumed,
                    gain: 0.7,
                    pan: 0.0,
                    pitch: 1.0,
                    duck: 0.0
                },
            ]
        );
        assert_eq!(volume_gain(0), 0.0);
        assert!(volume_gain(DEFAULT_VOLUME) > 0.5);
    }

    #[test]
    fn rapid_effects_are_throttled_and_panned() {
        let game = Game::with_seed(1);
        let mut d = Director::default();
        let mut out = Vec::new();
        d.update(&game, &[shot(0.0), shot(600.0)], &mut out);
        let Some(Command::Play { pan, gain, .. }) =
            out.iter().find(|c| matches!(c, Command::Play { .. }))
        else {
            panic!("{out:?}")
        };
        assert_eq!(*pan, -0.6);
        assert!(*gain < 0.35);
        assert_eq!(plays(&out).len(), 1, "one shot per tick");
        // Ticks 2..6 are inside the gap; tick 7 plays again.
        let mut played = 0;
        for _ in 0..6 {
            out.clear();
            d.update(&game, &[shot(300.0)], &mut out);
            played += plays(&out).len();
        }
        assert_eq!(played, 1);
    }

    #[test]
    fn the_mood_follows_bullets_chain_hull_and_boss_phase() {
        let mut game = Game::with_seed(1);
        game.state = GameState::Playing(PlayPhase::Waves);
        let calm = mood_for(&game);
        assert_eq!(
            (calm.cutoff, calm.drums_db, calm.danger, calm.cents),
            (-1.0, -8.0, 0.0, 0.0)
        );
        game.chain.multiplier = 5;
        game.player.hull = 1;
        let tense = mood_for(&game);
        assert_eq!((tense.drums_db, tense.danger), (1.5, 1.0));

        let mut d = Director::default();
        let mut out = Vec::new();
        for _ in 0..600 {
            d.update(&game, &[], &mut out);
        }
        assert_eq!(d.mood(), tense, "settles exactly, then stops changing");
        d.update(&game, &[], &mut out);
        assert_eq!(d.mood(), tense);
    }

    #[test]
    fn every_stinger_holds_the_music_and_effects_do_not() {
        use sonomorph::advanced::Sound;
        for &cue in Cue::ALL {
            let stinger = matches!(
                cue,
                Cue::Warning | Cue::Clear | Cue::GameOver | Cue::Victory | Cue::Logo
            );
            assert_eq!(cue.holds_music(), stinger, "{cue:?}");
        }
    }

    #[test]
    fn the_big_moments_outrank_the_rapid_cues() {
        use sonomorph::advanced::Sound;
        for &cue in Cue::ALL {
            let big = cue.holds_music()
                || matches!(
                    cue,
                    Cue::MegablastFired
                        | Cue::PlayerDied
                        | Cue::BossPhaseChanged
                        | Cue::BossDefeated
                );
            assert_eq!(cue.priority(), u8::from(big), "{cue:?}");
        }
        assert_eq!(Cue::ShotCannon.priority(), 0);
    }
}
