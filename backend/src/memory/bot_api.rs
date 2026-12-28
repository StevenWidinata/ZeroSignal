//! Memory Match against Zero-Bot: one game, the player moves first, most
//! pairs wins (equal pairs is a draw). The server plays the bot's turns
//! right after the player's move and sends every bot step back so the
//! screen can show them one by one. Wins pay coins by level, and every
//! finished game counts like a room game (stats, achievements, quests).

use axum::extract::{Path, State};
use axum::Json;
use rand::seq::SliceRandom;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::ai::{self, Level, Memory};
use super::rules::{self as mm, Action, Game, Mode, Power, Setup, Size};
use crate::auth::jwt::AuthUser;
use crate::economy::{self, game_xp, GameResult, Granted, Reward};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// The player is seat 0 (moves first); Zero-Bot is seat 1.
const PLAYER: usize = 0;
const BOT: usize = 1;
/// Bot actions in one reply at most (a long run of pairs plus powers).
const MAX_BOT_STEPS: usize = 200;

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    level: String,
    mode: String,
    size: String,
    seed: i64,
    kit_player: String,
    kit_bot: String,
    moves: String,
    memory: sqlx::types::Json<Memory>,
    status: String,
}

const COLUMNS: &str = "id, level, mode, size, seed, kit_player, kit_bot, moves, memory, status";

fn internal(e: &str) -> AppError {
    AppError::Internal(anyhow::anyhow!("memory bot game: {e}"))
}

impl Row {
    fn level(&self) -> Level {
        Level::parse(&self.level).unwrap_or(Level::Easy)
    }

    fn setup(&self) -> AppResult<Setup> {
        let kit = |s: &str| if s.is_empty() { Ok(vec![]) } else { mm::parse_kit(s) };
        Ok(Setup {
            size: Size::parse(&self.size).ok_or_else(|| internal("size"))?,
            mode: Mode::parse(&self.mode).ok_or_else(|| internal("mode"))?,
            seed: self.seed as u32,
            kits: [kit(&self.kit_player).map_err(internal)?, kit(&self.kit_bot).map_err(internal)?],
        })
    }

    fn game(&self) -> AppResult<Game> {
        Game::replay(self.setup()?, &self.moves).map_err(internal)
    }
}

/// Coins for beating each level.
pub fn win_coins(level: Level) -> i64 {
    match level {
        Level::Easy => 8,
        Level::Medium => 20,
        Level::Hard => 40,
        Level::Master => 90,
    }
}

pub fn reward(level: Level, result: GameResult) -> Reward {
    let coins = if result == GameResult::Win { win_coins(level) } else { 0 };
    Reward { coins, tokens: 0, xp: game_xp(result, level.mult()) }
}

#[derive(Serialize)]
pub struct BotView {
    pub id: Uuid,
    pub level: Level,
    /// active | won | lost | drawn | resigned
    pub status: String,
    /// The board as the player sees it (`Game::view`).
    pub board: Value,
    /// In a move reply: the board right after your action (with your Peek
    /// / X-Ray look), then after each of Zero-Bot's actions, in order.
    pub steps: Vec<Value>,
    /// Only in the reply that finished the game.
    pub rewards: Option<Granted>,
}

/// `reveal`: keep the player's Peek / X-Ray look (only in the answer to that move).
fn view(row: &Row, g: &Game, steps: Vec<Value>, rewards: Option<Granted>, reveal: bool) -> BotView {
    let mut board = g.view(Some(PLAYER));
    if !reveal {
        board["reveal"] = Value::Null;
    }
    BotView { id: row.id, level: row.level(), status: row.status.clone(), board, steps, rewards }
}

