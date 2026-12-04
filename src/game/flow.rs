//! The state machine around play (§1 menus, §6.4 shop input, §12 flow):
//! title, pause, game over, victory, sector intro/clear, shop and runs.

use super::menu::ConfirmPrompt;
use super::player;
use super::{shop, waves, Game, GameState, Input, Item, MenuItem, MenuKind, MenuView, PlayPhase};
use crate::events::GameEvent;
use crate::levels;

/// SectorIntro length (§12).
pub const INTRO_TICKS: u32 = 300;
/// SectorClear: minimum before Confirm skips, and the automatic exit.
pub const CLEAR_SKIP_TICKS: u32 = 120;
pub const CLEAR_TICKS: u32 = 360;
/// GameOver sequence before its menu appears.
pub const GAME_OVER_TICKS: u32 = 240;
/// The sim stays frozen this long after RESUME (§14.2 #12).
pub const RESUME_FREEZE_TICKS: u8 = 48;
/// Shop input lockout (§6.4).
pub const SHOP_LOCKOUT_TICKS: u16 = 72;
/// Back held this long on an owned item sells one level.
pub const SELL_HOLD_TICKS: u16 = 60;
/// Menu key repeat: first after 36 ticks held, then every 12 (§1).
const REPEAT_DELAY: u16 = 36;
const REPEAT_EVERY: u16 = 12;
const RUN_SEED_MIX: u64 = 0x9E37_79B9_7F4A_7C15;
pub const MAX_VOLUME: u8 = 10;

/// Directions with key repeat, in `Game.repeat` order.
#[derive(Clone, Copy)]
pub(crate) enum Dir {
    Up = 0,
    Down = 1,
    Left = 2,
    Right = 3,
}

fn held(input: &Input, d: Dir) -> bool {
    match d {
        Dir::Up => input.up,
        Dir::Down => input.down,
        Dir::Left => input.left,
        Dir::Right => input.right,
    }
}

impl Game {
    /// Advances key-repeat counters; call once per tick before menus read
    /// `nav`.
    pub(crate) fn update_repeat(&mut self, input: &Input) {
        for d in [Dir::Up, Dir::Down, Dir::Left, Dir::Right] {
            let c = &mut self.repeat[d as usize];
            *c = if held(input, d) {
                c.saturating_add(1)
            } else {
                0
            };
        }
    }

    /// A menu step in `d`: the press itself, then key repeat.
    pub(crate) fn nav(&self, input: &Input, d: Dir) -> bool {
        let n = self.repeat[d as usize];
        (held(input, d) && !held(&self.prev_input, d))
            || (n > REPEAT_DELAY && (n - REPEAT_DELAY).is_multiple_of(REPEAT_EVERY))
    }

    /// Starts a fresh run from `seed`, keeping the high score, volume,
    /// effects setting and run counter (§12), and opens sector 1.
    pub fn new_run(&mut self, seed: u64) {
        let old = std::mem::replace(self, Game::with_seed(seed));
        self.events = old.events;
        self.state = old.state;
        self.high_score = old.high_score;
        self.volume = old.volume;
        self.effects_reduced = old.effects_reduced;
        self.base_seed = old.base_seed;
        self.run_index = old.run_index;
        self.run_high_start = self.high_score;
        self.menu = None;
        self.events.push(GameEvent::RunStarted { seed });
        self.start_sector(1);
    }

    /// The seed of the next run started from a menu: the first run of a
    /// game uses its own seed (§12).
    fn restart(&mut self) {
        let seed = self.base_seed ^ self.run_index.wrapping_mul(RUN_SEED_MIX);
        self.run_index += 1;
        self.new_run(seed);
    }

    /// Opens sector `n` (or Victory past the last): SectorIntro, with the
    /// arena reset (§9.1).
    pub(crate) fn start_sector(&mut self, n: u8) {
        let Some(script) = levels::sector(n) else {
            return self.victory();
        };
        self.sector = n;
        self.sector_name = SECTOR_NAMES[(n as usize - 1).min(SECTOR_NAMES.len() - 1)];
        self.scroll_speed = script.scroll_speed(0.0);
        self.scheduler = waves::Scheduler::new(script);
        self.reset_arena();
        self.rebuild_drones();
        self.stats = super::scoring::SectorStats::default();
        // Partial charge carries over as a fraction of the stock cost (§4).
        let cost = super::megablast::stock_cost(n);
        let mb = &mut self.megablast;
        mb.meter *= cost as f32 / mb.stock_cost as f32;
        mb.stock_cost = cost;
        self.controls_card = n == 1;
        self.hitstop = 0;
        self.player
            .start_fly_in(player::FLY_IN_TICKS, player::InvulnCause::Intro);
        self.events.push(GameEvent::SectorStarted { sector: n });
        self.set_state(GameState::SectorIntro);
    }

