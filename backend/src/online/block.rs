//! Block Drop versus rooms: the pure part. Both seats play the same piece
//! order (one seed) at the same time; clearing lines sends junk rows to the
//! other board, and whoever tops out first loses that game.
//!
//! Each browser runs its own game and sends its inputs in batches ("u<tick>
//! <tick>.<code> ..."). The server keeps a copy of both games (engine
//! snapshots in the room's `block_versus` column) and steps them with those
//! inputs, so it always knows the true boards. A batch can't run ahead of
//! the clock. Junk a seat is sent must show up in its inputs (as a junk
//! code, the same rows and gap) before its due tick, or the batch is refused
//! and the browser picks its game up again from the server's copy. A seat
//! that falls far behind the clock (stopped sending) is moved on by the
//! server, with its junk put in when due.

use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::block_drop::engine::{self, End, Game};

use super::Seat;

/// From both players being in to the first tick.
pub const COUNTDOWN_MS: i64 = 3_000;
/// Ticks a batch may run ahead of the server's clock.
pub const SLACK_TICKS: u32 = 30;
/// Ticks a seat has to take in junk after it was sent (2 s).
pub const JUNK_GRACE: u32 = 120;
/// A seat this far behind the clock is moved on by the server (10 s).
pub const MAX_LAG: u32 = 600;
/// Most ticks and inputs one batch may cover.
pub const MAX_BATCH_TICKS: u32 = 900;
pub const MAX_BATCH_INPUTS: usize = 400;
/// A versus player unseen this long forfeits (like Echo Rally).
pub const AWAY_SECS: i64 = 30;

/// Junk on its way to a seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Junk {
    pub rows: u32,
    /// The column left open.
    pub gap: u32,
    /// The receiving game's tick by which it must be taken in.
    pub due: u32,
}

/// One seat's side of a versus game.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Side {
    pub game: Game,
    /// Junk sent to this seat and not taken in yet, oldest first.
    pub incoming: Vec<Junk>,
    /// Junk rows this seat has sent so far.
    pub sent: u32,
    /// Times the server refused a batch and the browser picked up its copy.
    pub resyncs: u32,
}

impl Side {
    fn new(seed: u32) -> Side {
        Side { game: Game::new(seed), incoming: Vec::new(), sent: 0, resyncs: 0 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Versus {
    pub seed: u32,
    /// Server epoch ms of tick 0 (after the countdown).
    pub start: i64,
    /// [host, guest].
    pub sides: [Side; 2],
    pub winner: Option<Seat>,
}

/// Why a batch was refused. `Resync` and `Stale` mean "pick your game up
/// from the server's copy and go on".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchError {
    NotStarted,
    Over,
    Stale,
    TooFast,
    TooLong,
    BadInputs,
    WrongJunk,
    Resync,
}

impl BatchError {
    pub fn message(self) -> &'static str {
        match self {
            BatchError::NotStarted => "the game hasn't started yet",
            BatchError::Over => "this game is over",
            BatchError::Stale => "resync: your game is behind the server's copy",
            BatchError::TooFast => "inputs are ahead of the clock",
            BatchError::TooLong => "too many inputs at once",
            BatchError::BadInputs => "those aren't game inputs",
            BatchError::WrongJunk => "resync: that junk was never sent to you",
            BatchError::Resync => "resync: junk rows weren't taken in on time",
        }
    }
}

/// A parsed batch: inputs up to (not including) tick `upto`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Batch {
    pub upto: u32,
    pub inputs: Vec<(u32, u32)>,
}

