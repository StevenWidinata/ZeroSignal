//! Block Drop Endless runs: `start` hands out a seed, `finish` replays the
//! input events and pays out. Also the shop.
//!
//! Board (`scores.level`): Endless (best score). `detail` is the number of
//! lines cleared.

use axum::extract::{Path, State};
use axum::Json;
use chrono::Utc;
use rand::Rng as _;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::engine::{self, Summary};
use super::items::{self, Kind as ItemKind};
use crate::auth::jwt::AuthUser;
use crate::economy::{self, Granted};
use crate::error::{AppError, AppResult};
use crate::quests;
use crate::scores::score_round_reward;
use crate::state::AppState;

pub const GAME_ID: &str = "block-drop";
/// A run must be finished within this many minutes of starting (the game
/// itself stops at 3 hours).
const RUN_EXPIRY_MIN: i64 = 200;
/// Allowed difference between the game clock and the server clock (ms).
const CLOCK_SLACK_MS: i64 = 3_000;
/// Runs shorter than this (10 s) still score, but pay nothing and don't count
/// for quests (so quitting at once can't farm them).
pub const MIN_REWARD_TICKS: u32 = 600;
/// Most coins one run pays (the daily coin cap still applies on top).
pub const MAX_RUN_COINS: i64 = 150;
/// Faster than this many pieces per second over a whole run is a program,
/// not a person: the run is refused.
pub const MAX_PIECES_PER_SEC: u32 = 6;
/// The finish request carries every input event: allow big logs (Vercel's
/// own cap is 4.5 MB).
pub const FINISH_BODY_LIMIT: usize = 4 * 1024 * 1024;

/// `scores.level` of the Endless board.
pub const BOARD_ENDLESS: i32 = 1;

/// What a run pays (before the daily coin cap): 1 coin per 1,000 points up to
/// `MAX_RUN_COINS`, XP for every run, a small chance of a token.
pub fn run_reward(score: i32, rng: &mut impl rand::Rng) -> economy::Reward {
    let mut r = score_round_reward(score, rng);
    r.coins = r.coins.min(MAX_RUN_COINS);
    r
}

/// The latest game tick a run can have reached after `elapsed_ms` of real
/// time (60 ticks a second, plus the clock slack).
pub fn ticks_allowed(elapsed_ms: f64) -> u32 {
    let ms = (elapsed_ms.max(0.0) as i64 + CLOCK_SLACK_MS).min(i64::from(u32::MAX) / 60);
    (ms * 60 / 1000) as u32
}

/// Was this run played faster than a person can place pieces?
pub fn too_fast(s: &Summary) -> bool {
    s.pieces > s.ticks / 60 * MAX_PIECES_PER_SEC + 10
}

// ---------------------------------------------------------------------------
// Runs
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartRequest {
    /// Cosmetics; you must own them. Default: the first free one.
    #[serde(default)]
    pub block: Option<String>,
    #[serde(default)]
    pub board: Option<String>,
    #[serde(default)]
    pub effect: Option<String>,
}

#[derive(Serialize)]
pub struct StartResponse {
    pub run_id: Uuid,
    pub seed: u32,
}

