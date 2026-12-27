//! Zero-Bot for Memory Match. It plays only from what a player could see:
//! cards turned face up, which spots a power touched, and its own Peek and
//! X-Ray looks. It never reads the face-down cards.
//!
//! Levels differ in memory: how likely it is to remember a card it saw, and
//! how many cards it can keep in mind (the oldest go first).
//! - Easy: remembers 35% of cards, keeps 4; random powers now and then.
//! - Medium: 60%, keeps 8; random powers more often.
//! - Hard: 85%, keeps 14; follows Swaps and Rotates; powers at good moments.
//! - Master: remembers everything; Hard's powers, timed a little better.
//!
//! Fog on its turn halves what it takes in; Mirror makes it misplace cards.

use rand::seq::SliceRandom;
use rand::Rng;
use serde::{Deserialize, Serialize};

use super::rules::{Action, Game, Power, Target};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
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

    /// 1 (Easy) … 4 (Master): scales rewards like the other bot games.
    pub fn mult(self) -> i64 {
        match self {
            Level::Easy => 1,
            Level::Medium => 2,
            Level::Hard => 3,
            Level::Master => 4,
        }
    }

    /// (% chance to remember a card it sees, cards it can keep in mind).
    fn memory(self) -> (u32, usize) {
        match self {
            Level::Easy => (35, 4),
            Level::Medium => (60, 8),
            Level::Hard => (85, 14),
            Level::Master => (100, usize::MAX),
        }
    }

    /// Follows cards a Swap or Rotate moved (instead of forgetting them).
    fn tracks_moves(self) -> bool {
        matches!(self, Level::Hard | Level::Master)
    }

    /// % chance per turn to fire a random power (Easy/Medium); Hard and
    /// Master pick their moments instead.
    fn random_power_pct(self) -> Option<u32> {
        match self {
            Level::Easy => Some(20),
            Level::Medium => Some(35),
            _ => None,
        }
    }
}

/// What Zero-Bot remembers: (position, symbol), oldest first.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Memory {
    pub known: Vec<(usize, u8)>,
    /// Actions already taken in (so `observe` is safe to call again).
    pub seen_moves: usize,
}

impl Memory {
    fn symbol_at(&self, pos: usize) -> Option<u8> {
        self.known.iter().find(|k| k.0 == pos).map(|k| k.1)
    }

    fn forget(&mut self, pos: usize) {
        self.known.retain(|k| k.0 != pos);
    }

    fn see(&mut self, level: Level, pos: usize, sym: u8, pct: u32, rng: &mut impl Rng) {
        self.forget(pos);
        if rng.gen_range(0..100) < pct {
            self.known.push((pos, sym));
            let (_, cap) = level.memory();
            while self.known.len() > cap {
                self.known.remove(0);
            }
        }
    }