/// Zero-Bot plays until its turn ends (or the game does). Returns the board
/// the player sees after each of its actions.
fn bot_turns(g: &mut Game, mem: &mut Memory, level: Level) -> Vec<Value> {
    let mut rng = rand::thread_rng();
    let mut steps = vec![];
    mem.observe(g, BOT, level, &mut rng);
    while !g.is_over() && g.turn == BOT && steps.len() < MAX_BOT_STEPS {
        let a = ai::choose(g, BOT, mem, level, &mut rng);
        if g.play(a).is_err() {
            // A power that doesn't fit right now: flip a card instead.
            let locked = g.locked_for(BOT);
            let options: Vec<usize> = g.face_down().into_iter().filter(|i| !locked.contains(i)).collect();
            let Some(&f) = options.choose(&mut rng) else { break };
            if g.play(Action::Flip(f)).is_err() {
                break;
            }
        }
        mem.observe(g, BOT, level, &mut rng);
        steps.push(g.view(Some(PLAYER)));
    }
    steps
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartRequest {
    /// easy | medium | hard | master
    pub level: String,
    /// classic (default) | chaos
    #[serde(default)]
    pub mode: Option<String>,
    /// small | medium (default) | large
    #[serde(default)]
    pub size: Option<String>,
    /// Chaos: your 3 powers, e.g. "shuffle,swap,peek".
    #[serde(default)]
    pub kit: Option<String>,
}

/// `POST /api/games/memory-match/bot`: a new game (ends any unfinished one).
pub async fn start(State(state): State<AppState>, user: AuthUser, Json(req): Json<StartRequest>) -> AppResult<Json<BotView>> {
    let level = Level::parse(&req.level).ok_or_else(|| AppError::Validation("level must be easy, medium, hard or master".into()))?;
    let mode = Mode::parse(req.mode.as_deref().unwrap_or("classic")).ok_or_else(|| AppError::Validation("mode must be classic or chaos".into()))?;
    let size = Size::parse(req.size.as_deref().unwrap_or("medium")).ok_or_else(|| AppError::Validation("size must be small, medium or large".into()))?;
    let kit_player = match (mode, req.kit.as_deref()) {
        (Mode::Chaos, Some(k)) => {
            let kit = mm::parse_kit(k).map_err(|e| AppError::Validation(e.into()))?;
            super::api::check_owned(&state.pool, user.user_id, &kit).await?;
            mm::kit_code(&kit)
        }
        (Mode::Chaos, None) => return Err(AppError::Validation("pick 3 powers for a Chaos game".into())),
        (Mode::Classic, Some(_)) => return Err(AppError::Validation("Classic games have no powers".into())),
        (Mode::Classic, None) => String::new(),
    };
    let (seed, kit_bot) = {
        let mut rng = rand::thread_rng();
        let kit = if mode == Mode::Chaos {
            let mut all = Power::ALL.to_vec();
            all.shuffle(&mut rng);
            mm::kit_code(&all[..mm::KIT_SIZE])
        } else {
            String::new()
        };
        (i64::from(rng.gen::<u32>()), kit)
    };
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE memory_bot_games SET status = 'resigned', finished_at = now() WHERE user_id = $1 AND status = 'active'")
        .bind(user.user_id)
        .execute(&mut *tx)
        .await?;
    let row: Row = sqlx::query_as(&format!(
        "INSERT INTO memory_bot_games (user_id, level, mode, size, seed, kit_player, kit_bot) VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING {COLUMNS}"
    ))
    .bind(user.user_id)
    .bind(level.as_str())
    .bind(mode.as_str())
    .bind(size.as_str())
    .bind(seed)
    .bind(&kit_player)
    .bind(&kit_bot)
    .fetch_one(&mut *tx)
    .await?;
    let g = row.game()?;
    tx.commit().await?;
    Ok(Json(view(&row, &g, vec![], None, false)))
}

/// `GET /api/games/memory-match/bot/active`: your unfinished game, if any.
pub async fn active(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Option<BotView>>> {
    let row: Option<Row> = sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM memory_bot_games WHERE user_id = $1 AND status = 'active' ORDER BY created_at DESC LIMIT 1"
    ))
    .bind(user.user_id)
    .fetch_optional(&state.pool)
    .await?;
    match row {
        Some(r) => {
            let g = r.game()?;
            Ok(Json(Some(view(&r, &g, vec![], None, false))))
        }
        None => Ok(Json(None)),
    }
}