/// "u300 12.4 12.8 250.103" -> upto 300, inputs [(12, 4), (12, 8), (250, 103)].
pub fn parse_batch(s: &str) -> Result<Batch, BatchError> {
    if s.len() > 12 + MAX_BATCH_INPUTS * 12 {
        return Err(BatchError::TooLong);
    }
    let mut parts = s.split_ascii_whitespace();
    let upto = parts.next().and_then(|p| p.strip_prefix('u')).and_then(|n| n.parse::<u32>().ok()).ok_or(BatchError::BadInputs)?;
    let mut inputs = Vec::new();
    for p in parts {
        let (t, c) = p.split_once('.').ok_or(BatchError::BadInputs)?;
        let t = t.parse::<u32>().map_err(|_| BatchError::BadInputs)?;
        let c = c.parse::<u32>().map_err(|_| BatchError::BadInputs)?;
        inputs.push((t, c));
        if inputs.len() > MAX_BATCH_INPUTS {
            return Err(BatchError::TooLong);
        }
    }
    Ok(Batch { upto, inputs })
}

fn other(i: usize) -> usize {
    1 - i
}

impl Versus {
    pub fn new(seed: u32, now: i64) -> Versus {
        Versus { seed, start: now + COUNTDOWN_MS, sides: [Side::new(seed), Side::new(seed)], winner: None }
    }

    /// The tick a game should have reached at `now`.
    pub fn clock(&self, now: i64) -> u32 {
        if now <= self.start {
            0
        } else {
            ((now - self.start) * 60 / 1000).min(i64::from(u32::MAX)) as u32
        }
    }

    /// After a seat's game moved on: send its new junk to the rival and
    /// settle a top-out.
    fn after_step(&mut self, i: usize, now: i64, rng: &mut impl Rng) {
        let r = engine::rules();
        let sent = self.sides[i].game.s.junk_sent;
        let new = sent.saturating_sub(self.sides[i].sent);
        self.sides[i].sent = sent;
        let rival = other(i);
        if new > 0 && self.sides[rival].game.over.is_none() && self.winner.is_none() {
            let due = self.clock(now) + JUNK_GRACE;
            let mut left = new;
            while left > 0 {
                let rows = left.min(r.junk.max_rows);
                left -= rows;
                let gap = rng.gen_range(0..r.width as u32);
                self.sides[rival].incoming.push(Junk { rows, gap, due });
            }
        }
        if self.winner.is_none() && self.sides[i].game.over == Some(End::TopOut) {
            self.winner = Some(rival as Seat + 1);
        }
    }

    /// Step a copy of seat `i`'s game to `upto` with `inputs`; checks junk.
    /// Returns the stepped game and how many incoming junk items it took in.
    fn run(&self, i: usize, upto: u32, inputs: &[(u32, u32)], force_junk: bool) -> Result<(Game, usize), BatchError> {
        let side = &self.sides[i];
        let mut g = side.game.clone();
        let mut k = 0usize;
        let mut taken = 0usize;
        let mut ev = Vec::new();
        while g.tick < upto && g.over.is_none() {
            ev.clear();
            while k < inputs.len() && inputs[k].0 == g.tick {
                let c = inputs[k].1;
                if let Some((rows, gap)) = engine::decode_junk(c) {
                    let want = side.incoming.get(taken).ok_or(BatchError::WrongJunk)?;
                    if (want.rows, want.gap) != (rows, gap) {
                        return Err(BatchError::WrongJunk);
                    }
                    taken += 1;
                }
                ev.push(c);
                k += 1;
            }
            // Junk that is due must be in by now.
            while let Some(j) = side.incoming.get(taken).filter(|j| j.due <= g.tick) {
                if !force_junk {
                    return Err(BatchError::Resync);
                }
                ev.push(engine::junk_code(j.rows, j.gap));
                taken += 1;
            }
            g.step(&ev);
        }
        Ok((g, taken))
    }

