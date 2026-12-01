//! Echo Rally rooms: the pure part. The two browsers play over a direct
//! WebRTC link and the host's browser runs the match; the room only carries
//! the link's setup messages (`signal`), each seat's Chaos kit and each
//! seat's report of the final score. A game counts once both reports agree;
//! if they don't, it is played again with a new seed.

use serde_json::{json, Value};

use crate::connect_four::board::{Outcome, Player};
use crate::echo_rally::engine::{kit_ok, rules, Power};

use super::Seat;

/// A player not seen for this long during an Echo Rally game forfeits
/// (other games wait 2 minutes).
pub const AWAY_SECS: i64 = 30;
/// Longest a room `GET` waits for news in an Echo Rally room, so each seat's
/// "last seen" stays well inside `AWAY_SECS`.
pub const WAIT_SECS: u64 = 10;
/// Longest SDP text in a signal.
const MAX_SDP: usize = 12_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

/// A room's Echo Rally mode and points target (other games may not set them).
pub fn options(is_rally: bool, mode: Option<&str>, target: Option<u32>) -> Result<(Mode, u32), &'static str> {
    if !is_rally {
        return match (mode, target) {
            (None, None) => Ok((Mode::Classic, 5)),
            _ => Err("rally_mode and rally_target are only for Echo Rally rooms"),
        };
    }
    let mode = mode.map_or(Some(Mode::Classic), Mode::parse).ok_or("rally_mode must be classic or chaos")?;
    let target = target.unwrap_or(5);
    if !rules().targets.contains(&target) {
        return Err("rally_target must be 5, 7 or 11");
    }
    Ok((mode, target))
}

/// A Chaos kit from "grow,smash,shield": 3 different powers.
pub fn parse_kit(code: &str) -> Result<Vec<Power>, &'static str> {
    let kit = code.split(',').map(|s| Power::parse(s.trim()).ok_or("unknown power")).collect::<Result<Vec<_>, _>>()?;
    if !kit_ok(&kit) {
        return Err("bring 3 different powers");
    }
    Ok(kit)
}

pub fn kit_code(kit: &[Power]) -> String {
    kit.iter().map(|p| p.id()).collect::<Vec<_>>().join(",")
}

/// "5-3" -> [5, 3] (host's points, then guest's).
pub fn parse_report(s: &str) -> Option<[u32; 2]> {
    let (a, b) = s.split_once('-')?;
    Some([a.parse().ok()?, b.parse().ok()?])
}

pub fn report_code(score: [u32; 2]) -> String {
    format!("{}-{}", score[0], score[1])
}

/// Could a match to `target` end with `score`? Someone reached the target
/// (and the other didn't), or the time cap ended it short of the target.
pub fn final_ok(score: [u32; 2], target: u32) -> bool {
    let (hi, lo) = (score[0].max(score[1]), score[0].min(score[1]));
    hi <= target && lo < target
}

/// The seat that won (1 = host, 2 = guest), or 0 for a draw at the time cap.
pub fn winner_seat(score: [u32; 2]) -> Seat {
    match score[0].cmp(&score[1]) {
        std::cmp::Ordering::Greater => 1,
        std::cmp::Ordering::Less => 2,
        std::cmp::Ordering::Equal => 0,
    }
}

