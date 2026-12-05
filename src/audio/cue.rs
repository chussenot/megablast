//! Every rendered sound, embedded from what build.rs wrote to
//! `$OUT_DIR/audio/` (music as QOA, effects as mu-law).

use sonomorph::advanced::{Clip, Sound};

macro_rules! cues {
    (music: [$($m:ident = $mf:literal,)*] sfx: [$($s:ident = $sf:literal,)*]) => {
        /// A music cue or an effect, named after its `.score`.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Cue { $($m,)* $($s,)* }

        impl Cue {
            /// Every cue, in declaration order (`self as usize` indexes it).
            pub const ALL: &[Cue] = &[$(Cue::$m,)* $(Cue::$s,)*];

            /// The `.score` file stem the cue was rendered from.
            pub fn name(self) -> &'static str {
                match self { $(Cue::$m => $mf,)* $(Cue::$s => $sf,)* }
            }
        }

        impl Sound for Cue {
            fn clip(self) -> Clip {
                match self {
                    $(Cue::$m => Clip::Qoa(include_bytes!(
                        concat!(env!("OUT_DIR"), "/audio/", $mf, ".qoa")
                    )),)*
                    $(Cue::$s => Clip::MuLaw(include_bytes!(
                        concat!(env!("OUT_DIR"), "/audio/", $sf, ".ulaw")
                    )),)*
                }
            }

            /// The stingers: a music change waits until they finish.
            fn holds_music(self) -> bool {
                matches!(
                    self,
                    Cue::Warning | Cue::Clear | Cue::GameOver | Cue::Victory | Cue::Logo
                )
            }

            /// Past the mixer's 48 voices it steals the lowest rank, the
            /// oldest among equals: the big moments (the stingers, a
            /// Megablast, a death, a boss phase, a boss's end) outrank
            /// the rapid cues, so a burst of shots can never take them.
            fn priority(self) -> u8 {
                match self {
                    Cue::Warning
                    | Cue::Clear
                    | Cue::GameOver
                    | Cue::Victory
                    | Cue::Logo
                    | Cue::MegablastFired
                    | Cue::PlayerDied
                    | Cue::BossPhaseChanged
                    | Cue::BossDefeated => 1,
                    _ => 0,
                }
            }
        }
    };
}

cues! {
music: [
    Title = "title",
    Sector1 = "sector1",
    Sector2 = "sector2",
    Sector3 = "sector3",
    Boss = "boss",
    Warning = "warning",
    Clear = "clear",
    Shop = "shop",
    GameOver = "gameover",
    Victory = "victory",
    Logo = "logo",
]
sfx: [
    ShotCannon = "shot_cannon",
    ShotWing = "shot_wing",
    ShotTail = "shot_tail",
    ShotDrone = "shot_drone",
    EnemyFired = "enemy_fired",
    BulletBurst = "bullet_burst",
    EdgeWarning = "edge_warning",
    EnemyTelegraph = "enemy_telegraph",
    BeamStarted = "beam_started",
    EnemyDamaged = "enemy_damaged",
    EnemyDiedSmall = "enemy_died_small",
    EnemyDiedMedium = "enemy_died_medium",
    EnemyDiedLarge = "enemy_died_large",
    PlayerHit = "player_hit",
    PlayerDied = "player_died",
    PlayerRespawned = "player_respawned",
    FocusOn = "focus_on",
    FocusOff = "focus_off",
    Graze = "graze",
    DroneHit = "drone_hit",
    DroneLost = "drone_lost",
    MegablastReady = "megablast_ready",
    MegablastFired = "megablast_fired",
    BulletsCancelled = "bullets_cancelled",
    ChainMilestone = "chain_milestone",
    ChainBroken = "chain_broken",
    PowerCoreDropped = "power_core_dropped",
    PowerCoreRecovered = "power_core_recovered",
    CreditCollected = "credit_collected",
    CollectLine = "collect_line",
    Extend = "extend",
    HintShown = "hint_shown",
    BossPattern = "boss_pattern",
    BossDamaged = "boss_damaged",
    BossPartDestroyed = "boss_part_destroyed",
    BossPhaseChanged = "boss_phase_changed",
    Overload = "overload",
    BossExplosion = "boss_explosion",
    BossDefeated = "boss_defeated",
    TallyLine = "tally_line",
    TallyDone = "tally_done",
    MenuMoved = "menu_moved",
    MenuConfirmed = "menu_confirmed",
    MenuBack = "menu_back",
    ShopItemBought = "shop_item_bought",
    ShopItemSold = "shop_item_sold",
    ShopPurchaseFailed = "shop_purchase_failed",
    ShopLaunched = "shop_launched",
    Paused = "paused",
    Resumed = "resumed",
    NewHighScore = "new_high_score",
]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_score_has_a_cue_and_every_cue_has_audio() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/audio");
        let mut scores: Vec<String> = std::fs::read_dir(format!("{root}/sfx"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "score"))
            .map(|p| p.file_stem().unwrap().to_str().unwrap().to_owned())
            .collect();
        for dir in std::fs::read_dir(format!("{root}/music")).unwrap() {
            let name = dir.unwrap().file_name().into_string().unwrap();
            if name != "shared" {
                scores.push(name);
            }
        }
        let mut names: Vec<String> = Cue::ALL.iter().map(|c| c.name().to_owned()).collect();
        scores.sort();
        names.sort();
        assert_eq!(scores, names);
        for (i, &cue) in Cue::ALL.iter().enumerate() {
            assert_eq!(cue as usize, i);
            let (Clip::Qoa(b) | Clip::MuLaw(b)) = cue.clip();
            assert!(!b.is_empty(), "{cue:?} rendered empty");
        }
    }
}
