//! Achievements: 82 one-time goals. Progress is computed live from data the
//! server already verified (matches, scores, ledger, inventory), so older
//! progress counts too. Claiming pays coins + the same XP once, plus a title.

use axum::extract::{Path, State};
use axum::Json;
use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::auth::jwt::{AuthUser, Member};
use crate::birds;
use crate::character::api::{inventory, level_of, stored_loadout};
use crate::character::catalog::{catalog, Unlock};
use crate::connect_four::skins::SKINS;
use crate::economy::{self, Granted, Reward};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::tic_tac_toe::items::items as ttt_items;

/// Everything achievements look at, gathered from the database.
#[derive(Debug, Default, Clone)]
pub struct Stats {
    /// Connect Four series won at Medium-or-harder, Hard-or-harder, Impossible.
    pub cf_wins: i64,
    pub cf_wins_medium: i64,
    pub cf_wins_hard: i64,
    pub cf_wins_impossible: i64,
    /// Best-of-5 Connect Four series won 3–0.
    pub cf_sweeps: i64,
    pub cf_skins_owned: i64,
    pub cf_skins_total: i64,
    pub ttt_wins: i64,
    pub ttt_hard_draws: i64,
    pub ttt_items_owned: i64,
    pub ttt_items_total: i64,
    pub has_photo: bool,
    pub ab_rounds: i64,
    /// Sling Squad campaign score: best of every level added up.
    pub ab_best: i64,
    pub ab_levels_cleared: i64,
    pub ab_three_star_levels: i64,
    pub level: i64,
    pub wheel_spins: i64,
    pub boxes_opened: i64,
    /// Non-starter items in the current outfit.
    pub worn_special: i64,
    /// Owned items that aren't part of the free starter set.
    pub owned_special: i64,
    pub coins_spent: i64,
    pub best_login_day: i64,
    pub quests_claimed: i64,
    pub quest_full_days: i64,
    pub wam_rounds: i64,
    pub wam_best: i64,
    pub wam_fever: bool,
    /// Longest Survival round, ms.
    pub wam_survival_ms: i64,
    pub wam_bosses: i64,
    pub mf_wins: i64,
    pub mf_expert_wins: i64,
    /// Fastest Beginner win, ms (0 = none).
    pub mf_best_beginner_ms: i64,
    /// Finished 2048 games, biggest tile ever, and 2048 reached without undo.
    pub g2048_games: i64,
    pub g2048_best_tile: i64,
    pub g2048_pure: bool,
    /// Chess vs Zero-Bot: checkmate wins, Master wins, mates in under 20 of your moves.
    pub chess_mates: i64,
    pub chess_master_wins: i64,
    pub chess_fast_mates: i64,
    /// Sonar vs Zero-Bot: wins, Master wins, wins vs Medium+ without losing a ship.
    pub sonar_wins: i64,
    pub sonar_master_wins: i64,
    pub sonar_flawless: i64,
    /// Sonar Tactics: wins vs Zero-Bot (Campaign missions count), the best
    /// Workshop Mk of any power, Campaign missions won and stars collected.
    pub sonar_tactics_wins: i64,
    pub sonar_best_mk: i64,
    pub sonar_missions_won: i64,
    pub sonar_stars: i64,
    /// Snake Signal: finished runs, longest snake, glitch bugs eaten, best score.
    pub snake_runs: i64,
    pub snake_longest: i64,
    pub snake_bugs: i64,
    pub snake_best: i64,
    /// Checkers vs Zero-Bot: wins, Master wins, Medium+ wins with 10+ pieces left.
    pub checkers_wins: i64,
    pub checkers_master_wins: i64,
    pub checkers_iron_wins: i64,
    /// Sudoku: puzzles solved, Expert solves, Medium-or-harder solves under
    /// 5 minutes without hints.
    pub sudoku_solves: i64,
    pub sudoku_expert_solves: i64,
    pub sudoku_quick_solves: i64,
    /// Memory Match (rooms and Zero-Bot): games won, the most pairs in one turn, Chaos
    /// games won, and power-ups owned (free ones count).
    pub memory_wins: i64,
    pub memory_best_run: i64,
    pub memory_chaos_wins: i64,
    pub memory_powers_owned: i64,
    /// Brick Breaker: World 1 levels cleared, levels with 3 stars, the best
    /// Endless wave and the most bricks broken by one explosion chain.
    pub brick_world1_cleared: i64,
    pub brick_three_stars: i64,
    pub brick_best_wave: i64,
    pub brick_best_chain: i64,
    /// Signal Flap: the most gaps passed in one run and bars picked up in total.
    pub flap_best_gaps: i64,
    pub flap_bars: i64,
    /// Echo Rally (matches against Zero-Bot the server replayed): wins vs
    /// Master, the longest rally, shutout wins to 7 or 11, and Chaos wins.
    pub rally_master_wins: i64,
    pub rally_longest: i64,
    pub rally_shutouts: i64,
    pub rally_chaos_wins: i64,
    /// Pixel Picross: campaign pictures solved and those with 3 stars, random
    /// 20x20 boards solved in under 10 minutes (mistake time included), and
    /// Chaos race games won.
    pub picross_pictures: i64,
    pub picross_three_stars: i64,
    pub picross_fast_20: i64,
    pub picross_chaos_wins: i64,
    /// Block Drop: the highest level and score in one Endless run the server
    /// replayed, the longest cascade in Endless or versus, and versus games won.
    pub block_best_level: i64,
    pub block_best_score: i64,
    pub block_best_chain: i64,
    pub block_versus_wins: i64,
}

pub struct Achievement {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub coins: i64,
    /// Character title item granted on claim.
    pub title: &'static str,
    pub target: i64,
    measure: fn(&Stats) -> i64,
}

impl Achievement {
    pub fn progress(&self, s: &Stats) -> i64 {
        (self.measure)(s).clamp(0, self.target)
    }

    pub fn reward(&self) -> Reward {
        Reward { coins: self.coins, tokens: 0, xp: self.coins }
    }
}

