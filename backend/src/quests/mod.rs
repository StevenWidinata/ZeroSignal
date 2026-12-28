//! Daily quests: 3 random quests per WIB day, progressed only by results the
//! server verified itself. Each pays coins + XP when claimed; claiming all 3
//! pays a bonus token. One free reroll (one quest) per day.
//!
//! This file is the pure part (pool + progress rules); `api` does the DB work.

pub mod api;

use rand::seq::SliceRandom;
use rand::Rng;

use crate::economy::{GameResult, Reward};

pub const QUESTS_PER_DAY: usize = 3;
pub const BONUS_TOKENS: i32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Game {
    ConnectFour,
    TicTacToe,
}

/// A server-verified thing that happened. `level` is the AI difficulty:
/// 1 Easy, 2 Medium, 3 Hard, 4 Impossible (Connect Four only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    AiGame { game: Game, level: i64, result: GameResult },
    SeriesWon { game: Game, level: i64, used_undo: bool },
    /// `cleared`: every pig in the level destroyed.
    AngryBirdRound { score: i64, cleared: bool },
    WhackRound { score: i64, golden_hits: i64 },
    /// `level`: 1 Beginner, 2 Intermediate, 3 Expert.
    MinefieldWin { level: i64, hints: i64 },
    /// A finished 2048 game (20+ moves): leaderboard points, biggest tile.
    Game2048 { points: i64, max_tile: i64 },
    MysteryBox,
    /// A finished chess game vs Zero-Bot (`level` 1 Easy … 4 Master) or online (0).
    ChessGame { level: i64, result: GameResult },
    /// A finished checkers game vs Zero-Bot (`level` 1 Easy … 4 Master) or online (0).
    CheckersGame { level: i64, result: GameResult },
    /// A finished Sonar game vs Zero-Bot (`level` 1 Easy … 4 Master).
    SonarGame { level: i64, result: GameResult },
    /// A finished Sonar Tactics game vs Zero-Bot (sent with `SonarGame`):
    /// ship powers (and Overdrive) used and supply crates opened.
    SonarTactics { result: GameResult, powers: i64, crates: i64 },
    /// A finished Snake Signal run (100+ ticks): score and best combo (1/2/3/5).
    SnakeRun { score: i64, best_combo: i64 },
    /// A solved Sudoku (`level` 1 Easy … 4 Expert).
    SudokuWin { level: i64, hints: i64 },
    /// A finished Memory Match game (in a room or vs Zero-Bot) and the power-ups you used in it.
    MemoryGame { result: GameResult, powers: i64 },
    /// A finished Brick Breaker run (10+ seconds, or a Campaign clear):
    /// bricks broken, whether it cleared a Campaign level, and the wave
    /// reached in Endless (0 in other modes).
    BrickRun { bricks: i64, level_cleared: bool, endless_wave: i64 },
    /// A finished Signal Flap run (10+ seconds): gaps passed and signal bars
    /// picked up.
    FlapRun { gaps: i64, bars: i64 },
    /// A finished Echo Rally match (vs Zero-Bot, or online): the most returns
    /// in one point and the powers you fired.
    RallyMatch { won: bool, longest_rally: i64, powers: i64 },
    /// A solved Pixel Picross puzzle (campaign or random) and its mistakes.
    PicrossSolve { mistakes: i64 },
    /// A finished online Pixel Picross race.
    PicrossRace { won: bool },
    /// A finished Block Drop run (10+ seconds): lines cleared and the most
    /// chain links from one piece.
    BlockRun { lines: i64, max_chain: i64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Goal {
    PlayAi(Game),
    WinAi { game: Option<Game>, min_level: i64 },
    WinOrDrawAi { game: Game, min_level: i64 },
    WinSeries { game: Option<Game>, min_level: i64, no_undo: bool },
    AngryBirdRounds,
    AngryBirdClears,
    AngryBirdSingleScore(i64),
    AngryBirdTotalScore,
    OpenMysteryBox,
    WhackRounds,
    WhackSingleScore(i64),
    WhackGoldenHits,
    MinefieldWins { min_level: i64, no_hints: bool },
    Games2048,
    ChessGames,
    ChessWins { min_level: i64 },
    CheckersGames,
    CheckersWins { min_level: i64 },
    SonarGames,
    SonarWins { min_level: i64 },
    SonarTacticsWins,
    SonarPowers,
    SonarCrates,
    Tile2048(i64),
    Score2048(i64),
    SnakeRuns,
    SnakeScore(i64),
    SnakeCombo(i64),
    SudokuWins { min_level: i64 },
    MemoryGames,
    MemoryWins,
    MemoryPowers,
    BrickBricks,
    BrickClears,
    BrickWave(i64),
    FlapRuns,
    FlapBars,
    FlapGaps(i64),
    RallyMatches,
    RallyLong(i64),
    RallyPowers,
    PicrossSolves,
    PicrossClean,
    PicrossRaces,
    BlockRuns,
    BlockLines,
    BlockChain(i64),
}

#[derive(Debug, Clone, Copy)]
pub struct QuestDef {
    pub id: &'static str,
    pub title: &'static str,
    goal: Goal,
    pub target: i32,
    pub coins: i64,
    pub xp: i64,
}

impl QuestDef {
    pub fn reward(&self) -> Reward {
        Reward { coins: self.coins, tokens: 0, xp: self.xp }
    }

    /// How much `ev` moves this quest forward (0 = not relevant).
    pub fn progress(&self, ev: &Event) -> i32 {
        use Event::*;
        let hit = |b: bool| i32::from(b);
        match (self.goal, *ev) {
            (Goal::PlayAi(g), AiGame { game, .. }) => hit(g == game),
            (Goal::WinAi { game: g, min_level }, AiGame { game, level, result }) => {
                hit(g.map_or(true, |g| g == game) && level >= min_level && result == GameResult::Win)
            }
            (Goal::WinOrDrawAi { game: g, min_level }, AiGame { game, level, result }) => {
                hit(g == game && level >= min_level && result != GameResult::Loss)
            }
            (Goal::WinSeries { game: g, min_level, no_undo }, SeriesWon { game, level, used_undo }) => {
                hit(g.map_or(true, |g| g == game) && level >= min_level && !(no_undo && used_undo))
            }
            (Goal::AngryBirdRounds, AngryBirdRound { .. }) => 1,
            (Goal::AngryBirdClears, AngryBirdRound { cleared, .. }) => hit(cleared),
            (Goal::AngryBirdSingleScore(min), AngryBirdRound { score, .. }) => hit(score >= min),
            (Goal::AngryBirdTotalScore, AngryBirdRound { score, .. }) => {
                score.clamp(0, i32::MAX as i64) as i32
            }
            (Goal::OpenMysteryBox, MysteryBox) => 1,
            (Goal::WhackRounds, WhackRound { .. }) => 1,
            (Goal::WhackSingleScore(min), WhackRound { score, .. }) => hit(score >= min),
            (Goal::WhackGoldenHits, WhackRound { golden_hits, .. }) => {
                golden_hits.clamp(0, i32::MAX as i64) as i32
            }
            (Goal::MinefieldWins { min_level, no_hints }, MinefieldWin { level, hints }) => {
                hit(level >= min_level && !(no_hints && hints > 0))
            }
            (Goal::Games2048, Game2048 { .. }) => 1,
            (Goal::ChessGames, ChessGame { .. }) => 1,
            (Goal::ChessWins { min_level }, ChessGame { level, result }) => hit(level >= min_level && result == GameResult::Win),
            (Goal::CheckersGames, CheckersGame { .. }) => 1,
            (Goal::CheckersWins { min_level }, CheckersGame { level, result }) => {
                hit(level >= min_level && result == GameResult::Win)
            }
            (Goal::SonarGames, SonarGame { .. }) => 1,
            (Goal::SonarWins { min_level }, SonarGame { level, result }) => hit(level >= min_level && result == GameResult::Win),
            (Goal::SonarTacticsWins, SonarTactics { result, .. }) => hit(result == GameResult::Win),
            (Goal::SonarPowers, SonarTactics { powers, .. }) => powers.clamp(0, i32::MAX as i64) as i32,
            (Goal::SonarCrates, SonarTactics { crates, .. }) => crates.clamp(0, i32::MAX as i64) as i32,
            (Goal::Tile2048(min), Game2048 { max_tile, .. }) => hit(max_tile >= min),
            (Goal::Score2048(min), Game2048 { points, .. }) => hit(points >= min),
            (Goal::SnakeRuns, SnakeRun { .. }) => 1,
            (Goal::SnakeScore(min), SnakeRun { score, .. }) => hit(score >= min),
            (Goal::SnakeCombo(min), SnakeRun { best_combo, .. }) => hit(best_combo >= min),
            (Goal::SudokuWins { min_level }, SudokuWin { level, .. }) => hit(level >= min_level),
            (Goal::MemoryGames, MemoryGame { .. }) => 1,
            (Goal::MemoryWins, MemoryGame { result, .. }) => hit(result == GameResult::Win),
            (Goal::MemoryPowers, MemoryGame { powers, .. }) => powers.clamp(0, i32::MAX as i64) as i32,
            (Goal::BrickBricks, BrickRun { bricks, .. }) => bricks.clamp(0, i32::MAX as i64) as i32,
            (Goal::BrickClears, BrickRun { level_cleared, .. }) => hit(level_cleared),
            (Goal::BrickWave(min), BrickRun { endless_wave, .. }) => hit(endless_wave >= min),
            (Goal::FlapRuns, FlapRun { .. }) => 1,
            (Goal::FlapBars, FlapRun { bars, .. }) => bars.clamp(0, i32::MAX as i64) as i32,
            (Goal::FlapGaps(min), FlapRun { gaps, .. }) => hit(gaps >= min),
            (Goal::RallyMatches, RallyMatch { .. }) => 1,
            (Goal::RallyLong(min), RallyMatch { longest_rally, .. }) => hit(longest_rally >= min),
            (Goal::RallyPowers, RallyMatch { powers, .. }) => powers.clamp(0, i32::MAX as i64) as i32,
            (Goal::PicrossSolves, PicrossSolve { .. }) => 1,
            (Goal::PicrossClean, PicrossSolve { mistakes }) => hit(mistakes == 0),
            (Goal::PicrossRaces, PicrossRace { .. }) => 1,
            (Goal::BlockRuns, BlockRun { .. }) => 1,
            (Goal::BlockLines, BlockRun { lines, .. }) => lines.clamp(0, i32::MAX as i64) as i32,
            (Goal::BlockChain(min), BlockRun { max_chain, .. }) => hit(max_chain >= min),
            _ => 0,
        }
    }
}

const fn q(id: &'static str, title: &'static str, goal: Goal, target: i32, coins: i64, xp: i64) -> QuestDef {
    QuestDef { id, title, goal, target, coins, xp }
}

use Game::{ConnectFour as CF, TicTacToe as TTT};

pub const POOL: [QuestDef; 54] = [
    q("cf_play_3", "Play 3 Connect Four games vs the AI", Goal::PlayAi(CF), 3, 20, 30),
    q("cf_win_2_medium", "Win 2 Connect Four games vs Medium or harder",
        Goal::WinAi { game: Some(CF), min_level: 2 }, 2, 40, 60),
    q("cf_series_hard", "Win a Connect Four series vs Hard or Impossible",
        Goal::WinSeries { game: Some(CF), min_level: 3, no_undo: false }, 1, 60, 100),
    q("ttt_play_3", "Play 3 Tic-Tac-Toe games vs the AI", Goal::PlayAi(TTT), 3, 20, 30),
    q("ttt_survive_hard_2", "Win or draw 2 Tic-Tac-Toe games vs Hard",
        Goal::WinOrDrawAi { game: TTT, min_level: 3 }, 2, 40, 60),
    q("ttt_series_medium", "Win a Tic-Tac-Toe series vs Medium",
        Goal::WinSeries { game: Some(TTT), min_level: 2, no_undo: false }, 1, 40, 60),
    q("ab_play_3", "Play 3 Sling Squad rounds", Goal::AngryBirdRounds, 3, 20, 30),
    q("ab_clear_2", "Clear 2 Sling Squad levels (every pig gone)", Goal::AngryBirdClears, 2, 40, 60),
    q("ab_score_5000", "Score 5,000 in one Sling Squad round", Goal::AngryBirdSingleScore(5_000), 1, 40, 60),
    q("ab_total_15000", "Score 15,000 in total in Sling Squad today", Goal::AngryBirdTotalScore, 15_000, 50, 80),
    q("series_no_undo", "Win any series without using undo",
        Goal::WinSeries { game: None, min_level: 1, no_undo: true }, 1, 50, 80),
    q("open_box", "Open a mystery box", Goal::OpenMysteryBox, 1, 30, 40),
    q("win_5_any", "Win 5 AI games in any game", Goal::WinAi { game: None, min_level: 1 }, 5, 60, 100),
    q("wam_play_3", "Play 3 Whack-a-Mole rounds", Goal::WhackRounds, 3, 20, 30),
    q("wam_score_5000", "Score 5,000 in one Whack-a-Mole round", Goal::WhackSingleScore(5_000), 1, 40, 60),
    q("wam_golden_5", "Hit 5 golden moles today", Goal::WhackGoldenHits, 5, 40, 60),
    q("mf_clear_2", "Clear 2 Minefield boards", Goal::MinefieldWins { min_level: 1, no_hints: false }, 2, 20, 30),
    q("mf_clear_intermediate", "Clear an Intermediate or harder Minefield board",
        Goal::MinefieldWins { min_level: 2, no_hints: false }, 1, 40, 60),
    q("mf_no_hints", "Clear a Minefield board without hints",
        Goal::MinefieldWins { min_level: 1, no_hints: true }, 1, 30, 40),
    q("g2048_play_3", "Play 3 games of 2048", Goal::Games2048, 3, 20, 30),
    q("chess_play_3", "Finish 3 chess games", Goal::ChessGames, 3, 20, 30),
    q("chess_win_medium", "Beat Zero-Bot at chess on Medium or harder", Goal::ChessWins { min_level: 2 }, 1, 40, 60),
    q("checkers_play_3", "Finish 3 checkers games", Goal::CheckersGames, 3, 20, 30),
    q("checkers_win_medium", "Beat Zero-Bot at checkers on Medium or harder", Goal::CheckersWins { min_level: 2 }, 1, 40, 60),
    q("sonar_play_3", "Finish 3 Sonar games vs Zero-Bot", Goal::SonarGames, 3, 20, 30),
    q("sonar_win_medium", "Beat Zero-Bot at Sonar on Medium or harder", Goal::SonarWins { min_level: 2 }, 1, 40, 60),
    q("sonar_tactics_win", "Win a Sonar Tactics game vs Zero-Bot", Goal::SonarTacticsWins, 1, 40, 60),
    q("sonar_powers_6", "Use 6 ship powers in Sonar Tactics", Goal::SonarPowers, 6, 30, 40),
    q("sonar_crates_2", "Open 2 supply crates in Sonar Tactics", Goal::SonarCrates, 2, 30, 40),
    q("g2048_tile_512", "Make a 512 tile in 2048", Goal::Tile2048(512), 1, 40, 60),
    q("g2048_score_10000", "Score 10,000 in one game of 2048", Goal::Score2048(10_000), 1, 40, 60),
    q("snake_play_3", "Play 3 Snake Signal runs", Goal::SnakeRuns, 3, 20, 30),
    q("snake_score_3000", "Score 3,000 in one Snake Signal run", Goal::SnakeScore(3_000), 1, 40, 60),
    q("snake_combo_5", "Reach a ×5 combo in Snake Signal", Goal::SnakeCombo(5), 1, 30, 40),
    q("sudoku_solve_2", "Solve 2 Sudoku puzzles", Goal::SudokuWins { min_level: 1 }, 2, 20, 30),
    q("sudoku_solve_hard", "Solve a Hard or Expert Sudoku", Goal::SudokuWins { min_level: 3 }, 1, 40, 60),
    q("memory_play_2", "Finish 2 Memory Match games", Goal::MemoryGames, 2, 20, 30),
    q("memory_win", "Win a Memory Match game", Goal::MemoryWins, 1, 40, 60),
    q("memory_powers_3", "Use 3 power-ups in Memory Match Chaos", Goal::MemoryPowers, 3, 30, 40),
    q("brick_bricks_150", "Brick by Brick: break 150 bricks in Brick Breaker", Goal::BrickBricks, 150, 30, 40),
    q("brick_clear_3", "Level Up: clear 3 Brick Breaker Campaign levels", Goal::BrickClears, 3, 40, 60),
    q("brick_wave_5", "Wave Rider: reach wave 5 in Brick Breaker Endless", Goal::BrickWave(5), 1, 40, 60),
    q("flap_play_3", "Lift Off: play 3 Signal Flap runs", Goal::FlapRuns, 3, 20, 30),
    q("flap_bars_30", "Bar Collector: pick up 30 signal bars in Signal Flap", Goal::FlapBars, 30, 30, 40),
    q("flap_gaps_25", "Long Flight: pass 25 gaps in one Signal Flap run", Goal::FlapGaps(25), 1, 40, 60),
    q("rally_play_3", "Rally Starter: play 3 Echo Rally matches", Goal::RallyMatches, 3, 20, 30),
    q("rally_long_15", "Long Rally: reach a 15-return rally in Echo Rally", Goal::RallyLong(15), 1, 40, 60),
    q("rally_powers_5", "Power Play: fire 5 powers in Echo Rally", Goal::RallyPowers, 5, 30, 40),
    q("picross_solve_3", "Pixel Painter: solve 3 Pixel Picross puzzles", Goal::PicrossSolves, 3, 40, 60),
    q("picross_clean", "Clean Canvas: solve a Pixel Picross puzzle with no mistakes", Goal::PicrossClean, 1, 50, 60),
    q("picross_race_2", "Race Day: play 2 Pixel Picross races online", Goal::PicrossRaces, 2, 40, 60),
    q("block_play_3", "Stacker: play 3 Block Drop runs", Goal::BlockRuns, 3, 20, 30),
    q("block_chain_3", "Chain Gang: make a 3-link cascade in Block Drop", Goal::BlockChain(3), 1, 40, 60),
    q("block_lines_40", "Line Crew: clear 40 lines in Block Drop", Goal::BlockLines, 40, 30, 40),
];

pub fn find(id: &str) -> Option<&'static QuestDef> {
    POOL.iter().find(|q| q.id == id)
}

