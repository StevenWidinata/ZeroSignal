//! The campaign pictures from `shared/picross_pictures.json` (the browser
//! reads the same file for the color reveal): 4 packs of 10, one size per
//! pack. The next pack opens after `unlock_after` solves in the one before.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

use super::rules::Grid;

const JSON: &str = include_str!("../../../shared/picross_pictures.json");

#[derive(Debug, Clone, Deserialize)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub size: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Picture {
    pub id: String,
    pub pack: String,
    #[allow(dead_code)] // for the browser
    pub name: String,
    pub rows: Vec<String>,
}

#[derive(Deserialize)]
pub struct Book {
    pub unlock_after: usize,
    pub packs: Vec<Pack>,
    pub palette: HashMap<String, String>,
    pub pictures: Vec<Picture>,
}

impl Book {
    pub fn picture(&self, id: &str) -> Option<&Picture> {
        self.pictures.iter().find(|p| p.id == id)
    }

    /// Index of a pack (0 = smallest).
    pub fn pack_index(&self, pack: &str) -> Option<usize> {
        self.packs.iter().position(|p| p.id == pack)
    }

    #[cfg(test)]
    pub fn in_pack(&self, pack: &str) -> impl Iterator<Item = &Picture> {
        let pack = pack.to_string();
        self.pictures.iter().filter(move |p| p.pack == pack)
    }

    /// Packs open so far, given how many pictures are solved in each pack
    /// (by pack index). The first pack is always open.
    pub fn packs_open(&self, solved_per_pack: &[usize]) -> usize {
        let mut open = 1;
        while open < self.packs.len() && solved_per_pack.get(open - 1).copied().unwrap_or(0) >= self.unlock_after {
            open += 1;
        }
        open
    }
}

impl Picture {
    pub fn grid(&self) -> Grid {
        Grid::from_rows(&self.rows).expect("checked at load")
    }
}

pub fn book() -> &'static Book {
    static B: OnceLock<Book> = OnceLock::new();
    B.get_or_init(|| {
        let b: Book = serde_json::from_str(JSON).expect("shared/picross_pictures.json");
        for p in &b.pictures {
            let pack = b.packs.iter().find(|k| k.id == p.pack).expect("picture in an unknown pack");
            let g = Grid::from_rows(&p.rows).expect("picture rows");
            assert_eq!(g.n, pack.size, "{} is not {}x{}", p.id, pack.size, pack.size);
            assert!(p.rows.iter().flat_map(|r| r.chars()).all(|c| c == '.' || b.palette.contains_key(&c.to_string())));
            assert!(p.id.len() <= 24);
        }
        b
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixel_picross::rules::clues;
    use crate::pixel_picross::solver::line_solvable;
    use std::collections::HashSet;

    #[test]
    fn forty_pictures_ten_per_pack() {
        let b = book();
        assert_eq!(b.packs.len(), 4);
        assert_eq!(b.pictures.len(), 40);
        for pack in &b.packs {
            assert_eq!(b.in_pack(&pack.id).count(), 10, "{}", pack.id);
        }
        let ids: HashSet<_> = b.pictures.iter().map(|p| &p.id).collect();
        assert_eq!(ids.len(), 40);
    }

    #[test]
    fn every_picture_solves_without_a_guess() {
        for p in &book().pictures {
            assert!(line_solvable(&clues(&p.grid())), "{} needs a guess", p.id);
        }
    }

    #[test]
    fn packs_open_after_seven() {
        let b = book();
        assert_eq!(b.packs_open(&[]), 1);
        assert_eq!(b.packs_open(&[6, 0, 0, 0]), 1);
        assert_eq!(b.packs_open(&[7, 0, 0, 0]), 2);
        assert_eq!(b.packs_open(&[10, 7, 6, 0]), 3);
        assert_eq!(b.packs_open(&[7, 7, 7, 7]), 4);
    }
}
