//! Pixel Picross race rooms: the pure part. Both seats solve the same random
//! puzzle at the same time and the first to paint every square wins. The
//! server keeps the solution and checks each fill as it arrives: a wrong one
//! becomes a locked X and freezes that seat for 5 s. In Chaos rooms each
//! seat brings 3 powers and can use each once.
//!
//! The race lives in the room's `picross_race` column as JSON. Times are
//! server epoch milliseconds; the view carries the server's `now` so a
//! browser can count down freezes and effects on its own clock.

use std::sync::OnceLock;

use rand::seq::SliceRandom;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::character::catalog::Rarity;
use crate::pixel_picross::generator::generate;
use crate::pixel_picross::rules::{clues, Grid};

use super::Seat;

const JSON: &str = include_str!("../../../shared/picross_powers.json");

pub const SIZES: [u8; 4] = [5, 10, 15, 20];
pub const KIT_SIZE: usize = 3;
/// Most fills in one move request (a fast drag sends a few every ~120 ms).
pub const MAX_BATCH: usize = 40;
/// Squares Eraser takes back.
pub const ERASE: usize = 6;
/// Squares Reveal lights up.
pub const REVEAL: usize = 3;
/// Power uses kept in the shared log.
const LOG_LEN: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Classic,
    Chaos,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        match s {
            "classic" => Some(Mode::Classic),
            "chaos" => Some(Mode::Chaos),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Classic => "classic",
            Mode::Chaos => "chaos",
        }
    }
}

/// A room's race mode and board size (other games may not set them).
pub fn options(is_picross: bool, mode: Option<&str>, size: Option<u8>) -> Result<(Mode, u8), &'static str> {
    if !is_picross {
        return match (mode, size) {
            (None, None) => Ok((Mode::Classic, 10)),
            _ => Err("picross_mode and picross_size are only for Pixel Picross rooms"),
        };
    }
    let mode = mode.map_or(Some(Mode::Classic), Mode::parse).ok_or("picross_mode must be classic or chaos")?;
    let size = size.unwrap_or(10);
    if !SIZES.contains(&size) {
        return Err("picross_size must be 5, 10, 15 or 20");
    }
    Ok((mode, size))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Power {
    Reveal,
    SolveLine,
    Freeze,
    InkBlot,
    Shield,
    Fog,
    Mirror,
    Eraser,
    ShuffleClues,
    Blackout,
}

impl Power {
    pub const ALL: [Power; 10] = [
        Power::Reveal,
        Power::SolveLine,
        Power::Freeze,
        Power::InkBlot,
        Power::Shield,
        Power::Fog,
        Power::Mirror,
        Power::Eraser,
        Power::ShuffleClues,
        Power::Blackout,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Power::Reveal => "reveal",
            Power::SolveLine => "solve-line",
            Power::Freeze => "freeze",
            Power::InkBlot => "ink-blot",
            Power::Shield => "shield",
            Power::Fog => "fog",
            Power::Mirror => "mirror",
            Power::Eraser => "eraser",
            Power::ShuffleClues => "shuffle-clues",
            Power::Blackout => "blackout",
        }
    }

    pub fn parse(s: &str) -> Option<Power> {
        Power::ALL.into_iter().find(|p| p.id() == s)
    }

    /// Sent at the rival (a Shield blocks it), rather than helping yourself.
    pub fn at_rival(self) -> bool {
        !matches!(self, Power::Reveal | Power::SolveLine | Power::Shield)
    }

    /// How long it lasts on the rival (0 = instant).
    pub fn ms(self) -> i64 {
        match self {
            Power::Freeze => 4_000,
            Power::InkBlot => 8_000,
            Power::Fog => 6_000,
            Power::Mirror => 8_000,
            Power::ShuffleClues => 8_000,
            Power::Blackout => 3_000,
            Power::Reveal | Power::SolveLine | Power::Shield | Power::Eraser => 0,
        }
    }
}

/// From the race start being set to the first fill.
pub const COUNTDOWN_MS: i64 = 3_000;
/// A wrong fill freezes its seat this long.
pub const MISTAKE_FREEZE_MS: i64 = 5_000;

