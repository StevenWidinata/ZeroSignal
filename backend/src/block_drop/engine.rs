//! Block Drop rules: a tick-by-tick falling-block stacker built from a seed,
//! and the replay that turns the player's input events into a score.
//!
//! The frontend has a line-for-line copy in `frontend/src/games/block-drop/
//! engine.ts`; both read their numbers from `shared/block_drop_rules.json`
//! and use only integer math, so the same seed and inputs always give the same
//! game. `shared/block_drop_vectors.json` is checked by both test suites.
//! Change both files together.
//!
//! The board is 12 wide; pieces of 3, 4 and 5 cells fall from the top (bigger
//! ones more often as the level rises). A full row clears; then every loose
//! group of cells (the cells of one piece stay stuck together) falls as one
//! unit until it lands, which can fill more rows: a chain. Each link of a
//! chain multiplies the points. In versus, clears send junk rows (one gap
//! each) that arrive as input events and rise from the bottom at the next
//! lock.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::rng::Rng;

const RULES_JSON: &str = include_str!("../../../shared/block_drop_rules.json");

#[derive(Debug, Deserialize)]
pub struct PieceDef {
    pub id: String,
    /// Shown by the frontend.
    #[allow(dead_code)]
    pub name: String,
    pub rows: Vec<String>,
    #[serde(default)]
    pub mirror: bool,
}

#[derive(Debug, Deserialize)]
pub struct MixRules {
    pub small_start: u32,
    pub small_min: u32,
    pub big_from: u32,
    pub big_step: u32,
    pub big_max: u32,
}

#[derive(Debug, Deserialize)]
pub struct JunkRules {
    pub send: Vec<u32>,
    pub chain_bonus: u32,
    pub max_rows: u32,
}

#[derive(Debug, Deserialize)]
pub struct Rules {
    pub width: i32,
    pub height: i32,
    pub hidden: i32,
    pub gravity: Vec<u32>,
    pub soft_ticks: u32,
    pub das: u32,
    pub arr: u32,
    pub lock_ticks: u32,
    pub lock_resets: u32,
    pub spawn_ticks: u32,
    pub clear_ticks: u32,
    pub clear_wait_max: u32,
    pub lines_per_level: u32,
    pub line_points: Vec<i64>,
    pub soft_points: i64,
    pub hard_points: i64,
    pub mix: MixRules,
    pub kicks: Vec<[i32; 2]>,
    pub junk: JunkRules,
    pub next_count: usize,
    pub max_ticks: u32,
    pub max_inputs: usize,
    pub max_per_tick: usize,
    pub pieces: Vec<PieceDef>,
}

impl Rules {
    /// Rows in the board, the hidden ones included.
    pub fn rows(&self) -> i32 {
        self.hidden + self.height
    }
}

/// A piece's cells for one side (plain / mirrored) and turn (0-3).
#[derive(Debug, Clone)]
pub struct Shape {
    /// Box size (N x N); turns rotate inside it.
    pub n: i32,
    /// Cells per piece: 3, 4 or 5.
    pub size: usize,
    /// cells[side][turn] = (x, y) inside the box.
    pub cells: [[Vec<(i32, i32)>; 4]; 2],
}

pub struct Catalog {
    pub rules: Rules,
    pub shapes: Vec<Shape>,
    /// Piece indexes by size: [3 cells, 4 cells, 5 cells], in rules order.
    pub by_size: [Vec<usize>; 3],
}

fn build_shape(def: &PieceDef) -> Shape {
    let n = def.rows.len() as i32;
    assert!(n >= 2 && def.rows.iter().all(|r| r.len() as i32 == n), "{}: rows must make a square", def.id);
    let mut base = Vec::new();
    for (y, row) in def.rows.iter().enumerate() {
        for (x, c) in row.chars().enumerate() {
            if c == '#' {
                base.push((x as i32, y as i32));
            }
        }
    }
    assert!((3..=5).contains(&base.len()), "{}: a piece has 3, 4 or 5 cells", def.id);
    let mirrored: Vec<(i32, i32)> = base.iter().map(|&(x, y)| (n - 1 - x, y)).collect();
    let turns = |start: &Vec<(i32, i32)>| -> [Vec<(i32, i32)>; 4] {
        let mut out: [Vec<(i32, i32)>; 4] = Default::default();
        let mut cur = start.clone();
        for slot in out.iter_mut() {
            *slot = cur.clone();
            // A quarter turn clockwise (y grows downwards).
            cur = cur.iter().map(|&(x, y)| (n - 1 - y, x)).collect();
        }
        out
    };
    Shape { n, size: base.len(), cells: [turns(&base), turns(&mirrored)] }
}

pub fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| {
        let rules: Rules = serde_json::from_str(RULES_JSON).expect("shared/block_drop_rules.json is valid");
        let shapes: Vec<Shape> = rules.pieces.iter().map(build_shape).collect();
        let mut by_size: [Vec<usize>; 3] = Default::default();
        for (i, s) in shapes.iter().enumerate() {
            by_size[s.size - 3].push(i);
        }
        assert!(by_size.iter().all(|b| !b.is_empty()), "every piece size needs a shape");
        Catalog { rules, shapes, by_size }
    })
}

pub fn rules() -> &'static Rules {
    &catalog().rules
}

/// `kinds` value of a junk cell (pieces are 1 + their index).
pub const JUNK: u8 = 255;

/// Input event codes. Junk is `JUNK_BASE + (rows - 1) * width + gap`.
pub mod code {
    pub const LEFT_DOWN: u32 = 0;
    pub const LEFT_UP: u32 = 1;
    pub const RIGHT_DOWN: u32 = 2;
    pub const RIGHT_UP: u32 = 3;
    pub const TURN_CW: u32 = 4;
    pub const TURN_CCW: u32 = 5;
    pub const SOFT_DOWN: u32 = 6;
    pub const SOFT_UP: u32 = 7;
    pub const HARD_DROP: u32 = 8;
    pub const HOLD: u32 = 9;
    pub const LAST_PLAYER: u32 = 9;
    pub const JUNK_BASE: u32 = 100;
}

