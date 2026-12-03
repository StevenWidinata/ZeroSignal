//! Pixel Picross solo API: campaign pictures and random boards. The server
//! picks the puzzle and keeps the clock; the browser gets the solution so a
//! wrong fill shows at once, and sends its move log when the picture is done.
//! The server replays the log (mistakes, solved) and times the game itself:
//! clock + 30 s per mistake. A finish faster than 0.4 s per painted cell is
//! refused (the game stays open). Also
//! the campaign progress and the cosmetics shop.

use axum::extract::{Path, State};
use axum::Json;
use chrono::{DateTime, Utc};
use rand::Rng as _;
use serde::{Deserialize, Serialize};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::generator::generate;
use super::items::{self, items, Kind};
use super::pictures::book;
use super::rules::{self, clues, parse_log, replay, Clues, Grid, ReplayError, MISTAKE_PENALTY_MS};
use crate::auth::jwt::AuthUser;
use crate::online::picross as race;
use crate::character::catalog::Rarity;
use crate::economy::{self, Granted, Reward};
use crate::error::{AppError, AppResult};
use crate::quests;
use crate::state::AppState;

pub const GAME_ID: &str = "pixel-picross";
/// Random board sizes (boards 1-3).
pub const RANDOM_SIZES: [usize; 3] = [10, 15, 20];
/// Coins for each new campaign star after the first solve (and the third
/// star on a first solve), outside the daily cap.
pub const STAR_COINS: i64 = 10;
/// The fastest time that counts: 0.4 s per painted cell.
pub const MS_PER_PAINTED_CELL: i64 = 400;
/// How far the log's last move may be past the server clock.
const CLOCK_SLACK_MS: i64 = 3_000;
/// A log has at most one fill per cell; "ms:cell," is at most ~14 bytes.
const MAX_LOG_BYTES: usize = 400 * 16;

// ---------------------------------------------------------------------------
// Modes, score, rewards
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Campaign,
    Random,
}

impl Mode {
    fn parse(s: &str) -> Option<Mode> {
        match s {
            "campaign" => Some(Mode::Campaign),
            "random" => Some(Mode::Random),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Mode::Campaign => "campaign",
            Mode::Random => "random",
        }
    }
}

/// `scores.level` of a random board: 1 = 10x10, 2 = 15x15, 3 = 20x20.
pub fn board_id(size: usize) -> Option<i32> {
    RANDOM_SIZES.iter().position(|&s| s == size).map(|i| i as i32 + 1)
}

/// (base points, par seconds) of a random board size.
fn par(size: usize) -> (i64, i64) {
    match size {
        10 => (1_000, 180),
        15 => (2_000, 420),
        _ => (4_000, 720),
    }
}

/// Points on a random board: the base, +10 for every second under par.
pub fn score(size: usize, counted_ms: i64) -> i32 {
    let (base, par) = par(size);
    (base + 10 * (par - counted_ms.max(0) / 1000).max(0)) as i32
}

/// Time for points: clock (at least 0.4 s per painted cell) + penalties.
pub fn counted_ms(clock_ms: i64, painted: usize, mistakes: u32) -> i64 {
    clock_ms.max(painted as i64 * MS_PER_PAINTED_CELL) + i64::from(mistakes) * MISTAKE_PENALTY_MS
}

/// Coins and XP for a random solve.
pub fn random_reward(size: usize) -> Reward {
    let (coins, step) = match size {
        10 => (10, 1),
        15 => (25, 2),
        _ => (45, 3),
    };
    Reward { coins, tokens: 0, xp: 20 * step }
}

/// Coins and XP for the first solve of a picture in pack `pack` (0-3).
pub fn first_solve_reward(pack: usize) -> Reward {
    let coins = [5, 15, 30, 50][pack.min(3)];
    Reward { coins, tokens: 0, xp: 20 * (pack as i64 + 1) }
}

