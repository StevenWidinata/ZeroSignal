-- Echo Rally online rooms. The two browsers play over a direct WebRTC link;
-- the room carries the link's setup messages and each seat's score report.
ALTER TABLE online_rooms DROP CONSTRAINT IF EXISTS online_rooms_game_check;
ALTER TABLE online_rooms ADD CONSTRAINT online_rooms_game_check
    CHECK (game IN ('connect-four', 'tic-tac-toe', 'chess', 'sonar', 'checkers', 'memory-match', 'echo-rally'));

-- The whole room plays one mode to one points target (other games keep the defaults).
ALTER TABLE online_rooms ADD COLUMN IF NOT EXISTS rally_mode VARCHAR(8) NOT NULL DEFAULT 'classic';
ALTER TABLE online_rooms DROP CONSTRAINT IF EXISTS online_rooms_rally_mode_check;
ALTER TABLE online_rooms ADD CONSTRAINT online_rooms_rally_mode_check CHECK (rally_mode IN ('classic', 'chaos'));
ALTER TABLE online_rooms ADD COLUMN IF NOT EXISTS rally_target SMALLINT NOT NULL DEFAULT 5;
ALTER TABLE online_rooms DROP CONSTRAINT IF EXISTS online_rooms_rally_target_check;
ALTER TABLE online_rooms ADD CONSTRAINT online_rooms_rally_target_check CHECK (rally_target IN (5, 7, 11));

-- The latest link message from each seat: an offer (host), an answer or a
-- request for a fresh offer (guest), as JSON text.
ALTER TABLE online_rooms ADD COLUMN IF NOT EXISTS host_signal TEXT;
ALTER TABLE online_rooms ADD COLUMN IF NOT EXISTS guest_signal TEXT;
ALTER TABLE online_rooms DROP CONSTRAINT IF EXISTS online_rooms_signal_size_check;
ALTER TABLE online_rooms ADD CONSTRAINT online_rooms_signal_size_check
    CHECK (octet_length(host_signal) <= 16384 AND octet_length(guest_signal) <= 16384);

-- Each seat's final score for this game ("5-3": host's points, then guest's).
-- The game counts once both agree.
ALTER TABLE online_rooms ADD COLUMN IF NOT EXISTS host_report VARCHAR(8);
ALTER TABLE online_rooms ADD COLUMN IF NOT EXISTS guest_report VARCHAR(8);
-- Reports that disagreed this game: the game is played again with a new seed.
ALTER TABLE online_rooms ADD COLUMN IF NOT EXISTS rally_restarts SMALLINT NOT NULL DEFAULT 0;