/// A Chaos kit from "reveal,freeze,shield": 3 different powers.
pub fn parse_kit(s: &str) -> Result<Vec<Power>, &'static str> {
    let kit = s.split(',').map(|p| Power::parse(p.trim())).collect::<Option<Vec<_>>>().ok_or("unknown power")?;
    if kit.len() != KIT_SIZE {
        return Err("bring exactly 3 powers");
    }
    if kit.iter().enumerate().any(|(i, p)| kit[i + 1..].contains(p)) {
        return Err("bring 3 different powers");
    }
    Ok(kit)
}

pub fn kit_code(kit: &[Power]) -> String {
    kit.iter().map(|p| p.id()).collect::<Vec<_>>().join(",")
}

// ---------------------------------------------------------------------------
// The shop list (shared/picross_powers.json)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct PowerItem {
    pub id: String,
    pub name: String,
    pub rarity: Rarity,
    /// `None` = free for everyone.
    pub price: Option<i64>,
    pub at: String,
    pub ms: i64,
}

impl PowerItem {
    pub fn free(&self) -> bool {
        self.price.is_none()
    }
}

#[derive(Deserialize)]
pub struct PowerList {
    pub countdown_ms: i64,
    pub mistake_freeze_ms: i64,
    pub powers: Vec<PowerItem>,
}

/// Stored ownership key in `picross_items`, e.g. "power:fog".
pub fn power_key(id: &str) -> String {
    format!("power:{id}")
}

impl PowerList {
    /// The file must list exactly the powers the rules know, with the same
    /// targets and times.
    fn parse(json: &str) -> Result<PowerList, String> {
        let list: PowerList = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if list.countdown_ms != COUNTDOWN_MS || list.mistake_freeze_ms != MISTAKE_FREEZE_MS {
            return Err("countdown_ms or mistake_freeze_ms don't match the rules".into());
        }
        if list.powers.len() != Power::ALL.len() {
            return Err(format!("expected {} powers", Power::ALL.len()));
        }
        for (p, item) in Power::ALL.into_iter().zip(&list.powers) {
            if item.id != p.id() {
                return Err(format!("{} is out of order or missing", p.id()));
            }
            if item.at != if p.at_rival() { "rival" } else { "self" } || item.ms != p.ms() {
                return Err(format!("{} doesn't match the rules", p.id()));
            }
            if item.price.is_some_and(|c| c <= 0) {
                return Err(format!("{} has a non-positive price", p.id()));
            }
        }
        if list.powers.iter().filter(|p| p.free()).count() < KIT_SIZE {
            return Err("everyone needs enough free powers for a kit".into());
        }
        Ok(list)
    }

    pub fn find(&self, id: &str) -> Option<&PowerItem> {
        self.powers.iter().find(|p| p.id == id)
    }

    pub fn owns(&self, id: &str, owned: &[String]) -> bool {
        self.find(id).is_some_and(|p| p.free() || owned.contains(&power_key(id)))
    }
}

pub fn powers() -> &'static PowerList {
    static LIST: OnceLock<PowerList> = OnceLock::new();
    LIST.get_or_init(|| PowerList::parse(JSON).expect("shared/picross_powers.json is invalid"))
}

// ---------------------------------------------------------------------------
// The race
// ---------------------------------------------------------------------------

/// A power's effect drawn on the seat it hit, until `until`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Effect {
    pub power: Power,
    pub until: i64,
    /// Ink Blot: [corner 0-3, clockwise from top-left]. Shuffle Clues: the
    /// row order shown on screen (`order[i]` = the clue drawn in row i).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arg: Vec<u8>,
}

/// One seat's side of the race.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Side {
    pub kit: Vec<Power>,
    pub used: Vec<Power>,
    /// Correct squares in the order they were painted (Eraser takes the last ones).
    pub painted: Vec<u16>,
    /// Wrong fills: locked X squares.
    pub crossed: Vec<u16>,
    pub mistakes: u16,
    pub frozen_until: i64,
    pub shield: bool,
    /// Squares lit up by Reveal (until painted).
    pub lit: Vec<u16>,
    /// Powers the rival sent at this seat.
    pub effects: Vec<Effect>,
    /// When this seat finished (the winner only).
    pub done_at: Option<i64>,
}

