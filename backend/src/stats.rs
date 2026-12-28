//! Your stats page: totals and per-game records, all read from results the
//! server already verified. Private (`/api/me/stats`).

use axum::extract::State;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::auth::jwt::AuthUser;
use crate::economy::level_info;
use crate::error::AppResult;
use crate::state::AppState;

#[derive(Serialize, sqlx::FromRow)]
pub struct SeriesRow {
    /// "connect-four" or "tic-tac-toe".
    pub game: String,
    pub difficulty: String,
    pub played: i64,
    pub won: i64,
    pub lost: i64,
    pub drawn: i64,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct BoardRow {
    pub game_id: String,
    /// Board within the game (Whack-a-Mole mode, Minefield size, Sling Squad level).
    pub level: i32,
    pub rounds: i64,
    pub best: i32,
    pub average: i64,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct MinefieldRow {
    pub difficulty: String,
    pub played: i64,
    pub won: i64,
    pub best_time_ms: Option<i32>,
}

/// Sudoku per level (easy … expert): finished games, solved, best time.
#[derive(Serialize, sqlx::FromRow)]
pub struct SudokuRow {
    pub level: String,
    pub played: i64,
    pub won: i64,
    pub best_time_ms: Option<i32>,
}

/// Memory Match games (rooms and Zero-Bot), per mode and board size.
#[derive(Serialize, sqlx::FromRow)]
pub struct MemoryRow {
    pub mode: String,
    pub size: String,
    pub played: i64,
    pub won: i64,
    pub drawn: i64,
    /// Most pairs found in one turn.
    pub best_run: Option<i32>,
    pub powers: i64,
}

#[derive(Serialize, sqlx::FromRow, Default)]
pub struct WhackRow {
    pub rounds: i64,
    pub best_streak: Option<i32>,
    pub fever_rounds: i64,
    pub golden_hits: Option<i64>,
    pub longest_survival_ms: Option<i32>,
}

#[derive(Serialize, sqlx::FromRow, Default)]
pub struct Row2048 {
    pub games: i64,
    pub best_tile: Option<i32>,
    /// Games that reached a 2048 tile.
    pub reached_2048: i64,
    pub moves: Option<i64>,
}

/// Games vs Zero-Bot at one level (Chess, Sonar).
#[derive(Serialize, sqlx::FromRow)]
pub struct LevelRow {
    pub level: String,
    pub played: i64,
    pub won: i64,
    pub drawn: i64,
}

#[derive(Serialize, Default)]
pub struct ChessStats {
    pub levels: Vec<LevelRow>,
}

#[derive(Serialize, Default)]
pub struct SonarStats {
    pub levels: Vec<LevelRow>,
    /// Wins without losing a ship.
    pub flawless: i64,
}

#[derive(Serialize, sqlx::FromRow, Default)]
pub struct SnakeRow {
    pub runs: i64,
    pub longest: Option<i32>,
    pub packets: Option<i64>,
    pub powers: Option<i64>,
    /// Runs that reached a ×5 combo.
    pub combo5_runs: i64,
    pub bugs_eaten: Option<i64>,
}

#[derive(Serialize, sqlx::FromRow, Default)]
pub struct BrickRow {
    /// Finished runs in every mode.
    pub runs: i64,
    pub bricks: Option<i64>,
    /// Best Endless wave and the most bricks broken by one explosion chain.
    pub best_wave: Option<i32>,
    pub best_chain: Option<i32>,
    /// Campaign: levels cleared and stars collected (best per level).
    pub levels_cleared: i64,
    pub stars: Option<i64>,
}

#[derive(Serialize, sqlx::FromRow, Default)]
pub struct FlapRow {
    /// Finished runs.
    pub runs: i64,
    pub gaps: Option<i64>,
    pub bars: Option<i64>,
    /// The most gaps passed in one run.
    pub best_gaps: Option<i32>,
}

/// Block Drop: Endless runs the server replayed (an abandoned or refused run
/// has no score) and online versus games (one row per game of a series).
#[derive(Serialize, sqlx::FromRow, Default)]
pub struct BlockRow {
    pub runs: i64,
    pub best_score: Option<i32>,
    pub lines: Option<i64>,
    pub best_level: Option<i32>,
    /// The longest cascade, Endless or versus.
    pub best_chain: Option<i32>,
    pub versus_played: i64,
    pub versus_won: i64,
    /// Junk rows sent in versus games.
    pub junk_sent: Option<i64>,
}

/// Echo Rally: matches against Zero-Bot (only those the server replayed to the
/// end: a win or the time cap) and online series.
#[derive(Serialize, sqlx::FromRow, Default)]
pub struct RallyTotals {
    pub matches: i64,
    pub wins: i64,
    /// Returns you made, in all matches.
    pub returns: Option<i64>,
    pub longest_rally: Option<i32>,
    pub powers: Option<i64>,
    /// Wins to 7 or 11 without losing a point.
    pub shutouts: i64,
    pub online_played: i64,
    pub online_won: i64,
}

#[derive(Serialize, Default)]
pub struct RallyStats {
    #[serde(flatten)]
    pub totals: RallyTotals,
    pub levels: Vec<LevelRow>,
}

/// Pixel Picross solo games (campaign and random) per board size.
#[derive(Serialize, sqlx::FromRow)]
pub struct PicrossSizeRow {
    pub size: i16,
    /// Finished games (solved or given up).
    pub played: i64,
    pub won: i64,
    /// Solved without a mistake.
    pub clean: i64,
    /// Fastest solve, mistake time included.
    pub best_time_ms: Option<i32>,
}

#[derive(Serialize, sqlx::FromRow, Default)]
pub struct PicrossTotals {
    /// Campaign pictures solved and stars (best per picture).
    pub pictures: i64,
    pub stars: Option<i64>,
    pub random_solved: i64,
    /// Online race games (one per game of a series).
    pub races: i64,
    pub races_won: i64,
    pub chaos_won: i64,
}

#[derive(Serialize, Default)]
pub struct PicrossStats {
    #[serde(flatten)]
    pub totals: PicrossTotals,
    pub sizes: Vec<PicrossSizeRow>,
}

#[derive(Serialize)]
pub struct StatsView {
    pub joined: DateTime<Utc>,
    pub level: i32,
    pub xp: i64,
    pub coins_earned: i64,
    pub coins_spent: i64,
    pub tokens_earned: i64,
    pub best_login_streak: i64,
    pub quests_claimed: i64,
    pub achievements_claimed: i64,
    pub series: Vec<SeriesRow>,
    pub boards: Vec<BoardRow>,
    pub minefield: Vec<MinefieldRow>,
    pub sudoku: Vec<SudokuRow>,
    pub memory: Vec<MemoryRow>,
    pub whack: WhackRow,
    pub snake: SnakeRow,
    pub brick: BrickRow,
    pub flap: FlapRow,
    pub rally: RallyStats,
    pub picross: PicrossStats,
    pub block: BlockRow,
    pub chess: ChessStats,
    pub checkers: ChessStats,
    pub sonar: SonarStats,
    pub g2048: Row2048,
}

pub async fn my_stats(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<StatsView>> {
    let pool = &state.pool;
    let id = user.user_id;

    let joined: DateTime<Utc> = sqlx::query_scalar("SELECT created_at FROM users WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await?;
    let xp: i64 = sqlx::query_scalar("SELECT COALESCE((SELECT xp FROM wallets WHERE user_id = $1), 0)")
        .bind(id)
        .fetch_one(pool)
        .await?;
    let (coins_earned, coins_spent, tokens_earned): (i64, i64, i64) = sqlx::query_as(
        r#"SELECT COALESCE(SUM(coins) FILTER (WHERE coins > 0), 0)::BIGINT,
                  COALESCE(SUM(-coins) FILTER (WHERE coins < 0), 0)::BIGINT,
                  COALESCE(SUM(tokens) FILTER (WHERE tokens > 0), 0)::BIGINT
           FROM wallet_ledger WHERE user_id = $1"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    let count = |sql: &'static str| async move {
        sqlx::query_scalar::<_, Option<i64>>(sql).bind(id).fetch_one(pool).await.map(|v| v.unwrap_or(0))
    };
    let best_login_streak = count("SELECT MAX(streak_day)::BIGINT FROM login_claims WHERE user_id = $1").await?;
    let quests_claimed =
        count("SELECT COUNT(*) FROM daily_quests WHERE user_id = $1 AND claimed_at IS NOT NULL").await?;
    let achievements_claimed = count("SELECT COUNT(*) FROM user_achievements WHERE user_id = $1").await?;

    // Finished AI series. Forfeits count as losses.
    let series: Vec<SeriesRow> = sqlx::query_as(
        r#"SELECT game, difficulty, COUNT(*) AS played,
                  COUNT(*) FILTER (WHERE status = 'won') AS won,
                  COUNT(*) FILTER (WHERE status IN ('lost', 'forfeited')) AS lost,
                  COUNT(*) FILTER (WHERE status = 'drawn') AS drawn
           FROM (SELECT 'connect-four' AS game, difficulty, status FROM cf_matches WHERE user_id = $1
                 UNION ALL
                 SELECT 'tic-tac-toe', difficulty, status FROM ttt_matches WHERE user_id = $1) m
           WHERE status <> 'active'
           GROUP BY game, difficulty
           ORDER BY game, CASE difficulty WHEN 'easy' THEN 1 WHEN 'medium' THEN 2 WHEN 'hard' THEN 3 ELSE 4 END"#,
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    let boards: Vec<BoardRow> = sqlx::query_as(
        r#"SELECT game_id, level, COUNT(*) AS rounds, MAX(score) AS best,
                  ROUND(AVG(score))::BIGINT AS average
           FROM scores WHERE user_id = $1
           GROUP BY game_id, level ORDER BY game_id, level"#,
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    let sudoku: Vec<SudokuRow> = sqlx::query_as(
        r#"SELECT level, COUNT(*) AS played,
                  COUNT(*) FILTER (WHERE status = 'won') AS won,
                  MIN(time_ms) FILTER (WHERE status = 'won') AS best_time_ms
           FROM sudoku_games WHERE user_id = $1 AND status <> 'playing'
           GROUP BY level
           ORDER BY CASE level WHEN 'easy' THEN 1 WHEN 'medium' THEN 2 WHEN 'hard' THEN 3 WHEN 'expert' THEN 4 ELSE 5 END"#,
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    let memory: Vec<MemoryRow> = sqlx::query_as(
        r#"SELECT mode, size, COUNT(*) AS played,
                  COUNT(*) FILTER (WHERE result = 'win') AS won,
                  COUNT(*) FILTER (WHERE result = 'draw') AS drawn,
                  MAX(best_run)::INT AS best_run,
                  COALESCE(SUM(powers), 0)::BIGINT AS powers
           FROM memory_games WHERE user_id = $1
           GROUP BY mode, size
           ORDER BY mode, CASE size WHEN 'small' THEN 1 WHEN 'medium' THEN 2 ELSE 3 END"#,
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    let minefield: Vec<MinefieldRow> = sqlx::query_as(
        r#"SELECT difficulty, COUNT(*) AS played,
                  COUNT(*) FILTER (WHERE status = 'won') AS won,
                  MIN(time_ms) FILTER (WHERE status = 'won') AS best_time_ms
           FROM mf_games WHERE user_id = $1 AND status IN ('won', 'lost')
           GROUP BY difficulty
           ORDER BY CASE difficulty WHEN 'beginner' THEN 1 WHEN 'intermediate' THEN 2 WHEN 'expert' THEN 3 ELSE 4 END"#,
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    let whack: WhackRow = sqlx::query_as(
        r#"SELECT COUNT(*) AS rounds, MAX(best_streak) AS best_streak,
                  COUNT(*) FILTER (WHERE fever) AS fever_rounds,
                  SUM(golden_hits)::BIGINT AS golden_hits,
                  MAX(ended_ms) FILTER (WHERE mode = 'survival') AS longest_survival_ms
           FROM wam_runs WHERE user_id = $1 AND finished_at IS NOT NULL"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await?;

    let g2048: Row2048 = sqlx::query_as(
        r#"SELECT COUNT(*) AS games, MAX(max_tile) AS best_tile,
                  COUNT(*) FILTER (WHERE max_tile >= 2048) AS reached_2048,
                  SUM(LENGTH(REPLACE(moves, 'Z', '')))::BIGINT AS moves
           FROM g2048_runs WHERE user_id = $1 AND finished_at IS NOT NULL AND NOT abandoned"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await?;

    let snake: SnakeRow = sqlx::query_as(
        r#"SELECT COUNT(*) AS runs, MAX(max_length) AS longest,
                  SUM(eaten)::BIGINT AS packets, SUM(powers)::BIGINT AS powers,
                  COUNT(*) FILTER (WHERE best_combo >= 5) AS combo5_runs,
                  SUM(bugs_eaten)::BIGINT AS bugs_eaten
           FROM snake_runs WHERE user_id = $1 AND finished_at IS NOT NULL"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await?;

    let brick: BrickRow = sqlx::query_as(
        r#"SELECT COUNT(*) AS runs, SUM(bricks)::BIGINT AS bricks,
                  MAX(wave) FILTER (WHERE mode = 'endless') AS best_wave, MAX(best_chain) AS best_chain,
                  (SELECT COUNT(*) FROM brick_levels WHERE user_id = $1) AS levels_cleared,
                  (SELECT SUM(stars)::BIGINT FROM brick_levels WHERE user_id = $1) AS stars
           FROM brick_runs WHERE user_id = $1 AND finished_at IS NOT NULL"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await?;

    let flap: FlapRow = sqlx::query_as(
        r#"SELECT COUNT(*) AS runs, SUM(gaps)::BIGINT AS gaps, SUM(bars)::BIGINT AS bars,
                  MAX(gaps) AS best_gaps
           FROM flap_runs WHERE user_id = $1 AND finished_at IS NOT NULL"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await?;

    let block: BlockRow = sqlx::query_as(
        r#"SELECT r.runs, r.best_score, r.lines, r.best_level,
                  GREATEST(r.best_chain, m.best_chain) AS best_chain,
                  m.versus_played, m.versus_won, m.junk_sent
           FROM (SELECT COUNT(*) AS runs, MAX(score) AS best_score, SUM(lines)::BIGINT AS lines,
                        MAX(level) AS best_level, MAX(max_chain) AS best_chain
                 FROM block_drop_runs WHERE user_id = $1 AND score IS NOT NULL) r,
                (SELECT COUNT(*) AS versus_played, COUNT(*) FILTER (WHERE won) AS versus_won,
                        SUM(sent)::BIGINT AS junk_sent, MAX(max_chain) AS best_chain
                 FROM block_drop_matches WHERE user_id = $1) m"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await?;

    let rally_totals: RallyTotals = sqlx::query_as(
        r#"SELECT COUNT(*) AS matches, COUNT(*) FILTER (WHERE won) AS wins, SUM(hits)::BIGINT AS returns,
                  MAX(longest_rally) AS longest_rally, SUM(powers)::BIGINT AS powers,
                  COUNT(*) FILTER (WHERE won AND target IN (7, 11) AND score_bot = 0) AS shutouts,
                  (SELECT COUNT(*) FROM online_results r
                    WHERE r.game = 'echo-rally' AND (r.host_id = $1 OR r.guest_id = $1)) AS online_played,
                  (SELECT COUNT(*) FROM online_results r
                    WHERE r.game = 'echo-rally' AND ((r.host_id = $1 AND r.winner = 1) OR (r.guest_id = $1 AND r.winner = 2))) AS online_won
           FROM rally_matches WHERE user_id = $1 AND ended_by IN ('win', 'time')"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    let rally_levels: Vec<LevelRow> = sqlx::query_as(
        r#"SELECT (ARRAY['easy', 'medium', 'hard', 'master'])[level + 1] AS level, COUNT(*) AS played,
                  COUNT(*) FILTER (WHERE won) AS won, 0::BIGINT AS drawn
           FROM rally_matches WHERE user_id = $1 AND ended_by IN ('win', 'time')
           GROUP BY rally_matches.level ORDER BY rally_matches.level"#,
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    let picross_totals: PicrossTotals = sqlx::query_as(
        r#"SELECT (SELECT COUNT(*) FROM picross_pictures WHERE user_id = $1) AS pictures,
                  (SELECT SUM(stars)::BIGINT FROM picross_pictures WHERE user_id = $1) AS stars,
                  (SELECT COUNT(*) FROM picross_games WHERE user_id = $1 AND mode = 'random' AND status = 'won') AS random_solved,
                  COUNT(*) AS races, COUNT(*) FILTER (WHERE won) AS races_won,
                  COUNT(*) FILTER (WHERE won AND mode = 'chaos') AS chaos_won
           FROM picross_races WHERE user_id = $1"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    let picross_sizes: Vec<PicrossSizeRow> = sqlx::query_as(
        r#"SELECT size, COUNT(*) AS played, COUNT(*) FILTER (WHERE status = 'won') AS won,
                  COUNT(*) FILTER (WHERE status = 'won' AND mistakes = 0) AS clean,
                  MIN(time_ms) FILTER (WHERE status = 'won') AS best_time_ms
           FROM picross_games WHERE user_id = $1 AND status <> 'playing'
           GROUP BY size ORDER BY size"#,
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    const LEVEL_ORDER: &str = "CASE level WHEN 'easy' THEN 1 WHEN 'medium' THEN 2 WHEN 'hard' THEN 3 ELSE 4 END";
    let chess_levels: Vec<LevelRow> = sqlx::query_as(&format!(
        r#"SELECT level::TEXT AS level, COUNT(*) AS played,
                  COUNT(*) FILTER (WHERE status = 'won') AS won,
                  COUNT(*) FILTER (WHERE status = 'drawn') AS drawn
           FROM chess_games WHERE user_id = $1 AND status <> 'active'
           GROUP BY level ORDER BY {LEVEL_ORDER}"#
    ))
    .bind(id)
    .fetch_all(pool)
    .await?;
    let checkers_levels: Vec<LevelRow> = sqlx::query_as(&format!(
        r#"SELECT level::TEXT AS level, COUNT(*) AS played,
                  COUNT(*) FILTER (WHERE status = 'won') AS won,
                  COUNT(*) FILTER (WHERE status = 'drawn') AS drawn
           FROM checkers_games WHERE user_id = $1 AND status <> 'active'
           GROUP BY level ORDER BY {LEVEL_ORDER}"#
    ))
    .bind(id)
    .fetch_all(pool)
    .await?;
    let sonar_levels: Vec<LevelRow> = sqlx::query_as(&format!(
        r#"SELECT level::TEXT AS level, COUNT(*) AS played,
                  COUNT(*) FILTER (WHERE status = 'won') AS won,
                  0::BIGINT AS drawn
           FROM sonar_games WHERE user_id = $1 AND status <> 'active'
           GROUP BY level ORDER BY {LEVEL_ORDER}"#
    ))
    .bind(id)
    .fetch_all(pool)
    .await?;
    let flawless: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sonar_games WHERE user_id = $1 AND status = 'won' AND ships_lost = 0",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;

    Ok(Json(StatsView {
        joined,
        level: level_info(xp).level,
        xp,
        coins_earned,
        coins_spent,
        tokens_earned,
        best_login_streak,
        quests_claimed,
        achievements_claimed,
        series,
        boards,
        minefield,
        sudoku,
        memory,
        whack,
        snake,
        brick,
        flap,
        rally: RallyStats { totals: rally_totals, levels: rally_levels },
        picross: PicrossStats { totals: picross_totals, sizes: picross_sizes },
        block,
        chess: ChessStats { levels: chess_levels },
        checkers: ChessStats { levels: checkers_levels },
        sonar: SonarStats { levels: sonar_levels, flawless },
        g2048,
    }))
}
