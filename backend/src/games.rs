//! Game catalog. The server only accepts scores and serves leaderboards for
//! games listed here.
//!
//! Adding a game:
//!   1. Add a `GameInfo` entry below (status `ComingSoon` until it is playable).
//!   2. When it goes live, add a submit handler that computes the score
//!      server-side from player *inputs* (never trust a client-sent score),
//!      and route it at `POST /api/games/<id>/scores`.
//! Leaderboards and history work automatically for every game in this list.

use axum::Json;
use serde::Serialize;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GameStatus {
    Live,
    /// No game is planned on the hub right now; the next one starts here.
    #[allow(dead_code)]
    ComingSoon,
}

/// How a game's leaderboard ranks players.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Ranking {
    /// Best single score.
    Best,
    /// Points added up (rows store a running total; `gained` holds each step).
    Total,
}

#[derive(Debug, Clone, Serialize)]
pub struct GameInfo {
    pub id: &'static str,
    pub title: &'static str,
    pub status: GameStatus,
    pub ranking: Ranking,
    /// Boards (`scores.level`) that pay weekly prizes; empty = the whole game.
    #[serde(skip)]
    pub prize_boards: &'static [i32],
}

pub const SLING_SQUAD: &str = "sling-squad";

pub const GAMES: &[GameInfo] = &[
    GameInfo {
        id: SLING_SQUAD,
        title: "Sling Squad",
        status: GameStatus::Live,
        ranking: Ranking::Best,
        prize_boards: &[],
    },
    GameInfo {
        id: "connect-four",
        title: "Connect Four",
        status: GameStatus::Live,
        ranking: Ranking::Total,
        prize_boards: &[],
    },
    GameInfo {
        id: "tic-tac-toe",
        title: "Tic-Tac-Toe",
        status: GameStatus::Live,
        ranking: Ranking::Total,
        prize_boards: &[],
    },
    GameInfo {
        id: "whack-a-mole",
        title: "Whack-a-Mole",
        status: GameStatus::Live,
        ranking: Ranking::Best,
        // Classic, Frenzy, Survival.
        prize_boards: &[1, 2, 3, 5],
    },
    GameInfo {
        id: "minefield",
        title: "Minefield",
        status: GameStatus::Live,
        ranking: Ranking::Best,
        // Beginner, Intermediate, Expert.
        prize_boards: &[1, 2, 3],
    },
    GameInfo {
        id: "2048",
        title: "2048",
        status: GameStatus::Live,
        ranking: Ranking::Best,
        // Classic, Big, Tiny.
        prize_boards: &[1, 2, 3],
    },
    GameInfo {
        id: "chess",
        title: "Chess",
        status: GameStatus::Live,
        ranking: Ranking::Total,
        prize_boards: &[],
    },
    GameInfo {
        id: "snake-signal",
        title: "Snake Signal",
        status: GameStatus::Live,
        ranking: Ranking::Best,
        prize_boards: &[1, 2],
    },
    GameInfo {
        id: "brick-breaker",
        title: "Brick Breaker",
        status: GameStatus::Live,
        ranking: Ranking::Best,
        // Endless and Campaign.
        prize_boards: &[1, 2],
    },
    GameInfo {
        id: "signal-flap",
        title: "Signal Flap",
        status: GameStatus::Live,
        ranking: Ranking::Best,
        prize_boards: &[1],
    },
    GameInfo {
        id: "echo-rally",
        title: "Echo Rally",
        status: GameStatus::Live,
        ranking: Ranking::Total,
        // The one vs Zero-Bot board (running total of points).
        prize_boards: &[1],
    },
    GameInfo {
        id: "pixel-picross",
        title: "Pixel Picross",
        status: GameStatus::Live,
        ranking: Ranking::Best,
        // Random boards: 10x10, 15x15 and 20x20 (the fastest solve scores most).
        prize_boards: &[1, 2, 3],
    },
    GameInfo {
        id: "block-drop",
        title: "Block Drop",
        status: GameStatus::Live,
        ranking: Ranking::Best,
        // The Endless board (best score of a replayed run).
        prize_boards: &[1],
    },
    GameInfo {
        id: "memory-match",
        title: "Memory Match",
        // No scores (vs Zero-Bot or in rooms): its board is the online rooms leaderboard.
        status: GameStatus::Live,
        ranking: Ranking::Best,
        prize_boards: &[],
    },
    GameInfo {
        id: "sudoku",
        title: "Sudoku",
        status: GameStatus::Live,
        ranking: Ranking::Best,
        // Easy, Medium, Hard, Expert.
        prize_boards: &[1, 2, 3, 4],
    },
    GameInfo {
        id: "sonar",
        title: "Sonar",
        status: GameStatus::Live,
        ranking: Ranking::Total,
        prize_boards: &[],
    },
    GameInfo {
        id: "checkers",
        title: "Checkers",
        status: GameStatus::Live,
        ranking: Ranking::Total,
        prize_boards: &[],
    },
];

pub fn find(id: &str) -> Option<&'static GameInfo> {
    GAMES.iter().find(|g| g.id == id)
}

/// Resolve a game id from the URL, rejecting unknown games with 404.
pub fn require(id: &str) -> AppResult<&'static GameInfo> {
    find(id).ok_or(AppError::NotFound)
}

pub async fn list() -> Json<&'static [GameInfo]> {
    Json(GAMES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_url_safe() {
        for (i, g) in GAMES.iter().enumerate() {
            assert!(!g.id.is_empty() && g.id.len() <= 64);
            assert!(g
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'));
            assert!(GAMES[i + 1..].iter().all(|o| o.id != g.id), "duplicate id {}", g.id);
        }
    }

    #[test]
    fn unknown_games_are_rejected() {
        assert!(require(SLING_SQUAD).is_ok());
        assert!(require("connect-four").is_ok());
        assert!(require("tic-tac-toe").is_ok());
        assert!(require("whack-a-mole").is_ok());
        assert!(require("minefield").is_ok());
        assert!(require("2048").is_ok());
        assert!(require("snake-signal").is_ok());
        assert!(require("checkers").is_ok());
        assert!(require("sudoku").is_ok());
        assert!(require("memory-match").is_ok());
        assert!(require("brick-breaker").is_ok());
        assert!(require("signal-flap").is_ok());
        assert!(require("echo-rally").is_ok());
        assert!(require("pixel-picross").is_ok());
        assert!(require("block-drop").is_ok());
        assert!(require("../etc").is_err());
        assert!(require("").is_err());
    }
}