/// "m:ss" for the board's detail column.
fn clock_text(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

// ---------------------------------------------------------------------------
// Storage
// ---------------------------------------------------------------------------

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    mode: String,
    picture: Option<String>,
    size: i16,
    seed: Option<i64>,
    status: String,
    mistakes: Option<i16>,
    stars: Option<i16>,
    time_ms: Option<i32>,
    score: Option<i32>,
    started_at: DateTime<Utc>,
}

const COLUMNS: &str = "id, mode, picture, size, seed, status, mistakes, stars, time_ms, score, started_at";

impl Row {
    fn mode(&self) -> AppResult<Mode> {
        Mode::parse(&self.mode).ok_or_else(|| AppError::Internal(anyhow::anyhow!("picross game {}: bad mode", self.id)))
    }

    fn solution(&self) -> AppResult<Grid> {
        match (self.mode()?, &self.picture, self.seed) {
            (Mode::Campaign, Some(p), _) => book()
                .picture(p)
                .map(|p| p.grid())
                .ok_or_else(|| AppError::Internal(anyhow::anyhow!("picross game {}: no picture {p}", self.id))),
            (Mode::Random, _, Some(seed)) => Ok(generate(self.size as usize, seed as u32)),
            _ => Err(AppError::Internal(anyhow::anyhow!("picross game {}: no puzzle", self.id))),
        }
    }

    fn playing(&self) -> bool {
        self.status == "playing"
    }

    fn elapsed_ms(&self) -> i64 {
        match self.time_ms {
            Some(t) => i64::from(t),
            None => (Utc::now() - self.started_at).num_milliseconds().max(0),
        }
    }
}

