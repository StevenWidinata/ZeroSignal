-- Memory Match against Zero-Bot: one game at a time per player. The board
-- comes from `seed`; `moves` replays it; `memory` is what the bot remembers
-- (it plays only from what a player could see).
CREATE TABLE IF NOT EXISTS memory_bot_games (
    id          UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    level       VARCHAR(8)  NOT NULL CHECK (level IN ('easy', 'medium', 'hard', 'master')),
    mode        VARCHAR(8)  NOT NULL CHECK (mode IN ('classic', 'chaos')),
    size        VARCHAR(8)  NOT NULL CHECK (size IN ('small', 'medium', 'large')),
    seed        BIGINT      NOT NULL,
    kit_player  TEXT        NOT NULL DEFAULT '',
    kit_bot     TEXT        NOT NULL DEFAULT '',
    moves       TEXT        NOT NULL DEFAULT '',
    memory      JSONB       NOT NULL DEFAULT '{"known": [], "seen_moves": 0}',
    status      VARCHAR(8)  NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'won', 'lost', 'drawn', 'resigned')),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS idx_memory_bot_games_user ON memory_bot_games (user_id, created_at DESC);

-- Games against Zero-Bot count like room games: no room, the bot's level.
ALTER TABLE memory_games ALTER COLUMN room_id DROP NOT NULL;
ALTER TABLE memory_games ADD COLUMN IF NOT EXISTS bot_level VARCHAR(8);