    /// SectorIntro → Waves after `INTRO_TICKS`.
    pub(crate) fn tick_intro_timer(&mut self) {
        if self.state == GameState::SectorIntro && self.state_ticks >= INTRO_TICKS {
            self.controls_card = false;
            self.set_state(GameState::Playing(PlayPhase::Waves));
        }
    }

    /// The boss is gone and the pickups collected: the tally.
    pub(crate) fn clear_sector(&mut self) {
        self.boss = None;
        self.collect_line_y = None;
        self.events.push(GameEvent::SectorCleared {
            sector: self.sector,
        });
        self.start_tally();
        self.set_state(GameState::SectorClear);
    }

    pub(crate) fn tick_sector_clear(&mut self, input: &Input) {
        let skip = self.state_ticks >= CLEAR_SKIP_TICKS && self.pressed(input, |i| i.confirm);
        let done = self.tick_tally(skip);
        self.check_extends();
        if !done {
            return;
        }
        if levels::sector(self.sector + 1).is_some() {
            self.open_shop();
        } else {
            self.victory();
        }
    }

    fn victory(&mut self) {
        self.final_tally();
        self.check_extends();
        self.events.push(GameEvent::Victory { score: self.score });
        self.end_run();
        self.menu = Some(MenuView::new(MenuKind::Victory));
        self.set_state(GameState::Victory);
    }

    /// Lives ran out.
    pub(crate) fn game_over(&mut self) {
        if self.attract {
            return self.end_attract();
        }
        self.events.push(GameEvent::GameOver {
            score: self.score,
            sector: self.sector,
        });
        self.end_run();
        self.menu = None;
        self.set_state(GameState::GameOver);
    }

    /// The live high score (§11): raised as the score passes it, with
    /// `NewHighScore` the first time a run beats the stored best.
    pub(crate) fn raise_high_score(&mut self) {
        if self.attract || self.score <= self.high_score {
            return;
        }
        if self.high_score == self.run_high_start {
            self.events
                .push(GameEvent::NewHighScore { score: self.score });
        }
        self.high_score = self.score;
    }

    fn end_run(&mut self) {
        self.raise_high_score();
        if !self.attract {
            self.events.push(GameEvent::RunEnded {
                score: self.score,
                new_high: self.score > self.run_high_start,
            });
        }
    }

    pub(crate) fn tick_game_over(&mut self, input: &Input) {
        if self.menu.is_none() && self.state_ticks >= GAME_OVER_TICKS {
            self.menu = Some(MenuView::new(MenuKind::GameOver));
            self.mask_buttons();
            return;
        }
        if self.menu.is_some() {
            self.tick_menu(input);
        }
    }

    /// The attract clock (§12): 20 s idle on the Title starts the demo;
    /// it ends after 45 s. Returns true when this tick changed state.
    pub(crate) fn tick_attract_clock(&mut self, input: &Input) -> bool {
        if self.attract {
            self.attract_ticks += 1;
            if self.attract_ticks >= ATTRACT_TICKS {
                self.end_attract();
                return true;
            }
            return false;
        }
        if self.state != GameState::Title
            || self
                .menu
                .as_ref()
                .is_some_and(|m| m.confirm_prompt.is_some())
        {
            self.idle_ticks = 0;
            return false;
        }
        self.idle_ticks = if input.to_bits() == 0 {
            self.idle_ticks + 1
        } else {
            0
        };
        if self.idle_ticks < ATTRACT_IDLE_TICKS {
            return false;
        }
        self.start_attract();
        true
    }

    /// Starts the attract demo: a fixed-seed run the autopilot plays
    /// (director decision 9). Never touches the high score.
    pub fn start_attract(&mut self) {
        self.idle_ticks = 0;
        self.events.push(GameEvent::AttractStarted);
        self.new_run(ATTRACT_SEED);
        self.attract = true;
        self.attract_ticks = 0;
        self.controls_card = false;
    }

