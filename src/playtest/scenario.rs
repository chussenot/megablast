//! Snapshot scenarios: scripted ways of driving a `Game` (with the
//! [`Autopilot`] and, where play can't be relied on to get there, by
//! setting public `Game` fields) to a moment worth looking at. The
//! `snapshot` binary only adds the GPU half: it steps a [`Director`] tick
//! by tick and renders the frames it is asked for.
//!
//! Ticks: `run`, `title` and `pause` captures are at absolute ticks since
//! the game was created. The other scenarios have an **anchor** -- the
//! tick their moment first happened (shop opened, boss on screen, game
//! over, victory) -- and captures are offsets from it.

use std::collections::VecDeque;
use std::fmt;
use std::str::FromStr;

use crate::events::GameEvent;
use crate::game::{shop, Game, GameState, Input, PlayPhase};
use crate::playtest::autopilot::LAST_LEVEL;
use crate::playtest::{Autopilot, Skill};
use crate::FIXED_DT;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    /// Just play (the bot, from the title screen on).
    Run,
    /// The title/menu screen: nothing is pressed.
    Title,
    /// Play like `run`; at each capture tick press Pause, capture the
    /// paused frame(s), then unpause and carry on.
    Pause,
    /// Play until the between-level shop opens (anchor), then keep
    /// shopping with the bot's policy but never press Leave, so every
    /// offset still shows the shop (purchases happen in front of the
    /// camera; the cursor ends parked on Leave). Fallback: a fresh game
    /// put straight into the level-1 shop with 1250 credits.
    Shop,
    /// Play until the first boss is on screen (anchor). Fallback: a fresh
    /// game with a boss spawned directly.
    Boss,
    /// Play until Game Over (anchor; use `--skill novice` for a natural
    /// one). Fallback: a fresh game on its last life on its last hull segment with the
    /// ship left idle until it dies; if even that times out, the state is
    /// set to GameOver directly.
    GameOver,
    /// Play until Victory (anchor). Fallback: a fresh game put in the
    /// final shop with the cursor on Leave, which the bot then presses.
    Victory,
}

impl Scenario {
    pub const ALL: [Scenario; 7] = [
        Scenario::Run,
        Scenario::Title,
        Scenario::Pause,
        Scenario::Shop,
        Scenario::Boss,
        Scenario::GameOver,
        Scenario::Victory,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Scenario::Run => "run",
            Scenario::Title => "title",
            Scenario::Pause => "pause",
            Scenario::Shop => "shop",
            Scenario::Boss => "boss",
            Scenario::GameOver => "gameover",
            Scenario::Victory => "victory",
        }
    }

    /// Whether `--ticks` are offsets from the scenario's anchor (vs
    /// absolute ticks since the game was created).
    pub fn is_anchored(self) -> bool {
        !matches!(self, Scenario::Run | Scenario::Title | Scenario::Pause)
    }

    /// Capture ticks used when `--ticks` isn't given.
    pub fn default_ticks(self) -> &'static [u64] {
        match self {
            Scenario::Run => &[600, 1800, 4200],
            Scenario::Title => &[0],
            Scenario::Pause => &[1800],
            Scenario::Shop => &[0, 30],
            // Boss patterns cycle every 2 s: catch all three.
            Scenario::Boss => &[0, 240, 480, 720],
            Scenario::GameOver | Scenario::Victory => &[0],
        }
    }
}

impl fmt::Display for Scenario {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Scenario {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.to_ascii_lowercase();
        Scenario::ALL
            .into_iter()
            .find(|sc| sc.name() == s || (s == "game_over" && *sc == Scenario::GameOver))
            .ok_or_else(|| {
                let names: Vec<_> = Scenario::ALL.iter().map(|s| s.name()).collect();
                format!(
                    "unknown scenario '{s}' (expected one of: {})",
                    names.join(", ")
                )
            })
    }
}

/// Steps a `Game` through a scenario one tick at a time.
pub struct Director {
    pub game: Game,
    bot: Autopilot,
    scenario: Scenario,
    seed: u64,
    tick: u64,
    anchor: Option<u64>,
    /// Ticks to search naturally for the anchor before constructing it.
    search_ticks: u64,
    provenance: String,
    /// Inputs that take precedence over the bot (pause choreography,
    /// idle ship in the game-over fallback).
    injected: VecDeque<Input>,
    idle: bool,
    fallback_started: Option<u64>,
    /// Cash to set when the anchor is reached (`--cash`).
    anchor_cash: Option<u32>,
}

