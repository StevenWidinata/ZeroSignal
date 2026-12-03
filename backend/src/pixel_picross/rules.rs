//! Picross rules shared with `frontend/src/games/pixel-picross/rules.ts`:
//! clues, finished lines and the replay of a solo move log. Both are checked
//! against `shared/picross_vectors.json`; change them together.

use serde::Serialize;

/// Board sizes: campaign packs use all four, random boards 10/15/20.
pub const SIZES: [usize; 4] = [5, 10, 15, 20];
/// Seconds added to the clock for each wrong fill.
pub const MISTAKE_PENALTY_MS: i64 = 30_000;

/// A square solution grid, row by row (`true` = painted).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grid {
    pub n: usize,
    pub cells: Vec<bool>,
}

impl Grid {
    pub fn new(n: usize, cells: Vec<bool>) -> Self {
        assert_eq!(cells.len(), n * n);
        Grid { n, cells }
    }

    /// From rows of characters: '.' is empty, anything else painted.
    pub fn from_rows(rows: &[impl AsRef<str>]) -> Option<Self> {
        let n = rows.len();
        let mut cells = Vec::with_capacity(n * n);
        for r in rows {
            let r = r.as_ref();
            if r.chars().count() != n {
                return None;
            }
            cells.extend(r.chars().map(|c| c != '.'));
        }
        Some(Grid { n, cells })
    }

    /// "0"/"1" per cell, row by row: how a grid is stored and sent.
    pub fn code(&self) -> String {
        self.cells.iter().map(|&c| if c { '1' } else { '0' }).collect()
    }

