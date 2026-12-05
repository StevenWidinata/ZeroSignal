-- Block Drop Endless runs. `start` stores the seed; `finish` replays the
-- player's input events against it, so the score is always computed by the
-- server. (Online versus adds its room columns in a later migration.)
CREATE TABLE IF NOT EXISTS block_drop_runs (
    id           UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id      UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    -- A u32 seed.
    seed         BIGINT      NOT NULL CHECK (seed BETWEEN 0 AND 4294967295),
    block        VARCHAR(24) NOT NULL,
    board        VARCHAR(24) NOT NULL,
    effect       VARCHAR(24) NOT NULL,
    started_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at  TIMESTAMPTZ,
    -- Filled in by `finish`.
    score        INTEGER,
    lines        INTEGER,
    level        INTEGER,
    pieces       INTEGER,
    max_chain    INTEGER,
    best_clear   INTEGER,
    ticks        INTEGER,
    ended_by     VARCHAR(8)  CHECK (ended_by IN ('top_out', 'time', 'quit'))
);

CREATE INDEX IF NOT EXISTS idx_block_drop_runs_user ON block_drop_runs (user_id, started_at DESC);
-- One open run per player: starting a run closes any earlier unfinished one,
-- so runs can't be farmed in parallel.
CREATE UNIQUE INDEX IF NOT EXISTS uq_block_drop_one_open ON block_drop_runs (user_id) WHERE finished_at IS NULL;

-- Block styles, boards and line-clear effects bought in the shop or found as
-- lucky drops.
CREATE TABLE IF NOT EXISTS block_drop_items (
    user_id    UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    item_key   VARCHAR(40) NOT NULL,
    source     VARCHAR(8)  NOT NULL CHECK (source IN ('shop', 'drop')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, item_key)
);