/// The junk event code for `rows` rows with the gap in column `gap`.
#[allow(dead_code)] // Sent by online versus (step 4).
pub fn junk_code(rows: u32, gap: u32) -> u32 {
    code::JUNK_BASE + (rows - 1) * rules().width as u32 + gap
}

/// (rows, gap) of a junk event code, if it is one.
pub fn decode_junk(c: u32) -> Option<(u32, u32)> {
    let r = rules();
    if c < code::JUNK_BASE {
        return None;
    }
    let w = r.width as u32;
    let rows = (c - code::JUNK_BASE) / w + 1;
    let gap = (c - code::JUNK_BASE) % w;
    (rows <= r.junk.max_rows).then_some((rows, gap))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    /// A new piece had no room, or junk pushed the stack off the top.
    TopOut,
    /// Reached the time cap.
    Time,
    Quit,
}

impl End {
    pub fn as_str(self) -> &'static str {
        match self {
            End::TopOut => "top_out",
            End::Time => "time",
            End::Quit => "quit",
        }
    }
}

/// What a game came to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub score: i64,
    pub lines: u32,
    pub level: u32,
    pub pieces: u32,
    /// Most chain links from one piece.
    pub max_chain: u32,
    /// Most lines in one clear step.
    pub best_clear: u32,
    /// Junk rows sent (versus).
    pub junk_sent: u32,
    pub ticks: u32,
    pub ended_by: Option<End>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub kind: usize,
    pub mirror: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Active {
    pub piece: Piece,
    pub turn: usize,
    pub x: i32,
    pub y: i32,
}

impl Active {
    pub fn cells(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        let s = &catalog().shapes[self.piece.kind];
        s.cells[self.piece.mirror as usize][self.turn].iter().map(move |&(cx, cy)| (self.x + cx, self.y + cy))
    }
}

/// The whole game state. It serializes to a snapshot that the frontend's
/// `Game.fromSnapshot` reads back (online versus hands games back and forth).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Game {
    pub rng: Rng,
    /// Group id per cell (0 = empty); the cells of one piece share an id.
    pub groups: Vec<u32>,
    /// 0 = empty, 1 + piece index, or JUNK.
    pub kinds: Vec<u8>,
    pub next_group: u32,
    pub active: Option<Active>,
    pub queue: Vec<Piece>,
    pub bags: [Vec<usize>; 3],
    pub hold: Option<Piece>,
    pub hold_used: bool,
    /// Ticks until the next piece comes in (when none is falling).
    pub wait: u32,
    pub left: bool,
    pub right: bool,
    /// Held direction: -1, 0 or 1.
    pub dir: i32,
    pub das_t: u32,
    pub soft: bool,
    pub fall_t: u32,
    pub lock_t: u32,
    pub resets: u32,
    pub low_y: i32,
    /// Junk waiting for the next lock: (rows, gap).
    pub pending: Vec<(u32, u32)>,
    pub tick: u32,
    pub over: Option<End>,
    pub s: Summary,
}

impl Game {
    pub fn new(seed: u32) -> Game {
        let r = rules();
        let n = (r.width * r.rows()) as usize;
        let mut g = Game {
            rng: Rng::new(seed),
            groups: vec![0; n],
            kinds: vec![0; n],
            next_group: 1,
            active: None,
            queue: Vec::new(),
            bags: Default::default(),
            hold: None,
            hold_used: false,
            wait: 0,
            left: false,
            right: false,
            dir: 0,
            das_t: 0,
            soft: false,
            fall_t: 0,
            lock_t: 0,
            resets: 0,
            low_y: 0,
            pending: Vec::new(),
            tick: 0,
            over: None,
            s: Summary { level: 1, ..Summary::default() },
        };
        while g.queue.len() < r.next_count {
            let p = g.draw();
            g.queue.push(p);
        }
        g
    }

    fn idx(x: i32, y: i32) -> usize {
        (y * rules().width + x) as usize
    }

    pub fn filled(&self, x: i32, y: i32) -> bool {
        self.kinds[Game::idx(x, y)] != 0
    }

    /// The next piece from the bags, by the current level's mix.
    fn draw(&mut self) -> Piece {
        let c = catalog();
        let m = &c.rules.mix;
        let level = self.s.level;
        let small = m.small_min.max(m.small_start.saturating_sub(level - 1));
        let big = if level < m.big_from { 0 } else { m.big_max.min((level - m.big_from + 1) * m.big_step) };
        let roll = self.rng.below(100);
        let size = if roll < small {
            0
        } else if roll < small + big {
            2
        } else {
            1
        };
        if self.bags[size].is_empty() {
            let mut bag = c.by_size[size].clone();
            let mut i = bag.len();
            while i > 1 {
                i -= 1;
                let j = self.rng.below(i as u32 + 1) as usize;
                bag.swap(i, j);
            }
            self.bags[size] = bag;
        }
        let kind = self.bags[size].pop().expect("refilled");
        let mirror = c.rules.pieces[kind].mirror && self.rng.below(2) == 1;
        Piece { kind, mirror }
    }

    fn fits(&self, a: &Active) -> bool {
        let r = rules();
        a.cells().all(|(x, y)| x >= 0 && x < r.width && y >= 0 && y < r.rows() && !self.filled(x, y))
    }

    fn on_ground(&self, a: &Active) -> bool {
        !self.fits(&Active { y: a.y + 1, ..*a })
    }

    /// Bring `piece` in at the top; no room = top out.
    fn enter(&mut self, piece: Piece) {
        let r = rules();
        let shape = &catalog().shapes[piece.kind];
        let bottom = shape.cells[piece.mirror as usize][0].iter().map(|&(_, y)| y).max().unwrap_or(0);
        let a = Active { piece, turn: 0, x: (r.width - shape.n) / 2, y: r.hidden - bottom };
        self.fall_t = 0;
        self.lock_t = 0;
        self.resets = r.lock_resets;
        self.low_y = a.y;
        if self.fits(&a) {
            self.active = Some(a);
        } else {
            self.active = None;
            self.over = Some(End::TopOut);
        }
    }