fn all_birds_score() -> i64 {
    birds::BIRDS.iter().map(|b| b.unlock_score as i64).max().unwrap_or(0)
}

macro_rules! ach {
    ($id:literal, $name:literal, $desc:literal, $coins:literal, $title:literal, $target:expr, $m:expr) => {
        Achievement { id: $id, name: $name, description: $desc, coins: $coins, title: $title, target: $target, measure: $m }
    };
}

pub static ACHIEVEMENTS: [Achievement; 82] = [
    ach!("cf_first_win", "First Drop", "Win your first Connect Four series", 30, "title-chip-dropper", 1, |s| s.cf_wins),
    ach!("cf_medium", "Thinking Ahead", "Win a Connect Four series vs Medium or harder", 40, "title-four-thinker", 1, |s| s.cf_wins_medium),
    ach!("cf_hard", "Hard Hitter", "Win a Connect Four series vs Hard or harder", 80, "title-grid-breaker", 1, |s| s.cf_wins_hard),
    ach!("cf_impossible", "Beat Impossible", "Win a Connect Four series vs Impossible", 300, "title-the-impossible", 1, |s| s.cf_wins_impossible),
    ach!("cf_sweep", "Clean Sweep", "Win a best-of-5 Connect Four series 3–0", 100, "title-flawless", 1, |s| s.cf_sweeps),
    ach!("cf_all_skins", "Skin Collector", "Own every Connect Four skin", 200, "title-collector", 1,
        |s| i64::from(s.cf_skins_total > 0 && s.cf_skins_owned >= s.cf_skins_total)),
    ach!("ttt_first_win", "Three in a Row", "Win your first Tic-Tac-Toe series", 30, "title-x-marks-it", 1, |s| s.ttt_wins),
    ach!("ttt_survive_hard", "Survive Hard", "Draw a whole Hard Tic-Tac-Toe series", 100, "title-unbreakable", 1, |s| s.ttt_hard_draws),
    ach!("ttt_all_items", "Board Collector", "Own every Tic-Tac-Toe board and face", 200, "title-board-baron", 1,
        |s| i64::from(s.ttt_items_total > 0 && s.ttt_items_owned >= s.ttt_items_total)),
    ach!("photo_face", "Say Cheese", "Add a photo face", 20, "title-say-cheese", 1, |s| i64::from(s.has_photo)),
    ach!("ab_first_round", "First Flight", "Finish your first Sling Squad round", 20, "title-fledgling", 1, |s| s.ab_rounds),
    ach!("ab_10000", "Big Score", "Reach a 10,000 Sling Squad campaign score (best of each level added up)", 80, "title-sharpshooter", 10_000, |s| s.ab_best),
    ach!("ab_25000", "Gobbo Smasher", "Reach a 25,000 Sling Squad campaign score", 200, "title-pig-slayer", 25_000, |s| s.ab_best),
    ach!("ab_world_tour", "World Tour", "Clear all 12 Sling Squad levels", 250, "title-world-tour", 12, |s| s.ab_levels_cleared),
    ach!("ab_three_star", "Three-Star General", "Get 3 stars on 6 Sling Squad levels", 200, "title-three-star", 6, |s| s.ab_three_star_levels),
    ach!("ab_all_birds", "Full Flock", "Unlock every bird", 150, "title-flock-leader", 1,
        |s| i64::from(s.ab_best >= all_birds_score())),
    ach!("level_5", "Level 5", "Reach level 5", 50, "title-rising-star", 5, |s| s.level),
    ach!("level_10", "Level 10", "Reach level 10", 150, "title-veteran", 10, |s| s.level),
    ach!("level_25", "Level 25", "Reach level 25", 400, "title-living-legend", 25, |s| s.level),
    ach!("wheel_spin", "Feeling Lucky", "Spin the token wheel", 30, "title-wheel-spinner", 1, |s| s.wheel_spins),
    ach!("boxes_10", "Box Fan", "Open 10 mystery boxes", 100, "title-box-hunter", 10, |s| s.boxes_opened),
    ach!("dress_10", "Dressed Up", "Wear 10 non-starter items at once", 30, "title-stylish", 10, |s| s.worn_special),
    ach!("own_50", "Wardrobe", "Own 50 items beyond the starter set", 150, "title-fashion-icon", 50, |s| s.owned_special),
    ach!("spend_5000", "Big Spender", "Spend 5,000 coins in total", 150, "title-high-roller", 5_000, |s| s.coins_spent),
    ach!("login_7", "Week Streak", "Reach a 7-day login streak", 100, "title-loyal", 7, |s| s.best_login_day),
    ach!("quests_10", "Quest Starter", "Claim 10 daily quests", 60, "title-adventurer", 10, |s| s.quests_claimed),
    ach!("wam_first_round", "First Bonk", "Finish your first Whack-a-Mole round", 20, "title-first-bonk", 1, |s| s.wam_rounds),
    ach!("wam_fever", "Fever Pitch", "Reach FEVER (10 hits in a row) in Whack-a-Mole", 80, "title-fever-pitch", 1,
        |s| i64::from(s.wam_fever)),
    ach!("wam_10000", "Mole Master", "Score 10,000 in one Whack-a-Mole round", 150, "title-mole-master", 10_000, |s| s.wam_best),
    ach!("wam_survivor", "Survivor", "Last 2 minutes in Whack-a-Mole Survival", 150, "title-survivor", 120,
        |s| s.wam_survival_ms / 1_000),
    ach!("wam_boss", "Boss Breaker", "Knock out a boss mole in Whack-a-Mole", 100, "title-boss-breaker", 1, |s| s.wam_bosses),
    ach!("mf_first_win", "First Sweep", "Clear your first Minefield board", 20, "title-first-sweep", 1, |s| s.mf_wins),
    ach!("mf_expert", "Expert Sweeper", "Clear an Expert Minefield board", 150, "title-expert-sweeper", 1, |s| s.mf_expert_wins),
    ach!("mf_speed", "Speed Sweeper", "Clear a Beginner Minefield board in under 20 seconds", 80, "title-speed-sweeper", 1,
        |s| i64::from(s.mf_best_beginner_ms > 0 && s.mf_best_beginner_ms < 20_000)),
    ach!("g2048_first", "First Slide", "Finish your first game of 2048", 20, "title-first-slide", 1, |s| s.g2048_games),
    ach!("g2048_2048", "2048!", "Make a 2048 tile", 150, "title-2048", 1, |s| i64::from(s.g2048_best_tile >= 2048)),
    ach!("g2048_4096", "Tile Tycoon", "Make a 4096 tile", 300, "title-tile-tycoon", 1, |s| i64::from(s.g2048_best_tile >= 4096)),
    ach!("g2048_pure", "Pure Skill", "Make a 2048 tile without using undo", 200, "title-pure-skill", 1, |s| i64::from(s.g2048_pure)),
    ach!("chess_first_mate", "First Checkmate", "Checkmate Zero-Bot in chess", 30, "title-checkmate", 1, |s| s.chess_mates),
    ach!("chess_master", "Beat Master", "Beat Zero-Bot on Master in chess", 300, "title-grandmaster", 1, |s| s.chess_master_wins),
    ach!("chess_lightning", "Lightning Mate", "Checkmate Zero-Bot in under 20 of your moves", 120, "title-lightning-mate", 1, |s| s.chess_fast_mates),
    ach!("sonar_first_win", "First Splash", "Sink Zero-Bot's whole fleet in Sonar", 30, "title-sea-legs", 1, |s| s.sonar_wins),
    ach!("sonar_master", "Fleet Admiral", "Beat Zero-Bot on Master in Sonar", 300, "title-fleet-admiral", 1, |s| s.sonar_master_wins),
    ach!("sonar_untouchable", "Untouchable", "Beat Zero-Bot on Medium or harder in Sonar without losing a ship", 150, "title-untouchable", 1, |s| s.sonar_flawless),
    ach!("sonar_tactician", "Tactician", "Beat Zero-Bot in a Sonar Tactics game", 60, "title-tactician", 1, |s| s.sonar_tactics_wins),
    ach!("sonar_shipwright", "Shipwright", "Upgrade a Sonar ship power to Mk III in the Workshop", 120, "title-shipwright", 1,
        |s| i64::from(s.sonar_best_mk >= 3)),
    ach!("sonar_commodore", "Commodore", "Win all 12 Sonar Campaign missions", 250, "title-commodore", 12, |s| s.sonar_missions_won),
    ach!("sonar_iron_admiral", "Iron Admiral", "Collect all 36 stars in the Sonar Campaign", 400, "title-iron-admiral", 36, |s| s.sonar_stars),
    ach!("snake_first_run", "Signal Found", "Finish your first Snake Signal run", 20, "title-signal-found", 1, |s| s.snake_runs),
    ach!("snake_long", "Long Cable", "Grow your snake to 50 long in Snake Signal", 100, "title-long-cable", 50, |s| s.snake_longest),
    ach!("snake_glitch_eater", "Glitch Eater", "Eat the glitch bug while Boosted in Snake Signal", 150, "title-glitch-eater", 1, |s| s.snake_bugs),
    ach!("snake_10000", "Full Bars", "Score 10,000 in one Snake Signal run", 300, "title-full-bars", 10_000, |s| s.snake_best),
    ach!("checkers_first_win", "First Crown", "Beat Zero-Bot at checkers", 30, "title-first-crown", 1, |s| s.checkers_wins),
    ach!("checkers_master", "Grandmaster of Draughts", "Beat Zero-Bot on Master at checkers", 300, "title-draughts-master", 1, |s| s.checkers_master_wins),
    ach!("checkers_iron_wall", "Iron Wall", "Beat Zero-Bot on Medium or harder at checkers with 10 or more pieces left", 150, "title-iron-wall", 1, |s| s.checkers_iron_wins),
    ach!("sudoku_first_solve", "Grid Filler", "Solve a Sudoku puzzle", 30, "title-grid-filler", 1, |s| s.sudoku_solves),
    ach!("sudoku_expert", "Number Sage", "Solve an Expert Sudoku", 300, "title-number-sage", 1, |s| s.sudoku_expert_solves),
    ach!("sudoku_quick", "Quick Pencil", "Solve a Medium or harder Sudoku in under 5 minutes without hints", 150, "title-quick-pencil", 1,
        |s| s.sudoku_quick_solves),
    ach!("memory_first_win", "Sharp Eye", "Win a Memory Match game", 30, "title-sharp-eye", 1, |s| s.memory_wins),
    ach!("memory_total_recall", "Total Recall", "Find 5 pairs in one turn in Memory Match", 150, "title-total-recall", 5, |s| s.memory_best_run),
    ach!("memory_chaos_master", "Chaos Master", "Win 10 Memory Match Chaos games", 300, "title-chaos-master", 10, |s| s.memory_chaos_wins),
    ach!("memory_full_locker", "Full Locker", "Own all 10 Memory Match power-ups", 150, "title-full-locker", 10, |s| s.memory_powers_owned),
    ach!("brick_wall_breaker", "Wall Breaker", "Clear all 12 World 1 levels in Brick Breaker", 120, "title-wall-breaker", 12, |s| s.brick_world1_cleared),
    ach!("brick_master", "Brick Master", "Get 3 stars on all 24 Brick Breaker levels", 400, "title-brick-master", 24, |s| s.brick_three_stars),
    ach!("brick_wave_survivor", "Wave Survivor", "Reach wave 10 in Brick Breaker Endless", 150, "title-wave-survivor", 10, |s| s.brick_best_wave),
    ach!("brick_chain_reaction", "Chain Reaction", "Break 8 or more bricks with one explosion chain in Brick Breaker", 150, "title-demolisher", 8,
        |s| s.brick_best_chain),
    ach!("flap_clear_signal", "Clear Signal", "Pass 50 gaps in one Signal Flap run", 120, "title-signal-pilot", 50, |s| s.flap_best_gaps),
    ach!("flap_long_range", "Long Range", "Pass 100 gaps in one Signal Flap run", 300, "title-long-range", 100, |s| s.flap_best_gaps),
    ach!("flap_bar_hoarder", "Bar Hoarder", "Pick up 1,000 signal bars in Signal Flap", 200, "title-bar-hoarder", 1_000, |s| s.flap_bars),
    ach!("rally_master", "Rally Master", "Beat Master Zero-Bot in Echo Rally", 300, "title-rally-master", 1, |s| s.rally_master_wins),
    ach!("rally_endless_echo", "Endless Echo", "Keep a 30-return rally going against Zero-Bot in Echo Rally", 150, "title-endless-echo", 30,
        |s| s.rally_longest),
    ach!("rally_shutout", "Shutout", "Beat Zero-Bot to 7 or 11 in Echo Rally without losing a point", 200, "title-shutout", 1,
        |s| s.rally_shutouts),
    ach!("rally_chaos_conductor", "Chaos Conductor", "Win 10 Echo Rally Chaos matches against Zero-Bot", 200, "title-chaos-conductor", 10,
        |s| s.rally_chaos_wins),
    ach!("picross_gallery", "Gallery Complete", "Solve all 40 Pixel Picross pictures", 300, "title-gallery-complete", 40,
        |s| s.picross_pictures),
    ach!("picross_palette", "Perfect Palette", "Earn 3 stars on 30 Pixel Picross pictures", 200, "title-perfect-palette", 30,
        |s| s.picross_three_stars),
    ach!("picross_speed", "Speed Painter", "Solve a random 20x20 Pixel Picross board in under 10 minutes", 200, "title-speed-painter", 1,
        |s| s.picross_fast_20),
    ach!("picross_chaos", "Chaos Artist", "Win 10 Pixel Picross Chaos races", 200, "title-chaos-artist", 10,
        |s| s.picross_chaos_wins),
    ach!("block_tower_keeper", "Tower Keeper", "Reach level 15 in one Block Drop Endless run", 200, "title-tower-keeper", 15,
        |s| s.block_best_level),
    ach!("block_chain_reactor", "Chain Reactor", "Set off a 5-link cascade in Block Drop", 200, "title-chain-reactor", 5,
        |s| s.block_best_chain),
    ach!("block_big_drop", "Big Drop", "Score 100,000 points in one Block Drop Endless run", 300, "title-big-drop", 100_000,
        |s| s.block_best_score),
    ach!("block_junk_mailer", "Junk Mailer", "Win 10 Block Drop versus games online", 200, "title-junk-mailer", 10,
        |s| s.block_versus_wins),
    ach!("quest_days_7","Quest Master", "Finish all 3 daily quests in one day, 7 times", 200, "title-quest-master", 7, |s| s.quest_full_days),
];

