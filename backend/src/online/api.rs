//! Online rooms API. Every action locks the room row, checks it's your turn
//! (or your seat), changes it and bumps `version`; `GET` waits up to
//! `WAIT_SECS` for a newer version so the other screen updates quickly
//! without sockets.

use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{Postgres, Transaction};
use tokio::sync::broadcast;
use uuid::Uuid;

use super::block::{self as bd, Versus};
use super::picross::{self as pr, Race};
use super::rally::{self, Settle};
use super::{
    clean_code, new_code, play, play_checkers, play_sonar, play_uci, replay, seat_of, series_xp, sonar_setup, sonar_shot, sonar_state, Game, GameState, Seat, Series,
    EMOTES,
};
use crate::auth::jwt::AuthUser;
use crate::connect_four::board::{Outcome, Player};
use crate::economy::{self, Reward};
use crate::error::{AppError, AppResult};
use crate::memory::rules::{self as mm, Game as MemoryGame};
use crate::sonar::CLASSIC_RETIRED;
use crate::state::AppState;

/// Longest a `GET` waits for news.
const WAIT_SECS: u64 = 20;
/// How often a waiting `GET` checks the room.
const POLL_MS: u64 = 700;
/// A player not seen for this long while playing forfeits.
pub const AWAY_SECS: i64 = 120;
/// Move clock: seconds for one move, and for Chess and Checkers. Running
/// out loses that game (the series goes on).
pub const TURN_SECS: i64 = 60;
pub const SLOW_TURN_SECS: i64 = 120;
/// Seconds to hide a fleet (Sonar) or pick powers (Memory Match Chaos).
pub const SETUP_SECS: i64 = 120;
/// A room nobody joined is closed after this many minutes.
const WAITING_MINUTES: i64 = 30;

#[derive(sqlx::FromRow, Clone)]
struct Room {
    id: Uuid,
    code: String,
    game: String,
    best_of: i16,
    host_id: Uuid,
    guest_id: Option<Uuid>,
    status: String,
    moves: String,
    game_no: i16,
    first_seat: i16,
    host_wins: i16,
    guest_wins: i16,
    draws: i16,
    game_over: bool,
    winner: Option<i16>,
    rewarded: bool,
    host_rematch: bool,
    guest_rematch: bool,
    host_emote: Option<String>,
    host_emote_at: Option<DateTime<Utc>>,
    guest_emote: Option<String>,
    guest_emote_at: Option<DateTime<Utc>>,
    host_seen: DateTime<Utc>,
    guest_seen: Option<DateTime<Utc>>,
    version: i32,
    created_at: DateTime<Utc>,
    /// Chess: the seat that offered a draw.
    draw_offer: Option<i16>,
    /// Sonar: each seat's secret fleet this game.
    host_fleet: Option<String>,
    guest_fleet: Option<String>,
    /// Sonar: "classic" or "tactics" for the whole room.
    sonar_mode: String,
    /// Sonar Tactics: this game's seed (hides the crates; new every game).
    /// Memory Match: this game's secret layout seed.
    sonar_seed: i64,
    /// Memory Match: "classic" or "chaos", and "small" | "medium" | "large".
    memory_mode: String,
    memory_size: String,
    /// Memory Match Chaos: each seat's 3 powers this game.
    host_kit: Option<String>,
    guest_kit: Option<String>,
    /// Echo Rally: "classic" or "chaos", and the points to win (5/7/11).
    rally_mode: String,
    rally_target: i16,
    /// Echo Rally: each seat's latest link message (JSON text).
    host_signal: Option<String>,
    guest_signal: Option<String>,
    /// Echo Rally: each seat's final score report this game ("5-3", host first).
    host_report: Option<String>,
    guest_report: Option<String>,
    /// Echo Rally: times this game was played again after reports disagreed.
    rally_restarts: i16,
    /// Pixel Picross: "classic" or "chaos", and the board size (5/10/15/20).
    picross_mode: String,
    picross_size: i16,
    /// Pixel Picross: this game's race as JSON (holds the solution: never
    /// sent as is). None until the race starts.
    picross_race: Option<String>,
    /// Block Drop versus: both games as JSON (engine snapshots). None until
    /// both players are in.
    block_versus: Option<String>,
    /// Move clock: when the current move (or setup) began, what it follows
    /// (`turn_key`), and the seat that ran out of time this game.
    turn_at: DateTime<Utc>,
    turn_key: String,
    timeout_seat: Option<i16>,
}

impl Room {
    fn game(&self) -> Game {
        Game::parse(&self.game).unwrap_or(Game::ConnectFour)
    }