    fn spawn(&mut self) {
        let p = self.queue.remove(0);
        let next = self.draw();
        self.queue.push(next);
        self.enter(p);
    }

    /// After a move or turn: touching down again gives more time, a few times.
    fn shifted(&mut self) {
        if let Some(a) = self.active {
            if self.on_ground(&a) && self.resets > 0 {
                self.resets -= 1;
                self.lock_t = 0;
            }
        }
    }

    fn try_move(&mut self, dx: i32) {
        let Some(a) = self.active else { return };
        let b = Active { x: a.x + dx, ..a };
        if self.fits(&b) {
            self.active = Some(b);
            self.shifted();
        }
    }

    fn try_turn(&mut self, turns: usize) {
        let Some(a) = self.active else { return };
        let turn = (a.turn + turns) % 4;
        for k in &rules().kicks {
            let b = Active { turn, x: a.x + k[0], y: a.y + k[1], ..a };
            if self.fits(&b) {
                self.active = Some(b);
                self.shifted();
                return;
            }
        }
    }

    fn hard_drop(&mut self) {
        let Some(mut a) = self.active else { return };
        let mut d = 0;
        while self.fits(&Active { y: a.y + 1, ..a }) {
            a.y += 1;
            d += 1;
        }
        self.active = Some(a);
        self.s.score += rules().hard_points * d;
        self.lock();
    }

    fn do_hold(&mut self) {
        let Some(a) = self.active else { return };
        if self.hold_used {
            return;
        }
        self.hold_used = true;
        self.active = None;
        match self.hold.replace(a.piece) {
            Some(h) => self.enter(h),
            None => self.spawn(),
        }
    }

    fn event(&mut self, c: u32) {
        match c {
            code::LEFT_DOWN => {
                self.left = true;
                self.dir = -1;
                self.das_t = 0;
                self.try_move(-1);
            }
            code::LEFT_UP => {
                self.left = false;
                if self.dir == -1 {
                    self.dir = if self.right { 1 } else { 0 };
                    self.das_t = 0;
                }
            }
            code::RIGHT_DOWN => {
                self.right = true;
                self.dir = 1;
                self.das_t = 0;
                self.try_move(1);
            }
            code::RIGHT_UP => {
                self.right = false;
                if self.dir == 1 {
                    self.dir = if self.left { -1 } else { 0 };
                    self.das_t = 0;
                }
            }
            code::TURN_CW => self.try_turn(1),
            code::TURN_CCW => self.try_turn(3),
            code::SOFT_DOWN => self.soft = true,
            code::SOFT_UP => self.soft = false,
            code::HARD_DROP => self.hard_drop(),
            code::HOLD => self.do_hold(),
            _ => {
                if let Some(j) = decode_junk(c) {
                    self.pending.push(j);
                }
            }
        }
    }

    /// One tick with this tick's input events, in order.
    pub fn step(&mut self, events: &[u32]) {
        if self.over.is_some() {
            return;
        }
        let r = rules();
        if self.active.is_none() {
            if self.wait > 0 {
                self.wait -= 1;
            }
            if self.wait == 0 {
                self.spawn();
            }
        }
        for &c in events {
            if self.over.is_some() {
                break;
            }
            self.event(c);
        }
        if self.over.is_none() && self.dir != 0 {
            self.das_t += 1;
            if self.active.is_some() && self.das_t >= r.das && (self.das_t - r.das) % r.arr == 0 {
                self.try_move(self.dir);
            }
        }
        if let (None, Some(a)) = (self.over, self.active) {
            let lv = (self.s.level as usize).min(r.gravity.len()) - 1;
            let mut every = r.gravity[lv];
            if self.soft {
                every = every.min(r.soft_ticks);
            }
            self.fall_t += 1;
            if self.fall_t >= every {
                self.fall_t = 0;
                let b = Active { y: a.y + 1, ..a };
                if self.fits(&b) {
                    self.active = Some(b);
                    if self.soft {
                        self.s.score += r.soft_points;
                    }
                    if b.y > self.low_y {
                        self.low_y = b.y;
                        self.resets = r.lock_resets;
                    }
                }
            }
        }
        if let (None, Some(a)) = (self.over, self.active) {
            if self.on_ground(&a) {
                self.lock_t += 1;
                if self.lock_t >= r.lock_ticks {
                    self.lock();
                }
            } else {
                self.lock_t = 0;
            }
        }
        self.tick += 1;
        self.s.ticks = self.tick;
        if self.over.is_none() && self.tick >= r.max_ticks {
            self.over = Some(End::Time);
            self.s.ended_by = Some(End::Time);
        }
        if self.over.is_some() {
            self.s.ended_by = self.over;
        }
    }

    pub fn quit(&mut self) {
        if self.over.is_none() {
            self.over = Some(End::Quit);
            self.s.ended_by = Some(End::Quit);
        }
    }

