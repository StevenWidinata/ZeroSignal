-- Pixel Picross online races. Both seats solve the same random puzzle at
-- once; the server keeps the solution and checks every fill. The race
-- (solution, each seat's squares, freezes, powers and effects) is kept as
-- JSON in `picross_race` and never sent whole to the browsers.
ALTER TABLE online_rooms DROP CONSTRAINT IF EXISTS online_rooms_game_check;
ALTER TABLE online_rooms ADD CONSTRAINT online_rooms_game_check
    CHECK (game IN ('connect-four', 'tic-tac-toe', 'chess', 'sonar', 'checkers', 'memory-match', 'echo-rally', 'pixel-picross'));

-- The whole room plays one mode on one board size (other games keep the defaults).
ALTER TABLE online_rooms ADD COLUMN IF NOT EXISTS picross_mode VARCHAR(8) NOT NULL DEFAULT 'classic';
ALTER TABLE online_rooms DROP CONSTRAINT IF EXISTS online_rooms_picross_mode_check;
ALTER TABLE online_rooms ADD CONSTRAINT online_rooms_picross_mode_check CHECK (picross_mode IN ('classic', 'chaos'));
ALTER TABLE online_rooms ADD COLUMN IF NOT EXISTS picross_size SMALLINT NOT NULL DEFAULT 10;
ALTER TABLE online_rooms DROP CONSTRAINT IF EXISTS online_rooms_picross_size_check;
ALTER TABLE online_rooms ADD CONSTRAINT online_rooms_picross_size_check CHECK (picross_size IN (5, 10, 15, 20));
-- This game's race; NULL until it starts (Chaos: once both kits are in).
ALTER TABLE online_rooms ADD COLUMN IF NOT EXISTS picross_race TEXT;
ALTER TABLE online_rooms DROP CONSTRAINT IF EXISTS online_rooms_picross_race_size_check;
ALTER TABLE online_rooms ADD CONSTRAINT online_rooms_picross_race_size_check CHECK (octet_length(picross_race) <= 32768);

-- Race powers are owned in picross_items next to the cosmetics, keyed
-- "power:<id>" (free ones are never stored).

-- One row per player per finished race game (stats, achievements).
CREATE TABLE IF NOT EXISTS picross_races (
    id         UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id    UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    room_id    UUID        NOT NULL REFERENCES online_rooms(id) ON DELETE CASCADE,
    mode       VARCHAR(8)  NOT NULL CHECK (mode IN ('classic', 'chaos')),
    size       SMALLINT    NOT NULL CHECK (size IN (5, 10, 15, 20)),
    won        BOOLEAN     NOT NULL,
    -- Start of painting to the last square (the winner only).
    time_ms    INTEGER     CHECK (time_ms >= 0),
    mistakes   SMALLINT    NOT NULL,
    powers     SMALLINT    NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_picross_races_user ON picross_races (user_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_picross_races_room ON picross_races (room_id);
