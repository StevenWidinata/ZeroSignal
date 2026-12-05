-- Block Drop online versus. Both seats play the same piece order at once;
-- the server keeps a copy of both games (engine snapshots, the junk on its
-- way to each seat) as JSON in `block_versus` and steps them with each
-- seat's inputs.
ALTER TABLE online_rooms DROP CONSTRAINT IF EXISTS online_rooms_game_check;
ALTER TABLE online_rooms ADD CONSTRAINT online_rooms_game_check
    CHECK (game IN ('connect-four', 'tic-tac-toe', 'chess', 'sonar', 'checkers', 'memory-match', 'echo-rally', 'pixel-picross', 'block-drop'));

-- This game's versus; NULL until both players are in.
ALTER TABLE online_rooms ADD COLUMN IF NOT EXISTS block_versus TEXT;
ALTER TABLE online_rooms DROP CONSTRAINT IF EXISTS online_rooms_block_versus_size_check;
ALTER TABLE online_rooms ADD CONSTRAINT online_rooms_block_versus_size_check CHECK (octet_length(block_versus) <= 65536);

-- One row per player per finished versus game (stats, achievements).
CREATE TABLE IF NOT EXISTS block_drop_matches (
    id         UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id    UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    room_id    UUID        NOT NULL REFERENCES online_rooms(id) ON DELETE CASCADE,
    won        BOOLEAN     NOT NULL,
    score      INTEGER     NOT NULL CHECK (score >= 0),
    lines      INTEGER     NOT NULL CHECK (lines >= 0),
    -- Junk rows sent to the other player.
    sent       INTEGER     NOT NULL CHECK (sent >= 0),
    max_chain  INTEGER     NOT NULL CHECK (max_chain >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_block_drop_matches_user ON block_drop_matches (user_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_block_drop_matches_room ON block_drop_matches (room_id);