    /// Ends the demo (any real key, 45 s or its game over) → Title.
    pub fn end_attract(&mut self) {
        if !self.attract {
            return;
        }
        self.events.push(GameEvent::AttractEnded);
        self.go_to_title();
    }

    fn go_to_title(&mut self) {
        self.menu = Some(MenuView::new(MenuKind::Title));
        self.attract = false;
        self.idle_ticks = 0;
        self.set_state(GameState::Title);
    }

    pub(crate) fn pause(&mut self) {
        // The pausing tick ran no world: it does not count.
        self.resume_to = (self.state, self.state_ticks.saturating_sub(1));
        self.menu = Some(MenuView::new(MenuKind::Pause));
        self.events.push(GameEvent::Paused);
        self.set_state(GameState::Paused);
    }

    fn resume(&mut self) {
        let (to, ticks) = self.resume_to;
        self.menu = None;
        self.events.push(GameEvent::Resumed);
        self.set_state(to);
        self.state_ticks = ticks;
        self.resume_freeze = RESUME_FREEZE_TICKS;
    }

    /// Title, Pause, Game Over and Victory menus (§1 "Menus").
    pub(crate) fn tick_menu(&mut self, input: &Input) {
        let Some(mut menu) = self.menu.take() else {
            return;
        };
        let kind = menu.kind;
        let pause = self.pressed(input, |i| i.pause);
        let back = self.pressed(input, |i| i.back) || (pause && kind != MenuKind::Pause);
        let confirm = self.pressed(input, |i| i.confirm);
        let step = |d| self.nav(input, d);
        let (up, down, left, right) = (
            step(Dir::Up),
            step(Dir::Down),
            step(Dir::Left),
            step(Dir::Right),
        );

        if let Some(prompt) = &mut menu.confirm_prompt {
            if up || down || left || right {
                prompt.yes = !prompt.yes;
                let index = prompt.yes as u8;
                self.events.push(GameEvent::MenuMoved { menu: kind, index });
            }
            let ConfirmPrompt { item, yes } = *prompt;
            if confirm {
                menu.confirm_prompt = None;
                self.events.push(GameEvent::MenuConfirmed {
                    menu: kind,
                    index: yes as u8,
                });
                self.menu = Some(menu);
                if yes {
                    self.menu_action(item);
                }
                return;
            }
            if back || pause {
                menu.confirm_prompt = None;
                self.events.push(GameEvent::MenuBack { menu: kind });
            }
            self.menu = Some(menu);
            return;
        }

        if kind == MenuKind::Pause && pause {
            self.menu = Some(menu);
            return self.resume();
        }
        let n = menu.items.len() as u8;
        if n > 1 && (up || down) {
            menu.cursor = if up {
                (menu.cursor + n - 1) % n
            } else {
                (menu.cursor + 1) % n
            };
            self.events.push(GameEvent::MenuMoved {
                menu: kind,
                index: menu.cursor,
            });
        }
        let selected = menu.selected();
        if left || right {
            match selected {
                Some(MenuItem::Volume) => {
                    let v = if right {
                        (self.volume + 1).min(MAX_VOLUME)
                    } else {
                        self.volume.saturating_sub(1)
                    };
                    if v != self.volume {
                        self.volume = v;
                        self.events.push(GameEvent::VolumeChanged { level: v });
                    }
                }
                Some(MenuItem::Effects) => self.toggle_effects(),
                _ => {}
            }
        }
        if confirm {
            if let Some(item) = selected {
                self.events.push(GameEvent::MenuConfirmed {
                    menu: kind,
                    index: menu.cursor,
                });
                if item.needs_confirm() {
                    menu.confirm_prompt = Some(ConfirmPrompt { item, yes: false });
                    self.menu = Some(menu);
                    return;
                }
                self.menu = Some(menu);
                return self.menu_action(item);
            }
        }
        if back && kind != MenuKind::GameOver {
            self.events.push(GameEvent::MenuBack { menu: kind });
            if kind == MenuKind::Pause {
                self.menu = Some(menu);
                return self.resume();
            }
        }
        self.menu = Some(menu);
    }

    fn toggle_effects(&mut self) {
        self.effects_reduced = !self.effects_reduced;
        self.events.push(GameEvent::EffectsChanged {
            reduced: self.effects_reduced,
        });
    }

