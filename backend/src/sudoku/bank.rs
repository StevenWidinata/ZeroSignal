//! The puzzle bank (`backend/data/sudoku_puzzles.json`, made by
//! `generator.rs`): a list per level. Only the server
//! reads it; the browser gets one puzzle's givens at a time.

use std::sync::OnceLock;

use serde::Deserialize;

use super::rules::{parse, Grid, Level};

const JSON: &str = include_str!("../../data/sudoku_puzzles.json");

#[derive(Deserialize)]
struct File {
    easy: Vec<String>,
    medium: Vec<String>,
    hard: Vec<String>,
    expert: Vec<String>,
}

pub struct Bank {
    levels: [Vec<Grid>; 4],
}

fn grids(list: &[String]) -> Vec<Grid> {
    list.iter().map(|s| parse(s).expect("a bad puzzle in sudoku_puzzles.json")).collect()
}

pub fn bank() -> &'static Bank {
    static B: OnceLock<Bank> = OnceLock::new();
    B.get_or_init(|| {
        let f: File = serde_json::from_str(JSON).expect("backend/data/sudoku_puzzles.json");
        Bank { levels: [grids(&f.easy), grids(&f.medium), grids(&f.hard), grids(&f.expert)] }
    })
}

impl Bank {
    pub fn count(&self, level: Level) -> usize {
        self.levels[level as usize].len()
    }

    pub fn puzzle(&self, level: Level, index: usize) -> Option<Grid> {
        self.levels[level as usize].get(index).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sudoku::generator::classify;
    use crate::sudoku::rules::code;
    use crate::sudoku::solver::count_solutions;
    use std::collections::HashSet;

    #[test]
    fn every_puzzle_has_one_solution_and_its_level() {
        let b = bank();
        let mut seen = HashSet::new();
        for level in Level::ALL {
            assert!(b.count(level) >= 200, "{level:?}: {}", b.count(level));
            for i in 0..b.count(level) {
                let g = b.puzzle(level, i).unwrap();
                assert_eq!(count_solutions(&g, 2), 1, "{level:?} {i}");
                assert_eq!(classify(&g), Some(level), "{level:?} {i}: {}", code(&g));
                assert!(seen.insert(g), "{level:?} {i} is a repeat");
            }
        }
    }

    #[test]
    fn hints_alone_finish_bank_puzzles_with_logic() {
        use crate::sudoku::rules::CELLS;
        use crate::sudoku::solver::{hint, solve};
        let b = bank();
        for level in Level::ALL {
            for i in 0..20 {
                let p = b.puzzle(level, i).unwrap();
                let s = solve(&p).unwrap();
                let mut g = p;
                while let Some(h) = hint(&g, &[false; CELLS], &s) {
                    assert_eq!(h.digit, s[h.cell], "{level:?} {i}");
                    assert!(h.tech.is_some(), "{level:?} {i}: graded puzzles never need a free reveal");
                    g[h.cell] = h.digit;
                }
                assert_eq!(g, s, "{level:?} {i}");
            }
        }
    }
}
