//! Zero-Bot, the chess AI: negamax with alpha-beta pruning, a capture-only
//! quiescence search, and material + piece-square evaluation. Levels differ
//! in depth and in how often it plays a deliberately weaker move.

use cozy_chess::{Board, Color, Move, Piece};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Easy,
    Medium,
    Hard,
    Master,
}

impl Level {
    pub const ALL: [Level; 4] = [Level::Easy, Level::Medium, Level::Hard, Level::Master];

    pub fn parse(s: &str) -> Option<Level> {
        Level::ALL.into_iter().find(|l| l.as_str() == s)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Level::Easy => "easy",
            Level::Medium => "medium",
            Level::Hard => "hard",
            Level::Master => "master",
        }
    }

    /// 1 (Easy) … 4 (Master): scales rewards like the other AI games.
    pub fn mult(self) -> i64 {
        match self {
            Level::Easy => 1,
            Level::Medium => 2,
            Level::Hard => 3,
            Level::Master => 4,
        }
    }

    /// (search depth, chance in % to pick a random reasonable move, eval noise).
    fn style(self) -> (u8, u32, i32) {
        match self {
            Level::Easy => (1, 35, 120),
            // Slips a quarter of the time: a careful novice can beat it.
            Level::Medium => (2, 25, 80),
            Level::Hard => (3, 0, 0),
            Level::Master => (5, 0, 0),
        }
    }
}

const MATE: i32 = 100_000;
const VALUE: [i32; 6] = [100, 320, 330, 500, 900, 0]; // P N B R Q K

// Piece-square tables, from White's side, rank 8 first (index = a8..h8, …, a1..h1).
#[rustfmt::skip]
const PST: [[i32; 64]; 6] = [
    // Pawn
    [  0,  0,  0,  0,  0,  0,  0,  0,
      50, 50, 50, 50, 50, 50, 50, 50,
      10, 10, 20, 30, 30, 20, 10, 10,
       5,  5, 10, 25, 25, 10,  5,  5,
       0,  0,  0, 20, 20,  0,  0,  0,
       5, -5,-10,  0,  0,-10, -5,  5,
       5, 10, 10,-20,-20, 10, 10,  5,
       0,  0,  0,  0,  0,  0,  0,  0],
    // Knight
    [-50,-40,-30,-30,-30,-30,-40,-50,
     -40,-20,  0,  0,  0,  0,-20,-40,
     -30,  0, 10, 15, 15, 10,  0,-30,
     -30,  5, 15, 20, 20, 15,  5,-30,
     -30,  0, 15, 20, 20, 15,  0,-30,
     -30,  5, 10, 15, 15, 10,  5,-30,
     -40,-20,  0,  5,  5,  0,-20,-40,
     -50,-40,-30,-30,-30,-30,-40,-50],
    // Bishop
    [-20,-10,-10,-10,-10,-10,-10,-20,
     -10,  0,  0,  0,  0,  0,  0,-10,
     -10,  0,  5, 10, 10,  5,  0,-10,
     -10,  5,  5, 10, 10,  5,  5,-10,
     -10,  0, 10, 10, 10, 10,  0,-10,
     -10, 10, 10, 10, 10, 10, 10,-10,
     -10,  5,  0,  0,  0,  0,  5,-10,
     -20,-10,-10,-10,-10,-10,-10,-20],
    // Rook
    [  0,  0,  0,  0,  0,  0,  0,  0,
       5, 10, 10, 10, 10, 10, 10,  5,
      -5,  0,  0,  0,  0,  0,  0, -5,
      -5,  0,  0,  0,  0,  0,  0, -5,
      -5,  0,  0,  0,  0,  0,  0, -5,
      -5,  0,  0,  0,  0,  0,  0, -5,
      -5,  0,  0,  0,  0,  0,  0, -5,
       0,  0,  0,  5,  5,  0,  0,  0],
    // Queen
    [-20,-10,-10, -5, -5,-10,-10,-20,
     -10,  0,  0,  0,  0,  0,  0,-10,
     -10,  0,  5,  5,  5,  5,  0,-10,
      -5,  0,  5,  5,  5,  5,  0, -5,
       0,  0,  5,  5,  5,  5,  0, -5,
     -10,  5,  5,  5,  5,  5,  0,-10,
     -10,  0,  5,  0,  0,  0,  0,-10,
     -20,-10,-10, -5, -5,-10,-10,-20],
    // King (middlegame: stay safe behind pawns)
    [-30,-40,-40,-50,-50,-40,-40,-30,
     -30,-40,-40,-50,-50,-40,-40,-30,
     -30,-40,-40,-50,-50,-40,-40,-30,
     -30,-40,-40,-50,-50,-40,-40,-30,
     -20,-30,-30,-40,-40,-30,-30,-20,
     -10,-20,-20,-20,-20,-20,-20,-10,
      20, 20,  0,  0,  0,  0, 20, 20,
      20, 30, 10,  0,  0, 10, 30, 20],
];

