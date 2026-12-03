-- Pixel Picross: solo games (campaign pictures and random boards), the
-- campaign progress per picture, and owned cosmetics. A random board's
-- solution comes from its seed; a picture's from shared/picross_pictures.json.
CREATE TABLE IF NOT EXISTS picross_games (
    id          UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    mode        VARCHAR(8)  NOT NULL CHECK (mode IN ('campaign', 'random')),
    -- Campaign: the picture id. Random: NULL.
    picture     VARCHAR(24),
    size        SMALLINT    NOT NULL CHECK (size IN (5, 10, 15, 20)),
    -- Random: the generator seed. Campaign: NULL.
    seed        BIGINT,
    status      VARCHAR(8)  NOT NULL DEFAULT 'playing' CHECK (status IN ('playing', 'won', 'gave_up')),
    mistakes    SMALLINT,
    stars       SMALLINT,
    -- Clock time plus 30 s per mistake.
    time_ms     INTEGER,
    score       INTEGER,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    started_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at TIMESTAMPTZ,
    CHECK ((mode = 'campaign') = (picture IS NOT NULL)),
    CHECK ((mode = 'random') = (seed IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS idx_picross_games_user ON picross_games (user_id, created_at DESC);
-- One unfinished game at a time.
CREATE UNIQUE INDEX IF NOT EXISTS uq_picross_one_playing ON picross_games (user_id) WHERE status = 'playing';

-- A row once a picture is solved: best stars and best time.
CREATE TABLE IF NOT EXISTS picross_pictures (
    user_id    UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    picture    VARCHAR(24) NOT NULL,
    stars      SMALLINT    NOT NULL CHECK (stars BETWEEN 1 AND 3),
    best_ms    INTEGER     NOT NULL CHECK (best_ms >= 0),
    solved_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, picture)
);

CREATE TABLE IF NOT EXISTS picross_items (
    user_id    UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    item_key   VARCHAR(40) NOT NULL,
    source     VARCHAR(8)  NOT NULL CHECK (source IN ('shop', 'drop')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, item_key)
);