    /// Take in every action since the last call, as player `me` saw it.
    /// Call it after each move (anyone's): only the latest action's details
    /// are visible, as on a player's screen.
    pub fn observe(&mut self, g: &Game, me: usize, level: Level, rng: &mut impl Rng) {
        if g.moves.len() == self.seen_moves {
            return;
        }
        self.seen_moves = g.moves.len();
        let Some(last) = g.last() else { return };
        let (base, _) = level.memory();
        // Fog on my turn: cards show only for a moment.
        let pct = if last.player == me && g.effects_of(me).fog { base / 2 } else { base };
        match last.kind {
            "flip" | "miss" => {
                for &(pos, sym) in &last.cards {
                    self.see(level, pos, sym, pct, rng);
                }
            }
            "match" => {
                for &(pos, _) in &last.cards {
                    self.forget(pos);
                }
            }
            "power" => match last.power {
                Some("swap") if level.tracks_moves() && last.spots.len() == 2 => {
                    let (a, b) = (last.spots[0], last.spots[1]);
                    let (sa, sb) = (self.symbol_at(a), self.symbol_at(b));
                    self.forget(a);
                    self.forget(b);
                    if let Some(s) = sa {
                        self.known.push((b, s));
                    }
                    if let Some(s) = sb {
                        self.known.push((a, s));
                    }
                }
                Some("rotate") if level.tracks_moves() && last.spots.len() == 4 => {
                    // Clockwise: spot k moves to spot k+1.
                    let old: Vec<Option<u8>> = last.spots.iter().map(|&p| self.symbol_at(p)).collect();
                    for &p in &last.spots {
                        self.forget(p);
                    }
                    for k in 0..4 {
                        if let Some(s) = old[k] {
                            self.known.push((last.spots[(k + 1) % 4], s));
                        }
                    }
                }
                Some("peek") | Some("xray") => {
                    if let Some(r) = g.reveal_for(me) {
                        for &(pos, sym) in r {
                            self.see(level, pos, sym, base, rng);
                        }
                    }
                }
                Some("swap") | Some("rotate") | Some("shuffle") | Some("scatter") => {
                    for &p in &last.spots {
                        self.forget(p);
                    }
                }
                _ => {}
            },
            _ => {}
        }
        // Taken cards can't be remembered.
        self.known.retain(|&(p, _)| !g.is_taken(p));
    }
}

/// Zero-Bot's next move as player `me` (call only on its turn).
pub fn choose(g: &Game, me: usize, mem: &Memory, level: Level, rng: &mut impl Rng) -> Action {
    if g.can_power() {
        if let Some(a) = pick_power(g, me, mem, level, rng) {
            return a;
        }
    }
    let locked = g.locked_for(me);
    let down: Vec<usize> = g.face_down().into_iter().filter(|i| !locked.contains(i)).collect();
    let mirrored = g.effects_of(me).mirror;
    // Mirror: misplaces what it remembers now and then.
    let trust = |rng: &mut dyn rand::RngCore| !mirrored || rng.gen_range(0..100) < 50;
    let known: Vec<(usize, u8)> = mem.known.iter().copied().filter(|k| down.contains(&k.0)).collect();
    let unknown: Vec<usize> = down.iter().copied().filter(|i| mem.symbol_at(*i).is_none()).collect();
    let fallback = |rng: &mut dyn rand::RngCore| -> Action {
        let pool = if unknown.is_empty() { &down } else { &unknown };
        Action::Flip(*pool.choose(rng).expect("a card to flip"))
    };

    if let Some((_, sym)) = g.up_card() {
        // Second card: the match if remembered, else something new.
        if let Some(&(p, _)) = known.iter().find(|k| k.1 == sym) {
            if trust(rng) {
                return Action::Flip(p);
            }
        }
        return fallback(rng);
    }
    // First card: a remembered pair, else something new.
    for (i, a) in known.iter().enumerate() {
        if known[i + 1..].iter().any(|b| b.1 == a.1) && trust(rng) {
            return Action::Flip(a.0);
        }
    }
    fallback(rng)
}

fn has_known_pair(g: &Game, me: usize, mem: &Memory) -> bool {
    let locked = g.locked_for(me);
    let k: Vec<&(usize, u8)> = mem.known.iter().filter(|k| !g.is_taken(k.0) && !locked.contains(&k.0)).collect();
    k.iter().enumerate().any(|(i, a)| k[i + 1..].iter().any(|b| b.1 == a.1))
}

