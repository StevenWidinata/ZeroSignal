-- The owner retired every game Daily (2026-12): the Daily modes of Snake
-- Signal, Brick Breaker, Signal Flap, Whack-a-Mole, Minefield, 2048 and
-- Sudoku, the Chess and Checkers daily puzzles, the Sonar Daily Hunt, the
-- 6 achievements (and titles) and 4 quests that needed them. Their data is
-- deleted for good. Coins and XP already paid stay (wallet ledger).

-- 1. Running-total boards (Chess, Checkers, Sonar): the daily puzzles and
-- the Daily Hunt wrote board 5 and added to the player's running total.
-- Take those points back out of every later row, then drop the rows.
UPDATE scores s
SET score = s.score - (
    SELECT COALESCE(SUM(d.gained), 0)
    FROM scores d
    WHERE d.user_id = s.user_id AND d.game_id = s.game_id AND d.level = 5 AND d.created_at < s.created_at
)
WHERE s.game_id IN ('chess', 'checkers', 'sonar') AND s.level <> 5
  AND EXISTS (
    SELECT 1 FROM scores d
    WHERE d.user_id = s.user_id AND d.game_id = s.game_id AND d.level = 5 AND d.created_at < s.created_at
  );
DELETE FROM scores WHERE game_id IN ('chess', 'checkers', 'sonar') AND level = 5;

-- 2. Best-score Daily boards.
DELETE FROM scores
WHERE (game_id, level) IN (
    ('snake-signal', 4), ('whack-a-mole', 4), ('minefield', 4), ('2048', 4),
    ('brick-breaker', 3), ('signal-flap', 2), ('sudoku', 5)
);

-- 3. Daily runs and games.
DELETE FROM snake_runs WHERE mode = 'daily';
DELETE FROM wam_runs WHERE mode = 'daily';
DELETE FROM mf_games WHERE difficulty = 'daily';
DELETE FROM g2048_runs WHERE mode = 'daily';
DELETE FROM brick_runs WHERE mode = 'daily';
DELETE FROM flap_runs WHERE mode = 'daily';
DELETE FROM sudoku_games WHERE level = 'daily';

DROP INDEX IF EXISTS uq_snake_daily;
DROP INDEX IF EXISTS uq_wam_daily;
DROP INDEX IF EXISTS idx_mf_one_daily;
DROP INDEX IF EXISTS uq_g2048_daily;
DROP INDEX IF EXISTS uq_brick_daily;
DROP INDEX IF EXISTS uq_flap_daily;
DROP INDEX IF EXISTS uq_sudoku_one_daily;

-- 4. The daily puzzles and the Daily Hunt.
DROP TABLE IF EXISTS chess_puzzle_runs;
DROP TABLE IF EXISTS checkers_puzzle_runs;
DROP TABLE IF EXISTS sonar_daily_runs;

-- 5. The 6 Daily achievements and their titles (taken off anyone wearing one).
DELETE FROM user_achievements
WHERE achievement_id IN ('mf_daily_5', 'chess_puzzle_streak', 'sonar_eagle_eye',
                         'checkers_puzzle_streak', 'sudoku_daily_streak', 'flap_daily_flyer');
DELETE FROM user_items
WHERE item_id IN ('title-daily-devotee', 'title-puzzle-sage', 'title-eagle-eye',
                  'title-jump-master', 'title-week-of-nines', 'title-daily-flyer');
UPDATE avatars SET loadout = loadout - 'title', updated_at = now()
WHERE loadout ->> 'title' IN ('title-daily-devotee', 'title-puzzle-sage', 'title-eagle-eye',
                              'title-jump-master', 'title-week-of-nines', 'title-daily-flyer');
UPDATE outfit_presets SET loadout = loadout - 'title', updated_at = now()
WHERE loadout ->> 'title' IN ('title-daily-devotee', 'title-puzzle-sage', 'title-eagle-eye',
                              'title-jump-master', 'title-week-of-nines', 'title-daily-flyer');

-- 6. The 4 Daily quests: unclaimed ones from earlier days go. Today's are
-- swapped for a new quest by the server; claimed ones stay as history.
DELETE FROM daily_quests
WHERE quest_id IN ('chess_puzzle', 'checkers_puzzle', 'sonar_daily', 'sudoku_daily')
  AND claimed_at IS NULL
  AND day < (now() AT TIME ZONE 'Asia/Jakarta')::date;
