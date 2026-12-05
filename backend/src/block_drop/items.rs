//! Block Drop block styles, boards and line-clear effects, loaded from
//! `shared/block_drop_items.json` (the frontend reads the same file and
//! draws them). Free items are owned by everyone; the rest are bought with
//! coins or found as lucky drops. Same shape as `signal_flap::items`.

use std::sync::OnceLock;

use rand::seq::SliceRandom;
use rand::Rng;
use serde::{Deserialize, Serialize};

use crate::character::catalog::Rarity;

const JSON: &str = include_str!("../../../shared/block_drop_items.json");

/// A run needs at least this score for a chance at a lucky drop...
pub const DROP_MIN_SCORE: i64 = 20_000;
/// ...and then drops an item this often.
pub const DROP_CHANCE: f64 = 0.20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Block,
    Board,
    Effect,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Block, Kind::Board, Kind::Effect];

    /// Also what the player calls it ("you don't own that board").
    pub fn prefix(self) -> &'static str {
        match self {
            Kind::Block => "block",
            Kind::Board => "board",
            Kind::Effect => "effect",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub rarity: Rarity,
    /// `None` = free for everyone.
    pub price: Option<i64>,
}

impl Item {
    pub fn free(&self) -> bool {
        self.price.is_none()
    }
}

#[derive(Deserialize)]
pub struct Items {
    pub palette: Vec<String>,
    pub blocks: Vec<Item>,
    pub boards: Vec<Item>,
    pub effects: Vec<Item>,
}

/// Stored ownership key, e.g. "board:dusk".
pub fn key(kind: Kind, id: &str) -> String {
    format!("{}:{id}", kind.prefix())
}

impl Items {
    fn parse(json: &str) -> Result<Items, String> {
        let items: Items = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if items.palette.len() != super::engine::rules().pieces.len() {
            return Err("the palette needs one colour per shape".into());
        }
        for list in [&items.blocks, &items.boards, &items.effects] {
            for (i, it) in list.iter().enumerate() {
                if list[i + 1..].iter().any(|o| o.id == it.id) {
                    return Err(format!("duplicate id {}", it.id));
                }
                // Stored in a VARCHAR(24) column with no prefix.
                if it.id.is_empty() || it.id.len() > 24 {
                    return Err(format!("bad id {}", it.id));
                }
                if it.price.is_some_and(|p| p <= 0) {
                    return Err(format!("{} has a non-positive price", it.id));
                }
            }
            if !list.iter().any(Item::free) {
                return Err("each list needs a free item".into());
            }
        }
        Ok(items)
    }

    pub fn list(&self, kind: Kind) -> &[Item] {
        match kind {
            Kind::Block => &self.blocks,
            Kind::Board => &self.boards,
            Kind::Effect => &self.effects,
        }
    }

    pub fn find(&self, kind: Kind, id: &str) -> Option<&Item> {
        self.list(kind).iter().find(|i| i.id == id)
    }

    pub fn default_id(&self, kind: Kind) -> &str {
        &self.list(kind).iter().find(|i| i.free()).expect("checked at load").id
    }

    pub fn owns(&self, kind: Kind, id: &str, owned: &[String]) -> bool {
        self.find(kind, id).is_some_and(|i| i.free() || owned.contains(&key(kind, id)))
    }

    /// A random paid item you don't own yet (for lucky drops).
    pub fn random_unowned(&self, owned: &[String], rng: &mut impl Rng) -> Option<String> {
        let pool: Vec<String> = Kind::ALL
            .into_iter()
            .flat_map(|k| self.list(k).iter().filter(|i| !i.free()).map(move |i| key(k, &i.id)))
            .filter(|k| !owned.contains(k))
            .collect();
        pool.choose(rng).cloned()
    }
}

pub fn items() -> &'static Items {
    static ITEMS: OnceLock<Items> = OnceLock::new();
    ITEMS.get_or_init(|| Items::parse(JSON).expect("shared/block_drop_items.json is invalid"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_8_of_each_half_free_at_the_agreed_prices() {
        let it = items();
        for k in Kind::ALL {
            let list = it.list(k);
            assert_eq!(list.len(), 8, "{k:?}");
            assert_eq!(list.iter().filter(|i| i.free()).count(), 4, "{k:?}");
            let prices: Vec<i64> = list.iter().filter_map(|i| i.price).collect();
            assert_eq!(prices, vec![300, 350, 550, 900], "{k:?}");
        }
        assert_eq!(it.default_id(Kind::Block), "bevel");
        assert_eq!(it.default_id(Kind::Board), "midnight");
        assert_eq!(it.default_id(Kind::Effect), "flash");
        assert!(it.owns(Kind::Board, "slate", &[]));
        assert!(!it.owns(Kind::Board, "dusk", &[]));
        assert!(it.owns(Kind::Board, "dusk", &[key(Kind::Board, "dusk")]));
        assert!(!it.owns(Kind::Block, "nope", &[]));
        let all: Vec<String> = Kind::ALL.into_iter().flat_map(|k| it.list(k).iter().map(move |i| key(k, &i.id))).collect();
        assert_eq!(it.random_unowned(&all, &mut rand::thread_rng()), None);
        let one = it.random_unowned(&[], &mut rand::thread_rng()).unwrap();
        assert!(all.contains(&one));
    }
}