    /// Set the falling piece into the board, clear rows, let loose groups
    /// fall (chains), then raise any waiting junk.
    fn lock(&mut self) {
        let r = rules();
        let Some(a) = self.active.take() else { return };
        let g = self.next_group;
        self.next_group += 1;
        for (x, y) in a.cells() {
            let i = Game::idx(x, y);
            self.groups[i] = g;
            self.kinds[i] = a.piece.kind as u8 + 1;
        }
        self.s.pieces += 1;
        self.hold_used = false;

        let mut chain = 0u32;
        let mut sent = 0u32;
        loop {
            let full: Vec<i32> = (0..r.rows()).filter(|&y| (0..r.width).all(|x| self.filled(x, y))).collect();
            if full.is_empty() {
                break;
            }
            chain += 1;
            let n = full.len() as u32;
            let k = (n as usize).min(5);
            self.s.score += r.line_points[k] * i64::from(self.s.level) * i64::from(chain);
            sent += r.junk.send[k];
            self.s.lines += n;
            self.s.best_clear = self.s.best_clear.max(n);
            for &y in &full {
                for x in 0..r.width {
                    let i = Game::idx(x, y);
                    self.groups[i] = 0;
                    self.kinds[i] = 0;
                }
            }
            self.settle();
            self.s.level = 1 + self.s.lines / r.lines_per_level;
        }
        if chain > 1 {
            sent += (chain - 1) * r.junk.chain_bonus;
        }
        self.s.max_chain = self.s.max_chain.max(chain);
        self.s.junk_sent += sent;

        let pending = std::mem::take(&mut self.pending);
        for (rows, gap) in pending {
            self.raise_junk(rows, gap);
        }
        self.wait = if chain > 0 { (r.clear_ticks * chain).min(r.clear_wait_max) } else { r.spawn_ticks };
        if self.over.is_some() {
            self.s.ended_by = self.over;
        }
    }

    /// Connected groups of cells (same group id, side by side), found by
    /// scanning from the bottom row up, left to right.
    fn components(&self) -> Vec<Vec<usize>> {
        let r = rules();
        let w = r.width;
        let mut seen = vec![false; self.groups.len()];
        let mut out = Vec::new();
        for y in (0..r.rows()).rev() {
            for x in 0..w {
                let start = Game::idx(x, y);
                if seen[start] || self.groups[start] == 0 {
                    continue;
                }
                let id = self.groups[start];
                let mut comp = Vec::new();
                let mut stack = vec![start];
                seen[start] = true;
                while let Some(i) = stack.pop() {
                    comp.push(i);
                    let (cx, cy) = ((i as i32) % w, (i as i32) / w);
                    for (dx, dy) in [(0, 1), (0, -1), (-1, 0), (1, 0)] {
                        let (nx, ny) = (cx + dx, cy + dy);
                        if nx < 0 || nx >= w || ny < 0 || ny >= r.rows() {
                            continue;
                        }
                        let j = Game::idx(nx, ny);
                        if !seen[j] && self.groups[j] == id {
                            seen[j] = true;
                            stack.push(j);
                        }
                    }
                }
                out.push(comp);
            }
        }
        out
    }