    /// Seat `seat`'s batch of inputs.
    pub fn batch(&mut self, seat: Seat, b: &Batch, now: i64, rng: &mut impl Rng) -> Result<(), BatchError> {
        if self.winner.is_some() {
            return Err(BatchError::Over);
        }
        if now < self.start {
            return Err(BatchError::NotStarted);
        }
        let i = usize::from(seat) - 1;
        let tick = self.sides[i].game.tick;
        if self.sides[i].game.over.is_some() {
            return Err(BatchError::Over);
        }
        if b.upto < tick {
            return Err(BatchError::Stale);
        }
        if b.upto > self.clock(now) + SLACK_TICKS {
            return Err(BatchError::TooFast);
        }
        if b.upto - tick > MAX_BATCH_TICKS {
            return Err(BatchError::TooLong);
        }
        engine::check_inputs(&b.inputs, true).map_err(|_| BatchError::BadInputs)?;
        if b.inputs.first().is_some_and(|&(t, _)| t < tick) {
            return Err(BatchError::Stale);
        }
        if b.inputs.last().is_some_and(|&(t, _)| t >= b.upto) {
            return Err(BatchError::BadInputs);
        }
        let (g, taken) = self.run(i, b.upto, &b.inputs, false).inspect_err(|e| {
            if matches!(e, BatchError::Resync | BatchError::WrongJunk) {
                self.sides[i].resyncs += 1;
            }
        })?;
        self.sides[i].game = g;
        self.sides[i].incoming.drain(..taken);
        self.after_step(i, now, rng);
        Ok(())
    }

    /// Move on any seat that fell more than `MAX_LAG` behind the clock (it
    /// stopped sending), putting its junk in when due. The browser picks up
    /// the server's copy on its next batch.
    pub fn catch_up(&mut self, now: i64, rng: &mut impl Rng) -> bool {
        if self.winner.is_some() || now < self.start {
            return false;
        }
        let target = self.clock(now).saturating_sub(MAX_LAG);
        let mut moved = false;
        for i in 0..2 {
            if self.winner.is_some() || self.sides[i].game.over.is_some() || self.sides[i].game.tick >= target {
                continue;
            }
            let (g, taken) = self.run(i, target, &[], true).expect("forced junk can't fail");
            self.sides[i].game = g;
            self.sides[i].incoming.drain(..taken);
            self.after_step(i, now, rng);
            moved = true;
        }
        moved
    }