pub async fn start(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<StartRequest>,
) -> AppResult<Json<StartResponse>> {
    let cat = items::items();
    let owned = owned_keys(&state.pool, user.user_id).await?;
    let pick = |kind: ItemKind, want: Option<String>| -> AppResult<String> {
        let id = want.unwrap_or_else(|| cat.default_id(kind).to_string());
        if cat.owns(kind, &id, &owned) {
            Ok(id)
        } else {
            Err(AppError::Validation(format!("you don't own that {}", kind.prefix())))
        }
    };
    let block = pick(ItemKind::Block, req.block)?;
    let board = pick(ItemKind::Board, req.board)?;
    let effect = pick(ItemKind::Effect, req.effect)?;

    let seed = rand::thread_rng().gen::<u32>();
    // One open run per player: an earlier unfinished run is closed (it pays
    // nothing), so runs can't be played in parallel.
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE block_drop_runs SET finished_at = now() WHERE user_id = $1 AND finished_at IS NULL")
        .bind(user.user_id)
        .execute(&mut *tx)
        .await?;
    let run_id: Uuid = sqlx::query_scalar(
        r#"INSERT INTO block_drop_runs (user_id, seed, block, board, effect)
           VALUES ($1, $2, $3, $4, $5) RETURNING id"#,
    )
    .bind(user.user_id)
    .bind(i64::from(seed))
    .bind(&block)
    .bind(&board)
    .bind(&effect)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(StartResponse { run_id, seed }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinishRequest {
    /// Every input as [tick, code], in tick order (60 ticks per second).
    pub inputs: Vec<(u32, u32)>,
    /// The tick where you ended the run yourself (None = it ended by itself).
    #[serde(default)]
    pub quit_at: Option<u32>,
}

#[derive(Serialize)]
pub struct FinishResponse {
    pub summary: Summary,
    /// Best score before the run.
    pub previous_best: i32,
    pub new_best: bool,
    pub rewards: Granted,
    /// Lucky drop: an item key ("board:dusk") you just got, if any.
    pub drop: Option<String>,
}

#[derive(sqlx::FromRow)]
struct RunRow {
    seed: i64,
    finished_at: Option<chrono::DateTime<Utc>>,
    elapsed_ms: f64,
}

fn replay_message(e: engine::ReplayError) -> &'static str {
    match e {
        engine::ReplayError::TooManyInputs => "too many inputs",
        engine::ReplayError::Unsorted => "the inputs are out of order",
        engine::ReplayError::TooManyInTick => "too many inputs at once",
        engine::ReplayError::BadInput => "an input is not a game key",
        engine::ReplayError::AfterEnd => "there are inputs after the game ended",
    }
}

pub async fn finish(
    State(state): State<AppState>,
    user: AuthUser,
    Path(run_id): Path<Uuid>,
    Json(req): Json<FinishRequest>,
) -> AppResult<Json<FinishResponse>> {
    let mut tx = state.pool.begin().await?;
    let run: RunRow = sqlx::query_as(
        r#"SELECT seed, finished_at,
                  EXTRACT(EPOCH FROM (now() - started_at))::FLOAT8 * 1000 AS elapsed_ms
           FROM block_drop_runs WHERE id = $1 AND user_id = $2 FOR UPDATE"#,
    )
    .bind(run_id)
    .bind(user.user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;

    if run.finished_at.is_some() {
        return Err(AppError::Conflict("this run is already finished".into()));
    }
    if run.elapsed_ms > (RUN_EXPIRY_MIN * 60_000) as f64 {
        return Err(AppError::Validation("this run has expired".into()));
    }

    // Inputs can't be later in the game than the time that has passed: check
    // before replaying, so a made-up hours-long log costs no replay.
    let tick_cap = ticks_allowed(run.elapsed_ms);
    let last = req.inputs.last().map(|&(t, _)| t).into_iter().chain(req.quit_at).max().unwrap_or(0);
    if last > tick_cap {
        return Err(AppError::Validation("run finished too fast".into()));
    }

    // A long run is a lot of ticks: replay it off the async threads.
    let seed = run.seed as u32;
    let quit_at = req.quit_at;
    let summary = tokio::task::spawn_blocking(move || engine::replay(seed, &req.inputs, quit_at, false))
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("replay task failed: {e}")))?
        .map_err(|e| AppError::Validation(replay_message(e).into()))?;
    // The run can't be over before that much real time has passed.
    let game_ms = i64::from(summary.ticks) * 1000 / 60;
    if (run.elapsed_ms as i64) + CLOCK_SLACK_MS < game_ms {
        return Err(AppError::Validation("run finished too fast".into()));
    }
    if too_fast(&summary) {
        return Err(AppError::Validation("pieces were placed faster than a person can".into()));
    }

    let score = summary.score.clamp(0, i64::from(i32::MAX)) as i32;
    let int = |v: u32| v.min(i32::MAX as u32) as i32;
    sqlx::query(
        r#"UPDATE block_drop_runs SET finished_at = now(), score = $2, lines = $3, level = $4, pieces = $5,
               max_chain = $6, best_clear = $7, ticks = $8, ended_by = $9
           WHERE id = $1"#,
    )
    .bind(run_id)
    .bind(score)
    .bind(int(summary.lines))
    .bind(int(summary.level))
    .bind(int(summary.pieces))
    .bind(int(summary.max_chain))
    .bind(int(summary.best_clear))
    .bind(int(summary.ticks))
    .bind(summary.ended_by.map(|e| e.as_str()))
    .execute(&mut *tx)
    .await?;

    let previous_best = board_best(&mut tx, user.user_id).await?;
    sqlx::query("INSERT INTO scores (user_id, game_id, score, level, gained, detail) VALUES ($1, $2, $3, $4, $3, $5)")
        .bind(user.user_id)
        .bind(GAME_ID)
        .bind(score)
        .bind(BOARD_ENDLESS)
        .bind(summary.lines.to_string())
        .execute(&mut *tx)
        .await?;
    let new_best = score > previous_best;

    let mut rewards = Granted::default();
    let mut drop = None;
    if summary.ticks >= MIN_REWARD_TICKS {
        let ev = quests::Event::BlockRun { lines: i64::from(summary.lines), max_chain: i64::from(summary.max_chain) };
        quests::api::record(&mut tx, user.user_id, &[ev]).await?;
        let reward = run_reward(score, &mut rand::thread_rng());
        rewards = economy::grant(&mut tx, user.user_id, reward, "block_drop_run", true).await?;

        // Lucky drop: a good run may give a look you don't own.
        let roll: f64 = rand::thread_rng().gen();
        if i64::from(score) >= items::DROP_MIN_SCORE && roll < items::DROP_CHANCE {
            let owned = owned_keys(&mut *tx, user.user_id).await?;
            let pick = items::items().random_unowned(&owned, &mut rand::thread_rng());
            if let Some(k) = pick {
                sqlx::query(
                    "INSERT INTO block_drop_items (user_id, item_key, source) VALUES ($1, $2, 'drop') ON CONFLICT DO NOTHING",
                )
                .bind(user.user_id)
                .bind(&k)
                .execute(&mut *tx)
                .await?;
                drop = Some(k);
            }
        }
    }
    tx.commit().await?;

    Ok(Json(FinishResponse { summary, previous_best, new_best, rewards, drop }))
}

