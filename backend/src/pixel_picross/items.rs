//! Pixel Picross shop: boards, fills and X marks, loaded from
//! `shared/picross_items.json` (the frontend reads the same file and draws
//! them). Free items are owned by everyone; the rest are bought with coins
//! or dropped by random 20x20 solves. Same shape as `echo_rally::items`.

use std::sync::OnceLock;

use rand::seq::SliceRandom;
use rand::Rng;
use serde::{Deserialize, Serialize};

use crate::character::catalog::Rarity;

const JSON: &str = include_str!("../../../shared/picross_items.json");

/// How often a random 20x20 solve drops a cosmetic you don't own.
pub const DROP_CHANCE: f64 = 0.20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Board,
    Fill,
    Mark,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Board, Kind::Fill, Kind::Mark];

    /// Also what the player calls it ("you don't own that fill").
    pub fn prefix(self) -> &'static str {
        match self {
            Kind::Board => "board",
            Kind::Fill => "fill",
            Kind::Mark => "mark",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.prefix() == s)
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
    pub boards: Vec<Item>,
    pub fills: Vec<Item>,
    pub marks: Vec<Item>,
}

/// Stored ownership key, e.g. "fill:gem".
pub fn key(kind: Kind, id: &str) -> String {
    format!("{}:{id}", kind.prefix())
}

impl Items {
    fn parse(json: &str) -> Result<Items, String> {
        let items: Items = serde_json::from_str(json).map_err(|e| e.to_string())?;
        for kind in Kind::ALL {
            let list = items.list(kind);
            for (i, it) in list.iter().enumerate() {
                if list[i + 1..].iter().any(|o| o.id == it.id) {
                    return Err(format!("duplicate id {}", it.id));
                }
                if it.id.is_empty() || it.id.len() > 24 || it.id.contains([',', ':']) {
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
            Kind::Board => &self.boards,
            Kind::Fill => &self.fills,
            Kind::Mark => &self.marks,
        }
    }

    pub fn find(&self, kind: Kind, id: &str) -> Option<&Item> {
        self.list(kind).iter().find(|i| i.id == id)
    }

    pub fn owns(&self, kind: Kind, id: &str, owned: &[String]) -> bool {
        self.find(kind, id).is_some_and(|i| i.free() || owned.contains(&key(kind, id)))
    }

    /// A random paid cosmetic you don't own yet (for lucky drops).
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
    ITEMS.get_or_init(|| Items::parse(JSON).expect("shared/picross_items.json is invalid"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_of_each_half_free() {
        let it = items();
        for k in Kind::ALL {
            assert_eq!(it.list(k).len(), 8, "{k:?}");
            assert_eq!(it.list(k).iter().filter(|i| i.free()).count(), 4, "{k:?}");
            let paid: Vec<i64> = it.list(k).iter().filter_map(|i| i.price).collect();
            assert_eq!(paid, vec![300, 350, 550, 900], "{k:?}");
        }
        assert_eq!(Kind::parse("mark"), Some(Kind::Mark));
        assert_eq!(Kind::parse("power"), None);
    }

    #[test]
    fn ownership_and_drops() {
        let it = items();
        assert!(it.owns(Kind::Fill, "ink", &[]));
        assert!(!it.owns(Kind::Fill, "gem", &[]));
        assert!(it.owns(Kind::Fill, "gem", &[key(Kind::Fill, "gem")]));
        // "pencil" is both a fill (free) and a mark (paid): lists are separate.
        assert!(it.owns(Kind::Fill, "pencil", &[]));
        assert!(!it.owns(Kind::Mark, "pencil", &[]));
        assert!(!it.owns(Kind::Board, "nope", &[]));
        let all: Vec<String> =
            Kind::ALL.into_iter().flat_map(|k| it.list(k).iter().map(move |i| key(k, &i.id))).collect();
        assert_eq!(it.random_unowned(&all, &mut rand::thread_rng()), None);
        for _ in 0..30 {
            assert!(all.contains(&it.random_unowned(&[], &mut rand::thread_rng()).unwrap()));
        }
    }
}