    fn menu_action(&mut self, item: MenuItem) {
        match item {
            MenuItem::Start | MenuItem::Retry | MenuItem::RestartRun => self.restart(),
            MenuItem::Quit => self.events.push(GameEvent::QuitRequested),
            MenuItem::Resume => self.resume(),
            MenuItem::QuitToTitle | MenuItem::Title => self.go_to_title(),
            MenuItem::Effects => self.toggle_effects(),
            MenuItem::Volume => {}
        }
    }

    pub(crate) fn open_shop(&mut self) {
        self.shop_state.lockout = SHOP_LOCKOUT_TICKS;
        self.shop_state.sell_hold = 0;
        self.shop_state.sell_armed = false;
        self.shop_state.ship_bought_this_visit = false;
        self.shop = Some(shop::ShopView {
            items: self.shop_items(),
            cursor: 0,
            sell_hold: 0.0,
            lockout_ticks: SHOP_LOCKOUT_TICKS,
        });
        self.set_state(GameState::Shop);
    }

    /// Shop input (§6.4): lockout, vertical cursor, Confirm buys or
    /// launches, Back tap jumps to LAUNCH, Back held sells one level.
    pub(crate) fn tick_shop(&mut self, input: &Input) {
        let Some(mut view) = self.shop.take() else {
            return self.open_shop();
        };
        let st = &mut self.shop_state;
        if st.lockout > 0 {
            st.lockout -= 1;
            view.lockout_ticks = st.lockout;
            self.shop = Some(view);
            return;
        }
        let slots = shop::LAUNCH + 1;
        if self.nav(input, Dir::Up) || self.nav(input, Dir::Down) {
            let up = self.nav(input, Dir::Up);
            view.cursor = if up {
                (view.cursor + slots - 1) % slots
            } else {
                (view.cursor + 1) % slots
            };
            self.shop_state.sell_armed = false;
            self.events.push(GameEvent::MenuMoved {
                menu: MenuKind::Shop,
                index: view.cursor,
            });
        }
        let item = Item::ALL.get(view.cursor as usize).copied();
        if self.pressed(input, |i| i.confirm) {
            self.events.push(GameEvent::MenuConfirmed {
                menu: MenuKind::Shop,
                index: view.cursor,
            });
            match item {
                Some(item) => {
                    let _ = self.shop_buy(item);
                }
                None => {
                    self.shop = None;
                    self.events.push(GameEvent::ShopLaunched);
                    return self.start_sector(self.sector + 1);
                }
            }
        }
        // Back: a press arms the hold; held long enough on an owned item
        // sells once; released early it was a tap → LAUNCH.
        let back_now = input.back || input.pause;
        let back_was = self.prev_input.back || self.prev_input.pause;
        let st = &mut self.shop_state;
        if back_now && !back_was {
            st.sell_armed = true;
            st.sell_hold = 0;
        } else if back_now && st.sell_armed {
            st.sell_hold += 1;
            if st.sell_hold >= SELL_HOLD_TICKS {
                st.sell_armed = false;
                st.sell_hold = 0;
                if let Some(item) = item {
                    self.shop_sell(item);
                }
            }
        } else if !back_now && back_was && st.sell_armed {
            st.sell_armed = false;
            st.sell_hold = 0;
            view.cursor = shop::LAUNCH;
            self.events.push(GameEvent::MenuBack {
                menu: MenuKind::Shop,
            });
        }
        view.sell_hold = self.shop_state.sell_hold as f32 / SELL_HOLD_TICKS as f32;
        view.lockout_ticks = 0;
        view.items = self.shop_items();
        self.shop = Some(view);
    }
}

/// Title idle before the attract demo, and the demo's length (§12).
pub const ATTRACT_IDLE_TICKS: u32 = 20 * 120;
pub const ATTRACT_TICKS: u32 = 45 * 120;
/// The attract run's seed (§12).
pub const ATTRACT_SEED: u64 = 0xA77AC7;