/// Best score on the Endless board.
async fn board_best(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, user_id: Uuid) -> AppResult<i32> {
    Ok(sqlx::query_scalar(
        r#"SELECT COALESCE(MAX(score), 0) FROM scores
           WHERE user_id = $1 AND game_id = $2 AND level = $3"#,
    )
    .bind(user_id)
    .bind(GAME_ID)
    .bind(BOARD_ENDLESS)
    .fetch_one(&mut **tx)
    .await?)
}

// ---------------------------------------------------------------------------
// Block styles, boards and effects
// ---------------------------------------------------------------------------

async fn owned_keys(ex: impl sqlx::PgExecutor<'_>, user_id: Uuid) -> AppResult<Vec<String>> {
    Ok(sqlx::query_scalar("SELECT item_key FROM block_drop_items WHERE user_id = $1")
        .bind(user_id)
        .fetch_all(ex)
        .await?)
}

#[derive(Serialize)]
pub struct ItemView {
    pub id: String,
    pub name: String,
    pub rarity: crate::character::catalog::Rarity,
    pub price: Option<i64>,
    pub owned: bool,
}

#[derive(Serialize)]
pub struct Collection {
    pub blocks: Vec<ItemView>,
    pub boards: Vec<ItemView>,
    pub effects: Vec<ItemView>,
}

async fn collection_of(state: &AppState, user_id: Uuid) -> AppResult<Collection> {
    let owned = owned_keys(&state.pool, user_id).await?;
    let cat = items::items();
    let view = |kind| {
        cat.list(kind)
            .iter()
            .map(|i| ItemView {
                id: i.id.clone(),
                name: i.name.clone(),
                rarity: i.rarity,
                price: i.price,
                owned: cat.owns(kind, &i.id, &owned),
            })
            .collect()
    };
    Ok(Collection { blocks: view(ItemKind::Block), boards: view(ItemKind::Board), effects: view(ItemKind::Effect) })
}

pub async fn collection(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Collection>> {
    Ok(Json(collection_of(&state, user.user_id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuyRequest {
    pub kind: ItemKind,
    pub id: String,
}

pub async fn buy(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<BuyRequest>,
) -> AppResult<Json<Collection>> {
    let it = items::items()
        .find(req.kind, &req.id)
        .ok_or_else(|| AppError::Validation(format!("unknown item: {}", req.id)))?;
    let price = it.price.ok_or_else(|| AppError::Validation(format!("{} is already free", it.name)))?;
    let key = items::key(req.kind, &it.id);
    let mut tx = state.pool.begin().await?;
    let inserted = sqlx::query(
        "INSERT INTO block_drop_items (user_id, item_key, source) VALUES ($1, $2, 'shop') ON CONFLICT DO NOTHING",
    )
    .bind(user.user_id)
    .bind(&key)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if inserted == 0 {
        return Err(AppError::Conflict(format!("you already own {}", it.name)));
    }
    economy::spend(&mut tx, user.user_id, price, 0, &format!("block_drop_shop:{key}")).await?;
    tx.commit().await?;
    Ok(Json(collection_of(&state, user.user_id).await?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    #[test]
    fn rewards_follow_the_score_and_stop_at_the_cap() {
        let mut r = ChaCha8Rng::seed_from_u64(1);
        assert_eq!(run_reward(0, &mut r).coins, 0);
        assert_eq!(run_reward(25_000, &mut r).coins, 25);
        assert_eq!(run_reward(999_999, &mut r).coins, MAX_RUN_COINS);
        assert_eq!(run_reward(i32::MAX, &mut r).coins, MAX_RUN_COINS);
        assert_eq!(run_reward(-5, &mut r).coins, 0);
        assert!(run_reward(10, &mut r).xp > 0);
    }

    #[test]
    fn ticks_allowed_follow_the_clock() {
        assert_eq!(ticks_allowed(0.0), 180);
        assert_eq!(ticks_allowed(60_000.0), 3_780);
        assert_eq!(ticks_allowed(-5.0), 180);
        assert!(ticks_allowed(1e18) > 0);
    }

    #[test]
    fn refuses_inhuman_piece_rates_but_not_people() {
        let s = |pieces, ticks| Summary { pieces, ticks, ..Summary::default() };
        // 3 pieces a second for 10 minutes is fine.
        assert!(!too_fast(&s(1800, 36_000)));
        // The test bot's pace (a piece every 7 ticks) is not.
        assert!(too_fast(&s(36_000 / 7, 36_000)));
        // A short burst at the start has some room.
        assert!(!too_fast(&s(10, 60)));
    }
}