/// The game's outcome for the series, where P1 = `first_seat`.
pub fn outcome(score: [u32; 2], first_seat: Seat) -> Outcome {
    match winner_seat(score) {
        0 => Outcome::Draw,
        s if s == first_seat => Outcome::Win(Player::P1),
        _ => Outcome::Win(Player::P2),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Settle {
    /// One report is still missing.
    Waiting,
    /// Both say the same final score.
    Agreed([u32; 2]),
    /// They disagree: play the game again.
    Disagree,
}

pub fn settle(host: Option<&str>, guest: Option<&str>) -> Settle {
    match (host.and_then(parse_report), guest.and_then(parse_report)) {
        (Some(a), Some(b)) if a == b => Settle::Agreed(a),
        (Some(_), Some(_)) => Settle::Disagree,
        _ => Settle::Waiting,
    }
}

/// Check a link message from `seat` and return it as stored JSON text.
/// The host sends offers; the guest sends answers, or asks for a fresh
/// offer ("restart") after reopening the page.
///
/// `{ "gen": 3, "kind": "offer", "sdp": "v=0..." }`, `{ "gen": 3, "kind": "restart", "n": 812 }`
pub fn clean_signal(seat: Seat, v: &Value) -> Result<String, &'static str> {
    let obj = v.as_object().ok_or("a signal is an object")?;
    if obj.keys().any(|k| !["gen", "kind", "sdp", "n"].contains(&k.as_str())) {
        return Err("a signal has gen, kind, sdp and n only");
    }
    let gen = obj.get("gen").and_then(Value::as_u64).filter(|g| *g <= u64::from(u32::MAX)).ok_or("gen must be a whole number")?;
    let kind = obj.get("kind").and_then(Value::as_str).ok_or("kind is missing")?;
    let allowed: &[&str] = if seat == 1 { &["offer"] } else { &["answer", "restart"] };
    if !allowed.contains(&kind) {
        return Err(if seat == 1 { "the host sends offers" } else { "the guest sends answers" });
    }
    let n = match obj.get("n") {
        None => None,
        Some(n) => Some(n.as_u64().filter(|n| *n <= u64::from(u32::MAX)).ok_or("n must be a whole number")?),
    };
    let sdp = match (kind, obj.get("sdp")) {
        ("restart", None) => None,
        ("restart", Some(_)) => return Err("a restart has no sdp"),
        (_, Some(Value::String(s))) if !s.is_empty() && s.len() <= MAX_SDP => Some(s.clone()),
        _ => return Err("sdp must be the session text"),
    };
    let mut out = json!({ "gen": gen, "kind": kind });
    if let Some(s) = sdp {
        out["sdp"] = s.into();
    }
    if let Some(n) = n {
        out["n"] = n.into();
    }
    Ok(out.to_string())
}

/// What a room's Echo Rally board shows `viewer` (1 or 2; 0 = nobody).
pub struct View<'a> {
    pub mode: Mode,
    pub target: u32,
    pub seed: u32,
    pub kits: [Option<&'a str>; 2],
    pub signals: [Option<&'a str>; 2],
    pub reports: [Option<&'a str>; 2],
    /// The agreed final score ("5-3"), once the game is over.
    pub result: Option<&'a str>,
    pub restarts: i16,
}

impl View<'_> {
    /// Both Chaos kits are in (Classic: always).
    pub fn ready(&self) -> bool {
        self.mode == Mode::Classic || (self.kits[0].is_some() && self.kits[1].is_some())
    }

    pub fn json(&self, viewer: Seat) -> Value {
        let parse = |s: Option<&str>| s.and_then(|s| serde_json::from_str::<Value>(s).ok()).unwrap_or(Value::Null);
        let ready = self.ready();
        let seat = (viewer == 1 || viewer == 2).then(|| usize::from(viewer) - 1);
        json!({
            "mode": self.mode.as_str(),
            "target": self.target,
            "ready": ready,
            "seed": self.seed,
            "kits_in": [self.kits[0].is_some(), self.kits[1].is_some()],
            // Kits are public once the game starts (each side sees the other's powers).
            "kits": if ready && self.mode == Mode::Chaos { json!([self.kits[0], self.kits[1]]) } else { Value::Null },
            "reports_in": [self.reports[0].is_some(), self.reports[1].is_some()],
            "score": self.result.and_then(parse_report),
            "restarts": self.restarts,
            // Link messages: only the two players see them (they hold network addresses).
            "signal": seat.map_or(Value::Null, |i| parse(self.signals[1 - i])),
            "my_signal": seat.map_or(Value::Null, |i| parse(self.signals[i])),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_only_for_rally_rooms() {
        assert_eq!(options(false, None, None), Ok((Mode::Classic, 5)));
        assert!(options(false, Some("chaos"), None).is_err());
        assert!(options(false, None, Some(7)).is_err());
        assert_eq!(options(true, None, None), Ok((Mode::Classic, 5)));
        assert_eq!(options(true, Some("chaos"), Some(11)), Ok((Mode::Chaos, 11)));
        assert!(options(true, Some("wild"), None).is_err());
        assert!(options(true, None, Some(6)).is_err());
    }

    #[test]
    fn kits_are_three_different_powers() {
        assert_eq!(kit_code(&parse_kit("grow,smash,shield").unwrap()), "grow,smash,shield");
        assert!(parse_kit("grow,grow,shield").is_err());
        assert!(parse_kit("grow,smash").is_err());
        assert!(parse_kit("grow,smash,laser").is_err());
    }

    #[test]
    fn reports_settle_when_they_agree() {
        assert_eq!(parse_report("5-3"), Some([5, 3]));
        assert_eq!(parse_report("5:3"), None);
        assert_eq!(report_code([11, 9]), "11-9");
        assert_eq!(settle(Some("5-3"), None), Settle::Waiting);
        assert_eq!(settle(Some("5-3"), Some("5-3")), Settle::Agreed([5, 3]));
        assert_eq!(settle(Some("5-3"), Some("3-5")), Settle::Disagree);
    }

    #[test]
    fn final_scores_must_fit_the_target() {
        assert!(final_ok([5, 3], 5));
        assert!(final_ok([4, 7], 7));
        assert!(final_ok([2, 2], 5), "a draw at the time cap");
        assert!(final_ok([3, 1], 5), "the time cap can end it early");
        assert!(!final_ok([5, 5], 5));
        assert!(!final_ok([6, 2], 5));
    }

    #[test]
    fn outcome_follows_who_moved_first() {
        assert_eq!(winner_seat([5, 2]), 1);
        assert_eq!(winner_seat([2, 5]), 2);
        assert_eq!(winner_seat([3, 3]), 0);
        assert_eq!(outcome([5, 2], 1), Outcome::Win(Player::P1));
        assert_eq!(outcome([5, 2], 2), Outcome::Win(Player::P2));
        assert_eq!(outcome([2, 5], 2), Outcome::Win(Player::P1));
        assert_eq!(outcome([4, 4], 1), Outcome::Draw);
    }

    #[test]
    fn signals_are_checked_by_seat() {
        let offer = json!({ "gen": 1, "kind": "offer", "sdp": "v=0" });
        assert!(clean_signal(1, &offer).is_ok());
        assert_eq!(clean_signal(2, &offer), Err("the guest sends answers"));
        assert_eq!(clean_signal(1, &json!({ "gen": 1, "kind": "answer", "sdp": "v=0" })), Err("the host sends offers"));
        let restart = clean_signal(2, &json!({ "gen": 4, "kind": "restart", "n": 77 })).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&restart).unwrap(), json!({ "gen": 4, "kind": "restart", "n": 77 }));
        assert!(clean_signal(2, &json!({ "gen": 1, "kind": "restart", "sdp": "v=0" })).is_err());
        assert!(clean_signal(2, &json!({ "gen": 1, "kind": "answer" })).is_err(), "an answer needs its sdp");
        assert!(clean_signal(1, &json!({ "gen": -1, "kind": "offer", "sdp": "v=0" })).is_err());
        assert!(clean_signal(1, &json!({ "gen": 1, "kind": "offer", "sdp": "x".repeat(MAX_SDP + 1) })).is_err());
        assert!(clean_signal(1, &json!({ "gen": 1, "kind": "offer", "sdp": "v=0", "ip": "1.2.3.4" })).is_err());
        assert!(clean_signal(1, &json!("offer")).is_err());
    }

    #[test]
    fn each_seat_sees_the_other_seats_signal() {
        let v = View {
            mode: Mode::Chaos,
            target: 7,
            seed: 9,
            kits: [Some("grow,smash,shield"), None],
            signals: [Some(r#"{"gen":1,"kind":"offer","sdp":"v=0"}"#), Some(r#"{"gen":1,"kind":"answer","sdp":"v=1"}"#)],
            reports: [None, None],
            result: None,
            restarts: 0,
        };
        assert!(!v.ready());
        let host = v.json(1);
        assert_eq!(host["signal"]["kind"], "answer");
        assert_eq!(host["my_signal"]["kind"], "offer");
        assert_eq!(host["kits"], Value::Null, "kits stay hidden until both are in");
        assert_eq!(v.json(2)["signal"]["kind"], "offer");
        assert_eq!(v.json(0)["signal"], Value::Null);
        let ready = View { kits: [Some("grow,smash,shield"), Some("fog,curve,echo")], result: Some("7-4"), ..v };
        assert!(ready.ready());
        assert_eq!(ready.json(2)["kits"][1], "fog,curve,echo");
        assert_eq!(ready.json(2)["score"], json!([7, 4]));
    }
}
