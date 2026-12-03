//! Random boards: draw a grid from the seed and keep it only if the line
//! solver fills it in alone, so it has exactly one solution and never needs
//! a guess. The same seed always gives the same puzzle.

use super::rules::{clues, Grid};
use super::solver::line_solvable;
use crate::rng::Rng;

/// Percent of painted cells, drawn per try from this range.
const FILL_MIN: u32 = 55;
const FILL_MAX: u32 = 62;

pub fn generate(n: usize, seed: u32) -> Grid {
    let mut rng = Rng::new(seed);
    loop {
        let fill = FILL_MIN + rng.below(FILL_MAX - FILL_MIN + 1);
        let cells: Vec<bool> = (0..n * n).map(|_| rng.below(100) < fill).collect();
        let g = Grid::new(n, cells);
        if line_solvable(&clues(&g)) {
            return g;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_puzzle() {
        assert_eq!(generate(10, 77), generate(10, 77));
        assert_ne!(generate(10, 77), generate(10, 78));
    }

    /// 200 per size: all line-solvable (so unique), sensible fill.
    #[test]
    fn random_boards_are_fair() {
        for n in [10, 15, 20] {
            for seed in 0..200u32 {
                let g = generate(n, seed.wrapping_mul(2_654_435_761));
                assert!(line_solvable(&clues(&g)));
                let pct = g.filled() * 100 / (n * n);
                assert!((40..=80).contains(&pct), "n={n} seed={seed} fill {pct}%");
            }
        }
    }
}