impl Director {
    /// A fresh `Game::with_seed(seed)` driven by `Autopilot::new(seed,
    /// skill)`. `search_ticks` caps how long an anchored scenario plays
    /// naturally before falling back to constructing its moment.
    pub fn new(scenario: Scenario, seed: u64, skill: Skill, search_ticks: u64) -> Self {
        let mut d = Self {
            game: Game::with_seed(seed),
            bot: Autopilot::new(seed, skill),
            scenario,
            seed,
            tick: 0,
            anchor: None,
            search_ticks,
            provenance: "natural".to_string(),
            injected: VecDeque::new(),
            idle: scenario == Scenario::Title,
            fallback_started: None,
            anchor_cash: None,
        };
        if !scenario.is_anchored() {
            d.anchor = Some(0);
        }
        d
    }

    /// Sets the player's cash to `cash` the moment the anchor is reached
    /// (e.g. to see the shop with money to spend).
    pub fn set_anchor_cash(&mut self, cash: Option<u32>) {
        self.anchor_cash = cash;
    }

    pub fn scenario(&self) -> Scenario {
        self.scenario
    }

    /// Ticks simulated so far.
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// Tick at which the scenario's moment happened, once it has.
    pub fn anchor(&self) -> Option<u64> {
        self.anchor
    }

    /// The tick `--ticks` values are measured in: ticks since the anchor
    /// (absolute ticks for unanchored scenarios), `None` before it.
    pub fn scenario_tick(&self) -> Option<u64> {
        self.anchor.map(|a| self.tick - a)
    }

    /// "natural", or how the moment was constructed.
    pub fn provenance(&self) -> &str {
        &self.provenance
    }

    /// Queues a Pause press for the next tick (takes effect from Playing).
    pub fn press_pause(&mut self) {
        self.injected.push_back(Input {
            pause: true,
            ..Input::default()
        });
    }

    /// Queues release + press so a paused game resumes.
    pub fn resume(&mut self) {
        self.injected.push_back(Input::default());
        self.press_pause();
    }

    /// Runs one tick and returns the events it produced.
    pub fn step(&mut self) -> Vec<GameEvent> {
        let input = if let Some(i) = self.injected.pop_front() {
            i
        } else if self.idle {
            Input {
                fire: self.game.state.in_sector(),
                ..Input::default()
            }
        } else {
            let mut input = self.bot.input(&self.game);
            let browsing_shop = self.scenario == Scenario::Shop
                && self.anchor.is_some()
                && self.game.state == GameState::Shop;
            if browsing_shop && input.confirm && shop_cursor(&self.game) == shop::LAUNCH {
                input = Input::default();
            }
            // The bot confirms through end screens (live autoplay loops
            // into a new run); an end-screen scenario holds its screen.
            let ended = matches!(self.game.state, GameState::GameOver | GameState::Victory);
            if ended && self.anchor.is_some() {
                input = Input::default();
            }
            input
        };
        self.game.tick(&input, FIXED_DT);
        self.tick += 1;
        let events = std::mem::take(&mut self.game.events);
        if self.anchor.is_none() {
            if self.reached() {
                self.set_anchor();
            } else {
                self.maybe_fall_back();
            }
        }
        events
    }

    fn set_anchor(&mut self) {
        self.anchor = Some(self.tick);
        if let Some(cash) = self.anchor_cash {
            self.game.credits = cash;
        }
    }

    fn reached(&self) -> bool {
        match self.scenario {
            Scenario::Run | Scenario::Title | Scenario::Pause => true,
            Scenario::Shop => self.game.state == GameState::Shop,
            Scenario::Boss => self.game.boss.as_ref().is_some_and(|b| b.y >= 0.0),
            Scenario::GameOver => self.game.state == GameState::GameOver,
            Scenario::Victory => self.game.state == GameState::Victory,
        }
    }

    /// Constructs the scenario's moment if natural play missed it: the
    /// game ended the wrong way, or `search_ticks` ran out.
    fn maybe_fall_back(&mut self) {
        let ended = matches!(self.game.state, GameState::GameOver | GameState::Victory);
        let budget_spent = self.tick >= self.search_ticks;
        if let Some(started) = self.fallback_started {
            // Game-over fallback still waiting for the idle ship to die.
            if self.scenario == Scenario::GameOver && self.tick - started >= self.search_ticks {
                self.game.state = GameState::GameOver;
                self.game.events.push(GameEvent::GameOver {
                    score: self.game.score,
                    sector: self.game.sector,
                });
                self.provenance.push_str("; state forced to GameOver");
                self.set_anchor();
            }
            return;
        }
        if !ended && !budget_spent {
            return;
        }
        self.fallback_started = Some(self.tick);
        let why = if ended {
            format!("natural play ended in {:?} first", self.game.state)
        } else {
            format!("not reached in {} ticks", self.search_ticks)
        };
        let mut game = Game::with_seed(self.seed);
        let how = match self.scenario {
            Scenario::Shop => {
                game.state = GameState::Shop;
                game.credits = 1250;
                "fresh game put straight into the level-1 shop with 1250 credits"
            }
            Scenario::Boss => {
                game.state = GameState::Playing(PlayPhase::Boss);
                game.boss = Some(crate::game::warden::new_warden());
                "fresh game with a boss spawned directly"
            }
            Scenario::GameOver => {
                game.state = GameState::Playing(PlayPhase::Waves);
                game.lives = 1;
                game.player.hull = 1;
                self.idle = true;
                "fresh game on its last life on its last hull segment, ship left idle until hit"
            }
            Scenario::Victory => {
                game.state = GameState::Shop;
                game.sector = LAST_LEVEL as u8;
                "fresh game put in the final shop with the cursor on Leave"
            }
            Scenario::Run | Scenario::Title | Scenario::Pause => unreachable!("never anchored"),
        };
        self.game = game;
        self.provenance = format!("constructed ({why}): {how}");
        if self.reached() {
            self.set_anchor();
        }
    }
}