pub fn find(id: &str) -> Option<&'static Achievement> {
    ACHIEVEMENTS.iter().find(|a| a.id == id)
}

// ---------------------------------------------------------------------------
// Stats from the database
// ---------------------------------------------------------------------------

async fn count(pool: &sqlx::PgPool, sql: &str, user_id: Uuid) -> AppResult<i64> {
    Ok(sqlx::query_scalar::<_, Option<i64>>(sql).bind(user_id).fetch_one(pool).await?.unwrap_or(0))
}

/// A sqlx read as an `AppResult`, so it can join the others in `try_join!`.
async fn one<T>(read: impl std::future::Future<Output = Result<T, sqlx::Error>>) -> AppResult<T> {
    Ok(read.await?)
}

pub async fn load_stats(pool: &sqlx::PgPool, user_id: Uuid) -> AppResult<Stats> {
    // The reads don't depend on each other: run them side by side (the
    // pool caps how many at once) instead of ~35 round trips in a row.
    let (
        cf,
        ttt,
        ab,
        ledger,
        wam,
        mf,
        g2048,
        chess,
        sonar,
        sonar_tactics_wins,
        sonar_best_mk,
        sonar_campaign,
        brick_levels,
        brick_runs,
        flap,
        rally,
        picross,
        block,
        snake,
        checkers,
        sudoku,
        memory,
        memory_bought,
        paid_skins,
        ttt_paid,
        bests,
        level,
        inv,
        stored,
        photos,
        best_login_day,
        quests_claimed,
        quest_full_days,
    ) = tokio::try_join!(
        one::<(i64, i64, i64, i64, i64)>(sqlx::query_as(
            r#"SELECT COUNT(*),
                      COUNT(*) FILTER (WHERE difficulty IN ('medium', 'hard', 'impossible')),
                      COUNT(*) FILTER (WHERE difficulty IN ('hard', 'impossible')),
                      COUNT(*) FILTER (WHERE difficulty = 'impossible'),
                      COUNT(*) FILTER (WHERE best_of = 5 AND ai_wins = 0)
               FROM cf_matches WHERE user_id = $1 AND status = 'won'"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(i64, i64)>(sqlx::query_as(
            r#"SELECT COUNT(*) FILTER (WHERE status = 'won'),
                      COUNT(*) FILTER (WHERE status = 'drawn' AND difficulty = 'hard')
               FROM ttt_matches WHERE user_id = $1"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(i64, Option<i32>)>(sqlx::query_as(
            "SELECT COUNT(*), MAX(score) FROM scores WHERE user_id = $1 AND game_id = 'sling-squad'",
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(i64, i64, Option<i64>)>(sqlx::query_as(
            r#"SELECT COUNT(*) FILTER (WHERE reason = 'token_wheel'),
                      COUNT(*) FILTER (WHERE reason = 'mystery_box'),
                      SUM(-coins) FILTER (WHERE coins < 0)::BIGINT
               FROM wallet_ledger WHERE user_id = $1"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(i64, Option<i32>, Option<bool>, Option<i32>, Option<i64>)>(sqlx::query_as(
            r#"SELECT COUNT(*), MAX(score), BOOL_OR(fever),
                      MAX(ended_ms) FILTER (WHERE mode = 'survival'),
                      SUM(bosses_beaten)::BIGINT
               FROM wam_runs WHERE user_id = $1 AND finished_at IS NOT NULL"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(i64, i64, Option<i32>)>(sqlx::query_as(
            r#"SELECT COUNT(*),
                      COUNT(*) FILTER (WHERE difficulty = 'expert'),
                      MIN(time_ms) FILTER (WHERE difficulty = 'beginner')
               FROM mf_games WHERE user_id = $1 AND status = 'won'"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(i64, Option<i32>, Option<bool>)>(sqlx::query_as(
            r#"SELECT COUNT(*), MAX(max_tile), BOOL_OR(max_tile >= 2048 AND undos_used = 0)
               FROM g2048_runs WHERE user_id = $1 AND finished_at IS NOT NULL AND NOT abandoned"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(i64, i64, i64)>(sqlx::query_as(
            r#"SELECT COUNT(*) FILTER (WHERE ending = 'checkmate'),
                      COUNT(*) FILTER (WHERE level = 'master'),
                      COUNT(*) FILTER (WHERE ending = 'checkmate' AND array_length(string_to_array(moves, ' '), 1) < 40)
               FROM chess_games WHERE user_id = $1 AND status = 'won'"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(i64, i64, i64)>(sqlx::query_as(
            r#"SELECT COUNT(*),
                      COUNT(*) FILTER (WHERE level = 'master'),
                      COUNT(*) FILTER (WHERE level <> 'easy' AND ships_lost = 0)
               FROM sonar_games WHERE user_id = $1 AND status = 'won'"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        count(pool, "SELECT COUNT(*) FROM sonar_games WHERE user_id = $1 AND status = 'won' AND mode <> 'classic'", user_id),
        count(pool, "SELECT MAX(level)::BIGINT FROM sonar_upgrades WHERE user_id = $1", user_id),
        one::<(i64, Option<i64>)>(sqlx::query_as("SELECT COUNT(*), SUM(stars)::BIGINT FROM sonar_campaign WHERE user_id = $1").bind(user_id).fetch_one(pool)),
        one::<(i64, i64)>(sqlx::query_as(
            r#"SELECT COUNT(*) FILTER (WHERE level <= 12), COUNT(*) FILTER (WHERE stars = 3)
               FROM brick_levels WHERE user_id = $1"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(Option<i32>, Option<i32>)>(sqlx::query_as(
            r#"SELECT MAX(wave) FILTER (WHERE mode = 'endless'), MAX(best_chain)
               FROM brick_runs WHERE user_id = $1 AND finished_at IS NOT NULL"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(Option<i32>, Option<i64>)>(sqlx::query_as(
            r#"SELECT MAX(gaps), SUM(bars)::BIGINT
               FROM flap_runs WHERE user_id = $1 AND finished_at IS NOT NULL"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(i64, Option<i32>, i64, i64)>(sqlx::query_as(
            r#"SELECT COUNT(*) FILTER (WHERE won AND level = 3), MAX(longest_rally),
                      COUNT(*) FILTER (WHERE won AND target IN (7, 11) AND score_bot = 0),
                      COUNT(*) FILTER (WHERE won AND mode = 'chaos')
               FROM rally_matches WHERE user_id = $1 AND ended_by IN ('win', 'time', 'quit')"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(i64, i64, i64, i64)>(sqlx::query_as(
            r#"SELECT (SELECT COUNT(*) FROM picross_pictures WHERE user_id = $1),
                      (SELECT COUNT(*) FROM picross_pictures WHERE user_id = $1 AND stars = 3),
                      (SELECT COUNT(*) FROM picross_games
                        WHERE user_id = $1 AND mode = 'random' AND size = 20 AND status = 'won' AND time_ms < 600000),
                      (SELECT COUNT(*) FROM picross_races WHERE user_id = $1 AND won AND mode = 'chaos')"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(Option<i32>, Option<i32>, Option<i32>, i64)>(sqlx::query_as(
            r#"SELECT (SELECT MAX(level) FROM block_drop_runs WHERE user_id = $1 AND score IS NOT NULL),
                      (SELECT MAX(score) FROM block_drop_runs WHERE user_id = $1 AND score IS NOT NULL),
                      (SELECT GREATEST(
                          (SELECT MAX(max_chain) FROM block_drop_runs WHERE user_id = $1 AND score IS NOT NULL),
                          (SELECT MAX(max_chain) FROM block_drop_matches WHERE user_id = $1))),
                      (SELECT COUNT(*) FROM block_drop_matches WHERE user_id = $1 AND won)"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(i64, Option<i32>, Option<i64>, Option<i32>)>(sqlx::query_as(
            r#"SELECT COUNT(*), MAX(max_length), SUM(bugs_eaten)::BIGINT, MAX(score)
               FROM snake_runs WHERE user_id = $1 AND finished_at IS NOT NULL"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(i64, i64, i64)>(sqlx::query_as(
            r#"SELECT COUNT(*),
                      COUNT(*) FILTER (WHERE level = 'master'),
                      COUNT(*) FILTER (WHERE level <> 'easy' AND pieces_left >= 10)
               FROM checkers_games WHERE user_id = $1 AND status = 'won'"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(i64, i64, i64)>(sqlx::query_as(
            r#"SELECT COUNT(*),
                      COUNT(*) FILTER (WHERE level = 'expert'),
                      COUNT(*) FILTER (WHERE level <> 'easy' AND hints = 0 AND time_ms < 300000)
               FROM sudoku_games WHERE user_id = $1 AND status = 'won'"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        one::<(i64, i64, i64)>(sqlx::query_as(
            r#"SELECT COUNT(*) FILTER (WHERE result = 'win'),
                      COALESCE(MAX(best_run), 0)::BIGINT,
                      COUNT(*) FILTER (WHERE result = 'win' AND mode = 'chaos')
               FROM memory_games WHERE user_id = $1"#,
        )
        .bind(user_id)
        .fetch_one(pool)),
        count(pool, "SELECT COUNT(*) FROM memory_items WHERE user_id = $1", user_id),
        count(pool, "SELECT COUNT(DISTINCT skin_id) FROM user_skins WHERE user_id = $1", user_id),
        count(pool, "SELECT COUNT(DISTINCT item_key) FROM ttt_items WHERE user_id = $1", user_id),
        crate::sling_squad::level_bests(pool, user_id),
        level_of(pool, user_id),
        inventory(pool, user_id),
        stored_loadout(pool, user_id),
        count(pool, "SELECT COUNT(*) FROM user_photos WHERE user_id = $1", user_id),
        count(pool, "SELECT MAX(streak_day)::BIGINT FROM login_claims WHERE user_id = $1", user_id),
        count(pool, "SELECT COUNT(*) FROM daily_quests WHERE user_id = $1 AND claimed_at IS NOT NULL", user_id),
        count(pool, "SELECT COUNT(*) FROM daily_quest_days WHERE user_id = $1 AND bonus_claimed", user_id),
    )?;
    let campaign = crate::sling_squad::campaign(&bests);




    // Matches the server replayed: finished by a win, the time cap or leaving
    // (an abandoned one never reached the server).
    // Picture rows exist once solved; the time counts the 30 s per mistake.
    // Endless runs count once the server replayed them (a refused or
    // abandoned run has no score); versus games are stored per game.
    let memory_free = crate::memory::items::items().powers.iter().filter(|p| p.free()).count() as i64;
    let free_skins = SKINS.iter().filter(|s| s.free).count() as i64;
    let t = ttt_items();
    let ttt_free = t.all().filter(|i| i.free()).count() as i64;

    let c = catalog();
    let loadout = c.sanitize(&stored, level, &inv);
    let special = |id: &str| c.item(id).is_some_and(|i| i.unlock != Unlock::Starter);
    let worn_special = loadout.values().filter(|id| special(id)).count() as i64;
    let owned_special =
        c.items.iter().filter(|i| i.unlock != Unlock::Starter && c.owns(i, level, &inv)).count() as i64;

    Ok(Stats {
        cf_wins: cf.0,
        cf_wins_medium: cf.1,
        cf_wins_hard: cf.2,
        cf_wins_impossible: cf.3,
        cf_sweeps: cf.4,
        cf_skins_owned: free_skins + paid_skins,
        cf_skins_total: SKINS.len() as i64,
        ttt_wins: ttt.0,
        ttt_hard_draws: ttt.1,
        ttt_items_owned: ttt_free + ttt_paid,
        ttt_items_total: t.all().count() as i64,
        has_photo: photos > 0,
        ab_rounds: ab.0,
        ab_best: campaign.score.max(i64::from(ab.1.unwrap_or(0))),
        ab_levels_cleared: campaign.levels_cleared,
        ab_three_star_levels: campaign.three_star_levels,
        level: level as i64,
        wheel_spins: ledger.0,
        boxes_opened: ledger.1,
        worn_special,
        owned_special,
        coins_spent: ledger.2.unwrap_or(0),
        best_login_day,
        quests_claimed,
        quest_full_days,
        wam_rounds: wam.0,
        wam_best: wam.1.unwrap_or(0) as i64,
        wam_fever: wam.2.unwrap_or(false),
        wam_survival_ms: wam.3.unwrap_or(0) as i64,
        wam_bosses: wam.4.unwrap_or(0),
        mf_wins: mf.0,
        mf_expert_wins: mf.1,
        mf_best_beginner_ms: mf.2.unwrap_or(0) as i64,
        g2048_games: g2048.0,
        g2048_best_tile: g2048.1.unwrap_or(0) as i64,
        g2048_pure: g2048.2.unwrap_or(false),
        chess_mates: chess.0,
        chess_master_wins: chess.1,
        chess_fast_mates: chess.2,
        checkers_wins: checkers.0,
        checkers_master_wins: checkers.1,
        checkers_iron_wins: checkers.2,
        sudoku_solves: sudoku.0,
        sudoku_expert_solves: sudoku.1,
        sudoku_quick_solves: sudoku.2,
        memory_wins: memory.0,
        memory_best_run: memory.1,
        memory_chaos_wins: memory.2,
        memory_powers_owned: memory_free + memory_bought,
        sonar_wins: sonar.0,
        sonar_master_wins: sonar.1,
        sonar_flawless: sonar.2,
        sonar_tactics_wins,
        sonar_best_mk,
        sonar_missions_won: sonar_campaign.0,
        sonar_stars: sonar_campaign.1.unwrap_or(0),
        snake_runs: snake.0,
        snake_longest: snake.1.unwrap_or(0).into(),
        snake_bugs: snake.2.unwrap_or(0),
        snake_best: snake.3.unwrap_or(0).into(),
        brick_world1_cleared: brick_levels.0,
        brick_three_stars: brick_levels.1,
        brick_best_wave: brick_runs.0.unwrap_or(0).into(),
        brick_best_chain: brick_runs.1.unwrap_or(0).into(),
        flap_best_gaps: flap.0.unwrap_or(0).into(),
        flap_bars: flap.1.unwrap_or(0),
        rally_master_wins: rally.0,
        rally_longest: rally.1.unwrap_or(0).into(),
        rally_shutouts: rally.2,
        rally_chaos_wins: rally.3,
        picross_pictures: picross.0,
        picross_three_stars: picross.1,
        picross_fast_20: picross.2,
        picross_chaos_wins: picross.3,
        block_best_level: block.0.unwrap_or(0).into(),
        block_best_score: block.1.unwrap_or(0).into(),
        block_best_chain: block.2.unwrap_or(0).into(),
        block_versus_wins: block.3,
    })
}

async fn claimed(pool: &sqlx::PgPool, user_id: Uuid) -> AppResult<Vec<(String, DateTime<Utc>)>> {
    Ok(sqlx::query_as(
        "SELECT achievement_id, claimed_at FROM user_achievements WHERE user_id = $1 ORDER BY claimed_at",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?)
}

// ---------------------------------------------------------------------------
// Views + handlers
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub struct AchievementView {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub coins: i64,
    pub xp: i64,
    /// Title item id (look it up in the shared character catalog).
    pub title: &'static str,
    pub progress: i64,
    pub target: i64,
    pub unlocked: bool,
    pub claimed_at: Option<DateTime<Utc>>,
}

#[derive(Serialize)]
pub struct AchievementsView {
    pub achievements: Vec<AchievementView>,
    /// Unlocked but not claimed yet (nav badge).
    pub ready: usize,
    pub claimed: usize,
}

pub fn build_view(stats: &Stats, claimed: &[(String, DateTime<Utc>)]) -> AchievementsView {
    let achievements: Vec<AchievementView> = ACHIEVEMENTS
        .iter()
        .map(|a| {
            let progress = a.progress(stats);
            let claimed_at = claimed.iter().find(|(id, _)| id == a.id).map(|(_, t)| *t);
            AchievementView {
                id: a.id,
                name: a.name,
                description: a.description,
                coins: a.coins,
                xp: a.reward().xp,
                title: a.title,
                // A claimed achievement stays complete even if, e.g., items were spent.
                progress: if claimed_at.is_some() { a.target } else { progress },
                target: a.target,
                unlocked: claimed_at.is_some() || progress >= a.target,
                claimed_at,
            }
        })
        .collect();
    AchievementsView {
        ready: achievements.iter().filter(|a| a.unlocked && a.claimed_at.is_none()).count(),
        claimed: achievements.iter().filter(|a| a.claimed_at.is_some()).count(),
        achievements,
    }
}

async fn view_for(state: &AppState, user_id: Uuid) -> AppResult<AchievementsView> {
    let stats = load_stats(&state.pool, user_id).await?;
    Ok(build_view(&stats, &claimed(&state.pool, user_id).await?))
}

/// `GET /api/me/achievements`
pub async fn list(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<AchievementsView>> {
    Ok(Json(view_for(&state, user.user_id).await?))
}

#[derive(Serialize)]
pub struct ClaimResponse {
    pub achievements: AchievementsView,
    pub granted: Granted,
    /// Title item now owned.
    pub title: &'static str,
}

/// `POST /api/me/achievements/:id/claim` - pays coins + XP once and grants
/// the title. Achievement coins don't count toward the daily cap.
pub async fn claim(
    State(state): State<AppState>,
    user: Member,
    Path(id): Path<String>,
) -> AppResult<Json<ClaimResponse>> {
    let a = find(&id).ok_or(AppError::NotFound)?;
    let stats = load_stats(&state.pool, user.user_id).await?;
    if a.progress(&stats) < a.target {
        return Err(AppError::Validation("achievement not unlocked yet".into()));
    }
    let mut tx = state.pool.begin().await?;
    // The primary key stops a second claim, even from parallel requests.
    let inserted = sqlx::query(
        "INSERT INTO user_achievements (user_id, achievement_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(user.user_id)
    .bind(a.id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if inserted != 1 {
        return Err(AppError::Validation("achievement already claimed".into()));
    }
    sqlx::query(
        "INSERT INTO user_items (user_id, item_id, source) VALUES ($1, $2, 'achievement') ON CONFLICT DO NOTHING",
    )
    .bind(user.user_id)
    .bind(a.title)
    .execute(&mut *tx)
    .await?;
    let granted =
        economy::grant(&mut tx, user.user_id, a.reward(), &format!("achievement:{}", a.id), false).await?;
    tx.commit().await?;
    Ok(Json(ClaimResponse {
        achievements: view_for(&state, user.user_id).await?,
        granted,
        title: a.title,
    }))
}

/// Claimed achievements for public profiles (no progress, nothing private).
#[derive(Serialize)]
pub struct PublicAchievement {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub title: &'static str,
    pub claimed_at: DateTime<Utc>,
}

pub async fn public_list(pool: &sqlx::PgPool, user_id: Uuid) -> AppResult<Vec<PublicAchievement>> {
    Ok(claimed(pool, user_id)
        .await?
        .into_iter()
        .filter_map(|(id, claimed_at)| {
            let a = find(&id)?;
            Some(PublicAchievement { id: a.id, name: a.name, description: a.description, title: a.title, claimed_at })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_match_achievements_follow_their_stats() {
        let s = Stats { memory_wins: 1, memory_best_run: 7, memory_chaos_wins: 3, memory_powers_owned: 5, ..Stats::default() };
        let p = |id: &str| find(id).unwrap().progress(&s);
        assert_eq!((p("memory_first_win"), p("memory_total_recall"), p("memory_chaos_master"), p("memory_full_locker")), (1, 5, 3, 5));
    }

    #[test]
    fn brick_breaker_achievements_follow_their_stats() {
        let s = Stats { brick_world1_cleared: 12, brick_three_stars: 9, brick_best_wave: 7, brick_best_chain: 11, ..Stats::default() };
        let p = |id: &str| find(id).unwrap().progress(&s);
        assert_eq!(
            (p("brick_wall_breaker"), p("brick_master"), p("brick_wave_survivor"), p("brick_chain_reaction")),
            (12, 9, 7, 8)
        );
        let v = build_view(&s, &[]);
        let ready: Vec<_> = v.achievements.iter().filter(|a| a.unlocked).map(|a| a.id).collect();
        assert_eq!(ready, vec!["brick_wall_breaker", "brick_chain_reaction"]);
    }

    #[test]
    fn signal_flap_achievements_follow_their_stats() {
        let s = Stats { flap_best_gaps: 64, flap_bars: 1_250, ..Stats::default() };
        let p = |id: &str| find(id).unwrap().progress(&s);
        assert_eq!((p("flap_clear_signal"), p("flap_long_range"), p("flap_bar_hoarder")), (50, 64, 1_000));
        let v = build_view(&s, &[]);
        let ready: Vec<_> = v.achievements.iter().filter(|a| a.unlocked).map(|a| a.id).collect();
        assert_eq!(ready, vec!["flap_clear_signal", "flap_bar_hoarder"]);
    }

    #[test]
    fn echo_rally_achievements_follow_their_stats() {
        let s = Stats { rally_master_wins: 0, rally_longest: 41, rally_shutouts: 2, rally_chaos_wins: 4, ..Stats::default() };
        let p = |id: &str| find(id).unwrap().progress(&s);
        assert_eq!(
            (p("rally_master"), p("rally_endless_echo"), p("rally_shutout"), p("rally_chaos_conductor")),
            (0, 30, 1, 4)
        );
        let v = build_view(&s, &[]);
        let ready: Vec<_> = v.achievements.iter().filter(|a| a.unlocked).map(|a| a.id).collect();
        assert_eq!(ready, vec!["rally_endless_echo", "rally_shutout"]);
    }

    #[test]
    fn pixel_picross_achievements_follow_their_stats() {
        let s = Stats { picross_pictures: 40, picross_three_stars: 12, picross_fast_20: 0, picross_chaos_wins: 11, ..Stats::default() };
        let p = |id: &str| find(id).unwrap().progress(&s);
        assert_eq!(
            (p("picross_gallery"), p("picross_palette"), p("picross_speed"), p("picross_chaos")),
            (40, 12, 0, 10)
        );
        let v = build_view(&s, &[]);
        let ready: Vec<_> = v.achievements.iter().filter(|a| a.unlocked).map(|a| a.id).collect();
        assert_eq!(ready, vec!["picross_gallery", "picross_chaos"]);
    }

    #[test]
    fn block_drop_achievements_follow_their_stats() {
        let s = Stats { block_best_level: 16, block_best_score: 64_000, block_best_chain: 3, block_versus_wins: 10, ..Stats::default() };
        let p = |id: &str| find(id).unwrap().progress(&s);
        assert_eq!(
            (p("block_tower_keeper"), p("block_chain_reactor"), p("block_big_drop"), p("block_junk_mailer")),
            (15, 3, 64_000, 10)
        );
        let v = build_view(&s, &[]);
        let ready: Vec<_> = v.achievements.iter().filter(|a| a.unlocked).map(|a| a.id).collect();
        assert_eq!(ready, vec!["block_tower_keeper", "block_junk_mailer"]);
    }

    #[test]
    fn there_are_82_unique_achievements() {
        let mut ids: Vec<_> = ACHIEVEMENTS.iter().map(|a| a.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 82);
        assert!(ACHIEVEMENTS.iter().all(|a| a.coins > 0 && a.target > 0 && a.id.len() <= 32));
    }

    #[test]
    fn every_achievement_has_its_own_title_and_every_title_is_used() {
        let c = catalog();
        for a in &ACHIEVEMENTS {
            let it = c.item(a.title).unwrap_or_else(|| panic!("{} title {} missing", a.id, a.title));
            assert_eq!(it.slot, "title");
            assert_eq!(it.unlock, Unlock::Achievement, "{} must be achievement-only", a.title);
        }
        let mut titles: Vec<_> = ACHIEVEMENTS.iter().map(|a| a.title).collect();
        titles.sort();
        titles.dedup();
        assert_eq!(titles.len(), 82);
        let achievement_items = c.items.iter().filter(|i| i.unlock == Unlock::Achievement).count();
        assert_eq!(achievement_items, 82, "orphan achievement-only items in catalog");
    }

    #[test]
    fn new_player_has_nothing_unlocked() {
        let v = build_view(&Stats { cf_skins_total: 10, ttt_items_total: 18, level: 1, ..Stats::default() }, &[]);
        assert_eq!(v.ready, 0);
        assert!(v.achievements.iter().all(|a| !a.unlocked));
    }

    #[test]
    fn progress_is_capped_and_unlocks_at_target() {
        let s = Stats { level: 12, ab_best: 30_000, boxes_opened: 4, ..Stats::default() };
        let get = |id| find(id).unwrap().progress(&s);
        assert_eq!(get("level_5"), 5);
        assert_eq!(get("level_10"), 10);
        assert_eq!(get("level_25"), 12);
        assert_eq!(get("ab_25000"), 25_000);
        assert_eq!(get("ab_all_birds"), 1);
        assert_eq!(get("boxes_10"), 4);
        let v = build_view(&s, &[]);
        let ready: Vec<_> = v.achievements.iter().filter(|a| a.unlocked).map(|a| a.id).collect();
        assert_eq!(ready, vec!["ab_10000", "ab_25000", "ab_all_birds", "level_5", "level_10"]);
        assert_eq!(v.ready, 5);
    }

    #[test]
    fn collections_need_every_item() {
        let mut s = Stats { cf_skins_owned: 9, cf_skins_total: 10, ..Stats::default() };
        assert_eq!(find("cf_all_skins").unwrap().progress(&s), 0);
        s.cf_skins_owned = 10;
        assert_eq!(find("cf_all_skins").unwrap().progress(&s), 1);
    }

    #[test]
    fn claimed_stays_complete() {
        let t = Utc::now();
        let v = build_view(&Stats::default(), &[("boxes_10".to_string(), t)]);
        let a = v.achievements.iter().find(|a| a.id == "boxes_10").unwrap();
        assert!(a.unlocked);
        assert_eq!(a.progress, 10);
        assert_eq!((v.ready, v.claimed), (0, 1));
    }

    #[test]
    fn reward_pays_coins_and_equal_xp() {
        let r = find("cf_impossible").unwrap().reward();
        assert_eq!((r.coins, r.xp, r.tokens), (300, 300, 0));
    }
}
