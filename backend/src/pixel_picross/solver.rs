//! The line solver: it only uses what each row or column proves on its own,
//! the way a person solves Picross without guessing. If it fills the whole
//! grid, the puzzle has exactly one solution and never needs a guess. The
//! generator and the picture test use it.

use super::rules::Clues;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    Unknown,
    Filled,
    Empty,
}

/// Everything one line proves: `None` if no placement fits the clue.
pub fn solve_line(clue: &[u8], cells: &[Cell]) -> Option<Vec<Cell>> {
    let n = cells.len();
    let k = clue.len();
    let fits = |s: usize, len: usize| s + len <= n && cells[s..s + len].iter().all(|&c| c != Cell::Empty);
    // fwd[i][j]: cells 0..i hold exactly blocks 0..j, the rest empty.
    let mut fwd = vec![vec![false; k + 1]; n + 1];
    fwd[0][0] = true;
    for i in 1..=n {
        for j in 0..=k {
            let mut ok = cells[i - 1] != Cell::Filled && fwd[i - 1][j];
            if !ok && j > 0 {
                let len = clue[j - 1] as usize;
                if i >= len && fits(i - len, len) {
                    let s = i - len;
                    ok = if s == 0 { j == 1 } else { cells[s - 1] != Cell::Filled && fwd[s - 1][j - 1] };
                }
            }
            fwd[i][j] = ok;
        }
    }
    if !fwd[n][k] {
        return None;
    }
    // bwd[i][j]: cells i..n hold exactly blocks j..k, the rest empty.
    let mut bwd = vec![vec![false; k + 1]; n + 1];
    bwd[n][k] = true;
    for i in (0..n).rev() {
        for j in (0..=k).rev() {
            let mut ok = cells[i] != Cell::Filled && bwd[i + 1][j];
            if !ok && j < k {
                let len = clue[j] as usize;
                if fits(i, len) {
                    let e = i + len;
                    ok = if e == n { j + 1 == k } else { cells[e] != Cell::Filled && bwd[e + 1][j + 1] };
                }
            }
            bwd[i][j] = ok;
        }
    }
    let mut can_empty = vec![false; n];
    for (t, slot) in can_empty.iter_mut().enumerate() {
        if cells[t] != Cell::Filled {
            *slot = (0..=k).any(|j| fwd[t][j] && bwd[t + 1][j]);
        }
    }
    // Every valid spot for every block marks its cells as possibly filled.
    let mut cover = vec![0i32; n + 1];
    for (j, &len) in clue.iter().enumerate() {
        let len = len as usize;
        for s in 0..n {
            if !fits(s, len) {
                continue;
            }
            let e = s + len;
            let left = if s == 0 { j == 0 } else { cells[s - 1] != Cell::Filled && fwd[s - 1][j] };
            let right = if e == n { j + 1 == k } else { cells[e] != Cell::Filled && bwd[e + 1][j + 1] };
            if left && right {
                cover[s] += 1;
                cover[e] -= 1;
            }
        }
    }
    let mut out = Vec::with_capacity(n);
    let mut run = 0;
    for t in 0..n {
        run += cover[t];
        let can_fill = run > 0;
        out.push(match (can_fill, can_empty[t]) {
            (true, false) => Cell::Filled,
            (false, true) => Cell::Empty,
            (false, false) => return None,
            (true, true) => cells[t],
        });
    }
    Some(out)
}

/// Runs the line solver to a standstill. `None` = the clues contradict.
pub fn solve(clues: &Clues) -> Option<Vec<Cell>> {
    let n = clues.rows.len();
    let mut g = vec![Cell::Unknown; n * n];
    // Lines to look at again: rows 0..n, columns n..2n.
    let mut dirty = vec![true; 2 * n];
    loop {
        let mut changed = false;
        for line in 0..2 * n {
            if !dirty[line] {
                continue;
            }
            dirty[line] = false;
            let idx: Vec<usize> =
                if line < n { (0..n).map(|c| line * n + c).collect() } else { (0..n).map(|r| r * n + line - n).collect() };
            let clue = if line < n { &clues.rows[line] } else { &clues.cols[line - n] };
            let cur: Vec<Cell> = idx.iter().map(|&i| g[i]).collect();
            let next = solve_line(clue, &cur)?;
            for (p, &i) in idx.iter().enumerate() {
                if next[p] != g[i] {
                    g[i] = next[p];
                    changed = true;
                    // The crossing line may learn something new.
                    let (r, c) = (i / n, i % n);
                    dirty[if line < n { n + c } else { r }] = true;
                }
            }
        }
        if !changed {
            return Some(g);
        }
    }
}

/// True if the line solver alone fills every cell.
pub fn line_solvable(clues: &Clues) -> bool {
    solve(clues).is_some_and(|g| g.iter().all(|&c| c != Cell::Unknown))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixel_picross::rules::{clues, Grid};
    use Cell::*;

    #[test]
    fn single_lines() {
        // 4 in 5: the middle three are sure.
        assert_eq!(solve_line(&[4], &[Unknown; 5]).unwrap(), vec![Unknown, Filled, Filled, Filled, Unknown]);
        // 2 1 in 4 fits one way only.
        assert_eq!(solve_line(&[2, 1], &[Unknown; 4]).unwrap(), vec![Filled, Filled, Empty, Filled]);
        // An empty clue empties the line.
        assert_eq!(solve_line(&[], &[Unknown; 3]).unwrap(), vec![Empty; 3]);
        // A known fill pins a single block.
        assert_eq!(
            solve_line(&[2], &[Unknown, Unknown, Unknown, Filled, Unknown]).unwrap(),
            vec![Empty, Empty, Unknown, Filled, Unknown]
        );
        // Contradictions.
        assert_eq!(solve_line(&[3], &[Unknown, Empty, Unknown, Unknown]), None);
        assert_eq!(solve_line(&[], &[Filled]), None);
    }

    #[test]
    fn needs_a_guess_or_not() {
        let plus = Grid::from_rows(&[".#.", "###", ".#."]).unwrap();
        assert!(line_solvable(&clues(&plus)));
        // The 2x2 diagonal has two solutions.
        let diag = Grid::from_rows(&["#.", ".#"]).unwrap();
        assert!(!line_solvable(&clues(&diag)));
    }
}