    /// The board as `viewer` may see it (0 = nobody in particular).
    fn state(&self, viewer: Seat) -> Result<GameState, &'static str> {
        match self.game() {
            Game::Sonar => {
                sonar_state(&self.moves, [self.host_fleet.as_deref(), self.guest_fleet.as_deref()], self.first_seat as u8, viewer, self.sonar_setup())
            }
            Game::Memory => self.memory_state(viewer),
            Game::EchoRally => Ok(self.rally_state(viewer)),
            Game::Picross => self.picross_state(viewer),
            Game::BlockDrop => self.block_state(viewer),
            g => replay(g, &self.moves),
        }
    }

    fn rally_view(&self) -> rally::View<'_> {
        rally::View {
            mode: rally::Mode::parse(&self.rally_mode).unwrap_or(rally::Mode::Classic),
            target: self.rally_target as u32,
            seed: self.sonar_seed as u32,
            kits: [self.host_kit.as_deref(), self.guest_kit.as_deref()],
            signals: [self.host_signal.as_deref(), self.guest_signal.as_deref()],
            reports: [self.host_report.as_deref(), self.guest_report.as_deref()],
            result: (!self.moves.is_empty()).then_some(self.moves.as_str()),
            restarts: self.rally_restarts,
        }
    }

    /// Echo Rally: the agreed score (in `moves`, "5-3") decides the outcome.
    fn rally_state(&self, viewer: Seat) -> GameState {
        let outcome = rally::parse_report(&self.moves).map_or(Outcome::Ongoing, |s| rally::outcome(s, self.first_seat as u8));
        GameState {
            cells: self.rally_view().json(viewer),
            outcome,
            highlight: serde_json::Value::Null,
            next: Player::P1,
        }
    }

    fn picross_mode(&self) -> pr::Mode {
        pr::Mode::parse(&self.picross_mode).unwrap_or(pr::Mode::Classic)
    }

    /// Pixel Picross: both kits as [host, guest] (empty in Classic); None
    /// while a Chaos kit is missing.
    fn picross_kits(&self) -> Option<[Vec<pr::Power>; 2]> {
        match self.picross_mode() {
            pr::Mode::Classic => Some([vec![], vec![]]),
            pr::Mode::Chaos => Some([pr::parse_kit(self.host_kit.as_deref()?).ok()?, pr::parse_kit(self.guest_kit.as_deref()?).ok()?]),
        }
    }

    /// Pixel Picross: this game's race, once it has started.
    fn picross_race(&self) -> Result<Option<Race>, &'static str> {
        self.picross_race.as_deref().map(|t| serde_json::from_str(t).map_err(|_| "a stored race doesn't read back")).transpose()
    }

    /// Pixel Picross: the race to store. A game that is ready (Classic, or
    /// both Chaos kits in) gets its race here, so the countdown starts the
    /// moment the second player is in or the second kit arrives.
    fn picross_race_to_store(&self, now: i64) -> Option<String> {
        if self.game() != Game::Picross || self.picross_race.is_some() || self.status != "playing" || self.game_over {
            return self.picross_race.clone();
        }
        let kits = self.picross_kits()?;
        let race = Race::new(self.picross_size as u8, self.picross_mode(), self.sonar_seed as u32, kits, now);
        Some(serde_json::to_string(&race).expect("a race serializes"))
    }

    /// Pixel Picross board for `viewer`: the race in `cells`, or the kit
    /// picking phase before it starts.
    fn picross_state(&self, viewer: Seat) -> Result<GameState, &'static str> {
        let now = Utc::now().timestamp_millis();
        let p1 = crate::connect_four::board::Player::P1;
        let Some(race) = self.picross_race()? else {
            return Ok(GameState {
                cells: serde_json::json!({
                    "phase": "kits", "ready": false, "mode": self.picross_mode(), "size": self.picross_size,
                    "kits_in": [self.host_kit.is_some(), self.guest_kit.is_some()], "now": now,
                }),
                outcome: Outcome::Ongoing,
                highlight: serde_json::Value::Null,
                next: p1,
            });
        };
        let outcome = match race.winner {
            None => Outcome::Ongoing,
            Some(s) if i16::from(s) == self.first_seat => Outcome::Win(p1),
            Some(_) => Outcome::Win(crate::connect_four::board::Player::P2),
        };
        let mut cells = race.view(viewer, now);
        cells["kits_in"] = serde_json::json!([self.host_kit.is_some(), self.guest_kit.is_some()]);
        Ok(GameState { cells, outcome, highlight: serde_json::Value::Null, next: p1 })
    }

    /// Block Drop: this game's versus, once both players are in.
    fn block_versus(&self) -> Result<Option<Versus>, &'static str> {
        self.block_versus.as_deref().map(|t| serde_json::from_str(t).map_err(|_| "a stored versus doesn't read back")).transpose()
    }

    /// Block Drop: the versus to store. A game gets its versus (and its
    /// countdown) the moment the second player is in.
    fn block_versus_to_store(&self, now: i64) -> Option<String> {
        if self.game() != Game::BlockDrop || self.block_versus.is_some() || self.status != "playing" || self.game_over {
            return self.block_versus.clone();
        }
        let v = Versus::new(self.sonar_seed as u32, now);
        Some(serde_json::to_string(&v).expect("a versus serializes"))
    }

    /// Block Drop board for `viewer`: your game, the rival's board, both scores.
    fn block_state(&self, viewer: Seat) -> Result<GameState, &'static str> {
        let now = Utc::now().timestamp_millis();
        let p1 = crate::connect_four::board::Player::P1;
        let Some(v) = self.block_versus()? else {
            return Ok(GameState {
                cells: serde_json::json!({ "phase": "waiting", "ready": false, "now": now }),
                outcome: Outcome::Ongoing,
                highlight: serde_json::Value::Null,
                next: p1,
            });
        };
        let outcome = match v.winner {
            None => Outcome::Ongoing,
            Some(s) if i16::from(s) == self.first_seat => Outcome::Win(p1),
            Some(_) => Outcome::Win(crate::connect_four::board::Player::P2),
        };
        Ok(GameState { cells: v.view(viewer, now), outcome, highlight: serde_json::Value::Null, next: p1 })
    }

    /// How long a seat may go unseen while playing before it forfeits.
    fn away_secs(&self) -> i64 {
        match self.game() {
            Game::EchoRally => rally::AWAY_SECS,
            Game::BlockDrop => bd::AWAY_SECS,
            _ => AWAY_SECS,
        }
    }

    /// Seconds for one move; None where both play at once.
    fn turn_secs(&self) -> Option<i64> {
        match self.game() {
            Game::EchoRally | Game::Picross | Game::BlockDrop => None,
            Game::Chess | Game::Checkers => Some(SLOW_TURN_SECS),
            _ => Some(TURN_SECS),
        }
    }

    /// The move clock restarts whenever this changes: a move, a new game,
    /// both players ready. Emotes and draw offers leave it running.
    fn turn_key(&self) -> String {
        format!("{}|{}|{}|{}|{}", self.status, self.game_no, self.moves.len(), self.ready(), self.game_over)
    }

    /// Who the clock runs for and the ms they have left (negative once it
    /// ran out). None when no clock runs: no turns, waiting, game over.
    fn clock(&self, now: DateTime<Utc>) -> Option<(Vec<Seat>, i64)> {
        let secs = self.turn_secs()?;
        if self.status != "playing" || self.game_over {
            return None;
        }
        let (who, limit) = if self.ready() {
            let board = self.state(0).ok()?;
            (vec![seat_of(board.next, self.first_seat as u8)], secs)
        } else {
            // Setup: whoever hasn't hidden a fleet / picked powers yet.
            let pending = match self.game() {
                Game::Sonar => [self.host_fleet.is_none(), self.guest_fleet.is_none()],
                Game::Memory => [self.host_kit.is_none(), self.guest_kit.is_none()],
                _ => return None,
            };
            let who: Vec<Seat> = (1..=2).filter(|&s| pending[usize::from(s) - 1]).collect();
            (who, SETUP_SECS)
        };
        Some((who, limit * 1000 - (now - self.turn_at).num_milliseconds()))
    }

    /// The one seat whose time ran out (both still setting up: nobody).
    fn timed_out(&self, now: DateTime<Utc>) -> Option<Seat> {
        match self.clock(now)? {
            (who, left) if left <= 0 && who.len() == 1 => Some(who[0]),
            _ => None,
        }
    }

    fn memory_size(&self) -> mm::Size {
        mm::Size::parse(&self.memory_size).unwrap_or(mm::Size::Medium)
    }

    fn memory_mode(&self) -> mm::Mode {
        mm::Mode::parse(&self.memory_mode).unwrap_or(mm::Mode::Classic)
    }

    /// Memory Match: this game's setup (kits ordered so player 0 = the seat
    /// moving first); None until both Chaos kits are in.
    fn memory_setup(&self) -> Option<mm::Setup> {
        let mode = self.memory_mode();
        let kits = match mode {
            mm::Mode::Classic => [vec![], vec![]],
            mm::Mode::Chaos => {
                let host = mm::parse_kit(self.host_kit.as_deref()?).ok()?;
                let guest = mm::parse_kit(self.guest_kit.as_deref()?).ok()?;
                if self.first_seat == 1 {
                    [host, guest]
                } else {
                    [guest, host]
                }
            }
        };
        Some(mm::Setup { size: self.memory_size(), mode, seed: self.sonar_seed as u32, kits })
    }

    /// Memory Match: the game so far (None while kits are being picked).
    fn memory_game(&self) -> Result<Option<MemoryGame>, &'static str> {
        self.memory_setup().map(|s| MemoryGame::replay(s, &self.moves)).transpose()
    }

    /// Memory Match: the rules' player index for a seat (0 = moved first).
    fn memory_player(&self, seat: Seat) -> Option<usize> {
        match seat {
            0 => None,
            s if i16::from(s) == self.first_seat => Some(0),
            _ => Some(1),
        }
    }

    /// Memory Match board for `viewer`. Arrays in `highlight` (pairs,
    /// powers, effects, stats) are by player: index 0 = `first_seat`.
    fn memory_state(&self, viewer: Seat) -> Result<GameState, &'static str> {
        let kits_in = serde_json::json!([self.host_kit.is_some(), self.guest_kit.is_some()]);
        match self.memory_game()? {
            Some(g) => {
                let mut v = g.view(self.memory_player(viewer));
                v["ready"] = true.into();
                v["kits_in"] = kits_in;
                Ok(GameState { cells: v["cells"].clone(), outcome: g.outcome(), highlight: v, next: g.next() })
            }
            None => {
                let size = self.memory_size();
                let cells = serde_json::json!(vec![0; size.cards()]);
                let v = serde_json::json!({
                    "size": size, "cols": size.cols(), "rows": size.rows(), "mode": self.memory_mode(),
                    "cells": cells, "ready": false, "kits_in": kits_in,
                });
                Ok(GameState { cells, outcome: Outcome::Ongoing, highlight: v, next: crate::connect_four::board::Player::P1 })
            }
        }
    }

    /// Sonar: this game's Tactics setup (None = Classic).
    fn sonar_setup(&self) -> Option<crate::sonar::tactics::Setup> {
        sonar_setup(self.sonar_mode == "tactics", self.sonar_seed as u32)
    }

    /// A fresh seed for the next Sonar game.
    fn new_sonar_seed(&mut self) {
        self.sonar_seed = i64::from(rand::Rng::gen::<u32>(&mut rand::thread_rng()));
    }

    /// Sonar: both fleets hidden; Memory Match Chaos: both kits in. Then play can start.
    fn ready(&self) -> bool {
        match self.game() {
            Game::Sonar => self.host_fleet.is_some() && self.guest_fleet.is_some(),
            Game::Memory => self.memory_setup().is_some(),
            Game::EchoRally => self.rally_view().ready(),
            Game::Picross => self.picross_kits().is_some(),
            _ => true,
        }
    }

    /// Clear everything that belongs to one game (fleets, kits, reports,
    /// seed). Echo Rally's link messages stay: the link lasts the series.
    fn reset_game(&mut self) {
        self.moves.clear();
        self.host_fleet = None;
        self.guest_fleet = None;
        self.host_kit = None;
        self.guest_kit = None;
        self.host_report = None;
        self.guest_report = None;
        self.rally_restarts = 0;
        self.picross_race = None;
        self.block_versus = None;
        self.new_sonar_seed();
        self.game_over = false;
        self.timeout_seat = None;
    }

    fn seat_of(&self, user: Uuid) -> Option<Seat> {
        if self.host_id == user {
            Some(1)
        } else if self.guest_id == Some(user) {
            Some(2)
        } else {
            None
        }
    }

    fn series(&self) -> Series {
        Series { best_of: self.best_of as u8, wins: [self.host_wins as u8, self.guest_wins as u8], draws: self.draws as u8 }
    }
}

#[derive(Serialize)]
pub struct PlayerView {
    pub username: String,
    pub is_guest: bool,
    /// Saved outfit (null = default look).
    pub avatar: Option<serde_json::Value>,
    /// Seen in the last few seconds.
    pub here: bool,
    pub emote: Option<String>,
    pub emote_at: Option<DateTime<Utc>>,
    pub rematch: bool,
}

#[derive(Serialize)]
pub struct RoomView {
    pub code: String,
    pub game: Game,
    pub best_of: i16,
    /// waiting | playing | finished | abandoned
    pub status: String,
    /// Your seat: 1 = host, 2 = joined.
    pub you: Seat,
    pub players: [Option<PlayerView>; 2],
    pub game_no: i16,
    /// Seat that moved first this game.
    pub first_seat: i16,
    pub board: GameState,
    /// This game's moves (digits), e.g. "3324".
    pub moves: String,
    pub your_turn: bool,
    pub game_over: bool,
    /// Wins of seat 1 and seat 2.
    pub wins: [i16; 2],
    pub draws: i16,
    /// Series result: 1/2 = that seat won, 0 = draw.
    pub winner: Option<i16>,
    /// Chess: the seat offering a draw right now.
    pub draw_offer: Option<i16>,
    /// Move clock: ms left to act (null: no clock running), and the seats it
    /// runs for (the player to move; in setup, whoever isn't ready).
    pub turn_left_ms: Option<i64>,
    pub clock_for: Vec<Seat>,
    /// The seat that ran out of time this game, if one did.
    pub timed_out: Option<i16>,
    pub version: i32,
}