fn shop_cursor(game: &Game) -> u8 {
    game.shop.as_ref().map_or(0, |s| s.cursor)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_until_anchor(scenario: Scenario, skill: Skill, search: u64) -> Director {
        let mut d = Director::new(scenario, 1, skill, search);
        while d.anchor().is_none() {
            d.step();
            assert!(d.tick() < 4 * search + 10_000, "{scenario} never anchored");
        }
        d
    }

    #[test]
    fn names_round_trip() {
        for s in Scenario::ALL {
            assert_eq!(s.name().parse::<Scenario>(), Ok(s));
        }
        assert!("credits".parse::<Scenario>().is_err());
    }

    #[test]
    fn title_stays_on_the_menu() {
        let mut d = Director::new(Scenario::Title, 1, Skill::Expert, 100);
        for _ in 0..300 {
            d.step();
        }
        assert_eq!(d.game.state, GameState::Title);
        assert_eq!(d.scenario_tick(), Some(300));
    }

    #[test]
    fn pause_choreography_pauses_and_resumes() {
        let mut d = Director::new(Scenario::Pause, 1, Skill::Expert, 100);
        for _ in 0..240 {
            d.step();
        }
        assert!(d.game.state.in_sector());
        d.press_pause();
        d.step();
        assert_eq!(d.game.state, GameState::Paused);
        for _ in 0..10 {
            d.step();
        }
        assert_eq!(d.game.state, GameState::Paused);
        d.resume();
        d.step();
        d.step();
        assert!(d.game.state.in_sector());
    }

    #[test]
    fn boss_scenario_reaches_the_boss_by_playing() {
        let d = run_until_anchor(Scenario::Boss, Skill::Expert, 40_000);
        assert_eq!(d.provenance(), "natural");
        assert!(d.game.boss.is_some());
    }

    #[test]
    fn shop_scenario_shops_but_never_leaves() {
        let mut d = Director::new(Scenario::Shop, 1, Skill::Expert, 50);
        d.set_anchor_cash(Some(1000));
        while d.anchor().is_none() {
            d.step();
        }
        for _ in 0..600 {
            d.step();
        }
        assert_eq!(d.game.state, GameState::Shop);
        assert_eq!(shop_cursor(&d.game), shop::LAUNCH);
        assert_eq!(d.game.loadout.cannon_tier, 2, "1000 buys the 600 cannon");
        assert_eq!(d.game.loadout.drones_owned, 1, "...then a 400 drone");
        assert_eq!(d.game.credits, 0);
    }

    #[test]
    fn fallbacks_construct_the_moment_when_play_misses_it() {
        let d = run_until_anchor(Scenario::Shop, Skill::Expert, 50);
        assert_eq!(d.game.state, GameState::Shop);
        assert!(d.provenance().starts_with("constructed"));

        let d = run_until_anchor(Scenario::Boss, Skill::Expert, 50);
        assert!(d.game.boss.is_some());

        let d = run_until_anchor(Scenario::Victory, Skill::Expert, 50);
        assert_eq!(d.game.state, GameState::Victory);

        let d = run_until_anchor(Scenario::GameOver, Skill::Expert, 50);
        assert_eq!(d.game.state, GameState::GameOver);
    }

    #[test]
    fn end_screen_scenarios_hold_their_screen() {
        for (sc, state) in [
            (Scenario::Victory, GameState::Victory),
            (Scenario::GameOver, GameState::GameOver),
        ] {
            let mut d = run_until_anchor(sc, Skill::Expert, 50);
            // Past the GameOver menu delay and Victory's input lock.
            for _ in 0..1200 {
                d.step();
            }
            assert_eq!(d.game.state, state, "{sc:?}");
        }
    }
}