/// Save a finished game: status, the history row (stats, achievements,
/// quests) and the reward. A resign is a loss.
async fn finish(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, user_id: Uuid, row: &mut Row, g: &Game, resigned: bool) -> AppResult<Granted> {
    let result = if resigned { GameResult::Loss } else { super::api::result_for(g, PLAYER) };
    row.status = match result {
        _ if resigned => "resigned",
        GameResult::Win => "won",
        GameResult::Loss => "lost",
        GameResult::Draw => "drawn",
    }
    .into();
    sqlx::query("UPDATE memory_bot_games SET status = $2, finished_at = now() WHERE id = $1")
        .bind(row.id)
        .bind(&row.status)
        .execute(&mut **tx)
        .await?;
    super::api::record_game(tx, None, Some(row.level().as_str()), user_id, g, PLAYER, result).await?;
    economy::grant(tx, user_id, reward(row.level(), result), "memory_bot", true).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveRequest {
    /// A card ("12") or a power with its targets ("swap:3,7", "xray:2").
    pub action: String,
}

/// `POST /api/games/memory-match/bot/:id/move`: your move, then Zero-Bot's turn if it's its go.
pub async fn make_move(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>, Json(req): Json<MoveRequest>) -> AppResult<Json<BotView>> {
    let row: Row = sqlx::query_as(&format!("SELECT {COLUMNS} FROM memory_bot_games WHERE id = $1 AND user_id = $2"))
        .bind(id)
        .bind(user.user_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(AppError::NotFound)?;
    if row.status != "active" {
        return Err(AppError::Conflict("this game is over".into()));
    }
    let mut g = row.game()?;
    if g.turn != PLAYER {
        return Err(AppError::Conflict("wait for Zero-Bot".into()));
    }
    let a = Action::parse(&req.action).map_err(|e| AppError::Validation(e.into()))?;
    g.play(a).map_err(|e| AppError::Validation(e.into()))?;
    let yours = g.view(Some(PLAYER));
    let level = row.level();
    let mut mem = row.memory.0.clone();
    let bot_steps = if !g.is_over() && g.turn == BOT {
        bot_turns(&mut g, &mut mem, level)
    } else {
        // Zero-Bot watches your cards too.
        mem.observe(&g, BOT, level, &mut rand::thread_rng());
        vec![]
    };

    let mut tx = state.pool.begin().await?;
    let mut row: Row = sqlx::query_as(&format!("SELECT {COLUMNS} FROM memory_bot_games WHERE id = $1 AND user_id = $2 FOR UPDATE"))
        .bind(id)
        .bind(user.user_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    // Another tab moved meanwhile: try again.
    if row.status != "active" || !g.move_string().starts_with(&row.moves) {
        return Err(AppError::Conflict("the game changed, reload it".into()));
    }
    row.moves = g.move_string();
    sqlx::query("UPDATE memory_bot_games SET moves = $2, memory = $3 WHERE id = $1")
        .bind(row.id)
        .bind(&row.moves)
        .bind(sqlx::types::Json(&mem))
        .execute(&mut *tx)
        .await?;
    let rewards = if g.is_over() { Some(finish(&mut tx, user.user_id, &mut row, &g, false).await?) } else { None };
    tx.commit().await?;
    // Your look stays on the final board only while it's still your turn.
    let keep_reveal = bot_steps.is_empty();
    let steps = std::iter::once(yours).chain(bot_steps).collect();
    Ok(Json(view(&row, &g, steps, rewards, keep_reveal)))
}

/// `POST /api/games/memory-match/bot/:id/resign`: counts as a loss.
pub async fn resign(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<BotView>> {
    let mut tx = state.pool.begin().await?;
    let mut row: Row = sqlx::query_as(&format!("SELECT {COLUMNS} FROM memory_bot_games WHERE id = $1 AND user_id = $2 FOR UPDATE"))
        .bind(id)
        .bind(user.user_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    if row.status != "active" {
        return Err(AppError::Conflict("this game is over".into()));
    }
    let g = row.game()?;
    let rewards = finish(&mut tx, user.user_id, &mut row, &g, true).await?;
    tx.commit().await?;
    Ok(Json(view(&row, &g, vec![], Some(rewards), false)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wins_pay_coins_by_level_and_every_game_pays_xp() {
        assert_eq!(Level::ALL.map(|l| reward(l, GameResult::Win).coins), [8, 20, 40, 90]);
        for l in Level::ALL {
            assert_eq!(reward(l, GameResult::Loss).coins, 0);
            assert!(reward(l, GameResult::Loss).xp > 0);
            assert!(reward(l, GameResult::Win).xp > reward(l, GameResult::Draw).xp);
        }
    }
}