#[derive(sqlx::FromRow)]
struct UserBits {
    username: String,
    is_guest: bool,
    avatar: Option<serde_json::Value>,
}

async fn user_bits(ex: impl sqlx::PgExecutor<'_>, id: Uuid) -> AppResult<UserBits> {
    Ok(sqlx::query_as(
        "SELECT u.username, u.is_guest, (SELECT a.loadout FROM avatars a WHERE a.user_id = u.id) AS avatar FROM users u WHERE u.id = $1",
    )
    .bind(id)
    .fetch_one(ex)
    .await?)
}

fn here(seen: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    seen.is_some_and(|t| (now - t).num_seconds() <= 30)
}

async fn view(pool: &sqlx::PgPool, r: &Room, you: Seat) -> AppResult<RoomView> {
    view_with(pool, r, you, false).await
}

/// `reveal`: keep a Memory Match Peek/X-Ray look in the view. Only the
/// answer to the power move itself carries it, so it can't be fetched again.
async fn view_with(pool: &sqlx::PgPool, r: &Room, you: Seat, reveal: bool) -> AppResult<RoomView> {
    let now = Utc::now();
    let mut board = r.state(you).map_err(|e| AppError::Internal(anyhow::anyhow!("room {}: {e}", r.code)))?;
    if !reveal && r.game() == Game::Memory && board.highlight.get("reveal").is_some() {
        board.highlight["reveal"] = serde_json::Value::Null;
    }
    // A game lost on time: the other seat won it, whatever the board says.
    if let (true, Some(s)) = (r.game_over, r.timeout_seat) {
        board.outcome = Outcome::Win(if 3 - s == r.first_seat { Player::P1 } else { Player::P2 });
    }
    let clock = r.clock(now);
    let host = user_bits(pool, r.host_id).await?;
    let guest = match r.guest_id {
        Some(g) => Some(user_bits(pool, g).await?),
        None => None,
    };
    let to_move = seat_of(board.next, r.first_seat as u8);
    let players = [
        Some(PlayerView {
            username: host.username,
            is_guest: host.is_guest,
            avatar: host.avatar,
            here: here(Some(r.host_seen), now),
            emote: r.host_emote.clone(),
            emote_at: r.host_emote_at,
            rematch: r.host_rematch,
        }),
        guest.map(|g| PlayerView {
            username: g.username,
            is_guest: g.is_guest,
            avatar: g.avatar,
            here: here(r.guest_seen, now),
            emote: r.guest_emote.clone(),
            emote_at: r.guest_emote_at,
            rematch: r.guest_rematch,
        }),
    ];
    Ok(RoomView {
        code: r.code.clone(),
        game: r.game(),
        best_of: r.best_of,
        status: r.status.clone(),
        you,
        players,
        game_no: r.game_no,
        first_seat: r.first_seat,
        // Echo Rally, Picross races and Block Drop have no turns: both play at once.
        your_turn: !matches!(r.game(), Game::EchoRally | Game::Picross | Game::BlockDrop) && r.status == "playing" && !r.game_over && r.ready() && to_move == you,
        board,
        moves: r.moves.clone(),
        game_over: r.game_over,
        wins: [r.host_wins, r.guest_wins],
        draws: r.draws,
        winner: r.winner,
        draw_offer: r.draw_offer,
        turn_left_ms: clock.as_ref().map(|c| c.1.max(0)),
        clock_for: clock.map(|c| c.0).unwrap_or_default(),
        timed_out: r.timeout_seat,
        version: r.version,
    })
}

async fn lock(tx: &mut Transaction<'_, Postgres>, code: &str) -> AppResult<Room> {
    let code = clean_code(code).ok_or(AppError::NotFound)?;
    sqlx::query_as("SELECT * FROM online_rooms WHERE code = $1 FOR UPDATE")
        .bind(code)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(AppError::NotFound)
}