    /// The game for `viewer`: their own game as an engine snapshot (to pick
    /// up from), the rival's board as text and both seats' numbers.
    pub fn view(&self, viewer: Seat, now: i64) -> Value {
        let r = engine::rules();
        let phase = if self.winner.is_some() {
            "over"
        } else if now < self.start {
            "countdown"
        } else {
            "playing"
        };
        let numbers: Vec<Value> = self
            .sides
            .iter()
            .map(|s| {
                json!({
                    "score": s.game.s.score, "lines": s.game.s.lines, "level": s.game.s.level,
                    "pieces": s.game.s.pieces, "sent": s.sent, "max_chain": s.game.s.max_chain,
                    "over": s.game.over.is_some(), "tick": s.game.tick,
                    "incoming": s.incoming.iter().map(|j| j.rows).sum::<u32>(),
                })
            })
            .collect();
        let mut v = json!({
            "phase": phase, "ready": true, "seed": self.seed, "start": self.start, "now": now,
            "clock": self.clock(now), "winner": self.winner, "sides": numbers,
        });
        if viewer == 1 || viewer == 2 {
            let i = usize::from(viewer) - 1;
            let me = &self.sides[i];
            let rival = &self.sides[other(i)];
            v["you"] = json!({ "game": me.game, "incoming": me.incoming });
            v["rival"] = json!({ "board": rival.game.rows_text(r.hidden, true) });
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_drop::engine::code;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    const T0: i64 = 1_000_000;
    const GO: i64 = T0 + COUNTDOWN_MS;
    /// Server time when a game should be at `tick`.
    fn at(tick: u32) -> i64 {
        GO + i64::from(tick) * 1000 / 60 + 1
    }
    fn rng() -> ChaCha8Rng {
        ChaCha8Rng::seed_from_u64(7)
    }
    fn batch(upto: u32, inputs: &[(u32, u32)]) -> Batch {
        Batch { upto, inputs: inputs.to_vec() }
    }

    /// Hand-build seat `i`'s board: the bottom `rows` rows full but for
    /// column 0, so a vertical Bit dropped there clears them.
    fn ready_to_clear(v: &mut Versus, i: usize, rows: i32) {
        let r = engine::rules();
        let g = &mut v.sides[i].game;
        for y in r.rows() - rows..r.rows() {
            for x in 1..r.width {
                let k = (y * r.width + x) as usize;
                g.groups[k] = 9_000 + y as u32;
                g.kinds[k] = 1;
            }
        }
    }

    #[test]
    fn parses_batches() {
        assert_eq!(parse_batch("u300 12.4 12.8 250.103"), Ok(batch(300, &[(12, 4), (12, 8), (250, 103)])));
        assert_eq!(parse_batch("u5"), Ok(batch(5, &[])));
        assert_eq!(parse_batch("300 1.2"), Err(BatchError::BadInputs));
        assert_eq!(parse_batch("u3 x.2"), Err(BatchError::BadInputs));
        assert_eq!(parse_batch("u3 1-2"), Err(BatchError::BadInputs));
        let long = format!("u9 {}", vec!["1.4"; MAX_BATCH_INPUTS + 1].join(" "));
        assert_eq!(parse_batch(&long), Err(BatchError::TooLong));
    }

    #[test]
    fn both_seats_get_the_same_pieces_and_the_clock_rules() {
        let mut v = Versus::new(42, T0);
        assert_eq!(v.sides[0].game.queue, v.sides[1].game.queue);
        assert_eq!(v.batch(1, &batch(10, &[]), T0 + 100, &mut rng()), Err(BatchError::NotStarted));
        // Ahead of the clock (plus slack) is refused.
        assert_eq!(v.batch(1, &batch(100, &[]), at(60), &mut rng()), Err(BatchError::TooFast));
        assert_eq!(v.batch(1, &batch(80, &[(3, 8)]), at(60), &mut rng()), Ok(()));
        assert_eq!(v.sides[0].game.tick, 80);
        assert_eq!(v.sides[0].game.s.pieces, 1);
        // Going back in time is stale; inputs before the copy's tick too.
        assert_eq!(v.batch(1, &batch(70, &[]), at(90), &mut rng()), Err(BatchError::Stale));
        assert_eq!(v.batch(1, &batch(100, &[(79, 8)]), at(90), &mut rng()), Err(BatchError::Stale));
        assert_eq!(v.batch(1, &batch(100, &[(100, 8)]), at(90), &mut rng()), Err(BatchError::BadInputs));
        assert_eq!(v.batch(1, &batch(100, &[(90, 55)]), at(90), &mut rng()), Err(BatchError::BadInputs));
        // The server's copy steps exactly like a local game.
        let mut local = Game::new(42);
        for t in 0..80 {
            local.step(if t == 3 { &[code::HARD_DROP] } else { &[] });
        }
        assert_eq!(serde_json::to_value(&local).unwrap(), serde_json::to_value(&v.sides[0].game).unwrap());
    }

    #[test]
    fn clears_send_junk_that_must_be_taken_in_on_time() {
        let mut v = Versus::new(1, T0);
        // Let the first piece come in for both seats.
        v.batch(1, &batch(2, &[]), at(2), &mut rng()).unwrap();
        v.batch(2, &batch(2, &[]), at(2), &mut rng()).unwrap();
        ready_to_clear(&mut v, 0, 3);
        // Seat 1 drops a vertical Bit into column 0: 3 lines = 2 junk rows.
        {
            let g = &mut v.sides[0].game;
            let bit = engine::rules().pieces.iter().position(|p| p.id == "bit").unwrap();
            g.active = Some(engine::Active { piece: engine::Piece { kind: bit, mirror: false }, turn: 1, x: -1, y: 5 });
        }
        v.batch(1, &batch(3, &[(2, code::HARD_DROP)]), at(3), &mut rng()).unwrap();
        assert_eq!(v.sides[0].game.s.lines, 3);
        assert_eq!(v.sides[0].sent, 2);
        let j = v.sides[1].incoming[0];
        assert_eq!((j.rows, j.due), (2, v.clock(at(3)) + JUNK_GRACE));
        // A batch past the due tick without it is refused (resync)...
        let late = j.due + 5;
        assert_eq!(v.batch(2, &batch(late, &[]), at(late), &mut rng()), Err(BatchError::Resync));
        assert_eq!(v.sides[1].resyncs, 1);
        // ...and junk that wasn't sent can't be made up.
        let fake = engine::junk_code(2, (j.gap + 1) % 12);
        assert_eq!(v.batch(2, &batch(10, &[(5, fake)]), at(10), &mut rng()), Err(BatchError::WrongJunk));
        // Taking it in on time works; it rises at the next lock.
        let real = engine::junk_code(j.rows, j.gap);
        v.batch(2, &batch(10, &[(5, real), (6, code::HARD_DROP)]), at(10), &mut rng()).unwrap();
        assert!(v.sides[1].incoming.is_empty());
        let r = engine::rules();
        let g = &v.sides[1].game;
        let bottom = r.rows() - 1;
        assert!((0..r.width).all(|x| g.filled(x, bottom) == (x as u32 != j.gap)));
    }

    #[test]
    fn a_seat_that_stops_sending_is_moved_on_and_can_lose() {
        let mut v = Versus::new(3, T0);
        v.batch(1, &batch(10, &[]), at(10), &mut rng()).unwrap();
        // Nobody is far behind yet.
        assert!(!v.catch_up(at(500), &mut rng()));
        // 40 s later seat 2 never sent anything: the server plays it on.
        assert!(v.catch_up(at(2400), &mut rng()));
        assert_eq!(v.sides[1].game.tick, 2400 - MAX_LAG);
        assert!(v.sides[1].game.s.pieces > 0);
        // Its old batch is now stale: the browser picks up the server's copy.
        assert_eq!(v.batch(2, &batch(30, &[]), at(2400), &mut rng()), Err(BatchError::Stale));
        v.batch(1, &batch(2400, &[]), at(2400), &mut rng()).unwrap();
        // Seat 1 keeps playing (its board kept clear here); seat 2, left
        // alone, stacks to the top: seat 1 wins.
        let mut t = 2400;
        while v.winner.is_none() && t < 60 * 60 * 20 {
            t += 600;
            v.batch(1, &batch(t, &[]), at(t), &mut rng()).unwrap();
            v.sides[0].game.kinds.fill(0);
            v.sides[0].game.groups.fill(0);
            v.catch_up(at(t), &mut rng());
        }
        assert_eq!(v.winner, Some(1));
        assert_eq!(v.batch(1, &batch(t, &[]), at(t), &mut rng()), Err(BatchError::Over));
    }

    #[test]
    fn the_view_hides_nothing_secret_and_shows_the_rival_board() {
        let mut v = Versus::new(5, T0);
        assert_eq!(v.view(1, T0)["phase"], "countdown");
        v.batch(2, &batch(30, &[]), at(30), &mut rng()).unwrap();
        let view = v.view(1, at(30));
        assert_eq!(view["phase"], "playing");
        assert_eq!(view["you"]["game"]["tick"], 0);
        assert!(view["rival"]["board"].as_str().unwrap().chars().any(|c| c.is_ascii_lowercase()), "the rival's falling piece shows");
        assert_eq!(view["sides"][1]["tick"], 30);
        // A snapshot in the view reads back into an engine game.
        let g: Game = serde_json::from_value(view["you"]["game"].clone()).unwrap();
        assert_eq!(g.tick, 0);
        // The whole versus fits the room column.
        assert!(serde_json::to_string(&v).unwrap().len() < 16_000);
    }
}