/// Sector names (§9.4–9.6).
pub const SECTOR_NAMES: [&str; 3] = ["HALO DRIFT", "FOUNDRY WARD", "THE CORE"];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FIXED_DT;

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

    fn tick(g: &mut Game, i: Input) {
        g.tick(&i, FIXED_DT);
    }

    /// One press-and-release of the buttons in `i`.
    fn press(g: &mut Game, i: Input) {
        tick(g, i);
        tick(g, IDLE);
    }

    fn btn(f: fn(&mut Input)) -> Input {
        let mut i = IDLE;
        f(&mut i);
        i
    }

    fn idle(g: &mut Game, n: u32) {
        for _ in 0..n {
            tick(g, IDLE);
        }
    }

    /// A new game, one tick past its startup input mask.
    fn fresh(seed: u64) -> Game {
        let mut g = Game::with_seed(seed);
        tick(&mut g, IDLE);
        g
    }

    fn started(g: &Game) -> Vec<u64> {
        g.events
            .iter()
            .filter_map(|e| match e {
                GameEvent::RunStarted { seed } => Some(*seed),
                _ => None,
            })
            .collect()
    }

    fn playing(seed: u64) -> Game {
        let mut g = fresh(seed);
        press(&mut g, btn(|i| i.confirm = true));
        assert_eq!(g.state, GameState::SectorIntro);
        idle(&mut g, INTRO_TICKS);
        assert_eq!(g.state, GameState::Playing(PlayPhase::Waves));
        g
    }

    #[test]
    fn start_opens_sector_1_through_the_intro_with_the_game_seed() {
        let mut g = fresh(42);
        press(&mut g, btn(|i| i.confirm = true));
        assert_eq!(started(&g), vec![42]);
        assert!(g.controls_card);
        idle(&mut g, INTRO_TICKS);
        assert!(g.state.is_playing());
        assert!(!g.controls_card);
    }

    #[test]
    fn held_or_mashed_confirm_never_buys_in_the_shop() {
        let mut g = fresh(1);
        g.credits = 5000;
        g.set_state(GameState::SectorClear);
        // Held through the whole tally: never a press.
        let hold = btn(|i| i.confirm = true);
        while g.state == GameState::SectorClear {
            tick(&mut g, hold);
        }
        assert_eq!(g.state, GameState::Shop);
        // Mashed through the lockout.
        for n in 0..SHOP_LOCKOUT_TICKS {
            tick(&mut g, if n % 2 == 0 { IDLE } else { hold });
        }
        assert!(!g
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::ShopItemBought { .. })));
        assert_eq!(g.credits, 5000);
        // After the lockout a deliberate press buys.
        tick(&mut g, IDLE);
        press(&mut g, hold);
        assert!(g.credits < 5000);
    }

    #[test]
    fn back_tap_jumps_to_launch_and_a_hold_sells_once() {
        let mut g = fresh(1);
        g.credits = 600;
        g.open_shop();
        idle(&mut g, SHOP_LOCKOUT_TICKS as u32 + 1);
        press(&mut g, btn(|i| i.confirm = true));
        assert_eq!(g.loadout.cannon_tier, 2);
        assert_eq!(g.credits, 0);
        for _ in 0..SELL_HOLD_TICKS * 3 {
            tick(&mut g, btn(|i| i.back = true));
        }
        tick(&mut g, IDLE);
        assert_eq!(g.loadout.cannon_tier, 1, "one level sold");
        assert!(g.credits > 0);
        assert_eq!(g.shop.as_ref().unwrap().cursor, 0, "a hold is no tap");
        press(&mut g, btn(|i| i.back = true));
        assert_eq!(g.shop.as_ref().unwrap().cursor, shop::LAUNCH);
        press(&mut g, btn(|i| i.confirm = true));
        assert_eq!((g.state, g.sector), (GameState::SectorIntro, 2));
    }

    fn snapshot(g: &Game) -> String {
        format!(
            "{:?} {} {} {} {} {:?} {:?}",
            g.resume_to,
            g.world_ticks,
            g.scroll_y,
            g.player.x,
            g.player.invuln,
            g.enemies.iter().map(|e| (e.x, e.y)).collect::<Vec<_>>(),
            g.enemy_bullets
                .iter()
                .map(|b| (b.x, b.y))
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn pause_freezes_every_timer_and_resume_holds_48_ticks() {
        let mut g = playing(3);
        idle(&mut g, 900);
        let ticks = g.state_ticks;
        let state = g.state;
        press(&mut g, btn(|i| i.pause = true));
        assert_eq!(g.state, GameState::Paused);
        let frozen = snapshot(&g);
        let mash = btn(|i| {
            i.fire = true;
            i.left = true;
        });
        for _ in 0..600 {
            tick(&mut g, mash);
        }
        assert_eq!(snapshot(&g), frozen);
        tick(&mut g, IDLE);
        press(&mut g, btn(|i| i.pause = true));
        assert_eq!((g.state, g.state_ticks), (state, ticks));
        assert!(g.events.iter().any(|e| matches!(e, GameEvent::Resumed)));
        let world = g.world_ticks;
        idle(&mut g, RESUME_FREEZE_TICKS as u32 - 1);
        assert_eq!(g.world_ticks, world, "frozen after RESUME");
        idle(&mut g, 2);
        assert!(g.world_ticks > world);
    }

    #[test]
    fn restart_works_from_pause_game_over_and_victory() {
        let mut g = playing(9);
        // Pause → RESTART RUN → NO/YES prompt (NO selected) → YES.
        press(&mut g, btn(|i| i.pause = true));
        for _ in 0..3 {
            press(&mut g, btn(|i| i.down = true));
        }
        assert_eq!(
            g.menu.as_ref().unwrap().selected(),
            Some(MenuItem::RestartRun)
        );
        press(&mut g, btn(|i| i.confirm = true));
        let prompt = g.menu.as_ref().unwrap().confirm_prompt.unwrap();
        assert!(!prompt.yes);
        press(&mut g, btn(|i| i.right = true));
        g.events.clear();
        press(&mut g, btn(|i| i.confirm = true));
        assert_eq!((g.state, g.sector, g.score), (GameState::SectorIntro, 1, 0));
        assert_eq!(started(&g), vec![9 ^ RUN_SEED_MIX]);

        // Game over: frozen sequence, then RETRY; Back is inert.
        g.score = 1234;
        g.game_over();
        idle(&mut g, GAME_OVER_TICKS);
        let menu = g.menu.as_ref().expect("the game-over menu");
        assert_eq!(menu.selected(), Some(MenuItem::Retry));
        press(&mut g, btn(|i| i.back = true));
        press(&mut g, btn(|i| i.pause = true));
        assert_eq!(g.state, GameState::GameOver);
        g.events.clear();
        press(&mut g, btn(|i| i.confirm = true));
        assert_eq!(g.state, GameState::SectorIntro);
        assert_eq!(g.high_score, 1234, "kept across runs");
        assert_eq!(started(&g), vec![9 ^ 2u64.wrapping_mul(RUN_SEED_MIX)]);

        // Victory → TITLE → START.
        g.sector = levels::SECTORS;
        g.set_state(GameState::SectorClear);
        idle(&mut g, CLEAR_TICKS + 1);
        assert_eq!(g.state, GameState::Victory);
        // Mashing Fire/Confirm through the last tally does not skip it.
        press(&mut g, btn(|i| i.confirm = true));
        assert_eq!(g.state, GameState::Victory);
        idle(&mut g, CLEAR_SKIP_TICKS);
        press(&mut g, btn(|i| i.confirm = true));
        assert_eq!(g.state, GameState::Title);
        press(&mut g, btn(|i| i.confirm = true));
        assert_eq!(g.state, GameState::SectorIntro);
    }

    #[test]
    fn menus_wrap_repeat_and_adjust_volume_and_effects() {
        let mut g = fresh(1);
        press(&mut g, btn(|i| i.up = true));
        assert_eq!(g.menu.as_ref().unwrap().selected(), Some(MenuItem::Quit));
        // Held Down: one step, then a repeat after 36 ticks and every 12.
        for _ in 0..(REPEAT_DELAY + REPEAT_EVERY * 2) as u32 + 1 {
            tick(&mut g, btn(|i| i.down = true));
        }
        tick(&mut g, IDLE);
        assert_eq!(
            g.menu.as_ref().unwrap().cursor,
            2,
            "Quit→Start→Volume→Effects wraps to 2"
        );
        press(&mut g, btn(|i| i.up = true));
        assert_eq!(g.menu.as_ref().unwrap().selected(), Some(MenuItem::Volume));
        press(&mut g, btn(|i| i.right = true));
        press(&mut g, btn(|i| i.right = true));
        press(&mut g, btn(|i| i.right = true));
        assert_eq!(g.volume, MAX_VOLUME);
        press(&mut g, btn(|i| i.down = true));
        press(&mut g, btn(|i| i.left = true));
        assert!(g.effects_reduced);
        assert!(g
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::EffectsChanged { reduced: true })));
    }

    #[test]
    fn quit_on_the_title_requests_quit() {
        let mut g = fresh(1);
        press(&mut g, btn(|i| i.up = true));
        press(&mut g, btn(|i| i.confirm = true));
        assert!(g
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::QuitRequested)));
    }
}