/// Pick `n` different quests, never one listed in `exclude`.
pub fn pick(n: usize, exclude: &[&str], rng: &mut impl Rng) -> Vec<&'static QuestDef> {
    let options: Vec<&QuestDef> = POOL.iter().filter(|q| !exclude.contains(&q.id)).collect();
    options.choose_multiple(rng, n).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    fn quest(id: &str) -> &'static QuestDef {
        find(id).unwrap()
    }

    const fn game(game: Game, level: i64, result: GameResult) -> Event {
        Event::AiGame { game, level, result }
    }

    #[test]
    fn pool_ids_are_unique_and_rewards_in_range() {
        let mut ids: Vec<_> = POOL.iter().map(|q| q.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), POOL.len());
        assert!(POOL.iter().all(|q| (20..=60).contains(&q.coins) && q.xp > 0 && q.target > 0));
    }

    #[test]
    fn picks_are_distinct_and_respect_exclusions() {
        let mut r = ChaCha8Rng::seed_from_u64(3);
        for _ in 0..200 {
            let p = pick(3, &[], &mut r);
            assert_eq!(p.len(), 3);
            assert!(p[0].id != p[1].id && p[1].id != p[2].id && p[0].id != p[2].id);
            let ex: Vec<&str> = p.iter().map(|q| q.id).collect();
            let swap = pick(1, &ex, &mut r);
            assert!(!ex.contains(&swap[0].id));
        }
    }

    #[test]
    fn memory_quests_count_online_games_wins_and_powers() {
        let ev = |result, powers| Event::MemoryGame { result, powers };
        assert_eq!(quest("memory_play_2").progress(&ev(GameResult::Loss, 0)), 1);
        assert_eq!(quest("memory_win").progress(&ev(GameResult::Draw, 2)), 0);
        assert_eq!(quest("memory_win").progress(&ev(GameResult::Win, 0)), 1);
        assert_eq!(quest("memory_powers_3").progress(&ev(GameResult::Loss, 2)), 2);
        assert_eq!(quest("memory_play_2").progress(&Event::MysteryBox), 0);
    }

    #[test]
    fn play_quests_count_any_result_of_their_game_only() {
        let q = quest("cf_play_3");
        assert_eq!(q.progress(&game(CF, 1, GameResult::Loss)), 1);
        assert_eq!(q.progress(&game(TTT, 1, GameResult::Win)), 0);
        assert_eq!(q.progress(&Event::MysteryBox), 0);
    }

    #[test]
    fn win_quests_check_difficulty_and_result() {
        let q = quest("cf_win_2_medium");
        assert_eq!(q.progress(&game(CF, 1, GameResult::Win)), 0);
        assert_eq!(q.progress(&game(CF, 2, GameResult::Draw)), 0);
        assert_eq!(q.progress(&game(CF, 4, GameResult::Win)), 1);
        let any = quest("win_5_any");
        assert_eq!(any.progress(&game(TTT, 1, GameResult::Win)), 1);
        assert_eq!(any.progress(&game(CF, 1, GameResult::Win)), 1);
        assert_eq!(any.progress(&game(CF, 1, GameResult::Loss)), 0);
    }

    #[test]
    fn surviving_hard_counts_draws() {
        let q = quest("ttt_survive_hard_2");
        assert_eq!(q.progress(&game(TTT, 3, GameResult::Draw)), 1);
        assert_eq!(q.progress(&game(TTT, 3, GameResult::Loss)), 0);
        assert_eq!(q.progress(&game(TTT, 2, GameResult::Draw)), 0);
    }

    #[test]
    fn series_quests_check_undo() {
        let won = |game, level, used_undo| Event::SeriesWon { game, level, used_undo };
        let q = quest("series_no_undo");
        assert_eq!(q.progress(&won(TTT, 1, false)), 1);
        assert_eq!(q.progress(&won(CF, 1, true)), 0);
        let hard = quest("cf_series_hard");
        assert_eq!(hard.progress(&won(CF, 3, true)), 1);
        assert_eq!(hard.progress(&won(CF, 2, false)), 0);
        assert_eq!(hard.progress(&won(TTT, 3, false)), 0);
    }

    #[test]
    fn whack_a_mole_quests() {
        let round = |score, golden_hits| Event::WhackRound { score, golden_hits };
        assert_eq!(quest("wam_play_3").progress(&round(0, 0)), 1);
        assert_eq!(quest("wam_score_5000").progress(&round(4_999, 3)), 0);
        assert_eq!(quest("wam_score_5000").progress(&round(5_000, 0)), 1);
        assert_eq!(quest("wam_golden_5").progress(&round(9_000, 2)), 2);
        assert_eq!(quest("wam_golden_5").progress(&Event::AngryBirdRound { score: 9_000, cleared: true }), 0);
        assert_eq!(quest("ab_play_3").progress(&round(100, 0)), 0);
    }

    #[test]
    fn minefield_quests() {
        let win = |level, hints| Event::MinefieldWin { level, hints };
        assert_eq!(quest("mf_clear_2").progress(&win(1, 3)), 1);
        assert_eq!(quest("mf_clear_intermediate").progress(&win(1, 0)), 0);
        assert_eq!(quest("mf_clear_intermediate").progress(&win(3, 1)), 1);
        assert_eq!(quest("mf_no_hints").progress(&win(2, 1)), 0);
        assert_eq!(quest("mf_no_hints").progress(&win(1, 0)), 1);
        assert_eq!(quest("wam_play_3").progress(&win(1, 0)), 0);
    }

    #[test]
    fn sudoku_quests() {
        let win = |level| Event::SudokuWin { level, hints: 0 };
        assert_eq!(quest("sudoku_solve_2").progress(&win(1)), 1);
        assert_eq!(quest("sudoku_solve_2").progress(&win(2)), 1);
        assert_eq!(quest("sudoku_solve_hard").progress(&win(2)), 0);
        assert_eq!(quest("sudoku_solve_hard").progress(&win(4)), 1);
        assert_eq!(quest("mf_clear_2").progress(&win(4)), 0);
    }

    #[test]
    fn chess_quests() {
        let game = |level, result| Event::ChessGame { level, result };
        assert_eq!(quest("chess_play_3").progress(&game(1, GameResult::Loss)), 1);
        assert_eq!(quest("chess_win_medium").progress(&game(1, GameResult::Win)), 0);
        assert_eq!(quest("chess_win_medium").progress(&game(3, GameResult::Win)), 1);
        assert_eq!(quest("chess_win_medium").progress(&game(4, GameResult::Draw)), 0);
    }

    #[test]
    fn sonar_quests_count_the_right_games() {
        let game = |level, result| Event::SonarGame { level, result };
        assert_eq!(quest("sonar_play_3").progress(&game(1, GameResult::Loss)), 1);
        assert_eq!(quest("sonar_win_medium").progress(&game(2, GameResult::Win)), 1);
        assert_eq!(quest("sonar_win_medium").progress(&game(1, GameResult::Win)), 0);
        let tactics = |result, powers, crates| Event::SonarTactics { result, powers, crates };
        assert_eq!(quest("sonar_tactics_win").progress(&tactics(GameResult::Win, 0, 0)), 1);
        assert_eq!(quest("sonar_tactics_win").progress(&tactics(GameResult::Loss, 9, 3)), 0);
        assert_eq!(quest("sonar_powers_6").progress(&tactics(GameResult::Loss, 4, 0)), 4);
        assert_eq!(quest("sonar_crates_2").progress(&tactics(GameResult::Win, 2, 1)), 1);
        // Tactics games still count as Sonar games.
        assert_eq!(quest("sonar_play_3").progress(&tactics(GameResult::Win, 2, 1)), 0);
    }

    #[test]
    fn quests_2048() {
        let game = |points, max_tile| Event::Game2048 { points, max_tile };
        assert_eq!(quest("g2048_play_3").progress(&game(0, 8)), 1);
        assert_eq!(quest("g2048_tile_512").progress(&game(9_000, 256)), 0);
        assert_eq!(quest("g2048_tile_512").progress(&game(3_000, 1024)), 1);
        assert_eq!(quest("g2048_score_10000").progress(&game(9_999, 2048)), 0);
        assert_eq!(quest("g2048_score_10000").progress(&game(10_000, 512)), 1);
        assert_eq!(quest("wam_play_3").progress(&game(10_000, 512)), 0);
    }

    #[test]
    fn sling_squad_quests() {
        let round = |score| Event::AngryBirdRound { score, cleared: false };
        assert_eq!(quest("ab_play_3").progress(&round(0)), 1);
        assert_eq!(quest("ab_score_5000").progress(&round(4_999)), 0);
        assert_eq!(quest("ab_score_5000").progress(&round(5_000)), 1);
        assert_eq!(quest("ab_total_15000").progress(&round(7_250)), 7_250);
        assert_eq!(quest("ab_total_15000").progress(&round(-3)), 0);
        let clear = |cleared| Event::AngryBirdRound { score: 3_000, cleared };
        assert_eq!(quest("ab_clear_2").progress(&clear(true)), 1);
        assert_eq!(quest("ab_clear_2").progress(&clear(false)), 0);
    }

    #[test]
    fn snake_quests() {
        let run = |score, best_combo| Event::SnakeRun { score, best_combo };
        assert_eq!(quest("snake_play_3").progress(&run(10, 1)), 1);
        assert_eq!(quest("snake_score_3000").progress(&run(2_999, 5)), 0);
        assert_eq!(quest("snake_score_3000").progress(&run(3_000, 1)), 1);
        assert_eq!(quest("snake_combo_5").progress(&run(100, 3)), 0);
        assert_eq!(quest("snake_combo_5").progress(&run(100, 5)), 1);
        assert_eq!(quest("snake_play_3").progress(&Event::WhackRound { score: 1, golden_hits: 0 }), 0);
    }

    #[test]
    fn checkers_quests() {
        let game = |level, result| Event::CheckersGame { level, result };
        assert_eq!(quest("checkers_play_3").progress(&game(1, GameResult::Loss)), 1);
        assert_eq!(quest("checkers_win_medium").progress(&game(1, GameResult::Win)), 0);
        assert_eq!(quest("checkers_win_medium").progress(&game(2, GameResult::Win)), 1);
        assert_eq!(quest("checkers_win_medium").progress(&game(3, GameResult::Draw)), 0);
    }

    #[test]
    fn brick_quests() {
        let run = |bricks, level_cleared, endless_wave| Event::BrickRun { bricks, level_cleared, endless_wave };
        assert_eq!(quest("brick_bricks_150").progress(&run(37, false, 0)), 37);
        assert_eq!(quest("brick_bricks_150").progress(&run(-4, false, 0)), 0);
        assert_eq!(quest("brick_clear_3").progress(&run(30, true, 0)), 1);
        assert_eq!(quest("brick_clear_3").progress(&run(30, false, 0)), 0);
        assert_eq!(quest("brick_wave_5").progress(&run(90, false, 4)), 0);
        assert_eq!(quest("brick_wave_5").progress(&run(90, false, 5)), 1);
        assert_eq!(quest("brick_wave_5").progress(&Event::SnakeRun { score: 9_000, best_combo: 5 }), 0);
    }

    #[test]
    fn flap_quests() {
        let run = |gaps, bars| Event::FlapRun { gaps, bars };
        assert_eq!(quest("flap_play_3").progress(&run(0, 0)), 1);
        assert_eq!(quest("flap_bars_30").progress(&run(12, 7)), 7);
        assert_eq!(quest("flap_bars_30").progress(&run(12, -2)), 0);
        assert_eq!(quest("flap_gaps_25").progress(&run(24, 9)), 0);
        assert_eq!(quest("flap_gaps_25").progress(&run(25, 0)), 1);
        assert_eq!(quest("flap_play_3").progress(&Event::MysteryBox), 0);
    }

    #[test]
    fn rally_quests() {
        let m = |longest_rally, powers| Event::RallyMatch { won: false, longest_rally, powers };
        assert_eq!(quest("rally_play_3").progress(&m(0, 0)), 1);
        assert_eq!(quest("rally_long_15").progress(&m(14, 0)), 0);
        assert_eq!(quest("rally_long_15").progress(&m(15, 0)), 1);
        assert_eq!(quest("rally_powers_5").progress(&m(3, 2)), 2);
        assert_eq!(quest("rally_powers_5").progress(&m(3, -1)), 0);
        assert_eq!(quest("rally_play_3").progress(&Event::MysteryBox), 0);
    }

    #[test]
    fn picross_quests() {
        let solve = |mistakes| Event::PicrossSolve { mistakes };
        assert_eq!(quest("picross_solve_3").progress(&solve(4)), 1);
        assert_eq!(quest("picross_clean").progress(&solve(1)), 0);
        assert_eq!(quest("picross_clean").progress(&solve(0)), 1);
        assert_eq!(quest("picross_race_2").progress(&Event::PicrossRace { won: false }), 1);
        assert_eq!(quest("picross_race_2").progress(&solve(0)), 0);
    }

    #[test]
    fn block_drop_quests() {
        let run = |lines, max_chain| Event::BlockRun { lines, max_chain };
        assert_eq!(quest("block_play_3").progress(&run(0, 0)), 1);
        assert_eq!(quest("block_lines_40").progress(&run(17, 1)), 17);
        assert_eq!(quest("block_lines_40").progress(&run(-3, 1)), 0);
        assert_eq!(quest("block_chain_3").progress(&run(30, 2)), 0);
        assert_eq!(quest("block_chain_3").progress(&run(30, 3)), 1);
        assert_eq!(quest("block_chain_3").progress(&Event::PicrossSolve { mistakes: 0 }), 0);
    }
}