/// A power with valid targets, or None to just flip.
fn pick_power(g: &Game, me: usize, mem: &Memory, level: Level, rng: &mut impl Rng) -> Option<Action> {
    let unused = g.unused(me);
    if unused.is_empty() {
        return None;
    }
    let down = g.face_down();
    let unknown: Vec<usize> = down.iter().copied().filter(|i| mem.symbol_at(*i).is_none()).collect();
    let cols = g.setup.size.cols();
    let rows = g.setup.size.rows();
    let them = 1 - me;
    let p = if let Some(pct) = level.random_power_pct() {
        if rng.gen_range(0..100) >= pct {
            return None;
        }
        *unused.choose(rng)?
    } else {
        // Hard / Master: a good moment for one of its powers?
        let knows_pair = has_known_pair(g, me, mem);
        let rival_saw = g.last().is_some_and(|l| l.player == them && l.kind == "miss");
        let good = |p: Power| -> bool {
            match p {
                Power::Peek | Power::XRay | Power::SecondChance => !knows_pair && unknown.len() >= 4,
                Power::Lock | Power::Swap | Power::Rotate => rival_saw,
                Power::Shuffle => rival_saw && down.len() >= 8,
                Power::Scatter => g.pairs[them] > g.pairs[me],
                Power::Fog | Power::Mirror => down.len() <= cols * rows / 2,
            }
        };
        let mut options: Vec<Power> = unused.into_iter().filter(|&p| good(p)).collect();
        if level == Level::Hard && rng.gen_range(0..100) < 30 {
            options.clear(); // Hard sometimes saves its powers for later.
        }
        *options.choose(rng)?
    };
    let last_miss: Vec<usize> = g
        .last()
        .filter(|l| l.kind == "miss")
        .map(|l| l.cards.iter().map(|c| c.0).filter(|i| down.contains(i)).collect())
        .unwrap_or_default();
    let targets: Vec<usize> = match p.target() {
        Target::None => vec![],
        Target::Two => {
            let pool = match p {
                // Lock and Swap: the cards the rival just saw, if still there.
                Power::Lock | Power::Swap if last_miss.len() == 2 => last_miss.clone(),
                // Peek: two cards it doesn't know.
                _ => {
                    let src = if unknown.len() >= 2 { &unknown } else { &down };
                    src.choose_multiple(rng, 2).copied().collect()
                }
            };
            if pool.len() < 2 {
                return None;
            }
            pool
        }
        Target::Block => {
            let tops: Vec<usize> = (0..(rows - 1) * cols)
                .filter(|&i| i % cols < cols - 1)
                .filter(|&i| [i, i + 1, i + cols, i + cols + 1].iter().filter(|j| down.contains(j)).count() >= 2)
                .collect();
            // Rotate where the rival just looked, else anywhere.
            let best = tops.iter().copied().max_by_key(|&i| [i, i + 1, i + cols, i + cols + 1].iter().filter(|j| last_miss.contains(j)).count());
            vec![if last_miss.is_empty() { *tops.choose(rng)? } else { best? }]
        }
        Target::Row => {
            // The row with the most cards it doesn't know.
            let row = (0..rows).max_by_key(|&r| unknown.iter().filter(|&&i| i / cols == r).count())?;
            if !(0..cols).any(|c| down.contains(&(row * cols + c))) {
                return None;
            }
            vec![row]
        }
    };
    Some(Action::Power(p, targets))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::rules::{Mode, Setup, Size};
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    /// A bot game between two levels; returns pairs [p0, p1] and powers used.
    fn play(levels: [Level; 2], mode: Mode, size: Size, seed: u64) -> ([u32; 2], [u32; 2]) {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let kits = if mode == Mode::Chaos {
            let mut all = Power::ALL.to_vec();
            all.shuffle(&mut rng);
            [all[..3].to_vec(), all[3..6].to_vec()]
        } else {
            [vec![], vec![]]
        };
        let mut g = Game::new(Setup { size, mode, seed: seed as u32, kits }).unwrap();
        let mut mem = [Memory::default(), Memory::default()];
        let mut guard = 0;
        while !g.is_over() {
            let me = g.turn;
            for p in 0..2 {
                mem[p].observe(&g, p, levels[p], &mut rng);
            }
            let a = choose(&g, me, &mem[me], levels[me], &mut rng);
            if g.play(a.clone()).is_err() {
                // A power that doesn't fit: flip instead (the API does too).
                let flip = *g.face_down().iter().find(|i| !g.locked_for(me).contains(i)).unwrap();
                g.play(Action::Flip(flip)).unwrap_or_else(|e| panic!("{a:?} then flip failed: {e}"));
            }
            guard += 1;
            assert!(guard < 2000, "game never ended");
        }
        (g.pairs, [g.stats[0].powers, g.stats[1].powers])
    }

    fn win_rate(a: Level, b: Level, mode: Mode, n: u64) -> f64 {
        let mut score = 0.0;
        for s in 0..n {
            // Alternate who moves first.
            let (pairs, flip) = if s % 2 == 0 { (play([a, b], mode, Size::Medium, s).0, false) } else { (play([b, a], mode, Size::Medium, s).0, true) };
            let (mine, theirs) = if flip { (pairs[1], pairs[0]) } else { (pairs[0], pairs[1]) };
            score += if mine > theirs { 1.0 } else if mine == theirs { 0.5 } else { 0.0 };
        }
        score / n as f64
    }

    #[test]
    fn every_level_finishes_legal_games_in_both_modes_and_sizes() {
        for l in Level::ALL {
            for mode in [Mode::Classic, Mode::Chaos] {
                for size in [Size::Small, Size::Medium, Size::Large] {
                    play([l, l], mode, size, 3);
                }
            }
        }
    }

    #[test]
    fn better_memory_wins_more() {
        let medium = win_rate(Level::Medium, Level::Easy, Mode::Classic, 120);
        let hard = win_rate(Level::Hard, Level::Medium, Mode::Classic, 120);
        let master = win_rate(Level::Master, Level::Hard, Mode::Classic, 120);
        eprintln!("classic win rates: medium vs easy {medium:.2}, hard vs medium {hard:.2}, master vs hard {master:.2}");
        assert!(medium >= 0.7, "medium vs easy {medium}");
        assert!(hard >= 0.6, "hard vs medium {hard}");
        assert!(master >= 0.55, "master vs hard {master}");
    }

    #[test]
    fn chaos_bots_use_their_powers() {
        let mut used = 0;
        for s in 0..20 {
            let (_, p) = play([Level::Master, Level::Medium], Mode::Chaos, Size::Medium, s);
            used += p[0] + p[1];
        }
        assert!(used >= 40, "powers used {used} in 20 games");
    }

    #[test]
    fn it_takes_a_pair_it_remembers() {
        let mut g = Game::new(Setup { size: Size::Small, mode: Mode::Classic, seed: 5, kits: [vec![], vec![]] }).unwrap();
        // Find a pair the bot "saw": memory holds both cards.
        let syms: Vec<(usize, u8)> = (0..g.setup.size.cards()).map(|i| (i, symbol(&g, i))).collect();
        let (a, b) = syms.iter().flat_map(|x| syms.iter().map(move |y| (x, y))).find(|(x, y)| x.0 < y.0 && x.1 == y.1).map(|(x, y)| (x.0, y.0)).unwrap();
        let mem = Memory { known: vec![(a, syms[a].1), (b, syms[b].1)], seen_moves: 0 };
        let mut rng = ChaCha8Rng::seed_from_u64(1);
        let first = choose(&g, 0, &mem, Level::Master, &mut rng);
        assert!(first == Action::Flip(a) || first == Action::Flip(b));
        g.play(first.clone()).unwrap();
        let second = choose(&g, 0, &mem, Level::Master, &mut rng);
        let other = if first == Action::Flip(a) { b } else { a };
        assert_eq!(second, Action::Flip(other));
    }

    /// Test helper: the symbol at `i` (flip it alone on a copy and look).
    fn symbol(g: &Game, i: usize) -> u8 {
        let mut c = g.clone();
        c.play(Action::Flip(i)).unwrap();
        c.up_card().unwrap().1
    }
}