    pub fn parse(n: usize, code: &str) -> Option<Self> {
        if code.len() != n * n {
            return None;
        }
        let cells = code
            .bytes()
            .map(|b| match b {
                b'1' => Some(true),
                b'0' => Some(false),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Grid { n, cells })
    }

    pub fn row(&self, r: usize) -> Vec<bool> {
        self.cells[r * self.n..(r + 1) * self.n].to_vec()
    }

    pub fn col(&self, c: usize) -> Vec<bool> {
        (0..self.n).map(|r| self.cells[r * self.n + c]).collect()
    }

    pub fn filled(&self) -> usize {
        self.cells.iter().filter(|&&c| c).count()
    }
}

/// Lengths of the painted runs in a line; an empty line has no runs.
pub fn runs(line: &[bool]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut run = 0u8;
    for &c in line {
        if c {
            run += 1;
        } else if run > 0 {
            out.push(run);
            run = 0;
        }
    }
    if run > 0 {
        out.push(run);
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Clues {
    pub rows: Vec<Vec<u8>>,
    pub cols: Vec<Vec<u8>>,
}

pub fn clues(g: &Grid) -> Clues {
    Clues {
        rows: (0..g.n).map(|r| runs(&g.row(r))).collect(),
        cols: (0..g.n).map(|c| runs(&g.col(c))).collect(),
    }
}

/// A line is done when its painted cells match its clue exactly. Painted
/// cells are always correct (wrong fills turn into an X), so a match means
/// every cell of the line is painted.
pub fn line_done(painted: &[bool], clue: &[u8]) -> bool {
    runs(painted) == clue
}

/// Stars for a solved puzzle: 0 mistakes = 3, 1-2 = 2, 3+ = 1.
pub fn stars(mistakes: u32) -> u8 {
    match mistakes {
        0 => 3,
        1 | 2 => 2,
        _ => 1,
    }
}

/// One fill in a solo move log: `ms` since the start, cell index.
/// X marks are notes and stay in the browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fill {
    pub ms: u32,
    pub cell: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ReplayOut {
    pub mistakes: u32,
    /// Cells painted correctly.
    pub painted: u32,
    pub solved: bool,
    pub last_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplayError {
    /// A cell index off the board.
    BadCell,
    /// A time earlier than the move before it.
    TimeBackwards,
    /// A fill on a cell already painted or already crossed by a mistake.
    Repeat,
    /// A move after the picture was finished.
    AfterSolved,
}

/// Plays a move log on the solution. A fill on a painted cell of the
/// solution paints it; any other fill is a mistake and that cell becomes a
/// locked X. Logs from the real board never repeat a cell, so a repeat is
/// refused.
pub fn replay(solution: &Grid, fills: &[Fill]) -> Result<ReplayOut, ReplayError> {
    let total = solution.n * solution.n;
    let goal = solution.filled() as u32;
    let mut done = vec![false; total];
    let mut out = ReplayOut { mistakes: 0, painted: 0, solved: goal == 0, last_ms: 0 };
    for f in fills {
        let i = f.cell as usize;
        if i >= total {
            return Err(ReplayError::BadCell);
        }
        if f.ms < out.last_ms {
            return Err(ReplayError::TimeBackwards);
        }
        if out.solved {
            return Err(ReplayError::AfterSolved);
        }
        if done[i] {
            return Err(ReplayError::Repeat);
        }
        done[i] = true;
        out.last_ms = f.ms;
        if solution.cells[i] {
            out.painted += 1;
            out.solved = out.painted == goal;
        } else {
            out.mistakes += 1;
        }
    }
    Ok(out)
}

/// Parses a log sent as "ms:cell,ms:cell,...". Empty = no moves.
pub fn parse_log(s: &str) -> Option<Vec<Fill>> {
    if s.is_empty() {
        return Some(Vec::new());
    }
    s.split(',')
        .map(|part| {
            let (ms, cell) = part.split_once(':')?;
            Some(Fill { ms: ms.parse().ok()?, cell: cell.parse().ok()? })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(rows: &[&str]) -> Grid {
        Grid::from_rows(rows).unwrap()
    }

    #[test]
    fn runs_and_clues() {
        assert_eq!(runs(&[false, true, true, false, true]), vec![2, 1]);
        assert_eq!(runs(&[false, false]), Vec::<u8>::new());
        let c = clues(&g(&[".#.", "###", "#.#"]));
        assert_eq!(c.rows, vec![vec![1], vec![3], vec![1, 1]]);
        assert_eq!(c.cols, vec![vec![2], vec![2], vec![2]]);
    }

    #[test]
    fn code_round_trip() {
        let a = g(&["#.", ".#"]);
        assert_eq!(a.code(), "1001");
        assert_eq!(Grid::parse(2, "1001"), Some(a));
        assert_eq!(Grid::parse(2, "10x1"), None);
        assert_eq!(Grid::parse(2, "100"), None);
    }

    #[test]
    fn replay_counts_mistakes_and_solves() {
        let s = g(&["#.", ".#"]);
        let log = [Fill { ms: 100, cell: 1 }, Fill { ms: 200, cell: 0 }, Fill { ms: 300, cell: 3 }];
        let out = replay(&s, &log).unwrap();
        assert_eq!(out, ReplayOut { mistakes: 1, painted: 2, solved: true, last_ms: 300 });
        assert_eq!(stars(out.mistakes), 2);
        assert_eq!(replay(&s, &[Fill { ms: 0, cell: 4 }]), Err(ReplayError::BadCell));
        assert_eq!(
            replay(&s, &[Fill { ms: 5, cell: 0 }, Fill { ms: 4, cell: 3 }]),
            Err(ReplayError::TimeBackwards)
        );
        assert_eq!(replay(&s, &[Fill { ms: 0, cell: 1 }, Fill { ms: 1, cell: 1 }]), Err(ReplayError::Repeat));
        let after = [Fill { ms: 0, cell: 0 }, Fill { ms: 1, cell: 3 }, Fill { ms: 2, cell: 1 }];
        assert_eq!(replay(&s, &after), Err(ReplayError::AfterSolved));
    }

    #[test]
    fn log_parsing() {
        assert_eq!(parse_log(""), Some(vec![]));
        assert_eq!(parse_log("10:3,20:4"), Some(vec![Fill { ms: 10, cell: 3 }, Fill { ms: 20, cell: 4 }]));
        assert_eq!(parse_log("10:3,"), None);
        assert_eq!(parse_log("a:3"), None);
    }

    #[test]
    fn star_bands() {
        assert_eq!([0, 1, 2, 3, 9].map(stars), [3, 2, 2, 1, 1]);
        assert!(line_done(&[true, false, true], &[1, 1]));
        assert!(!line_done(&[true, false, false], &[1, 1]));
    }
}