/// A power use, shown to both seats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub seat: Seat,
    pub power: Power,
    pub at: i64,
    /// A Shield stopped it.
    pub blocked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Race {
    pub n: u8,
    pub mode: Mode,
    /// "0"/"1" per square, row by row. Never sent before the race is over.
    pub solution: String,
    /// When painting opens (after the countdown).
    pub start: i64,
    /// [host, guest].
    pub sides: [Side; 2],
    pub log: Vec<LogEntry>,
    /// The seat that finished first.
    pub winner: Option<Seat>,
}

/// What a batch of fills did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FillOut {
    pub painted: usize,
    pub mistake: bool,
    pub won: bool,
}

fn idx(seat: Seat) -> usize {
    usize::from(seat) - 1
}

impl Race {
    /// A new race on the puzzle from `seed`; kits are [host, guest].
    pub fn new(n: u8, mode: Mode, seed: u32, kits: [Vec<Power>; 2], now: i64) -> Race {
        let g = generate(usize::from(n), seed);
        let [host, guest] = kits;
        Race {
            n,
            mode,
            solution: g.code(),
            start: now + COUNTDOWN_MS,
            sides: [Side { kit: host, ..Side::default() }, Side { kit: guest, ..Side::default() }],
            log: Vec::new(),
            winner: None,
        }
    }

    pub fn grid(&self) -> Grid {
        Grid::parse(usize::from(self.n), &self.solution).expect("a stored race has a valid solution")
    }

    fn is_on(&self, cell: u16) -> bool {
        self.solution.as_bytes().get(usize::from(cell)) == Some(&b'1')
    }

    pub fn goal(&self) -> usize {
        self.solution.bytes().filter(|&b| b == b'1').count()
    }

    fn cells(&self) -> u16 {
        u16::from(self.n) * u16::from(self.n)
    }