const PIECES: [Piece; 6] = [Piece::Pawn, Piece::Knight, Piece::Bishop, Piece::Rook, Piece::Queen, Piece::King];

fn piece_index(p: Piece) -> usize {
    PIECES.iter().position(|&x| x == p).unwrap_or(0)
}

/// Score from the side to move's point of view (centipawns).
pub fn evaluate(b: &Board) -> i32 {
    let mut score = 0;
    for (i, &p) in PIECES.iter().enumerate() {
        for sq in b.colored_pieces(Color::White, p) {
            score += VALUE[i] + PST[i][(sq as usize) ^ 56];
        }
        for sq in b.colored_pieces(Color::Black, p) {
            score -= VALUE[i] + PST[i][sq as usize];
        }
    }
    if b.side_to_move() == Color::White {
        score
    } else {
        -score
    }
}

fn legal_moves(b: &Board) -> Vec<Move> {
    let mut v = Vec::with_capacity(48);
    b.generate_moves(|pm| {
        v.extend(pm);
        false
    });
    v
}

/// Captures and promotions first, biggest victim by smallest attacker.
fn order(b: &Board, moves: &mut [Move]) {
    moves.sort_by_cached_key(|m| {
        let victim = b.piece_on(m.to).filter(|_| b.color_on(m.to) != Some(b.side_to_move()));
        let attacker = b.piece_on(m.from).map_or(0, |p| VALUE[piece_index(p)]);
        let mut k = 0;
        if let Some(v) = victim {
            k -= 10 * VALUE[piece_index(v)] - attacker;
        }
        if m.promotion.is_some() {
            k -= 8_000;
        }
        k
    });
}

struct Search {
    deadline: Instant,
    nodes: u64,
    out_of_time: bool,
}

impl Search {
    fn quiesce(&mut self, b: &Board, mut alpha: i32, beta: i32, ply: i32) -> i32 {
        self.nodes += 1;
        let stand = evaluate(b);
        if stand >= beta {
            return beta;
        }
        alpha = alpha.max(stand);
        if ply > 8 {
            return alpha;
        }
        let them = b.colors(!b.side_to_move());
        let mut caps: Vec<Move> = legal_moves(b).into_iter().filter(|m| them.has(m.to) || m.promotion.is_some()).collect();
        order(b, &mut caps);
        for m in caps {
            let mut c = b.clone();
            c.play_unchecked(m);
            let s = -self.quiesce(&c, -beta, -alpha, ply + 1);
            if s >= beta {
                return beta;
            }
            alpha = alpha.max(s);
        }
        alpha
    }

    fn negamax(&mut self, b: &Board, depth: u8, mut alpha: i32, beta: i32, ply: i32) -> i32 {
        self.nodes += 1;
        if self.nodes & 1023 == 0 && Instant::now() >= self.deadline {
            self.out_of_time = true;
        }
        if self.out_of_time {
            return 0;
        }
        let mut moves = legal_moves(b);
        if moves.is_empty() {
            return if b.checkers().is_empty() { 0 } else { -MATE + ply };
        }
        if b.halfmove_clock() >= 100 {
            return 0;
        }
        if depth == 0 {
            return self.quiesce(b, alpha, beta, ply);
        }
        order(b, &mut moves);
        for m in moves {
            let mut c = b.clone();
            c.play_unchecked(m);
            let s = -self.negamax(&c, depth - 1, -beta, -alpha, ply + 1);
            if s >= beta {
                return beta;
            }
            alpha = alpha.max(s);
        }
        alpha
    }
}

/// Every move with its score at `depth` (best first). With `exact`, every
/// move gets its true score (needed to pick a "reasonable" random move);
/// otherwise moves only need to prove they aren't better than the best.
fn scored_moves(b: &Board, depth: u8, deadline: Instant, exact: bool) -> Option<Vec<(Move, i32)>> {
    let mut search = Search { deadline, nodes: 0, out_of_time: false };
    let mut moves = legal_moves(b);
    order(b, &mut moves);
    let mut out = Vec::with_capacity(moves.len());
    let mut alpha = -MATE - 1;
    for m in moves {
        let mut c = b.clone();
        c.play_unchecked(m);
        let beta = if exact { MATE + 1 } else { -alpha + 1 };
        let s = -search.negamax(&c, depth.saturating_sub(1), -MATE - 1, beta, 1);
        if search.out_of_time {
            return None;
        }
        alpha = alpha.max(s);
        out.push((m, s));
    }
    out.sort_by_key(|&(_, s)| -s);
    Some(out)
}

