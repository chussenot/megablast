//! The shop between sectors (§6.4): items, prices, buy and sell, and the
//! `ShopView` render reads.

use super::Game;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Item {
    MainCannon,
    WingGuns,
    TailGun,
    Drone,
    Magnet,
    Capacitor,
    Repair,
    ExtraShip,
}

impl Item {
    /// Display order, top to bottom (LAUNCH follows).
    pub const ALL: [Item; 8] = [
        Item::MainCannon,
        Item::WingGuns,
        Item::TailGun,
        Item::Drone,
        Item::Magnet,
        Item::Capacitor,
        Item::Repair,
        Item::ExtraShip,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FailReason {
    Funds,
    MaxLevel,
    FullHull,
    VisitLimit,
    MaxLives,
}

pub const CANNON_PRICES: [u32; 3] = [600, 900, 1400];
pub const WING_PRICES: [u32; 2] = [450, 650];
pub const TAIL_PRICES: [u32; 2] = [300, 450];
pub const DRONE_PRICES: [u32; 2] = [400, 550];
pub const MAGNET_PRICES: [u32; 2] = [150, 300];
pub const CAPACITOR_PRICES: [u32; 2] = [500, 800];
pub const REPAIR_PRICE: u32 = 120;
pub const EXTRA_SHIP_PRICES: [u32; 2] = [900, 1300];
pub const MAX_LIVES: u8 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemView {
    pub item: Item,
    /// Owned level (cannon: tier 1–4; repair: hull; extra ship: lives).
    pub level: u8,
    pub max_level: u8,
    /// Price of the next level; `None` at max.
    pub price: Option<u32>,
    pub affordable: bool,
    pub owned: bool,
    /// Refund for selling one level; 0 when it can't be sold.
    pub sell_value: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShopView {
    pub items: Vec<ItemView>,
    /// 0..8 = items, 8 = LAUNCH.
    pub cursor: u8,
    /// 0..1 progress of a sell hold.
    pub sell_hold: f32,
    pub lockout_ticks: u16,
}

/// Cursor index of LAUNCH.
pub const LAUNCH: u8 = Item::ALL.len() as u8;

impl Game {
    /// `(level, max_level)` of an item for the current run.
    pub fn item_level(&self, item: Item) -> (u8, u8) {
        let l = &self.loadout;
        match item {
            Item::MainCannon => (l.cannon_tier, 4),
            Item::WingGuns => (l.wing_lv, 2),
            Item::TailGun => (l.tail_lv, 2),
            Item::Drone => (l.drones_owned, 2),
            Item::Magnet => (l.magnet_lv, 2),
            Item::Capacitor => (l.capacitor_lv, 2),
            Item::Repair => (self.player.hull, self.player.max_hull),
            Item::ExtraShip => (self.lives, MAX_LIVES),
        }
    }

    /// Price of the next level of `item`, or why it can't be bought
    /// (funds are not checked here).
    pub fn item_price(&self, item: Item) -> Result<u32, FailReason> {
        let (level, max) = self.item_level(item);
        let table = |prices: &[u32], owned: u8| {
            prices
                .get(owned as usize)
                .copied()
                .ok_or(FailReason::MaxLevel)
        };
        let l = &self.loadout;
        match item {
            Item::MainCannon => table(&CANNON_PRICES, l.cannon_tier - 1),
            Item::WingGuns => table(&WING_PRICES, l.wing_lv),
            Item::TailGun => table(&TAIL_PRICES, l.tail_lv),
            Item::Drone => table(&DRONE_PRICES, l.drones_owned),
            Item::Magnet => table(&MAGNET_PRICES, l.magnet_lv),
            Item::Capacitor => table(&CAPACITOR_PRICES, l.capacitor_lv),
            Item::Repair if level >= max => Err(FailReason::FullHull),
            Item::Repair => Ok(REPAIR_PRICE),
            Item::ExtraShip if level >= max => Err(FailReason::MaxLives),
            Item::ExtraShip if self.shop_state.ship_bought_this_visit => {
                Err(FailReason::VisitLimit)
            }
            Item::ExtraShip => Ok(EXTRA_SHIP_PRICES
                [(self.shop_state.ships_bought as usize).min(EXTRA_SHIP_PRICES.len() - 1)]),
        }
    }

    /// Refund for selling one level of `item` (50% of what that level
    /// cost, rounded down), or `None` if it can't be sold.
    pub fn item_refund(&self, item: Item) -> Option<u32> {
        let l = &self.loadout;
        let half = |prices: &[u32], owned: u8| (owned > 0).then(|| prices[owned as usize - 1] / 2);
        match item {
            Item::MainCannon => half(&CANNON_PRICES, l.cannon_tier - 1),
            Item::WingGuns => half(&WING_PRICES, l.wing_lv),
            Item::TailGun => half(&TAIL_PRICES, l.tail_lv),
            Item::Drone => half(&DRONE_PRICES, l.drones_owned),
            Item::Magnet => half(&MAGNET_PRICES, l.magnet_lv),
            Item::Capacitor => half(&CAPACITOR_PRICES, l.capacitor_lv),
            Item::Repair | Item::ExtraShip => None,
        }
    }

    /// Buys one level of `item`, emitting `ShopItemBought` or
    /// `ShopPurchaseFailed`.
    pub fn shop_buy(&mut self, item: Item) -> Result<(), FailReason> {
        use crate::events::GameEvent;
        let result = self.item_price(item).and_then(|price| {
            if self.credits < price {
                Err(FailReason::Funds)
            } else {
                Ok(price)
            }
        });
        let price = match result {
            Ok(p) => p,
            Err(reason) => {
                self.events
                    .push(GameEvent::ShopPurchaseFailed { item, reason });
                return Err(reason);
            }
        };
        self.credits -= price;
        let l = &mut self.loadout;
        match item {
            Item::MainCannon => l.cannon_tier += 1,
            Item::WingGuns => l.wing_lv += 1,
            Item::TailGun => l.tail_lv += 1,
            Item::Drone => l.drones_owned += 1,
            Item::Magnet => l.magnet_lv += 1,
            Item::Capacitor => l.capacitor_lv += 1,
            Item::Repair => self.player.repair(),
            Item::ExtraShip => {
                self.lives += 1;
                self.shop_state.ships_bought += 1;
                self.shop_state.ship_bought_this_visit = true;
            }
        }
        self.sync_loadout();
        let level = self.item_level(item).0;
        self.events
            .push(GameEvent::ShopItemBought { item, level, price });
        Ok(())
    }

    /// Sells one level of `item`. Returns the refund.
    pub fn shop_sell(&mut self, item: Item) -> Option<u32> {
        let refund = self.item_refund(item)?;
        let level = self.item_level(item).0;
        let l = &mut self.loadout;
        match item {
            Item::MainCannon => l.cannon_tier -= 1,
            Item::WingGuns => l.wing_lv -= 1,
            Item::TailGun => l.tail_lv -= 1,
            Item::Drone => l.drones_owned -= 1,
            Item::Magnet => l.magnet_lv -= 1,
            Item::Capacitor => l.capacitor_lv -= 1,
            Item::Repair | Item::ExtraShip => return None,
        }
        self.credits += refund;
        self.sync_loadout();
        self.events.push(crate::events::GameEvent::ShopItemSold {
            item,
            level,
            refund,
        });
        Some(refund)
    }

    /// The live shop listing.
    pub fn shop_items(&self) -> Vec<ItemView> {
        Item::ALL
            .iter()
            .map(|&item| {
                let (level, max_level) = self.item_level(item);
                let price = self.item_price(item).ok();
                let sell_value = self.item_refund(item).unwrap_or(0);
                ItemView {
                    item,
                    level,
                    max_level,
                    price,
                    affordable: price.is_some_and(|p| p <= self.credits),
                    owned: sell_value > 0,
                    sell_value,
                }
            })
            .collect()
    }
}

/// Per-visit and per-run shop bookkeeping.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ShopState {
    pub ships_bought: u8,
    pub ship_bought_this_visit: bool,
    pub lockout: u16,
    pub sell_hold: u16,
    pub sell_armed: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(credits: u32) -> Game {
        let mut g = Game::with_seed(1);
        g.credits = credits;
        g
    }

    #[test]
    fn cannon_prices_progress_and_cap_at_t4() {
        let mut g = game(10_000);
        for (tier, price) in [(2, 600), (3, 900), (4, 1400)] {
            g.shop_buy(Item::MainCannon).unwrap();
            assert_eq!(g.loadout.cannon_tier, tier);
            assert_eq!(g.item_refund(Item::MainCannon), Some(price / 2));
        }
        assert_eq!(g.shop_buy(Item::MainCannon), Err(FailReason::MaxLevel));
        assert_eq!(g.credits, 10_000 - 2900);
    }

    #[test]
    fn insufficient_funds_fails_and_costs_nothing() {
        let mut g = game(100);
        assert_eq!(g.shop_buy(Item::Drone), Err(FailReason::Funds));
        assert_eq!(g.credits, 100);
        assert_eq!(g.loadout.drones_owned, 0);
    }

    #[test]
    fn sell_refunds_half_and_cannon_never_below_t1() {
        let mut g = game(1000);
        assert_eq!(g.shop_sell(Item::MainCannon), None);
        g.shop_buy(Item::WingGuns).unwrap();
        assert_eq!(g.shop_sell(Item::WingGuns), Some(225));
        assert_eq!(g.credits, 1000 - 450 + 225);
        assert_eq!(g.shop_sell(Item::Repair), None);
        assert_eq!(g.shop_sell(Item::ExtraShip), None);
    }

    #[test]
    fn every_item_buys_sells_and_fails_on_its_own_paths() {
        let mut g = game(20_000);
        for item in Item::ALL {
            let before = g.credits;
            match item {
                Item::Repair => {
                    assert_eq!(g.shop_buy(item), Err(FailReason::FullHull));
                    g.player.hull -= 1;
                    g.shop_buy(item).unwrap();
                    assert_eq!(g.player.hull, g.player.max_hull);
                    assert_eq!(before - g.credits, REPAIR_PRICE);
                    assert_eq!(g.shop_sell(item), None);
                }
                Item::ExtraShip => {}
                _ => {
                    while g.shop_buy(item).is_ok() {}
                    let (level, max) = g.item_level(item);
                    assert_eq!(level, max, "{item:?}");
                    assert!(matches!(
                        g.events.last(),
                        Some(crate::events::GameEvent::ShopPurchaseFailed {
                            reason: FailReason::MaxLevel,
                            ..
                        })
                    ));
                    let refund = g.item_refund(item).unwrap();
                    assert_eq!(g.shop_sell(item), Some(refund));
                    assert_eq!(g.item_level(item).0, level - 1);
                }
            }
        }
        assert_eq!(game(0).shop_buy(Item::Magnet), Err(FailReason::Funds));
    }

    #[test]
    fn selling_a_capacitor_level_clamps_the_stocks() {
        let mut g = game(2_000);
        g.shop_buy(Item::Capacitor).unwrap();
        g.shop_buy(Item::Capacitor).unwrap();
        g.megablast.stocks = 3;
        assert_eq!(g.megablast.capacity, 3);
        g.shop_sell(Item::Capacitor);
        assert_eq!((g.megablast.capacity, g.megablast.stocks), (2, 2));
        g.shop_sell(Item::Capacitor);
        assert_eq!((g.megablast.capacity, g.megablast.stocks), (1, 1));
        assert!(g.megablast.full);
    }

    #[test]
    fn one_extra_ship_per_visit_and_max_lives() {
        let mut g = game(10_000);
        g.shop_buy(Item::ExtraShip).unwrap();
        assert_eq!(g.shop_buy(Item::ExtraShip), Err(FailReason::VisitLimit));
        g.shop_state.ship_bought_this_visit = false;
        assert_eq!(g.item_price(Item::ExtraShip), Ok(1300));
        g.lives = MAX_LIVES;
        assert_eq!(g.shop_buy(Item::ExtraShip), Err(FailReason::MaxLives));
    }
}