    fn open(&self, seat: Seat, now: i64) -> Result<(), &'static str> {
        if self.winner.is_some() {
            return Err("the race is already over");
        }
        if now < self.start {
            return Err("the race hasn't started yet");
        }
        if !(1..=2).contains(&seat) {
            return Err("you're not in this race");
        }
        Ok(())
    }

    /// Paint `cells` in order. A wrong one becomes a locked X, freezes the
    /// seat and drops the rest of the batch; squares already painted or
    /// crossed are skipped (a batch can cross an earlier answer).
    pub fn fill(&mut self, seat: Seat, cells: &[u16], now: i64) -> Result<FillOut, &'static str> {
        self.open(seat, now)?;
        if cells.len() > MAX_BATCH {
            return Err("too many squares at once");
        }
        if cells.iter().any(|&c| c >= self.cells()) {
            return Err("that isn't a square on the board");
        }
        if now < self.sides[idx(seat)].frozen_until {
            return Err("you're frozen for a moment");
        }
        let goal = self.goal();
        let mut out = FillOut::default();
        for &c in cells {
            let on = self.is_on(c);
            let s = &mut self.sides[idx(seat)];
            if s.painted.contains(&c) || s.crossed.contains(&c) {
                continue;
            }
            if on {
                s.painted.push(c);
                s.lit.retain(|&l| l != c);
                out.painted += 1;
                if s.painted.len() == goal {
                    s.done_at = Some(now);
                    self.winner = Some(seat);
                    out.won = true;
                    break;
                }
            } else {
                s.crossed.push(c);
                s.mistakes = s.mistakes.saturating_add(1);
                s.frozen_until = now + MISTAKE_FREEZE_MS;
                out.mistake = true;
                break;
            }
        }
        self.prune(now);
        Ok(out)
    }

    /// Use a power from your kit (once each).
    pub fn power(&mut self, seat: Seat, p: Power, now: i64, rng: &mut impl Rng) -> Result<(), &'static str> {
        self.open(seat, now)?;
        let me = idx(seat);
        let them = 1 - me;
        if !self.sides[me].kit.contains(&p) {
            return Err("that power isn't in your kit");
        }
        if self.sides[me].used.contains(&p) {
            return Err("you already used that power");
        }
        self.sides[me].used.push(p);
        let mut blocked = false;
        if p.at_rival() && self.sides[them].shield {
            self.sides[them].shield = false;
            blocked = true;
        } else {
            self.apply(seat, p, now, rng);
        }
        self.log.push(LogEntry { seat, power: p, at: now, blocked });
        if self.log.len() > LOG_LEN {
            self.log.remove(0);
        }
        self.prune(now);
        Ok(())
    }

    fn apply(&mut self, seat: Seat, p: Power, now: i64, rng: &mut impl Rng) {
        let n = usize::from(self.n);
        let me = idx(seat);
        let them = 1 - me;
        let goal = self.goal();
        match p {
            Power::Reveal => {
                let mut pool: Vec<u16> =
                    self.unpainted(me, 0..self.cells()).into_iter().filter(|c| !self.sides[me].lit.contains(c)).collect();
                pool.shuffle(rng);
                pool.truncate(REVEAL);
                self.sides[me].lit.extend(pool);
            }
            Power::SolveLine => {
                // The unfinished row with the fewest squares left (topmost on a tie).
                let row = (0..n)
                    .map(|r| self.unpainted(me, (r * n) as u16..((r + 1) * n) as u16))
                    .filter(|r| !r.is_empty())
                    .min_by_key(Vec::len);
                if let Some(row) = row {
                    let s = &mut self.sides[me];
                    for c in row {
                        s.painted.push(c);
                        s.lit.retain(|&l| l != c);
                    }
                    if s.painted.len() == goal {
                        s.done_at = Some(now);
                        self.winner = Some(seat);
                    }
                }
            }
            Power::Shield => self.sides[me].shield = true,
            Power::Freeze => {
                let s = &mut self.sides[them];
                s.frozen_until = s.frozen_until.max(now + p.ms());
            }
            Power::Eraser => {
                let s = &mut self.sides[them];
                let keep = s.painted.len().saturating_sub(ERASE);
                s.painted.truncate(keep);
            }
            Power::InkBlot => self.hit(them, p, now, vec![rng.gen_range(0..4)]),
            Power::ShuffleClues => {
                let mut order: Vec<u8> = (0..self.n).collect();
                order.shuffle(rng);
                if order.iter().enumerate().all(|(i, &o)| usize::from(o) == i) {
                    order.rotate_left(1);
                }
                self.hit(them, p, now, order);
            }
            Power::Fog | Power::Mirror | Power::Blackout => self.hit(them, p, now, Vec::new()),
        }
    }

    /// Squares of the picture in `cells` that seat index `me` hasn't painted.
    fn unpainted(&self, me: usize, cells: std::ops::Range<u16>) -> Vec<u16> {
        cells.filter(|&c| self.is_on(c) && !self.sides[me].painted.contains(&c)).collect()
    }

    fn hit(&mut self, side: usize, power: Power, now: i64, arg: Vec<u8>) {
        self.sides[side].effects.push(Effect { power, until: now + power.ms(), arg });
    }

    /// Drop effects that have worn off.
    fn prune(&mut self, now: i64) {
        for s in &mut self.sides {
            s.effects.retain(|e| e.until > now);
        }
    }

    /// The race as `viewer` may see it: your own board in full, only your
    /// rival's progress, and the solution once the race is over.
    pub fn view(&self, viewer: Seat, now: i64) -> Value {
        let c = clues(&self.grid());
        fn live(s: &Side, now: i64) -> Vec<&Effect> {
            s.effects.iter().filter(|e| e.until > now).collect()
        }
        let public = |s: &Side| {
            json!({
                "progress": s.painted.len(),
                "mistakes": s.mistakes,
                "frozen_until": s.frozen_until,
                "shield": s.shield,
                "kit": s.kit,
                "used": s.used,
                "effects": live(s, now).iter().map(|e| json!({ "power": e.power, "until": e.until })).collect::<Vec<_>>(),
                "done_at": s.done_at,
            })
        };
        let mut v = json!({
            "phase": "race",
            "ready": true,
            "mode": self.mode,
            "size": self.n,
            "goal": self.goal(),
            "clues": c,
            "start_at": self.start,
            "now": now,
            "log": self.log,
            "winner": self.winner,
            "solution": self.winner.map(|_| self.solution.as_str()),
        });
        if (1..=2).contains(&viewer) {
            let me = &self.sides[idx(viewer)];
            let mut you = public(me);
            you["painted"] = json!(me.painted);
            you["crossed"] = json!(me.crossed);
            you["lit"] = json!(me.lit);
            you["effects"] = json!(live(me, now));
            v["you"] = you;
            v["rival"] = public(&self.sides[1 - idx(viewer)]);
        } else {
            v["sides"] = json!([public(&self.sides[0]), public(&self.sides[1])]);
        }
        v
    }
}