/// Zero-Bot's move for the position, within `budget` (deeper levels use
/// iterative deepening and keep the best fully searched depth).
pub fn best_move(b: &Board, level: Level, budget: Duration, rng: &mut impl Rng) -> Option<Move> {
    pick(b, level.style(), budget, rng)
}

/// `best_move` with a level's (depth, blunder %, noise) given directly.
fn pick(b: &Board, (depth, blunder, noise): (u8, u32, i32), budget: Duration, rng: &mut impl Rng) -> Option<Move> {
    let deadline = Instant::now() + budget;
    let mut best: Option<Vec<(Move, i32)>> = None;
    let exact = blunder > 0 || noise > 0;
    for d in 1..=depth {
        match scored_moves(b, d, deadline, exact) {
            Some(s) => best = Some(s),
            None => break,
        }
    }
    let scored = best.or_else(|| scored_moves(b, 1, Instant::now() + Duration::from_secs(5), exact))?;
    if scored.is_empty() {
        return None;
    }
    // Never miss a mate in one, even on Easy.
    if scored[0].1 >= MATE - 2 {
        return Some(scored[0].0);
    }
    // Weaker levels sometimes play a random move that isn't a disaster.
    if blunder > 0 && rng.gen_range(0..100) < blunder {
        let floor = scored[0].1 - 350;
        let ok: Vec<&(Move, i32)> = scored.iter().filter(|(_, s)| *s >= floor).collect();
        return Some(ok[rng.gen_range(0..ok.len())].0);
    }
    if noise > 0 {
        return scored
            .iter()
            .map(|&(m, s)| (m, s + rng.gen_range(-noise..=noise)))
            .max_by_key(|&(_, s)| s)
            .map(|(m, _)| m);
    }
    Some(scored[0].0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chess::Game;
    use cozy_chess::util::display_uci_move;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    fn uci(b: &Board, m: Move) -> String {
        display_uci_move(b, m).to_string()
    }

    #[test]
    fn start_position_is_even() {
        assert_eq!(evaluate(&Board::default()), 0);
    }

    #[test]
    fn every_level_finds_mate_in_one() {
        // Back-rank mate: Ra8#.
        let b = Board::from_fen("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", false).unwrap();
        let mut r = ChaCha8Rng::seed_from_u64(1);
        for l in Level::ALL {
            let m = best_move(&b, l, Duration::from_secs(5), &mut r).unwrap();
            assert_eq!(uci(&b, m), "a1a8", "{l:?}");
        }
    }

    #[test]
    fn hard_takes_a_free_queen() {
        let b = Board::from_fen("4k3/8/8/3q4/8/8/8/3QK3 w - - 0 1", false).unwrap();
        let m = best_move(&b, Level::Hard, Duration::from_secs(5), &mut ChaCha8Rng::seed_from_u64(2)).unwrap();
        assert_eq!(uci(&b, m), "d1d5");
    }

    #[test]
    fn master_moves_quickly_from_the_start() {
        let t = Instant::now();
        let m = best_move(&Board::default(), Level::Master, Duration::from_millis(1500), &mut ChaCha8Rng::seed_from_u64(3));
        assert!(m.is_some());
        assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
    }

    #[test]
    fn easy_is_weaker_than_hard() {
        // Over many games from move 1, Easy should not beat Hard.
        let mut r = ChaCha8Rng::seed_from_u64(9);
        let mut hard_points = 0;
        for game in 0..4 {
            let mut g = Game::new();
            let hard_is_white = game % 2 == 0;
            for _ in 0..120 {
                if g.outcome().is_over() {
                    break;
                }
                let white = g.to_move() == crate::chess::Side::White;
                let level = if white == hard_is_white { Level::Hard } else { Level::Easy };
                let m = best_move(g.board(), level, Duration::from_millis(400), &mut r).unwrap();
                g.play_move(m);
            }
            match g.outcome() {
                crate::chess::Outcome::Checkmate(side) => {
                    if (side == crate::chess::Side::White) == hard_is_white {
                        hard_points += 2;
                    }
                }
                _ => hard_points += 1,
            }
        }
        assert!(hard_points >= 5, "Hard scored {hard_points}/8 against Easy");
    }

    /// Material only, from the side to move's view.
    fn material(b: &Board) -> i32 {
        let mut s = 0;
        for (i, &p) in PIECES.iter().enumerate().take(5) {
            s += VALUE[i] * (b.colored_pieces(Color::White, p).len() as i32 - b.colored_pieces(Color::Black, p).len() as i32);
        }
        if b.side_to_move() == Color::White { s } else { -s }
    }

    fn value_on(b: &Board, sq: cozy_chess::Square) -> i32 {
        b.piece_on(sq).map_or(0, |p| VALUE[piece_index(p)])
    }

    /// Beginner models. 0 grabber: the biggest capture that isn't a losing
    /// trade, else random. 1 novice: best material after the opponent's best
    /// capture reply (never hangs a piece on purpose), ties random.
    fn beginner(b: &Board, kind: u8, rng: &mut impl Rng) -> Move {
        let moves = legal_moves(b);
        for &m in &moves {
            let mut t = b.clone();
            t.play(m);
            if t.status() == cozy_chess::GameStatus::Won {
                return m;
            }
        }
        if kind == 0 {
            let caps: Vec<(Move, i32)> = moves
                .iter()
                .filter(|m| b.color_on(m.to) == Some(!b.side_to_move()))
                .map(|&m| (m, value_on(b, m.to)))
                .filter(|&(m, v)| v >= value_on(b, m.from))
                .collect();
            if let Some(&(m, _)) = caps.iter().max_by_key(|c| c.1) {
                return m;
            }
            return moves[rng.gen_range(0..moves.len())];
        }
        let mut best = (i32::MIN, Vec::new());
        for &m in &moves {
            let mut t = b.clone();
            t.play(m);
            // Opponent's best immediate capture (material only).
            let mut worst = -material(&t);
            for r in legal_moves(&t) {
                if t.color_on(r.to) == Some(!t.side_to_move()) {
                    let mut u = t.clone();
                    u.play(r);
                    worst = worst.min(material(&u));
                }
            }
            if worst > best.0 {
                best = (worst, vec![m]);
            } else if worst == best.0 {
                best.1.push(m);
            }
        }
        best.1[rng.gen_range(0..best.1.len())]
    }

    /// `cargo test --release chess_print_vs_beginners -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn chess_print_vs_beginners() {
        let mut rng = ChaCha8Rng::seed_from_u64(3);
        for level in Level::ALL {
            for (name, kind) in [("grabber", 0u8), ("novice", 1u8)] {
                let games = if level == Level::Master { 10 } else { 40 };
                let (mut w, mut d, mut l, mut ahead) = (0, 0, 0, 0);
                for g in 0..games {
                    let mut b = Board::default();
                    let human = if g % 2 == 0 { Color::White } else { Color::Black };
                    let mut plies = 0;
                    while b.status() == cozy_chess::GameStatus::Ongoing && plies < 160 {
                        let m = if b.side_to_move() == human {
                            beginner(&b, kind, &mut rng)
                        } else {
                            best_move(&b, level, Duration::from_millis(400), &mut rng).unwrap()
                        };
                        b.play(m);
                        plies += 1;
                    }
                    match b.status() {
                        cozy_chess::GameStatus::Won => {
                            // The side to move is mated.
                            if b.side_to_move() == human { l += 1 } else { w += 1 }
                        }
                        cozy_chess::GameStatus::Drawn => d += 1,
                        cozy_chess::GameStatus::Ongoing => {
                            let m = material(&b) * if b.side_to_move() == human { 1 } else { -1 };
                            if m > 0 { ahead += 1 }
                            d += 1;
                        }
                    }
                }
                eprintln!("CHESS {level:?} vs {name}: beginner mates {w}, draws/unfinished {d} (ahead on material in {ahead}), mated {l}");
            }
        }
    }

    #[test]
    fn medium_beats_easy_most_of_the_time() {
        let mut rng = ChaCha8Rng::seed_from_u64(8);
        let (mut medium, mut easy) = (0, 0);
        for g in 0..16 {
            let mut b = Board::default();
            let medium_side = if g % 2 == 0 { Color::White } else { Color::Black };
            for _ in 0..160 {
                if b.status() != cozy_chess::GameStatus::Ongoing {
                    break;
                }
                let level = if b.side_to_move() == medium_side { Level::Medium } else { Level::Easy };
                let m = best_move(&b, level, Duration::from_millis(200), &mut rng).unwrap();
                b.play(m);
            }
            // Mated side loses; otherwise whoever is ahead on material.
            let medium_ahead = match b.status() {
                cozy_chess::GameStatus::Won => Some(b.side_to_move() != medium_side),
                cozy_chess::GameStatus::Drawn => None,
                cozy_chess::GameStatus::Ongoing => {
                    let m = material(&b) * if b.side_to_move() == medium_side { 1 } else { -1 };
                    (m != 0).then_some(m > 0)
                }
            };
            match medium_ahead {
                Some(true) => medium += 1,
                Some(false) => easy += 1,
                None => {}
            }
        }
        assert!(medium >= easy * 2, "medium {medium} easy {easy}");
    }
}