/// Save every changeable column and bump the version.
async fn save(tx: &mut Transaction<'_, Postgres>, r: &Room) -> AppResult<()> {
    sqlx::query(
        r#"UPDATE online_rooms SET guest_id = $2, status = $3, moves = $4, game_no = $5, first_seat = $6,
               host_wins = $7, guest_wins = $8, draws = $9, game_over = $10, winner = $11, rewarded = $12,
               host_rematch = $13, guest_rematch = $14, host_emote = $15, host_emote_at = $16,
               guest_emote = $17, guest_emote_at = $18, host_seen = $19, guest_seen = $20,
               draw_offer = $21, host_fleet = $22, guest_fleet = $23, sonar_seed = $24, host_kit = $25, guest_kit = $26,
               host_signal = $27, guest_signal = $28, host_report = $29, guest_report = $30, rally_restarts = $31,
               picross_race = $32, block_versus = $33,
               turn_at = CASE WHEN turn_key IS DISTINCT FROM $34 THEN now() ELSE turn_at END,
               turn_key = $34, timeout_seat = $35,
               version = version + 1, updated_at = now()
           WHERE id = $1"#,
    )
    .bind(r.id)
    .bind(r.guest_id)
    .bind(&r.status)
    .bind(&r.moves)
    .bind(r.game_no)
    .bind(r.first_seat)
    .bind(r.host_wins)
    .bind(r.guest_wins)
    .bind(r.draws)
    .bind(r.game_over)
    .bind(r.winner)
    .bind(r.rewarded)
    .bind(r.host_rematch)
    .bind(r.guest_rematch)
    .bind(&r.host_emote)
    .bind(r.host_emote_at)
    .bind(&r.guest_emote)
    .bind(r.guest_emote_at)
    .bind(r.host_seen)
    .bind(r.guest_seen)
    .bind(r.draw_offer)
    .bind(&r.host_fleet)
    .bind(&r.guest_fleet)
    .bind(r.sonar_seed)
    .bind(&r.host_kit)
    .bind(&r.guest_kit)
    .bind(&r.host_signal)
    .bind(&r.guest_signal)
    .bind(&r.host_report)
    .bind(&r.guest_report)
    .bind(r.rally_restarts)
    .bind(r.picross_race_to_store(Utc::now().timestamp_millis()))
    .bind(r.block_versus_to_store(Utc::now().timestamp_millis()))
    .bind(r.turn_key())
    .bind(r.timeout_seat)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Pay XP once when the series is decided (no coins).
async fn pay_if_decided(tx: &mut Transaction<'_, Postgres>, r: &mut Room) -> AppResult<()> {
    let Some(w) = r.winner else { return Ok(()) };
    if r.rewarded {
        return Ok(());
    }
    r.rewarded = true;
    let abandoned = r.status == "abandoned";
    sqlx::query(
        "INSERT INTO online_results (room_id, game, host_id, guest_id, winner, abandoned) VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(r.id)
    .bind(&r.game)
    .bind(r.host_id)
    .bind(r.guest_id)
    .bind(w)
    .bind(abandoned)
    .execute(&mut **tx)
    .await?;
    for (seat, user) in [(1u8, Some(r.host_id)), (2u8, r.guest_id)] {
        let Some(user) = user else { continue };
        // Whoever walked away gets nothing.
        if abandoned && i16::from(seat) != w {
            continue;
        }
        let xp = series_xp(Some(w as u8), seat);
        if xp > 0 {
            economy::grant(tx, user, Reward { coins: 0, tokens: 0, xp }, "online_series", false).await?;
        }
    }
    Ok(())
}

/// End this game for the seat whose move clock ran out: the other seat
/// wins it and the series goes on. True if it did.
async fn expire_clock(tx: &mut Transaction<'_, Postgres>, r: &mut Room, now: DateTime<Utc>) -> AppResult<bool> {
    let Some(seat) = r.timed_out(now) else { return Ok(false) };
    r.timeout_seat = Some(i16::from(seat));
    let winner = if 3 - seat == r.first_seat as u8 { Player::P1 } else { Player::P2 };
    end_game(tx, r, Outcome::Win(winner)).await?;
    Ok(true)
}

/// A request that came after the clock ran out: save the lost game and
/// say so instead of doing what was asked.
async fn lost_on_time(state: &AppState, mut tx: Transaction<'_, Postgres>, r: &mut Room, now: DateTime<Utc>) -> AppResult<Json<RoomView>> {
    expire_clock(&mut tx, r, now).await?;
    save(&mut tx, r).await?;
    committed(state, tx, r.id).await?;
    Err(AppError::Conflict("the move clock ran out".into()))
}

/// Forfeit for a player who has been away too long (only while playing).
fn check_away(r: &mut Room, now: DateTime<Utc>) -> bool {
    if r.status != "playing" {
        return false;
    }
    let away = r.away_secs();
    let host_away = (now - r.host_seen).num_seconds() > away;
    let guest_away = r.guest_seen.map_or(true, |t| (now - t).num_seconds() > away);
    let winner = match (host_away, guest_away) {
        (true, false) => 2,
        (false, true) => 1,
        _ => return false,
    };
    r.status = "abandoned".into();
    r.winner = Some(winner);
    true
}

fn mark_seen(r: &mut Room, seat: Seat, now: DateTime<Utc>) {
    if seat == 1 {
        r.host_seen = now;
    } else {
        r.guest_seen = Some(now);
    }
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateRequest {
    pub game: String,
    #[serde(default = "default_best_of")]
    pub best_of: i16,
    /// Sonar only: "tactics" (the default and the only choice; old "classic"
    /// rooms still play).
    #[serde(default)]
    pub sonar_mode: Option<String>,
    /// Memory Match only: "classic" (default) or "chaos".
    #[serde(default)]
    pub memory_mode: Option<String>,
    /// Memory Match only: "small", "medium" (default) or "large".
    #[serde(default)]
    pub memory_size: Option<String>,
    /// Echo Rally only: "classic" (default) or "chaos".
    #[serde(default)]
    pub rally_mode: Option<String>,
    /// Echo Rally only: points to win, 5 (default), 7 or 11.
    #[serde(default)]
    pub rally_target: Option<u32>,
    /// Pixel Picross only: "classic" (default) or "chaos".
    #[serde(default)]
    pub picross_mode: Option<String>,
    /// Pixel Picross only: board size 5, 10 (default), 15 or 20.
    #[serde(default)]
    pub picross_size: Option<u8>,
}

fn default_best_of() -> i16 {
    3
}

/// A room's Memory Match mode and size (other games may not set them).
fn memory_options(game: Game, mode: Option<&str>, size: Option<&str>) -> Result<(mm::Mode, mm::Size), &'static str> {
    if game != Game::Memory {
        return match (mode, size) {
            (None, None) => Ok((mm::Mode::Classic, mm::Size::Medium)),
            _ => Err("memory_mode and memory_size are only for Memory Match rooms"),
        };
    }
    let mode = mode.map_or(Some(mm::Mode::Classic), mm::Mode::parse).ok_or("memory_mode must be classic or chaos")?;
    let size = size.map_or(Some(mm::Size::Medium), mm::Size::parse).ok_or("memory_size must be small, medium or large")?;
    Ok((mode, size))
}

/// `POST /api/rooms`: open a room and wait for a friend.
pub async fn create(State(state): State<AppState>, user: AuthUser, Json(req): Json<CreateRequest>) -> AppResult<Json<RoomView>> {
    let game = Game::parse(&req.game)
        .ok_or_else(|| AppError::Validation("game must be connect-four, tic-tac-toe, chess, sonar, checkers, memory-match, echo-rally, pixel-picross or block-drop".into()))?;
    if ![1, 3, 5].contains(&req.best_of) {
        return Err(AppError::Validation("best_of must be 1, 3 or 5".into()));
    }
    // Every Sonar room is Tactics (ship powers). Other games store the unused
    // column's old default.
    let sonar_mode = match (game, req.sonar_mode.as_deref()) {
        (Game::Sonar, None | Some("tactics")) => "tactics",
        (_, None) => "classic",
        (Game::Sonar, Some("classic")) => return Err(AppError::Validation(CLASSIC_RETIRED.into())),
        (Game::Sonar, Some(_)) => return Err(AppError::Validation("sonar_mode must be tactics".into())),
        (_, Some(_)) => return Err(AppError::Validation("sonar_mode is only for Sonar rooms".into())),
    };
    let (memory_mode, memory_size) = memory_options(game, req.memory_mode.as_deref(), req.memory_size.as_deref())
        .map_err(|e| AppError::Validation(e.into()))?;
    let (rally_mode, rally_target) = rally::options(game == Game::EchoRally, req.rally_mode.as_deref(), req.rally_target)
        .map_err(|e| AppError::Validation(e.into()))?;
    let (picross_mode, picross_size) = pr::options(game == Game::Picross, req.picross_mode.as_deref(), req.picross_size)
        .map_err(|e| AppError::Validation(e.into()))?;
    let seed = i64::from(rand::Rng::gen::<u32>(&mut rand::thread_rng()));
    // A fresh code; retry on the rare clash.
    for _ in 0..5 {
        let code = new_code(&mut rand::thread_rng());
        let r: Option<Room> = sqlx::query_as(
            r#"INSERT INTO online_rooms (code, game, best_of, host_id, sonar_mode, sonar_seed, memory_mode, memory_size, rally_mode, rally_target,
                                        picross_mode, picross_size)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
               ON CONFLICT (code) DO NOTHING RETURNING *"#,
        )
        .bind(&code)
        .bind(game.as_str())
        .bind(req.best_of)
        .bind(user.user_id)
        .bind(sonar_mode)
        .bind(seed)
        .bind(memory_mode.as_str())
        .bind(memory_size.as_str())
        .bind(rally_mode.as_str())
        .bind(rally_target as i16)
        .bind(picross_mode.as_str())
        .bind(i16::from(picross_size))
        .fetch_optional(&state.pool)
        .await?;
        if let Some(r) = r {
            return Ok(Json(view(&state.pool, &r, 1).await?));
        }
    }
    Err(AppError::Conflict("couldn't make a room code, try again".into()))
}

/// `POST /api/rooms/:code/join`: take the empty seat (or rejoin your own).
pub async fn join(State(state): State<AppState>, user: AuthUser, Path(code): Path<String>) -> AppResult<Json<RoomView>> {
    let mut tx = state.pool.begin().await?;
    let mut r = lock(&mut tx, &code).await?;
    let now = Utc::now();
    let seat = match r.seat_of(user.user_id) {
        Some(s) => s,
        None => {
            if r.guest_id.is_some() {
                return Err(AppError::Conflict("this room is already full".into()));
            }
            if r.status != "waiting" || (now - r.created_at).num_minutes() > WAITING_MINUTES {
                return Err(AppError::Conflict("this room has closed. Ask your friend for a new code.".into()));
            }
            r.guest_id = Some(user.user_id);
            r.status = "playing".into();
            2
        }
    };
    mark_seen(&mut r, seat, now);
    save(&mut tx, &r).await?;
    let r = committed(&state, tx, r.id).await?;
    Ok(Json(view(&state.pool, &r, seat).await?))
}

/// Commit a room change, wake whoever waits for it on this server, and
/// read the room back.
async fn committed(state: &AppState, tx: Transaction<'_, Postgres>, id: Uuid) -> AppResult<Room> {
    tx.commit().await?;
    let _ = state.room_news.send(id);
    reload(&state.pool, id).await
}

async fn reload(pool: &sqlx::PgPool, id: Uuid) -> AppResult<Room> {
    Ok(sqlx::query_as("SELECT * FROM online_rooms WHERE id = $1").bind(id).fetch_one(pool).await?)
}

#[derive(Deserialize, Default)]
pub struct WaitQuery {
    /// Return as soon as the room's version is newer than this.
    pub since: Option<i32>,
}

/// `GET /api/rooms/:code?since=N`: the room, waiting up to 20 s for news.
pub async fn get(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
    q: Option<Query<WaitQuery>>,
) -> AppResult<Json<RoomView>> {
    let since = q.and_then(|q| q.0.since);
    // Say we're here (and forfeit an opponent who left), then wait.
    let (id, seat, wait, clock_ms) = {
        let mut tx = state.pool.begin().await?;
        let mut r = lock(&mut tx, &code).await?;
        let seat = r.seat_of(user.user_id).ok_or(AppError::NotFound)?;
        let now = Utc::now();
        mark_seen(&mut r, seat, now);
        let forfeited = check_away(&mut r, now) || expire_clock(&mut tx, &mut r, now).await?;
        if forfeited {
            pay_if_decided(&mut tx, &mut r).await?;
            save(&mut tx, &r).await?;
        } else {
            // Presence only: no version bump, so nobody wakes up for it.
            sqlx::query("UPDATE online_rooms SET host_seen = $2, guest_seen = $3 WHERE id = $1")
                .bind(r.id)
                .bind(r.host_seen)
                .bind(r.guest_seen)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        if forfeited {
            let _ = state.room_news.send(r.id);
        }
        let wait = if r.game() == Game::EchoRally { rally::WAIT_SECS } else { WAIT_SECS };
        // Answer when the move clock runs out, so the lost game shows at once.
        let clock_ms = r.clock(now).filter(|(who, left)| who.len() == 1 && *left > 0).map(|c| c.1);
        (r.id, seat, wait, clock_ms)
    };
    // Listen before the first check, so a change in between isn't missed.
    let mut news = state.room_news.subscribe();
    let mut deadline = tokio::time::Instant::now() + Duration::from_secs(wait);
    if let Some(ms) = clock_ms {
        deadline = deadline.min(tokio::time::Instant::now() + Duration::from_millis(ms as u64 + 250));
    }
    loop {
        // Only the version: the full room is read once, when there's news.
        let version: i32 = sqlx::query_scalar("SELECT version FROM online_rooms WHERE id = $1")
            .bind(id)
            .fetch_one(&state.pool)
            .await?;
        if since.map_or(true, |s| version > s) || tokio::time::Instant::now() >= deadline {
            let r = reload(&state.pool, id).await?;
            return Ok(Json(view(&state.pool, &r, seat).await?));
        }
        // Sleep until this room changes on this server, or the next poll
        // (the other player may be on another server).
        let nap = tokio::time::sleep_until(deadline.min(tokio::time::Instant::now() + Duration::from_millis(POLL_MS)));
        tokio::pin!(nap);
        loop {
            tokio::select! {
                _ = &mut nap => break,
                msg = news.recv() => match msg {
                    Ok(room) if room == id => break,
                    Ok(_) => {}
                    Err(broadcast::error::RecvError::Lagged(_)) => break,
                    Err(broadcast::error::RecvError::Closed) => {
                        (&mut nap).await;
                        break;
                    }
                },
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveRequest {
    /// Column (Connect Four, 0–6) or square (Tic-Tac-Toe, 0–8).
    #[serde(default)]
    pub cell: Option<u8>,
    /// Chess move in UCI ("e2e4", "e7e8q", castling "e1g1").
    #[serde(default)]
    pub uci: Option<String>,
    /// Sonar: a sonar ping centred on `cell` instead of a shot.
    #[serde(default)]
    pub ping: Option<bool>,
}

/// A Sonar move from a request: a shot or ping at `cell`, or (Tactics) a
/// move code in `uci` ("a12h", "o2", …).
fn sonar_move(cell: Option<u8>, code: Option<&str>, ping: bool) -> Result<crate::sonar::rules::Move, &'static str> {
    match (cell, code) {
        (Some(c), _) => sonar_shot(c, ping),
        (None, Some(code)) => crate::sonar::rules::Move::parse(code).ok_or("that isn't a Sonar move"),
        (None, None) => Err("send the square to fire at"),
    }
}

/// `POST /api/rooms/:code/move`
pub async fn make_move(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
    Json(req): Json<MoveRequest>,
) -> AppResult<Json<RoomView>> {
    let mut tx = state.pool.begin().await?;
    let mut r = lock(&mut tx, &code).await?;
    let seat = r.seat_of(user.user_id).ok_or(AppError::NotFound)?;
    let now = Utc::now();
    mark_seen(&mut r, seat, now);
    if r.status != "playing" || r.game_over {
        return Err(AppError::Conflict("there's no game in progress".into()));
    }
    if r.timed_out(now).is_some() {
        return lost_on_time(&state, tx, &mut r, now).await;
    }
    if !r.ready() {
        let wait = if matches!(r.game(), Game::Memory | Game::Picross) { "wait until both players pick their powers" } else { "wait until both fleets are hidden" };
        return Err(AppError::Conflict(wait.into()));
    }
    if r.game() == Game::Picross {
        return picross_move(&state, tx, r, seat, req.uci.as_deref()).await;
    }
    if r.game() == Game::BlockDrop {
        return block_move(&state, tx, r, seat, req.uci.as_deref()).await;
    }
    let board = r.state(0).map_err(|e| AppError::Internal(anyhow::anyhow!(e)))?;
    if seat_of(board.next, r.first_seat as u8) != seat {
        return Err(AppError::Conflict("it's your friend's turn".into()));
    }
    r.moves = match (r.game(), req.cell, req.uci.as_deref()) {
        (Game::Sonar, cell, code) => sonar_move(cell, code, req.ping.unwrap_or(false)).and_then(|m| {
            play_sonar(
                &r.moves,
                [r.host_fleet.as_deref().unwrap_or_default(), r.guest_fleet.as_deref().unwrap_or_default()],
                r.first_seat as u8,
                r.sonar_setup(),
                m,
            )
        }),
        (Game::Chess, _, Some(uci)) => play_uci(&r.moves, uci),
        (Game::Chess, _, None) => Err("send a chess move as uci"),
        (Game::Checkers, _, Some(mv)) => play_checkers(&r.moves, mv),
        (Game::Checkers, _, None) => Err("send a checkers move as uci, e.g. 11-15"),
        (Game::Memory, cell, code) => play_memory(&r, cell, code),
        (g, Some(cell), _) => play(g, &r.moves, cell),
        (_, None, _) => Err("send the cell to play"),
    }
    .map_err(|e| AppError::Validation(e.into()))?;
    r.draw_offer = None;
    let after = r.state(0).map_err(|e| AppError::Internal(anyhow::anyhow!(e)))?;
    if after.outcome != Outcome::Ongoing {
        if r.game() == Game::Memory {
            record_memory(&mut tx, &r).await?;
        }
        end_game(&mut tx, &mut r, after.outcome).await?;
    }
    save(&mut tx, &r).await?;
    let r = committed(&state, tx, r.id).await?;
    Ok(Json(view_with(&state.pool, &r, seat, true).await?))
}

/// A Pixel Picross race move: a batch of fills ("f12 f13") or a power
/// ("power:fog"). No turns: both seats send whenever they like, and the row
/// lock puts their moves in order.
async fn picross_move(
    state: &AppState,
    mut tx: Transaction<'_, Postgres>,
    mut r: Room,
    seat: Seat,
    code: Option<&str>,
) -> AppResult<Json<RoomView>> {
    let action = pr::parse_action(code.ok_or_else(|| AppError::Validation("send fills as uci, e.g. f12 f13".into()))?)
        .map_err(|e| AppError::Validation(e.into()))?;
    let mut race = r
        .picross_race()
        .map_err(|e| AppError::Internal(anyhow::anyhow!(e)))?
        .ok_or_else(|| AppError::Conflict("the race hasn't started yet".into()))?;
    let now = Utc::now().timestamp_millis();
    match action {
        pr::Action::Fill(cells) => race.fill(seat, &cells, now).map(|_| ()),
        pr::Action::Power(p) => race.power(seat, p, now, &mut rand::thread_rng()),
    }
    .map_err(|e| AppError::Conflict(e.into()))?;
    r.picross_race = Some(serde_json::to_string(&race).map_err(|e| AppError::Internal(e.into()))?);
    let after = r.state(0).map_err(|e| AppError::Internal(anyhow::anyhow!(e)))?;
    if after.outcome != Outcome::Ongoing {
        record_picross(&mut tx, &r, &race).await?;
        end_game(&mut tx, &mut r, after.outcome).await?;
    }
    save(&mut tx, &r).await?;
    let r = committed(&state, tx, r.id).await?;
    Ok(Json(view(&state.pool, &r, seat).await?))
}

/// A Block Drop versus batch: "u<tick> <tick>.<code> ...". No turns: both
/// seats send whenever they like, and the row lock puts them in order. A
/// seat that stopped sending is moved on first. A refused batch whose
/// message starts with "resync" means: pick your game up from the room.
async fn block_move(
    state: &AppState,
    mut tx: Transaction<'_, Postgres>,
    mut r: Room,
    seat: Seat,
    code: Option<&str>,
) -> AppResult<Json<RoomView>> {
    let batch = bd::parse_batch(code.ok_or_else(|| AppError::Validation("send inputs as uci, e.g. u300 12.4".into()))?)
        .map_err(|e| AppError::Validation(e.message().into()))?;
    let mut v = r
        .block_versus()
        .map_err(|e| AppError::Internal(anyhow::anyhow!(e)))?
        .ok_or_else(|| AppError::Conflict("the game hasn't started yet".into()))?;
    let now = Utc::now().timestamp_millis();
    // The random gaps are picked here, before any await (ThreadRng isn't Send).
    let (caught_up, result) = {
        let mut rng = rand::thread_rng();
        let caught_up = v.catch_up(now, &mut rng);
        (caught_up, v.batch(seat, &batch, now, &mut rng))
    };
    // Keep what changed even when the batch is refused (catch-up, resync count).
    if caught_up || result.is_ok() || matches!(result, Err(bd::BatchError::Resync | bd::BatchError::WrongJunk)) {
        r.block_versus = Some(serde_json::to_string(&v).map_err(|e| AppError::Internal(e.into()))?);
        let after = r.state(0).map_err(|e| AppError::Internal(anyhow::anyhow!(e)))?;
        if after.outcome != Outcome::Ongoing {
            record_block(&mut tx, &r, &v).await?;
            end_game(&mut tx, &mut r, after.outcome).await?;
        }
        save(&mut tx, &r).await?;
        tx.commit().await?;
        let _ = state.room_news.send(r.id);
    }
    if let Err(e) = result {
        // Malformed batches are the sender's mistake; the rest are timing.
        return Err(match e {
            bd::BatchError::BadInputs | bd::BatchError::TooLong => AppError::Validation(e.message().into()),
            _ => AppError::Conflict(e.message().into()),
        });
    }
    let r = reload(&state.pool, r.id).await?;
    Ok(Json(view(&state.pool, &r, seat).await?))
}

/// Save a finished versus game for both players (stats, achievements).
async fn record_block(tx: &mut Transaction<'_, Postgres>, r: &Room, v: &Versus) -> AppResult<()> {
    for (seat, user) in [(1u8, Some(r.host_id)), (2u8, r.guest_id)] {
        let Some(user) = user else { continue };
        let side = &v.sides[usize::from(seat) - 1];
        let int = |n: u32| n.min(i32::MAX as u32) as i32;
        sqlx::query(
            r#"INSERT INTO block_drop_matches (user_id, room_id, won, score, lines, sent, max_chain)
               VALUES ($1, $2, $3, $4, $5, $6, $7)"#,
        )
        .bind(user)
        .bind(r.id)
        .bind(v.winner == Some(seat))
        .bind(side.game.s.score.clamp(0, i64::from(i32::MAX)) as i32)
        .bind(int(side.game.s.lines))
        .bind(int(side.sent))
        .bind(int(side.game.s.max_chain))
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Save a finished race for both players (stats, quests).
async fn record_picross(tx: &mut Transaction<'_, Postgres>, r: &Room, race: &Race) -> AppResult<()> {
    for (seat, user) in [(1u8, Some(r.host_id)), (2u8, r.guest_id)] {
        let Some(user) = user else { continue };
        let side = &race.sides[usize::from(seat) - 1];
        let won = race.winner == Some(seat);
        let time_ms = side.done_at.map(|t| (t - race.start).clamp(0, i64::from(i32::MAX)) as i32);
        sqlx::query(
            r#"INSERT INTO picross_races (user_id, room_id, mode, size, won, time_ms, mistakes, powers)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#,
        )
        .bind(user)
        .bind(r.id)
        .bind(race.mode.as_str())
        .bind(i16::from(race.n))
        .bind(won)
        .bind(time_ms)
        .bind(side.mistakes.min(i16::MAX as u16) as i16)
        .bind(side.used.len() as i16)
        .execute(&mut **tx)
        .await?;
        crate::quests::api::record(tx, user, &[crate::quests::Event::PicrossRace { won }]).await?;
    }
    Ok(())
}

/// A Memory Match move: flip `cell`, or a code in `uci` ("12", "swap:3,7").
fn play_memory(r: &Room, cell: Option<u8>, code: Option<&str>) -> Result<String, &'static str> {
    let mut g = r.memory_game()?.ok_or("wait until both players pick their powers")?;
    let action = match (cell, code) {
        (Some(c), _) => mm::Action::Flip(usize::from(c)),
        (None, Some(code)) => mm::Action::parse(code)?,
        (None, None) => return Err("send the card to flip"),
    };
    g.play(action)?;
    Ok(g.move_string())
}

/// Save a finished Memory Match game for both players (stats, quests).
async fn record_memory(tx: &mut Transaction<'_, Postgres>, r: &Room) -> AppResult<()> {
    let g = r
        .memory_game()
        .map_err(|e| AppError::Internal(anyhow::anyhow!(e)))?
        .ok_or_else(|| AppError::Internal(anyhow::anyhow!("no Memory Match game")))?;
    for (seat, user) in [(1u8, Some(r.host_id)), (2u8, r.guest_id)] {
        let (Some(user), Some(player)) = (user, r.memory_player(seat)) else { continue };
        let result = crate::memory::api::result_for(&g, player);
        crate::memory::api::record_game(tx, Some(r.id), None, user, &g, player, result).await?;
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KitRequest {
    /// Three different power ids, e.g. "shuffle,swap,peek".
    pub kit: String,
}

/// `POST /api/rooms/:code/kit`: bring 3 powers into this Chaos game
/// (Memory Match, Echo Rally or a Pixel Picross race).
pub async fn kit(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
    Json(req): Json<KitRequest>,
) -> AppResult<Json<RoomView>> {
    let game = {
        let code = clean_code(&code).ok_or(AppError::NotFound)?;
        let g: String = sqlx::query_scalar("SELECT game FROM online_rooms WHERE code = $1")
            .bind(code)
            .fetch_optional(&state.pool)
            .await?
            .ok_or(AppError::NotFound)?;
        Game::parse(&g).ok_or(AppError::NotFound)?
    };
    let kit_code = if game == Game::EchoRally {
        let kit = rally::parse_kit(&req.kit).map_err(|e| AppError::Validation(e.into()))?;
        crate::echo_rally::api::check_owned(&state.pool, user.user_id, &kit).await?;
        rally::kit_code(&kit)
    } else if game == Game::Picross {
        let kit = pr::parse_kit(&req.kit).map_err(|e| AppError::Validation(e.into()))?;
        crate::pixel_picross::api::check_owned_powers(&state.pool, user.user_id, &kit).await?;
        pr::kit_code(&kit)
    } else {
        let kit = mm::parse_kit(&req.kit).map_err(|e| AppError::Validation(e.into()))?;
        crate::memory::api::check_owned(&state.pool, user.user_id, &kit).await?;
        mm::kit_code(&kit)
    };
    let mut tx = state.pool.begin().await?;
    let mut r = lock(&mut tx, &code).await?;
    let seat = r.seat_of(user.user_id).ok_or(AppError::NotFound)?;
    let chaos = match r.game() {
        Game::Memory => r.memory_mode() == mm::Mode::Chaos,
        Game::EchoRally => r.rally_mode == "chaos",
        Game::Picross => r.picross_mode() == pr::Mode::Chaos,
        _ => false,
    };
    if !chaos || r.status != "playing" || r.game_over {
        return Err(AppError::Conflict("there's no Chaos game to bring powers to".into()));
    }
    let now = Utc::now();
    if r.timed_out(now).is_some() {
        return lost_on_time(&state, tx, &mut r, now).await;
    }
    let slot = if seat == 1 { &mut r.host_kit } else { &mut r.guest_kit };
    if slot.is_some() {
        return Err(AppError::Conflict("you already picked your powers".into()));
    }
    *slot = Some(kit_code);
    mark_seen(&mut r, seat, Utc::now());
    save(&mut tx, &r).await?;
    let r = committed(&state, tx, r.id).await?;
    Ok(Json(view(&state.pool, &r, seat).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignalRequest {
    /// `{ gen, kind: "offer" | "answer" | "restart", sdp?, n? }`
    pub signal: serde_json::Value,
}

/// `POST /api/rooms/:code/signal`: pass a WebRTC link message to the other
/// seat (Echo Rally). It replaces this seat's last one and wakes the other
/// screen's long-poll.
pub async fn signal(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
    Json(req): Json<SignalRequest>,
) -> AppResult<Json<RoomView>> {
    let mut tx = state.pool.begin().await?;
    let mut r = lock(&mut tx, &code).await?;
    let seat = r.seat_of(user.user_id).ok_or(AppError::NotFound)?;
    if r.game() != Game::EchoRally || r.status != "playing" {
        return Err(AppError::Conflict("there's no Echo Rally game to link up".into()));
    }
    let text = rally::clean_signal(seat, &req.signal).map_err(|e| AppError::Validation(e.into()))?;
    if seat == 1 {
        r.host_signal = Some(text);
    } else {
        r.guest_signal = Some(text);
    }
    mark_seen(&mut r, seat, Utc::now());
    save(&mut tx, &r).await?;
    let r = committed(&state, tx, r.id).await?;
    Ok(Json(view(&state.pool, &r, seat).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScoreRequest {
    /// The game this report is for (a late report can't end the next one).
    pub game_no: i16,
    /// Final points: [host, guest].
    pub score: [u32; 2],
}

/// `POST /api/rooms/:code/score`: report how an Echo Rally game ended. It
/// counts once both seats report the same score; if they disagree, the game
/// is played again with a new seed.
pub async fn score(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
    Json(req): Json<ScoreRequest>,
) -> AppResult<Json<RoomView>> {
    let mut tx = state.pool.begin().await?;
    let mut r = lock(&mut tx, &code).await?;
    let seat = r.seat_of(user.user_id).ok_or(AppError::NotFound)?;
    if r.game() != Game::EchoRally || r.status != "playing" || r.game_over || req.game_no != r.game_no {
        return Err(AppError::Conflict("that game is already over".into()));
    }
    if !r.ready() {
        return Err(AppError::Conflict("wait until both players pick their powers".into()));
    }
    if !rally::final_ok(req.score, r.rally_target as u32) {
        return Err(AppError::Validation("that can't be a final score".into()));
    }
    let report = Some(rally::report_code(req.score));
    if seat == 1 {
        r.host_report = report;
    } else {
        r.guest_report = report;
    }
    match rally::settle(r.host_report.as_deref(), r.guest_report.as_deref()) {
        Settle::Waiting => {}
        Settle::Agreed(s) => {
            r.moves = rally::report_code(s);
            let outcome = rally::outcome(s, r.first_seat as u8);
            end_game(&mut tx, &mut r, outcome).await?;
        }
        Settle::Disagree => {
            r.host_report = None;
            r.guest_report = None;
            r.rally_restarts = r.rally_restarts.saturating_add(1);
            r.new_sonar_seed();
        }
    }
    mark_seen(&mut r, seat, Utc::now());
    save(&mut tx, &r).await?;
    let r = committed(&state, tx, r.id).await?;
    Ok(Json(view(&state.pool, &r, seat).await?))
}

/// Count a finished game in the series; finish the series when decided.
async fn end_game(tx: &mut Transaction<'_, Postgres>, r: &mut Room, outcome: Outcome) -> AppResult<()> {
    r.game_over = true;
    r.draw_offer = None;
    let mut s = r.series();
    s.record(outcome, r.first_seat as u8);
    r.host_wins = i16::from(s.wins[0]);
    r.guest_wins = i16::from(s.wins[1]);
    r.draws = i16::from(s.draws);
    if let Some(w) = s.winner() {
        r.winner = Some(i16::from(w));
        r.status = "finished".into();
        pay_if_decided(tx, r).await?;
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawRequest {
    /// "offer", "accept" or "decline".
    pub action: String,
}

/// `POST /api/rooms/:code/draw`: offer a draw, or answer the other player's offer (chess).
pub async fn draw(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
    Json(req): Json<DrawRequest>,
) -> AppResult<Json<RoomView>> {
    let mut tx = state.pool.begin().await?;
    let mut r = lock(&mut tx, &code).await?;
    let seat = r.seat_of(user.user_id).ok_or(AppError::NotFound)?;
    if r.game() != Game::Chess || r.status != "playing" || r.game_over {
        return Err(AppError::Conflict("there's no chess game to draw".into()));
    }
    let theirs = r.draw_offer.is_some_and(|s| s != i16::from(seat));
    match req.action.as_str() {
        "offer" => r.draw_offer = Some(i16::from(seat)),
        "accept" if theirs => end_game(&mut tx, &mut r, Outcome::Draw).await?,
        "decline" if theirs => r.draw_offer = None,
        "accept" | "decline" => return Err(AppError::Conflict("there's no draw offer to answer".into())),
        _ => return Err(AppError::Validation("action must be offer, accept or decline".into())),
    }
    mark_seen(&mut r, seat, Utc::now());
    save(&mut tx, &r).await?;
    let r = committed(&state, tx, r.id).await?;
    Ok(Json(view(&state.pool, &r, seat).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleetRequest {
    /// Fleet code, e.g. "a1h a3h a5h a7h a9h".
    pub fleet: String,
}

/// `POST /api/rooms/:code/fleet`: hide your Sonar fleet for this game.
pub async fn fleet(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
    Json(req): Json<FleetRequest>,
) -> AppResult<Json<RoomView>> {
    let fleet = crate::sonar::rules::Fleet::parse(&req.fleet).map_err(|e| AppError::Validation(e.text().into()))?;
    let mut tx = state.pool.begin().await?;
    let mut r = lock(&mut tx, &code).await?;
    let seat = r.seat_of(user.user_id).ok_or(AppError::NotFound)?;
    if r.game() != Game::Sonar || r.status != "playing" || r.game_over {
        return Err(AppError::Conflict("there's no Sonar game to place a fleet in".into()));
    }
    if r.sonar_mode != "tactics" && !fleet.mines.is_empty() {
        return Err(AppError::Validation("mines are only for Tactics games".into()));
    }
    let now = Utc::now();
    if r.timed_out(now).is_some() {
        return lost_on_time(&state, tx, &mut r, now).await;
    }
    let slot = if seat == 1 { &mut r.host_fleet } else { &mut r.guest_fleet };
    if slot.is_some() {
        return Err(AppError::Conflict("your fleet is already hidden".into()));
    }
    *slot = Some(fleet.code());
    mark_seen(&mut r, seat, Utc::now());
    save(&mut tx, &r).await?;
    let r = committed(&state, tx, r.id).await?;
    Ok(Json(view(&state.pool, &r, seat).await?))
}

/// `POST /api/rooms/:code/next`: start the next game of the series.
pub async fn next_game(State(state): State<AppState>, user: AuthUser, Path(code): Path<String>) -> AppResult<Json<RoomView>> {
    let mut tx = state.pool.begin().await?;
    let mut r = lock(&mut tx, &code).await?;
    let seat = r.seat_of(user.user_id).ok_or(AppError::NotFound)?;
    if r.status == "playing" && r.game_over {
        r.reset_game();
        r.game_no += 1;
        r.first_seat = 3 - r.first_seat;
        save(&mut tx, &r).await?;
    }
    let r = committed(&state, tx, r.id).await?;
    Ok(Json(view(&state.pool, &r, seat).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmoteRequest {
    pub emote: String,
}

/// `POST /api/rooms/:code/emote`: 👋 😀 😮 😢 🔥 for the other screen.
pub async fn emote(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
    Json(req): Json<EmoteRequest>,
) -> AppResult<Json<RoomView>> {
    if !EMOTES.contains(&req.emote.as_str()) {
        return Err(AppError::Validation("unknown emote".into()));
    }
    let mut tx = state.pool.begin().await?;
    let mut r = lock(&mut tx, &code).await?;
    let seat = r.seat_of(user.user_id).ok_or(AppError::NotFound)?;
    let now = Utc::now();
    // At most one emote a second per player.
    let last = if seat == 1 { r.host_emote_at } else { r.guest_emote_at };
    if last.is_some_and(|t| (now - t).num_milliseconds() < 1000) {
        return Err(AppError::Conflict("slow down a little".into()));
    }
    if seat == 1 {
        r.host_emote = Some(req.emote);
        r.host_emote_at = Some(now);
    } else {
        r.guest_emote = Some(req.emote);
        r.guest_emote_at = Some(now);
    }
    mark_seen(&mut r, seat, now);
    save(&mut tx, &r).await?;
    let r = committed(&state, tx, r.id).await?;
    Ok(Json(view(&state.pool, &r, seat).await?))
}

/// `POST /api/rooms/:code/leave`: give up (the other player wins the series).
pub async fn leave(State(state): State<AppState>, user: AuthUser, Path(code): Path<String>) -> AppResult<Json<RoomView>> {
    let mut tx = state.pool.begin().await?;
    let mut r = lock(&mut tx, &code).await?;
    let seat = r.seat_of(user.user_id).ok_or(AppError::NotFound)?;
    match r.status.as_str() {
        "waiting" => {
            r.status = "abandoned".into();
        }
        "playing" => {
            r.status = "abandoned".into();
            r.winner = Some(i16::from(3 - seat));
            pay_if_decided(&mut tx, &mut r).await?;
        }
        _ => {}
    }
    save(&mut tx, &r).await?;
    let r = committed(&state, tx, r.id).await?;
    Ok(Json(view(&state.pool, &r, seat).await?))
}

/// `POST /api/rooms/:code/rematch`: when both ask, a new series starts.
pub async fn rematch(State(state): State<AppState>, user: AuthUser, Path(code): Path<String>) -> AppResult<Json<RoomView>> {
    let mut tx = state.pool.begin().await?;
    let mut r = lock(&mut tx, &code).await?;
    let seat = r.seat_of(user.user_id).ok_or(AppError::NotFound)?;
    if r.status != "finished" {
        return Err(AppError::Conflict("the series isn't over yet".into()));
    }
    if seat == 1 {
        r.host_rematch = true;
    } else {
        r.guest_rematch = true;
    }
    if r.host_rematch && r.guest_rematch {
        r.status = "playing".into();
        r.reset_game();
        r.game_no = 1;
        r.first_seat = 3 - r.first_seat;
        r.host_wins = 0;
        r.guest_wins = 0;
        r.draws = 0;
        r.winner = None;
        r.rewarded = false;
        r.host_rematch = false;
        r.guest_rematch = false;
    }
    mark_seen(&mut r, seat, Utc::now());
    save(&mut tx, &r).await?;
    let r = committed(&state, tx, r.id).await?;
    Ok(Json(view(&state.pool, &r, seat).await?))
}

#[derive(Deserialize)]
pub struct BoardQuery {
    pub game: String,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct OnlineEntry {
    pub rank: i64,
    pub username: String,
    pub wins: i64,
    pub played: i64,
    pub avatar: Option<serde_json::Value>,
}

/// `GET /api/rooms/leaderboard?game=connect-four`: most online series won.
pub async fn leaderboard(State(state): State<AppState>, Query(q): Query<BoardQuery>) -> AppResult<Json<Vec<OnlineEntry>>> {
    let game = Game::parse(&q.game).ok_or_else(|| AppError::Validation("unknown game".into()))?;
    Ok(Json(
        sqlx::query_as(
            r#"WITH seats AS (
                   SELECT host_id AS user_id, winner = 1 AS won FROM online_results WHERE game = $1
                   UNION ALL
                   SELECT guest_id, winner = 2 FROM online_results WHERE game = $1 AND guest_id IS NOT NULL
               )
               SELECT ROW_NUMBER() OVER (ORDER BY COUNT(*) FILTER (WHERE s.won) DESC, COUNT(*) ASC) AS rank,
                      u.username, COUNT(*) FILTER (WHERE s.won) AS wins, COUNT(*) AS played,
                      (SELECT a.loadout FROM avatars a WHERE a.user_id = u.id) AS avatar
               FROM seats s JOIN users u ON u.id = s.user_id
               WHERE NOT u.is_guest AND NOT u.hide_on_leaderboards AND u.delete_requested_at IS NULL
               GROUP BY u.id, u.username
               HAVING COUNT(*) FILTER (WHERE s.won) > 0
               ORDER BY rank
               LIMIT 20"#,
        )
        .bind(game.as_str())
        .fetch_all(&state.pool)
        .await?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room() -> Room {
        let t = Utc::now();
        Room {
            id: Uuid::nil(),
            code: "ABCDEF".into(),
            game: "tic-tac-toe".into(),
            best_of: 3,
            host_id: Uuid::from_u128(1),
            guest_id: Some(Uuid::from_u128(2)),
            status: "playing".into(),
            moves: String::new(),
            game_no: 1,
            first_seat: 1,
            host_wins: 0,
            guest_wins: 0,
            draws: 0,
            game_over: false,
            winner: None,
            rewarded: false,
            host_rematch: false,
            guest_rematch: false,
            host_emote: None,
            host_emote_at: None,
            guest_emote: None,
            guest_emote_at: None,
            host_seen: t,
            guest_seen: Some(t),
            version: 1,
            created_at: t,
            draw_offer: None,
            host_fleet: None,
            guest_fleet: None,
            sonar_mode: "classic".into(),
            sonar_seed: 0,
            memory_mode: "classic".into(),
            memory_size: "medium".into(),
            host_kit: None,
            guest_kit: None,
            rally_mode: "classic".into(),
            rally_target: 5,
            host_signal: None,
            guest_signal: None,
            host_report: None,
            guest_report: None,
            rally_restarts: 0,
            picross_mode: "classic".into(),
            picross_size: 10,
            picross_race: None,
            block_versus: None,
            turn_at: t,
            turn_key: String::new(),
            timeout_seat: None,
        }
    }

    #[test]
    fn the_player_to_move_runs_out_of_time() {
        let mut r = room();
        let now = r.turn_at;
        let (who, left) = r.clock(now).unwrap();
        assert_eq!((who, left), (vec![1], TURN_SECS * 1000));
        assert_eq!(r.timed_out(now + chrono::Duration::seconds(TURN_SECS - 1)), None);
        assert_eq!(r.timed_out(now + chrono::Duration::seconds(TURN_SECS + 1)), Some(1));
        // After a move it's the other seat's clock.
        r.moves = "4".into();
        assert_eq!(r.clock(now).unwrap().0, vec![2]);
        // Chess and Checkers get longer.
        r.game = "chess".into();
        r.moves.clear();
        assert_eq!(r.clock(now).unwrap().1, SLOW_TURN_SECS * 1000);
    }

    #[test]
    fn no_clock_while_waiting_after_a_game_or_without_turns() {
        let now = Utc::now();
        let mut w = room();
        w.status = "waiting".into();
        assert!(w.clock(now).is_none());
        let mut over = room();
        over.game_over = true;
        assert!(over.clock(now).is_none());
        let mut rally = room();
        rally.game = "echo-rally".into();
        assert!(rally.clock(now).is_none());
    }

    #[test]
    fn setup_clock_only_forfeits_the_one_who_isnt_ready() {
        let mut r = room();
        r.game = "sonar".into();
        r.sonar_mode = "tactics".into();
        let late = r.turn_at + chrono::Duration::seconds(SETUP_SECS + 1);
        // Neither fleet hidden: nobody loses on time.
        assert_eq!(r.clock(late).unwrap().0, vec![1, 2]);
        assert_eq!(r.timed_out(late), None);
        r.host_fleet = Some("x".into());
        assert_eq!(r.timed_out(late), Some(2));
    }

    #[test]
    fn the_clock_follows_moves_games_and_readiness_not_emotes() {
        let mut r = room();
        let k = r.turn_key();
        r.host_emote = Some("wave".into());
        r.draw_offer = Some(1);
        assert_eq!(r.turn_key(), k);
        r.moves = "0".into();
        assert_ne!(r.turn_key(), k);
        let mut w = room();
        w.status = "waiting".into();
        assert_ne!(w.turn_key(), room().turn_key(), "joining starts the clock");
    }

    #[test]
    fn rally_rooms_wait_for_kits_and_count_the_agreed_score() {
        let mut r = room();
        r.game = "echo-rally".into();
        r.rally_mode = "chaos".into();
        r.rally_target = 7;
        r.first_seat = 2;
        assert!(!r.ready());
        r.host_kit = Some("grow,smash,shield".into());
        r.guest_kit = Some("fog,curve,echo".into());
        r.host_signal = Some(r#"{"gen":2,"kind":"offer","sdp":"v=0"}"#.into());
        assert!(r.ready());
        let s = r.state(2).unwrap();
        assert_eq!(s.outcome, Outcome::Ongoing);
        assert_eq!(s.cells["target"], 7);
        assert_eq!(s.cells["signal"]["gen"], 2);
        // Agreed 4-7: the guest (seat 2) won, and the guest moved first, so P1.
        r.moves = "4-7".into();
        assert_eq!(r.state(1).unwrap().outcome, Outcome::Win(crate::connect_four::board::Player::P1));
        // The next game keeps the link but clears kits and reports.
        r.host_report = Some("4-7".into());
        r.reset_game();
        assert!(!r.ready() && r.host_report.is_none() && r.host_signal.is_some());
    }

    #[test]
    fn rally_players_forfeit_after_thirty_seconds_away() {
        let now = Utc::now();
        let mut r = room();
        r.game = "echo-rally".into();
        r.guest_seen = Some(now - chrono::Duration::seconds(rally::AWAY_SECS + 2));
        assert!(check_away(&mut r, now));
        assert_eq!(r.winner, Some(1));
        let mut other = room();
        other.guest_seen = Some(now - chrono::Duration::seconds(rally::AWAY_SECS + 2));
        assert!(!check_away(&mut other, now), "other games still wait 2 minutes");
    }

    #[test]
    fn memory_rooms_hide_the_layout_and_order_kits_by_who_moves_first() {
        let mut r = room();
        r.game = "memory-match".into();
        r.memory_mode = "chaos".into();
        r.memory_size = "small".into();
        r.sonar_seed = 42;
        r.first_seat = 2;
        assert!(!r.ready());
        let s = r.state(1).unwrap();
        assert_eq!(s.highlight["ready"], serde_json::json!(false));
        assert_eq!(s.cells.as_array().unwrap().len(), 16);
        r.host_kit = Some("shuffle,swap,peek".into());
        r.guest_kit = Some("fog,lock,x-ray".into());
        assert!(r.ready());
        // The guest moves first, so their kit is player 0's.
        let setup = r.memory_setup().unwrap();
        assert_eq!(mm::kit_code(&setup.kits[0]), "fog,lock,x-ray");
        assert_eq!((r.memory_player(2), r.memory_player(1), r.memory_player(0)), (Some(0), Some(1), None));
        let s = r.state(1).unwrap();
        assert!(s.cells.as_array().unwrap().iter().all(|c| c == 0));
        assert_eq!(s.next, crate::connect_four::board::Player::P1);
        // Seat 2 (player 0) flips, peeks are private to the seat that used them.
        assert_eq!(play_memory(&r, None, Some("peek:0,1")), Err("that power isn't in your kit"));
        r.moves = play_memory(&r, None, Some("x-ray:0")).unwrap();
        assert!(r.state(2).unwrap().highlight["reveal"].is_array());
        assert!(r.state(1).unwrap().highlight["reveal"].is_null());
        r.reset_game();
        assert!(!r.ready() && r.moves.is_empty());
    }

    #[test]
    fn picross_races_start_once_ready_and_hide_the_solution() {
        let mut r = room();
        r.game = "pixel-picross".into();
        r.picross_mode = "chaos".into();
        r.picross_size = 5;
        r.sonar_seed = 9;
        r.first_seat = 2;
        let now = Utc::now().timestamp_millis();
        // Chaos: no race until both kits are in.
        assert!(!r.ready());
        assert_eq!(r.picross_race_to_store(now), None);
        assert_eq!(r.state(1).unwrap().cells["phase"], "kits");
        r.host_kit = Some("reveal,freeze,shield".into());
        r.guest_kit = Some("fog,mirror,eraser".into());
        assert!(r.ready());
        r.picross_race = r.picross_race_to_store(now);
        let race = r.picross_race().unwrap().unwrap();
        assert_eq!((race.n, race.start), (5, now + pr::COUNTDOWN_MS));
        assert_eq!(race.sides[1].kit, pr::parse_kit("fog,mirror,eraser").unwrap());
        // Stored once: saving again keeps the same race.
        assert_eq!(r.picross_race_to_store(now + 50_000), r.picross_race);
        let s = r.state(2).unwrap();
        assert_eq!(s.outcome, Outcome::Ongoing);
        assert_eq!(s.cells["phase"], "race");
        assert!(!s.cells.to_string().contains(&race.solution));
        // The guest moved first, so a guest win is P1's.
        let mut won = race.clone();
        let on: Vec<u16> = (0..25).filter(|&c| race.solution.as_bytes()[c as usize] == b'1').collect();
        won.fill(2, &on, race.start).unwrap();
        r.picross_race = Some(serde_json::to_string(&won).unwrap());
        assert_eq!(r.state(1).unwrap().outcome, Outcome::Win(crate::connect_four::board::Player::P1));
        // The next game starts with no race and no kits.
        r.reset_game();
        assert!(r.picross_race.is_none() && !r.ready());
        // A Classic room is ready at once; a waiting room never starts one.
        let mut c = room();
        c.game = "pixel-picross".into();
        assert!(c.picross_race_to_store(now).is_some());
        c.status = "waiting".into();
        assert_eq!(c.picross_race_to_store(now), None);
    }

    #[test]
    fn memory_options_only_for_memory_rooms() {
        assert!(memory_options(Game::Chess, Some("chaos"), None).is_err());
        assert_eq!(memory_options(Game::Chess, None, None), Ok((mm::Mode::Classic, mm::Size::Medium)));
        assert_eq!(memory_options(Game::Memory, Some("chaos"), Some("large")), Ok((mm::Mode::Chaos, mm::Size::Large)));
        assert!(memory_options(Game::Memory, Some("wild"), None).is_err());
        assert!(memory_options(Game::Memory, None, Some("huge")).is_err());
    }

    #[test]
    fn seats_belong_to_the_two_players_only() {
        let r = room();
        assert_eq!(r.seat_of(Uuid::from_u128(1)), Some(1));
        assert_eq!(r.seat_of(Uuid::from_u128(2)), Some(2));
        assert_eq!(r.seat_of(Uuid::from_u128(3)), None);
    }

    #[test]
    fn a_player_away_for_two_minutes_forfeits() {
        let now = Utc::now();
        let mut r = room();
        assert!(!check_away(&mut r, now));
        r.guest_seen = Some(now - chrono::Duration::seconds(AWAY_SECS + 5));
        assert!(check_away(&mut r, now));
        assert_eq!((r.status.as_str(), r.winner), ("abandoned", Some(1)));
        // Waiting rooms never forfeit.
        let mut w = room();
        w.status = "waiting".into();
        w.guest_seen = None;
        assert!(!check_away(&mut w, now));
    }
}