/// What a race move asks for: "f12 f13 f40" (fills) or "power:fog".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Fill(Vec<u16>),
    Power(Power),
}

pub fn parse_action(code: &str) -> Result<Action, &'static str> {
    // "f399 " is at most 5 bytes a square.
    if code.len() > MAX_BATCH * 5 + 8 {
        return Err("too many squares at once");
    }
    if let Some(id) = code.strip_prefix("power:") {
        return Power::parse(id.trim()).map(Action::Power).ok_or("unknown power");
    }
    let cells = code
        .split_whitespace()
        .map(|t| t.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()))
        .collect::<Option<Vec<_>>>()
        .ok_or("send fills as f12 f13 or a power as power:fog")?;
    if cells.is_empty() {
        return Err("send at least one square");
    }
    if cells.len() > MAX_BATCH {
        return Err("too many squares at once");
    }
    Ok(Action::Fill(cells))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    const T0: i64 = 1_000_000;

    fn race(mode: Mode, kits: [&str; 2]) -> Race {
        let k = |s: &str| if s.is_empty() { Vec::new() } else { parse_kit(s).unwrap() };
        Race::new(5, mode, 42, [k(kits[0]), k(kits[1])], T0)
    }

    fn on_cells(r: &Race) -> Vec<u16> {
        (0..25).filter(|&c| r.is_on(c)).collect()
    }

    fn off_cell(r: &Race) -> u16 {
        (0..25).find(|&c| !r.is_on(c)).unwrap()
    }

    fn rng() -> ChaCha8Rng {
        ChaCha8Rng::seed_from_u64(7)
    }

    const GO: i64 = T0 + COUNTDOWN_MS;

    #[test]
    fn the_shared_power_list_matches_the_rules() {
        let list = powers();
        let free: Vec<&str> = list.powers.iter().filter(|p| p.free()).map(|p| p.id.as_str()).collect();
        assert_eq!(free, ["reveal", "solve-line", "freeze", "ink-blot", "shield"]);
        let prices: Vec<i64> = list.powers.iter().filter_map(|p| p.price).collect();
        assert_eq!(prices, [300, 350, 400, 450, 500]);
        assert!(list.owns("freeze", &[]));
        assert!(!list.owns("fog", &[]));
        assert!(list.owns("fog", &[power_key("fog")]));
        assert!(PowerList::parse(&JSON.replace("\"ms\": 3000", "\"ms\": 2000")).is_err());
    }

    #[test]
    fn options_and_kits() {
        assert_eq!(options(false, None, None), Ok((Mode::Classic, 10)));
        assert!(options(false, Some("chaos"), None).is_err());
        assert_eq!(options(true, Some("chaos"), Some(20)), Ok((Mode::Chaos, 20)));
        assert!(options(true, None, Some(12)).is_err());
        assert!(options(true, Some("wild"), None).is_err());
        assert_eq!(kit_code(&parse_kit("reveal, fog,shield").unwrap()), "reveal,fog,shield");
        assert_eq!(parse_kit("reveal,reveal,fog"), Err("bring 3 different powers"));
        assert_eq!(parse_kit("reveal,fog"), Err("bring exactly 3 powers"));
        assert_eq!(parse_kit("reveal,fog,nope"), Err("unknown power"));
        assert_eq!(parse_action("f1 f20 f3"), Ok(Action::Fill(vec![1, 20, 3])));
        assert_eq!(parse_action("power:solve-line"), Ok(Action::Power(Power::SolveLine)));
        assert!(parse_action(&"f1 ".repeat(5_000)).is_err());
        assert!(parse_action("x1").is_err() && parse_action("").is_err() && parse_action("power:nope").is_err());
    }

    #[test]
    fn countdown_then_first_to_finish_wins() {
        let mut r = race(Mode::Classic, ["", ""]);
        let on = on_cells(&r);
        assert_eq!(r.fill(1, &on[..1], GO - 1), Err("the race hasn't started yet"));
        assert_eq!(r.fill(1, &on[..2], GO).unwrap(), FillOut { painted: 2, mistake: false, won: false });
        // Repeats are skipped, not errors.
        assert_eq!(r.fill(1, &on[..3], GO + 10).unwrap().painted, 1);
        r.fill(2, &on[..1], GO + 20).unwrap();
        let out = r.fill(1, &on[3..], GO + 30).unwrap();
        assert!(out.won);
        assert_eq!(r.winner, Some(1));
        assert_eq!(r.sides[0].done_at, Some(GO + 30));
        assert_eq!(r.fill(2, &on[1..], GO + 40), Err("the race is already over"));
        assert_eq!(r.fill(1, &[25], GO), Err("the race is already over"));
    }

    #[test]
    fn a_wrong_fill_crosses_freezes_and_drops_the_rest() {
        let mut r = race(Mode::Classic, ["", ""]);
        let on = on_cells(&r);
        let bad = off_cell(&r);
        let out = r.fill(2, &[on[0], bad, on[1]], GO).unwrap();
        assert_eq!(out, FillOut { painted: 1, mistake: true, won: false });
        assert_eq!((r.sides[1].painted.clone(), r.sides[1].crossed.clone(), r.sides[1].mistakes), (vec![on[0]], vec![bad], 1));
        assert_eq!(r.fill(2, &[on[1]], GO + MISTAKE_FREEZE_MS - 1), Err("you're frozen for a moment"));
        assert_eq!(r.fill(2, &[on[1]], GO + MISTAKE_FREEZE_MS).unwrap().painted, 1);
        assert_eq!(r.fill(2, &[25], GO + MISTAKE_FREEZE_MS), Err("that isn't a square on the board"));
        // The other seat isn't touched.
        assert_eq!(r.sides[0], Side::default());
    }

    #[test]
    fn views_hide_the_solution_and_the_rivals_squares() {
        let mut r = race(Mode::Classic, ["", ""]);
        let on = on_cells(&r);
        r.fill(1, &on[..4], GO).unwrap();
        let v = r.view(2, GO);
        assert_eq!(v["solution"], Value::Null);
        assert_eq!(v["rival"]["progress"], 4);
        assert!(v["rival"].get("painted").is_none());
        assert_eq!(v["you"]["painted"], json!([]));
        assert_eq!(v["goal"], on.len());
        assert_eq!(v["clues"]["rows"].as_array().unwrap().len(), 5);
        assert!(!v.to_string().contains(&r.solution));
        let mine = r.view(1, GO);
        assert_eq!(mine["you"]["painted"], json!(on[..4]));
        r.fill(1, &on[4..], GO + 1).unwrap();
        assert_eq!(r.view(2, GO + 2)["solution"], r.solution.as_str());
        // Same seed, same puzzle; a stored race round-trips.
        assert_eq!(race(Mode::Classic, ["", ""]).solution, r.solution);
        let back: Race = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(back, r);
    }

    #[test]
    fn self_powers_reveal_solve_line_and_shield() {
        let mut r = race(Mode::Chaos, ["reveal,solve-line,shield", "freeze,ink-blot,eraser"]);
        let mut g = rng();
        assert_eq!(r.power(1, Power::Fog, GO, &mut g), Err("that power isn't in your kit"));
        assert_eq!(r.power(1, Power::Reveal, GO - 1, &mut g), Err("the race hasn't started yet"));
        r.power(1, Power::Reveal, GO, &mut g).unwrap();
        let lit = r.sides[0].lit.clone();
        assert_eq!(lit.len(), REVEAL);
        assert!(lit.iter().all(|&c| r.is_on(c)));
        assert_eq!(r.power(1, Power::Reveal, GO, &mut g), Err("you already used that power"));
        // Painting a lit square clears it.
        r.fill(1, &lit[..1], GO + 1).unwrap();
        assert_eq!(r.sides[0].lit, lit[1..]);
        // Solve Line paints the unfinished row with the fewest squares left.
        let n = 5usize;
        let left: Vec<usize> = (0..n)
            .map(|row| (0..n).filter(|&c| r.is_on((row * n + c) as u16) && !r.sides[0].painted.contains(&((row * n + c) as u16))).count())
            .collect();
        let want = left.iter().copied().filter(|&k| k > 0).min().unwrap();
        let before = r.sides[0].painted.len();
        r.power(1, Power::SolveLine, GO + 2, &mut g).unwrap();
        assert_eq!(r.sides[0].painted.len(), before + want);
        r.power(1, Power::Shield, GO + 3, &mut g).unwrap();
        assert!(r.sides[0].shield);
        assert_eq!(r.view(2, GO + 3)["log"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn a_shield_blocks_the_next_power_sent_at_you() {
        let mut r = race(Mode::Chaos, ["shield,reveal,fog", "freeze,ink-blot,eraser"]);
        let mut g = rng();
        r.power(1, Power::Shield, GO, &mut g).unwrap();
        r.power(2, Power::Freeze, GO + 1, &mut g).unwrap();
        assert!(!r.sides[0].shield, "used up");
        assert_eq!(r.sides[0].frozen_until, 0, "blocked");
        assert!(r.log.last().unwrap().blocked);
        r.power(2, Power::InkBlot, GO + 2, &mut g).unwrap();
        let ink = &r.sides[0].effects[0];
        assert_eq!((ink.power, ink.until), (Power::InkBlot, GO + 2 + 8_000));
        assert!(ink.arg[0] < 4);
        // With the shield gone, the next power lands.
        r.power(2, Power::Eraser, GO + 3, &mut g).unwrap();
        assert!(!r.log.last().unwrap().blocked);
    }

    #[test]
    fn freeze_eraser_and_timed_effects() {
        let mut r = race(Mode::Chaos, ["freeze,eraser,shuffle-clues", "fog,mirror,blackout"]);
        let mut g = rng();
        let on = on_cells(&r);
        r.fill(2, &on[..8], GO).unwrap();
        r.power(1, Power::Freeze, GO + 100, &mut g).unwrap();
        assert_eq!(r.fill(2, &on[8..9], GO + 4_099), Err("you're frozen for a moment"));
        r.power(1, Power::Eraser, GO + 200, &mut g).unwrap();
        assert_eq!(r.sides[1].painted, on[..2], "the last 6 are gone");
        r.power(1, Power::ShuffleClues, GO + 300, &mut g).unwrap();
        let order = &r.sides[1].effects[0].arg;
        let mut sorted = order.clone();
        sorted.sort();
        assert_eq!(sorted, vec![0, 1, 2, 3, 4]);
        assert_ne!(*order, vec![0, 1, 2, 3, 4]);
        for p in [Power::Fog, Power::Mirror, Power::Blackout] {
            r.power(2, p, GO + 400, &mut g).unwrap();
        }
        let ids = |v: &Value| v["you"]["effects"].as_array().unwrap().iter().map(|e| e["power"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(ids(&r.view(1, GO + 401)), ["fog", "mirror", "blackout"]);
        // Blackout ends after 3 s, Fog after 6 s, Mirror after 8 s.
        assert_eq!(ids(&r.view(1, GO + 400 + 3_000)), ["fog", "mirror"]);
        assert_eq!(ids(&r.view(1, GO + 400 + 6_000)), ["mirror"]);
        assert_eq!(r.view(2, GO + 401)["rival"]["effects"].as_array().unwrap().len(), 3, "both see what hit whom");
        // Shuffle's order only reaches the seat it hit.
        assert!(r.view(1, GO + 401)["rival"]["effects"][0].get("arg").is_none());
        assert!(r.view(2, GO + 401)["you"]["effects"][0]["arg"].is_array());
    }

    #[test]
    fn solve_line_can_finish_the_race() {
        let mut r = race(Mode::Chaos, ["solve-line,reveal,shield", "freeze,fog,mirror"]);
        let on = on_cells(&r);
        // Paint everything but one row's squares.
        let last_row: Vec<u16> = on.iter().copied().filter(|&c| c / 5 == 4).collect();
        let rest: Vec<u16> = on.iter().copied().filter(|c| !last_row.contains(c)).collect();
        assert!(!last_row.is_empty());
        r.fill(1, &rest, GO).unwrap();
        r.power(1, Power::SolveLine, GO + 5, &mut rng()).unwrap();
        assert_eq!(r.winner, Some(1));
        assert_eq!(r.power(2, Power::Freeze, GO + 6, &mut rng()), Err("the race is already over"));
    }
}