async fn lock(tx: &mut Transaction<'_, Postgres>, id: Uuid, user_id: Uuid) -> AppResult<Row> {
    sqlx::query_as(&format!("SELECT {COLUMNS} FROM picross_games WHERE id = $1 AND user_id = $2 FOR UPDATE"))
        .bind(id)
        .bind(user_id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(AppError::NotFound)
}

async fn save(tx: &mut Transaction<'_, Postgres>, row: &Row) -> AppResult<()> {
    sqlx::query(
        r#"UPDATE picross_games SET status = $2, mistakes = $3, stars = $4, time_ms = $5, score = $6, finished_at = now()
           WHERE id = $1"#,
    )
    .bind(row.id)
    .bind(&row.status)
    .bind(row.mistakes)
    .bind(row.stars)
    .bind(row.time_ms)
    .bind(row.score)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Pictures solved per pack (by pack index).
async fn solved_per_pack(ex: impl sqlx::PgExecutor<'_>, user_id: Uuid) -> AppResult<(Vec<usize>, Vec<(String, i16, i32)>)> {
    let rows: Vec<(String, i16, i32)> =
        sqlx::query_as("SELECT picture, stars, best_ms FROM picross_pictures WHERE user_id = $1")
            .bind(user_id)
            .fetch_all(ex)
            .await?;
    let b = book();
    let mut per = vec![0usize; b.packs.len()];
    for (id, _, _) in &rows {
        if let Some(i) = b.picture(id).and_then(|p| b.pack_index(&p.pack)) {
            per[i] += 1;
        }
    }
    Ok((per, rows))
}

// ---------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------

#[derive(Serialize, Default)]
pub struct CampaignResult {
    pub stars: u8,
    pub new_stars: u8,
    pub first_solve: bool,
    pub best_ms: i32,
    pub total_stars: i64,
    pub solved: usize,
    pub packs_open: usize,
    /// This solve opened the next pack.
    pub opened_pack: bool,
}

#[derive(Serialize)]
pub struct ResultView {
    pub won: bool,
    pub mistakes: Option<i16>,
    pub stars: Option<i16>,
    /// Clock + 30 s per mistake.
    pub time_ms: Option<i32>,
    /// Board points (random boards).
    pub score: Option<i32>,
    /// Only in the reply that ended the game.
    pub previous_best: Option<i32>,
    pub new_best: Option<bool>,
    pub rewards: Option<Granted>,
    pub campaign: Option<CampaignResult>,
    /// A lucky cosmetic drop ("fill:gem").
    pub drop: Option<String>,
}

#[derive(Serialize)]
pub struct GameView {
    pub id: Uuid,
    pub mode: Mode,
    pub picture: Option<String>,
    pub size: usize,
    pub status: String,
    /// The solution, "0"/"1" per cell, so wrong fills show at once.
    pub grid: String,
    pub clues: Clues,
    pub elapsed_ms: i64,
    pub result: Option<ResultView>,
}

fn view(row: &Row) -> AppResult<GameView> {
    let g = row.solution()?;
    Ok(GameView {
        id: row.id,
        mode: row.mode()?,
        picture: row.picture.clone(),
        size: g.n,
        status: row.status.clone(),
        grid: g.code(),
        clues: clues(&g),
        elapsed_ms: row.elapsed_ms(),
        result: (!row.playing()).then(|| ResultView {
            won: row.status == "won",
            mistakes: row.mistakes,
            stars: row.stars,
            time_ms: row.time_ms,
            score: row.score,
            previous_best: None,
            new_best: None,
            rewards: None,
            campaign: None,
            drop: None,
        }),
    })
}

// ---------------------------------------------------------------------------
// Games
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateRequest {
    /// campaign or random.
    pub mode: String,
    /// Campaign: a picture id.
    pub picture: Option<String>,
    /// Random: 10, 15 or 20.
    pub size: Option<usize>,
}

/// `POST /api/games/pixel-picross/games`: a new puzzle (your unfinished one
/// is given up).
pub async fn create(State(state): State<AppState>, user: AuthUser, Json(req): Json<CreateRequest>) -> AppResult<Json<GameView>> {
    let mode = Mode::parse(&req.mode).ok_or_else(|| AppError::Validation("mode must be campaign or random".into()))?;
    let mut tx = state.pool.begin().await?;
    let (picture, size, seed) = match mode {
        Mode::Campaign => {
            let id = req.picture.as_deref().ok_or_else(|| AppError::Validation("pick a picture".into()))?;
            let p = book().picture(id).ok_or_else(|| AppError::Validation(format!("unknown picture: {id}")))?;
            let pack = book().pack_index(&p.pack).expect("checked at load");
            let (per, _) = solved_per_pack(&mut *tx, user.user_id).await?;
            if pack >= book().packs_open(&per) {
                return Err(AppError::Conflict(format!(
                    "solve {} pictures in the pack before to open this one",
                    book().unlock_after
                )));
            }
            (Some(p.id.clone()), book().packs[pack].size, None)
        }
        Mode::Random => {
            let size = req.size.filter(|s| RANDOM_SIZES.contains(s)).ok_or_else(|| AppError::Validation("size must be 10, 15 or 20".into()))?;
            (None, size, Some(i64::from(rand::thread_rng().gen::<u32>())))
        }
    };
    sqlx::query("UPDATE picross_games SET status = 'gave_up', finished_at = now() WHERE user_id = $1 AND status = 'playing'")
        .bind(user.user_id)
        .execute(&mut *tx)
        .await?;
    let row: Row = sqlx::query_as(&format!(
        "INSERT INTO picross_games (user_id, mode, picture, size, seed) VALUES ($1, $2, $3, $4, $5) RETURNING {COLUMNS}"
    ))
    .bind(user.user_id)
    .bind(mode.as_str())
    .bind(&picture)
    .bind(size as i16)
    .bind(seed)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(view(&row)?))
}

/// `GET /api/games/pixel-picross/games/active`: your unfinished puzzle.
pub async fn active(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Option<GameView>>> {
    let row: Option<Row> =
        sqlx::query_as(&format!("SELECT {COLUMNS} FROM picross_games WHERE user_id = $1 AND status = 'playing' LIMIT 1"))
            .bind(user.user_id)
            .fetch_optional(&state.pool)
            .await?;
    Ok(Json(row.map(|r| view(&r)).transpose()?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinishRequest {
    /// Every fill, "ms:cell,ms:cell,...", ms since the start.
    pub log: String,
}

fn replay_message(e: ReplayError) -> &'static str {
    match e {
        ReplayError::BadCell => "a move is off the board",
        ReplayError::TimeBackwards => "the moves are out of order",
        ReplayError::Repeat => "a cell was filled twice",
        ReplayError::AfterSolved => "there are moves after the picture was done",
    }
}

/// `POST /api/games/pixel-picross/games/:id/finish`: send the log of a
/// finished picture.
pub async fn finish(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>, Json(req): Json<FinishRequest>) -> AppResult<Json<GameView>> {
    if req.log.len() > MAX_LOG_BYTES {
        return Err(AppError::Validation("the move log is too long".into()));
    }
    let fills = parse_log(&req.log).ok_or_else(|| AppError::Validation("the move log must look like ms:cell,ms:cell".into()))?;
    let mut tx = state.pool.begin().await?;
    let mut row = lock(&mut tx, id, user.user_id).await?;
    if !row.playing() {
        return Err(AppError::Conflict("this game is over".into()));
    }
    let solution = row.solution()?;
    let out = replay(&solution, &fills).map_err(|e| AppError::Validation(replay_message(e).into()))?;
    if !out.solved {
        return Err(AppError::Validation("the picture isn't finished yet".into()));
    }
    let clock_ms = row.elapsed_ms();
    // Nobody paints faster than the floor; a script that finishes at once
    // must wait like a person (no instant coins, XP or quest progress).
    if clock_ms < solution.filled() as i64 * MS_PER_PAINTED_CELL {
        return Err(AppError::Conflict("that was faster than anyone can paint: keep going".into()));
    }
    if i64::from(out.last_ms) > clock_ms + CLOCK_SLACK_MS {
        return Err(AppError::Validation("the move times run ahead of the game clock".into()));
    }
    let time_ms = clock_ms + i64::from(out.mistakes) * MISTAKE_PENALTY_MS;
    let mode = row.mode()?;
    row.status = "won".into();
    row.mistakes = Some(out.mistakes.min(i16::MAX as u32) as i16);
    row.stars = Some(i16::from(rules::stars(out.mistakes)));
    row.time_ms = Some(time_ms.clamp(0, i32::MAX as i64) as i32);
    if mode == Mode::Random {
        row.score = Some(score(solution.n, counted_ms(clock_ms, solution.filled(), out.mistakes)));
    }
    save(&mut tx, &row).await?;
    quests::api::record(&mut tx, user.user_id, &[quests::Event::PicrossSolve { mistakes: i64::from(out.mistakes) }]).await?;

    let (previous_best, new_best, rewards, campaign, drop) = match mode {
        Mode::Campaign => {
            let (before, result) = record_picture(&mut tx, user.user_id, &row).await?;
            let pack = book().picture(row.picture.as_deref().unwrap_or("")).and_then(|p| book().pack_index(&p.pack)).unwrap_or(0);
            let mut granted = Granted::default();
            if result.first_solve {
                granted = economy::grant(&mut tx, user.user_id, first_solve_reward(pack), "picross_picture", true).await?;
            }
            if result.new_stars > 0 && !(result.first_solve && result.stars < 3) {
                // First solve: only the third star pays. Replays: every new star.
                let n = if result.first_solve { 1 } else { i64::from(result.new_stars) };
                let g = economy::grant(&mut tx, user.user_id, Reward { coins: STAR_COINS * n, tokens: 0, xp: 0 }, "picross_stars", false).await?;
                granted = merge(granted, g);
            }
            let new_best = before.is_none_or(|b| result.best_ms < b);
            (before, Some(new_best), granted, Some(result), None)
        }
        Mode::Random => {
            let points = row.score.unwrap_or(0);
            let board = board_id(solution.n).expect("random sizes");
            let before = board_best(&mut tx, user.user_id, board).await?;
            sqlx::query("INSERT INTO scores (user_id, game_id, score, level, gained, detail) VALUES ($1, $2, $3, $4, $3, $5)")
                .bind(user.user_id)
                .bind(GAME_ID)
                .bind(points)
                .bind(board)
                .bind(clock_text(time_ms))
                .execute(&mut *tx)
                .await?;
            let (lucky, pick_seed) = {
                let mut rng = rand::thread_rng();
                (rng.gen_bool(items::DROP_CHANCE), rng.gen::<u64>())
            };
            let granted = economy::grant(&mut tx, user.user_id, random_reward(solution.n), "picross_random", true).await?;
            let mut drop = None;
            if solution.n == 20 && lucky {
                let owned = owned_keys(&mut *tx, user.user_id).await?;
                let pick = {
                    use rand::SeedableRng;
                    items().random_unowned(&owned, &mut rand_chacha::ChaCha8Rng::seed_from_u64(pick_seed))
                };
                if let Some(k) = pick {
                    sqlx::query("INSERT INTO picross_items (user_id, item_key, source) VALUES ($1, $2, 'drop') ON CONFLICT DO NOTHING")
                        .bind(user.user_id)
                        .bind(&k)
                        .execute(&mut *tx)
                        .await?;
                    drop = Some(k);
                }
            }
            (Some(before), Some(points > before), granted, None, drop)
        }
    };
    tx.commit().await?;
    let mut v = view(&row)?;
    if let Some(r) = v.result.as_mut() {
        r.previous_best = previous_best;
        r.new_best = new_best;
        r.rewards = Some(rewards);
        r.campaign = campaign;
        r.drop = drop;
    }
    Ok(Json(v))
}

fn merge(a: Granted, b: Granted) -> Granted {
    if a == Granted::default() {
        return b;
    }
    Granted {
        coins: a.coins + b.coins,
        tokens: a.tokens + b.tokens,
        xp: a.xp + b.xp,
        coins_capped: a.coins_capped + b.coins_capped,
        level_before: a.level_before,
        level_after: b.level_after,
    }
}

/// Saves a solved picture: best stars and time. Returns the best time
/// before (None = first solve) and the campaign result.
async fn record_picture(tx: &mut Transaction<'_, Postgres>, user_id: Uuid, row: &Row) -> AppResult<(Option<i32>, CampaignResult)> {
    // One update at a time per player, so two finishes can't both pay a star.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('picross_pictures'), hashtext($1::text))")
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    let picture = row.picture.clone().unwrap_or_default();
    let (per_before, _) = solved_per_pack(&mut **tx, user_id).await?;
    let before: Option<(i16, i32)> =
        sqlx::query_as("SELECT stars, best_ms FROM picross_pictures WHERE user_id = $1 AND picture = $2")
            .bind(user_id)
            .bind(&picture)
            .fetch_optional(&mut **tx)
            .await?;
    let stars = row.stars.unwrap_or(1).clamp(1, 3);
    let time = row.time_ms.unwrap_or(i32::MAX);
    let (best_stars, best_ms): (i16, i32) = sqlx::query_as(
        r#"INSERT INTO picross_pictures (user_id, picture, stars, best_ms) VALUES ($1, $2, $3, $4)
           ON CONFLICT (user_id, picture) DO UPDATE
           SET stars = GREATEST(picross_pictures.stars, EXCLUDED.stars),
               best_ms = LEAST(picross_pictures.best_ms, EXCLUDED.best_ms),
               updated_at = now()
           RETURNING stars, best_ms"#,
    )
    .bind(user_id)
    .bind(&picture)
    .bind(stars)
    .bind(time)
    .fetch_one(&mut **tx)
    .await?;
    let (per, rows) = solved_per_pack(&mut **tx, user_id).await?;
    let b = book();
    let open_before = b.packs_open(&per_before);
    let open = b.packs_open(&per);
    Ok((
        before.map(|(_, ms)| ms),
        CampaignResult {
            stars: best_stars as u8,
            new_stars: (best_stars - before.map_or(0, |(s, _)| s)).max(0) as u8,
            first_solve: before.is_none(),
            best_ms,
            total_stars: rows.iter().map(|r| i64::from(r.1)).sum(),
            solved: rows.len(),
            packs_open: open,
            opened_pack: open > open_before,
        },
    ))
}

async fn board_best(tx: &mut Transaction<'_, Postgres>, user_id: Uuid, board: i32) -> AppResult<i32> {
    Ok(sqlx::query_scalar("SELECT COALESCE(MAX(score), 0) FROM scores WHERE user_id = $1 AND game_id = $2 AND level = $3")
        .bind(user_id)
        .bind(GAME_ID)
        .bind(board)
        .fetch_one(&mut **tx)
        .await?)
}

/// `POST /api/games/pixel-picross/games/:id/give-up`: end it, no reward.
pub async fn give_up(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<GameView>> {
    let mut tx = state.pool.begin().await?;
    let mut row = lock(&mut tx, id, user.user_id).await?;
    if !row.playing() {
        return Err(AppError::Conflict("this game is over".into()));
    }
    row.status = "gave_up".into();
    save(&mut tx, &row).await?;
    tx.commit().await?;
    Ok(Json(view(&row)?))
}

// ---------------------------------------------------------------------------
// Campaign progress
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub struct PackView {
    pub id: String,
    pub name: String,
    pub size: usize,
    pub open: bool,
    pub solved: usize,
    pub stars: i64,
}

#[derive(Serialize)]
pub struct PictureProgress {
    pub id: String,
    pub stars: i16,
    pub best_ms: i32,
}

#[derive(Serialize)]
pub struct CampaignView {
    pub unlock_after: usize,
    pub packs: Vec<PackView>,
    /// Solved pictures only.
    pub pictures: Vec<PictureProgress>,
    pub total_stars: i64,
    pub solved: usize,
}

/// `GET /api/games/pixel-picross/campaign`
pub async fn campaign(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<CampaignView>> {
    let (per, rows) = solved_per_pack(&state.pool, user.user_id).await?;
    let b = book();
    let open = b.packs_open(&per);
    let stars_in = |pack: &str| -> i64 {
        rows.iter().filter(|r| b.picture(&r.0).is_some_and(|p| p.pack == pack)).map(|r| i64::from(r.1)).sum()
    };
    Ok(Json(CampaignView {
        unlock_after: b.unlock_after,
        packs: b
            .packs
            .iter()
            .enumerate()
            .map(|(i, p)| PackView { id: p.id.clone(), name: p.name.clone(), size: p.size, open: i < open, solved: per[i], stars: stars_in(&p.id) })
            .collect(),
        pictures: rows.iter().map(|r| PictureProgress { id: r.0.clone(), stars: r.1, best_ms: r.2 }).collect(),
        total_stars: rows.iter().map(|r| i64::from(r.1)).sum(),
        solved: rows.len(),
    }))
}

// ---------------------------------------------------------------------------
// Shop
// ---------------------------------------------------------------------------

async fn owned_keys(ex: impl sqlx::PgExecutor<'_>, user_id: Uuid) -> AppResult<Vec<String>> {
    Ok(sqlx::query_scalar("SELECT item_key FROM picross_items WHERE user_id = $1").bind(user_id).fetch_all(ex).await?)
}

#[derive(Serialize)]
pub struct ItemView {
    pub id: String,
    pub name: String,
    pub rarity: Rarity,
    pub price: Option<i64>,
    pub owned: bool,
}

#[derive(Serialize)]
pub struct Collection {
    pub boards: Vec<ItemView>,
    pub fills: Vec<ItemView>,
    pub marks: Vec<ItemView>,
    /// Race powers (Chaos rooms).
    pub powers: Vec<ItemView>,
}

/// Every power in a race kit is free or bought by `user_id`.
pub async fn check_owned_powers(ex: impl sqlx::PgExecutor<'_>, user_id: Uuid, kit: &[race::Power]) -> AppResult<()> {
    let owned = owned_keys(ex, user_id).await?;
    for p in kit {
        if !race::powers().owns(p.id(), &owned) {
            let name = race::powers().find(p.id()).map_or(p.id(), |i| i.name.as_str());
            return Err(AppError::Validation(format!("you don't own {name} yet")));
        }
    }
    Ok(())
}

async fn collection_of(state: &AppState, user_id: Uuid) -> AppResult<Collection> {
    let owned = owned_keys(&state.pool, user_id).await?;
    let cat = items();
    let list = |k: Kind| -> Vec<ItemView> {
        cat.list(k)
            .iter()
            .map(|i| ItemView { id: i.id.clone(), name: i.name.clone(), rarity: i.rarity, price: i.price, owned: cat.owns(k, &i.id, &owned) })
            .collect()
    };
    let powers = race::powers()
        .powers
        .iter()
        .map(|p| ItemView { id: p.id.clone(), name: p.name.clone(), rarity: p.rarity, price: p.price, owned: race::powers().owns(&p.id, &owned) })
        .collect();
    Ok(Collection { boards: list(Kind::Board), fills: list(Kind::Fill), marks: list(Kind::Mark), powers })
}

/// `GET /api/games/pixel-picross/collection`
pub async fn collection(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Collection>> {
    Ok(Json(collection_of(&state, user.user_id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuyRequest {
    /// board, fill, mark or power.
    pub kind: String,
    pub id: String,
}

/// `POST /api/games/pixel-picross/buy`
pub async fn buy(State(state): State<AppState>, user: AuthUser, Json(req): Json<BuyRequest>) -> AppResult<Json<Collection>> {
    let (name, price, key) = if req.kind == "power" {
        let p = race::powers().find(&req.id).ok_or_else(|| AppError::Validation(format!("unknown power: {}", req.id)))?;
        (p.name.clone(), p.price, race::power_key(&p.id))
    } else {
        let kind = Kind::parse(&req.kind).ok_or_else(|| AppError::Validation("kind must be board, fill, mark or power".into()))?;
        let it = items().find(kind, &req.id).ok_or_else(|| AppError::Validation(format!("unknown {}: {}", kind.prefix(), req.id)))?;
        (it.name.clone(), it.price, items::key(kind, &it.id))
    };
    let price = price.ok_or_else(|| AppError::Validation(format!("{name} is already free")))?;
    let mut tx = state.pool.begin().await?;
    let inserted = sqlx::query("INSERT INTO picross_items (user_id, item_key, source) VALUES ($1, $2, 'shop') ON CONFLICT DO NOTHING")
        .bind(user.user_id)
        .bind(&key)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if inserted == 0 {
        return Err(AppError::Conflict(format!("you already own {name}")));
    }
    economy::spend(&mut tx, user.user_id, price, 0, &format!("picross_shop:{key}")).await?;
    tx.commit().await?;
    Ok(Json(collection_of(&state, user.user_id).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faster_solves_score_more_and_bigger_boards_pay_more() {
        assert_eq!(score(10, 180_000), 1_000);
        assert_eq!(score(10, 179_999), 1_010);
        assert_eq!(score(10, 60_000), 1_000 + 10 * 120);
        assert_eq!(score(20, 3_600_000), 4_000);
        // At par a bigger board is worth more.
        assert!(score(10, 180_000) < score(15, 420_000));
        assert!(score(15, 420_000) < score(20, 720_000));
        // The floor: 0.4 s per painted cell, then 30 s per mistake.
        assert_eq!(counted_ms(1_000, 60, 0), 24_000);
        assert_eq!(counted_ms(100_000, 60, 2), 160_000);
        assert_eq!([10, 15, 20, 5].map(board_id), [Some(1), Some(2), Some(3), None]);
        assert_eq!(random_reward(10).coins, 10);
        assert_eq!(random_reward(20).coins, 45);
        assert_eq!([0, 1, 2, 3].map(|p| first_solve_reward(p).coins), [5, 15, 30, 50]);
        assert_eq!(clock_text(754_321), "12:34");
        assert_eq!(Mode::parse("daily"), None);
    }
}