    /// Let every loose group fall as one unit until nothing moves.
    fn settle(&mut self) {
        let r = rules();
        let w = r.width;
        loop {
            let mut moved = false;
            for comp in self.components() {
                let cells: Vec<(i32, i32, u32, u8)> =
                    comp.iter().map(|&i| ((i as i32) % w, (i as i32) / w, self.groups[i], self.kinds[i])).collect();
                for &(x, y, _, _) in &cells {
                    let i = Game::idx(x, y);
                    self.groups[i] = 0;
                    self.kinds[i] = 0;
                }
                let mut d = 0;
                while cells.iter().all(|&(x, y, _, _)| y + d + 1 < r.rows() && !self.filled(x, y + d + 1)) {
                    d += 1;
                }
                for &(x, y, g, k) in &cells {
                    let i = Game::idx(x, y + d);
                    self.groups[i] = g;
                    self.kinds[i] = k;
                }
                if d > 0 {
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
    }

    /// Push the stack up `rows` rows and fill them with junk (one gap per
    /// row). Cells pushed off the top end the game.
    fn raise_junk(&mut self, rows: u32, gap: u32) {
        let r = rules();
        let w = r.width as usize;
        let rows = rows as usize;
        let total = r.rows() as usize;
        if self.kinds[..rows * w].iter().any(|&k| k != 0) {
            self.over = Some(End::TopOut);
        }
        self.groups.copy_within(rows * w.., 0);
        self.kinds.copy_within(rows * w.., 0);
        for y in total - rows..total {
            let g = self.next_group;
            self.next_group += 1;
            for x in 0..w {
                let i = y * w + x;
                if x as u32 == gap {
                    self.groups[i] = 0;
                    self.kinds[i] = 0;
                } else {
                    self.groups[i] = g;
                    self.kinds[i] = JUNK;
                }
            }
        }
    }

    /// The board as text, top row first, rows joined by '/': '.' empty,
    /// 'a'.. a piece, 'x' junk. For test vectors.
    #[cfg(test)]
    pub fn board_text(&self) -> String {
        self.rows_text(0, false)
    }

    /// Rows from `from` down as text (as `board_text`); with `piece`, the
    /// falling piece is drawn in too. Versus shows the rival's board this way.
    pub fn rows_text(&self, from: i32, piece: bool) -> String {
        let r = rules();
        let mut kinds = self.kinds.clone();
        if piece {
            if let Some(a) = self.active {
                for (x, y) in a.cells() {
                    kinds[Game::idx(x, y)] = a.piece.kind as u8 + 1;
                }
            }
        }
        (from..r.rows())
            .map(|y| {
                (0..r.width)
                    .map(|x| match kinds[Game::idx(x, y)] {
                        0 => '.',
                        JUNK => 'x',
                        k => (b'a' + k - 1) as char,
                    })
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("/")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayError {
    TooManyInputs,
    Unsorted,
    TooManyInTick,
    BadInput,
    AfterEnd,
}

/// Check an input list: `[tick, code]` pairs in tick order. Junk codes only
/// when `junk` (versus).
pub fn check_inputs(inputs: &[(u32, u32)], junk: bool) -> Result<(), ReplayError> {
    let r = rules();
    if inputs.len() > r.max_inputs {
        return Err(ReplayError::TooManyInputs);
    }
    let mut run = 0;
    for (i, &(t, c)) in inputs.iter().enumerate() {
        let ok = c <= code::LAST_PLAYER || (junk && decode_junk(c).is_some());
        if !ok {
            return Err(ReplayError::BadInput);
        }
        if i > 0 {
            let prev = inputs[i - 1].0;
            if t < prev {
                return Err(ReplayError::Unsorted);
            }
            run = if t == prev { run + 1 } else { 1 };
        } else {
            run = 1;
        }
        if run > r.max_per_tick {
            return Err(ReplayError::TooManyInTick);
        }
    }
    Ok(())
}

/// Play `inputs` from `seed` until the game ends (or is quit at `stop_at`).
pub fn replay_game(seed: u32, inputs: &[(u32, u32)], stop_at: Option<u32>, junk: bool) -> Result<Game, ReplayError> {
    check_inputs(inputs, junk)?;
    let mut g = Game::new(seed);
    let mut i = 0;
    let mut events = Vec::new();
    while g.over.is_none() {
        if stop_at.is_some_and(|s| g.tick >= s) {
            g.quit();
            break;
        }
        events.clear();
        while i < inputs.len() && inputs[i].0 == g.tick {
            events.push(inputs[i].1);
            i += 1;
        }
        g.step(&events);
    }
    if i < inputs.len() {
        return Err(ReplayError::AfterEnd);
    }
    Ok(g)
}

pub fn replay(seed: u32, inputs: &[(u32, u32)], stop_at: Option<u32>, junk: bool) -> Result<Summary, ReplayError> {
    replay_game(seed, inputs, stop_at, junk).map(|g| g.s)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Put cells on the board by hand: rows from the bottom up, '#' = a cell
    /// of group `g` (one per character class: each distinct letter is its own
    /// group; '#' and 'x' rows are junk-like single groups per row).
    fn board(rows_from_bottom: &[&str]) -> Game {
        let r = rules();
        let mut g = Game::new(1);
        let mut ids = std::collections::HashMap::new();
        for (k, row) in rows_from_bottom.iter().enumerate() {
            let y = r.rows() - 1 - k as i32;
            for (x, ch) in row.chars().enumerate() {
                if ch == '.' {
                    continue;
                }
                let key = if ch == 'x' { format!("x{k}") } else { ch.to_string() };
                let next = ids.len() as u32 + 1;
                let id = *ids.entry(key).or_insert(next);
                let i = Game::idx(x as i32, y);
                g.groups[i] = id;
                g.kinds[i] = if ch == 'x' { JUNK } else { 1 };
            }
        }
        g.next_group = ids.len() as u32 + 1;
        g
    }

    fn cells(g: &Game) -> usize {
        g.kinds.iter().filter(|&&k| k != 0).count()
    }

    /// Drop the piece that is falling straight down, with nothing else.
    fn run_until_spawn(g: &mut Game) {
        for _ in 0..200 {
            if g.active.is_some() || g.over.is_some() {
                return;
            }
            g.step(&[]);
        }
    }

    #[test]
    fn rules_build_twelve_shapes_of_three_sizes() {
        let c = catalog();
        assert_eq!(c.shapes.len(), 12);
        assert_eq!(c.by_size.iter().map(Vec::len).collect::<Vec<_>>(), vec![2, 5, 5]);
        for s in &c.shapes {
            for side in &s.cells {
                for turn in side {
                    assert_eq!(turn.len(), s.size);
                    assert!(turn.iter().all(|&(x, y)| x >= 0 && y >= 0 && x < s.n && y < s.n));
                }
                // Four turns come back to the start.
                let mut back = side[3].clone();
                back = back.iter().map(|&(x, y)| (s.n - 1 - y, x)).collect();
                let (mut a, mut b) = (back, side[0].clone());
                a.sort();
                b.sort();
                assert_eq!(a, b);
            }
        }
        assert_eq!(junk_code(1, 0), code::JUNK_BASE);
        assert_eq!(decode_junk(junk_code(4, 7)), Some((4, 7)));
        assert_eq!(decode_junk(junk_code(12, 11)), Some((12, 11)));
        assert_eq!(decode_junk(junk_code(13, 0)), None);
        assert_eq!(decode_junk(5), None);
    }

    #[test]
    fn early_levels_have_no_five_cell_pieces_and_late_ones_do() {
        let mut g = Game::new(42);
        let mut sizes = [0; 3];
        for _ in 0..600 {
            let p = g.draw();
            sizes[catalog().shapes[p.kind].size - 3] += 1;
        }
        assert_eq!(sizes[2], 0);
        assert!(sizes[0] > 60 && sizes[0] < 180, "{sizes:?}");
        g.s.level = 20;
        let mut big = 0;
        for _ in 0..1000 {
            if catalog().shapes[g.draw().kind].size == 5 {
                big += 1;
            }
        }
        assert!((420..=580).contains(&big), "{big}");
    }

    #[test]
    fn every_shape_comes_up_within_a_bag() {
        let mut g = Game::new(9);
        g.s.level = 20;
        let mut seen = std::collections::HashSet::new();
        let mut mirrored = false;
        for _ in 0..200 {
            let p = g.draw();
            seen.insert(p.kind);
            mirrored |= p.mirror;
        }
        assert_eq!(seen.len(), 12);
        assert!(mirrored);
    }

    #[test]
    fn a_piece_falls_by_gravity_and_locks_after_the_delay() {
        let r = rules();
        let mut g = Game::new(3);
        g.step(&[]);
        let a = g.active.expect("spawned on the first tick");
        let y0 = a.y;
        for _ in 0..r.gravity[0] {
            g.step(&[]);
        }
        assert_eq!(g.active.unwrap().y, y0 + 1);
        // Hard drop scores 2 per row and locks at once.
        let before = g.s.score;
        g.step(&[code::HARD_DROP]);
        assert!(g.active.is_none());
        assert_eq!(g.s.pieces, 1);
        assert!(g.s.score > before);
        // The next one comes in after the spawn wait.
        for _ in 0..r.spawn_ticks - 1 {
            g.step(&[]);
            assert!(g.active.is_none());
        }
        g.step(&[]);
        assert!(g.active.is_some());
        // Left alone it lands and locks after lock_ticks on the ground.
        let mut n = 0;
        while g.s.pieces == 1 && n < 5000 {
            g.step(&[]);
            n += 1;
        }
        assert_eq!(g.s.pieces, 2);
        assert!(g.s.score > 0);
    }

    #[test]
    fn moves_auto_repeat_while_held_and_stop_at_the_wall() {
        let mut g = Game::new(5);
        g.step(&[]);
        let x0 = g.active.unwrap().x;
        g.step(&[code::LEFT_DOWN]);
        assert_eq!(g.active.unwrap().x, x0 - 1);
        for _ in 0..60 {
            g.step(&[]);
        }
        let a = g.active.unwrap();
        assert!(a.cells().any(|(x, _)| x == 0), "slid to the wall");
        g.step(&[code::LEFT_UP, code::RIGHT_DOWN, code::RIGHT_UP]);
        assert_eq!(g.active.unwrap().x, a.x + 1);
    }

    #[test]
    fn hold_swaps_once_per_piece() {
        let mut g = Game::new(8);
        g.step(&[]);
        let first = g.active.unwrap().piece;
        let next = g.queue[0];
        g.step(&[code::HOLD]);
        assert_eq!(g.hold, Some(first));
        assert_eq!(g.active.unwrap().piece, next);
        g.step(&[code::HOLD]);
        assert_eq!(g.active.unwrap().piece, next, "only once per drop");
        g.step(&[code::HARD_DROP]);
        run_until_spawn(&mut g);
        let cur = g.active.unwrap().piece;
        g.step(&[code::HOLD]);
        assert_eq!(g.active.unwrap().piece, first);
        assert_eq!(g.hold, Some(cur));
    }

    /// A vertical Bit with its top cell in column `x`, bottom cell on row
    /// `bottom` (1 = the bottom row).
    fn vertical_bit(x: i32, bottom: i32) -> Active {
        let r = rules();
        let bit = r.pieces.iter().position(|p| p.id == "bit").unwrap();
        Active { piece: Piece { kind: bit, mirror: false }, turn: 1, x: x - 1, y: r.rows() - bottom - 2 }
    }

    #[test]
    fn a_two_line_clear_pays_and_sends_one_junk_row() {
        let mut g = board(&[".xxxxxxxxxxx", ".ddddddddddd"]);
        let a = vertical_bit(0, 1);
        assert!(g.fits(&a));
        g.active = Some(a);
        g.lock();
        assert_eq!((g.s.lines, g.s.best_clear, g.s.max_chain), (2, 2, 1));
        assert_eq!(g.s.score, 300);
        assert_eq!(g.s.junk_sent, 1);
        // The Bit's last cell fell to the bottom.
        assert_eq!(cells(&g), 1);
        assert!(g.filled(0, rules().rows() - 1));
        assert_eq!(g.wait, rules().clear_ticks);
    }

    #[test]
    fn a_falling_group_fills_a_gap_and_clears_a_second_link() {
        let r = rules();
        // Row 3 clears when column 0 is filled; the group 'h' standing on it
        // then falls through to row 2's gap and clears row 2 as link 2.
        let mut g = board(&[
            "xxxxxxxxxxx.", // row 1: never full
            "aaaaa.aaaaaa", // row 2: gap at column 5
            ".ccccccccccc", // row 3: gap at column 0
            ".....h......",
            ".....h......",
        ]);
        let a = vertical_bit(0, 3);
        assert!(g.fits(&a));
        g.active = Some(a);
        g.lock();
        assert_eq!(g.s.max_chain, 2);
        assert_eq!(g.s.lines, 2);
        assert_eq!(g.s.best_clear, 1);
        // 100 x level 1 x link 1, then 100 x level 1 x link 2.
        assert_eq!(g.s.score, 300);
        // No junk for single lines, +1 for the second link.
        assert_eq!(g.s.junk_sent, 1);
        // Left: row 1 untouched, the Bit's two cells and h's last cell on row 2.
        let bottom = r.rows() - 1;
        assert!((0..11).all(|x| g.filled(x, bottom)) && !g.filled(11, bottom));
        assert!(g.filled(0, bottom - 1) && g.filled(0, bottom - 2) && g.filled(5, bottom - 1));
        assert_eq!(cells(&g), 11 + 3);
        assert_eq!(g.wait, r.clear_ticks * 2);
    }

    #[test]
    fn cells_of_one_piece_fall_together() {
        let r = rules();
        // An L of group 'l' hangs over a gap, held up only by row 2; when
        // row 2 clears, the whole L drops as one and keeps its shape.
        let mut g = board(&[
            "xxxxxxxxxxx.",
            ".bbbbbbbbbbb",
            "..ll........",
            "..l.........",
        ]);
        g.active = Some(vertical_bit(0, 2));
        g.lock();
        assert_eq!(g.s.lines, 1);
        let bottom = r.rows() - 1;
        // The L now stands on row 1: cells (2,row2), (3,row2), (2,row3).
        assert!(g.filled(2, bottom - 1) && g.filled(3, bottom - 1) && g.filled(2, bottom - 2));
        assert!(!g.filled(3, bottom - 2));
    }

    #[test]
    fn junk_rises_from_the_bottom_with_one_gap() {
        let r = rules();
        let mut g = Game::new(4);
        g.step(&[]);
        g.step(&[junk_code(3, 5)]);
        assert_eq!(g.pending, vec![(3, 5)]);
        g.step(&[code::HARD_DROP]);
        assert!(g.pending.is_empty());
        for y in r.rows() - 3..r.rows() {
            for x in 0..r.width {
                assert_eq!(g.filled(x, y), x != 5, "junk row {y} col {x}");
            }
        }
        let piece = g.kinds.iter().filter(|&&k| k != 0 && k != JUNK).count();
        assert_eq!(cells(&g), 3 * 11 + piece);
        assert!(piece >= 3);
    }

    #[test]
    fn junk_off_the_top_ends_the_game() {
        let r = rules();
        let mut g = Game::new(4);
        g.step(&[]);
        for _ in 0..3 {
            g.step(&[junk_code(r.junk.max_rows, 0)]);
        }
        g.step(&[code::HARD_DROP]);
        assert_eq!(g.over, Some(End::TopOut));
        assert_eq!(g.s.ended_by, Some(End::TopOut));
    }

    #[test]
    fn checks_inputs() {
        assert_eq!(check_inputs(&[(5, 0), (4, 1)], false), Err(ReplayError::Unsorted));
        assert_eq!(check_inputs(&[(5, 10)], false), Err(ReplayError::BadInput));
        assert_eq!(check_inputs(&[(5, junk_code(2, 3))], false), Err(ReplayError::BadInput));
        assert_eq!(check_inputs(&[(5, junk_code(2, 3))], true), Ok(()));
        let many: Vec<(u32, u32)> = (0..17).map(|_| (3, 4)).collect();
        assert_eq!(check_inputs(&many, false), Err(ReplayError::TooManyInTick));
        assert_eq!(replay(1, &[(9_999_999, 0)], None, false), Err(ReplayError::AfterEnd));
        let s = replay(1, &[], Some(300), false).unwrap();
        assert_eq!(s.ended_by, Some(End::Quit));
        assert_eq!(s.ticks, 300);
    }

    // -----------------------------------------------------------------------
    // Bots for tests and vectors
    // -----------------------------------------------------------------------

    /// How good a board is for the next pieces (higher = better).
    fn rate(g: &Game) -> i64 {
        if g.over.is_some() {
            return i64::MIN / 2;
        }
        let r = rules();
        let mut heights = vec![0i64; r.width as usize];
        let mut holes = 0i64;
        for x in 0..r.width {
            let mut top = None;
            for y in 0..r.rows() {
                if g.filled(x, y) {
                    if top.is_none() {
                        top = Some(y);
                    }
                } else if top.is_some() {
                    holes += 1;
                }
            }
            heights[x as usize] = top.map_or(0, |t| i64::from(r.rows() - t));
        }
        let total: i64 = heights.iter().sum();
        let bump: i64 = heights.windows(2).map(|w| (w[0] - w[1]).abs()).sum();
        let max = *heights.iter().max().unwrap();
        -51 * total - 36 * 10 * holes - 18 * bump - 40 * (max - 12).max(0) * 10 + g.s.score / 20
    }

    /// The events that turn the falling piece `turns` times and move it `dx`.
    pub fn place_events(turns: usize, dx: i32) -> Vec<u32> {
        let mut ev = Vec::new();
        match turns {
            1 => ev.push(code::TURN_CW),
            2 => ev.extend([code::TURN_CW, code::TURN_CW]),
            3 => ev.push(code::TURN_CCW),
            _ => {}
        }
        let (down, up) = if dx < 0 { (code::LEFT_DOWN, code::LEFT_UP) } else { (code::RIGHT_DOWN, code::RIGHT_UP) };
        for _ in 0..dx.abs() {
            ev.push(down);
            ev.push(up);
        }
        ev
    }

    /// The best (events) for the falling piece, hard-dropped, by `rate`;
    /// with `hold` it also tries holding first.
    pub fn best_events(g: &Game, hold: bool) -> Vec<u32> {
        let mut best: Option<(i64, Vec<u32>)> = None;
        let mut consider = |prefix: &[u32], g0: &Game| {
            for turns in 0..4 {
                for dx in -7..=7 {
                    let mut ev = prefix.to_vec();
                    ev.extend(place_events(turns, dx));
                    ev.push(code::HARD_DROP);
                    if ev.len() > rules().max_per_tick {
                        continue;
                    }
                    let mut c = g0.clone();
                    c.step(&ev);
                    // Count only placements that really moved as asked.
                    let v = rate(&c);
                    if best.as_ref().is_none_or(|(b, _)| v > *b) {
                        best = Some((v, ev));
                    }
                }
            }
        };
        consider(&[], g);
        if hold && !g.hold_used {
            consider(&[code::HOLD], g);
        }
        best.map(|(_, e)| e).unwrap_or_else(|| vec![code::HARD_DROP])
    }

    /// Play with `pick` choosing the events whenever a new piece is falling.
    pub fn bot_run(seed: u32, max_ticks: u32, hold: bool) -> (Vec<(u32, u32)>, Game) {
        let mut g = Game::new(seed);
        let mut inputs = Vec::new();
        let mut handled = u32::MAX;
        while g.over.is_none() && g.tick < max_ticks {
            let mut ev = Vec::new();
            if g.active.is_some() && handled != g.s.pieces {
                handled = g.s.pieces;
                ev = best_events(&g, hold);
            }
            for &c in &ev {
                inputs.push((g.tick, c));
            }
            g.step(&ev);
            if ev.contains(&code::HOLD) && g.active.is_some() {
                // The held piece was swapped in; it was placed by the same events.
            }
        }
        (inputs, g)
    }

    /// Random presses mixed with good placements: covers holds, auto-repeat,
    /// soft drop, turns and kicks, and still clears lines and makes chains.
    /// With `junk`, junk rows arrive now and then (versus).
    pub fn random_run(seed: u32, max_ticks: u32, junk: bool) -> (Vec<(u32, u32)>, Game) {
        let mut g = Game::new(seed);
        let mut rng = Rng::new(seed ^ 0x5eed);
        let mut inputs = Vec::new();
        let mut handled = u32::MAX;
        let mut smart = false;
        while g.over.is_none() && g.tick < max_ticks {
            let mut ev = Vec::new();
            if g.active.is_some() && handled != g.s.pieces {
                handled = g.s.pieces;
                smart = rng.below(100) < 70;
                if smart {
                    ev = best_events(&g, false);
                }
            }
            if !smart && rng.below(100) < 30 {
                ev.push(rng.below(code::LAST_PLAYER + 1));
                if rng.below(4) == 0 {
                    ev.push(rng.below(code::LAST_PLAYER + 1));
                }
            }
            if junk && rng.below(240) == 0 {
                ev.push(junk_code(1 + rng.below(4), rng.below(rules().width as u32)));
            }
            for &c in &ev {
                inputs.push((g.tick, c));
            }
            g.step(&ev);
        }
        (inputs, g)
    }

    #[test]
    fn random_play_keeps_the_board_whole() {
        let r = rules();
        for seed in 1..=6u32 {
            let (inputs, g) = random_run(seed, 60 * 60, seed % 2 == 0);
            // Every cell has a group and a kind together.
            for i in 0..g.kinds.len() {
                assert_eq!(g.kinds[i] == 0, g.groups[i] == 0);
            }
            // No full row is ever left on the board.
            for y in 0..r.rows() {
                assert!(!(0..r.width).all(|x| g.filled(x, y)));
            }
            // The replay gives the same game.
            let stop = (g.over.is_none()).then_some(g.tick);
            let again = replay_game(seed, &inputs, stop, seed % 2 == 0).unwrap();
            assert_eq!(again.board_text(), g.board_text());
            let mut s = g.s.clone();
            if stop.is_some() {
                s.ended_by = Some(End::Quit);
            }
            assert_eq!(again.s, s);
        }
    }

    #[test]
    fn a_simple_bot_clears_lines_and_climbs_levels() {
        let (inputs, g) = bot_run(7, 60 * 60 * 2, false);
        assert!(g.s.lines >= 40, "{:?}", g.s);
        assert!(g.s.level >= 5);
        let stop = (g.over.is_none()).then_some(g.tick);
        let s = replay(7, &inputs, stop, false).unwrap();
        assert_eq!(s.lines, g.s.lines);
        assert_eq!(s.score, g.s.score);
    }

    #[test]
    fn replays_the_shared_vectors() {
        let v: serde_json::Value = serde_json::from_str(include_str!("../../../shared/block_drop_vectors.json")).unwrap();
        let runs = v["runs"].as_array().unwrap();
        assert!(runs.len() >= 7);
        for run in runs {
            let seed = run["seed"].as_u64().unwrap() as u32;
            let junk = run["junk"].as_bool().unwrap();
            let stop = run["stop_at"].as_u64().map(|t| t as u32);
            let inputs: Vec<(u32, u32)> =
                run["inputs"].as_array().unwrap().iter().map(|p| (p[0].as_u64().unwrap() as u32, p[1].as_u64().unwrap() as u32)).collect();
            let g = replay_game(seed, &inputs, stop, junk).unwrap();
            let want: Summary = serde_json::from_value(run["summary"].clone()).unwrap();
            assert_eq!(g.s, want, "seed {seed}");
            assert_eq!(g.board_text(), run["board"].as_str().unwrap(), "seed {seed}");
        }
    }

    /// `cargo test --release block_drop_print_vectors -- --ignored --nocapture`
    /// prints `shared/block_drop_vectors.json` (one line starting with '{').
    #[test]
    #[ignore]
    fn block_drop_print_vectors() {
        let mut out = Vec::new();
        let mut push = |seed: u32, inputs: Vec<(u32, u32)>, g: Game, junk: bool| {
            let stop = (g.over.is_none()).then_some(g.tick);
            let again = replay_game(seed, &inputs, stop, junk).unwrap();
            assert_eq!(again.board_text(), g.board_text());
            out.push(serde_json::json!({
                "seed": seed,
                "junk": junk,
                "stop_at": stop,
                "inputs": inputs.iter().map(|&(t, c)| [t, c]).collect::<Vec<_>>(),
                "summary": again.s,
                "board": again.board_text(),
            }));
        };
        // A long bot run: high levels, 5-cell pieces, chains.
        let (i, g) = bot_run(11, 60 * 60 * 2, true);
        eprintln!("bot 11: {:?}", g.s);
        push(11, i, g, false);
        let (i, g) = bot_run(12, 60 * 40, false);
        eprintln!("bot 12: {:?}", g.s);
        push(12, i, g, false);
        for seed in [21u32, 22, 23] {
            let (i, g) = random_run(seed, 60 * 60 * 2, false);
            eprintln!("random {seed}: {:?}", g.s);
            push(seed, i, g, false);
        }
        for seed in [31u32, 32] {
            let (i, g) = random_run(seed, 60 * 60 * 2, true);
            eprintln!("junk {seed}: {:?}", g.s);
            push(seed, i, g, true);
        }
        // A snapshot mid-game, then the rest of the inputs: the frontend
        // must pick the game up from the snapshot and end the same way.
        let (inputs, g) = random_run(41, 60 * 60 * 2, true);
        let cut = inputs.len() / 2;
        let at = inputs[cut].0;
        let mut mid = Game::new(41);
        let mut i = 0;
        let mut ev = Vec::new();
        while mid.tick < at {
            ev.clear();
            while i < inputs.len() && inputs[i].0 == mid.tick {
                ev.push(inputs[i].1);
                i += 1;
            }
            mid.step(&ev);
        }
        let snapshot = serde_json::to_value(&mid).unwrap();
        let back: Game = serde_json::from_value(snapshot.clone()).unwrap();
        let mut end = back.clone();
        let rest: Vec<(u32, u32)> = inputs[i..].to_vec();
        let mut j = 0;
        while end.over.is_none() && end.tick < g.tick {
            ev.clear();
            while j < rest.len() && rest[j].0 == end.tick {
                ev.push(rest[j].1);
                j += 1;
            }
            end.step(&ev);
        }
        assert_eq!(end.board_text(), g.board_text());
        let snap = serde_json::json!({
            "snapshot": snapshot,
            "inputs": rest.iter().map(|&(t, c)| [t, c]).collect::<Vec<_>>(),
            "until": g.tick,
            "summary": g.s,
            "board": g.board_text(),
        });
        println!("{}", serde_json::json!({ "runs": out, "snapshot": snap }));
    }
}
