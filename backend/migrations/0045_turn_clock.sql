-- Online turn clock: when the current move (or fleet/powers setup) began,
-- what it was keyed on (the clock restarts when that changes), and which
-- seat ran out of time this game, if one did.
ALTER TABLE online_rooms ADD COLUMN IF NOT EXISTS turn_at TIMESTAMPTZ NOT NULL DEFAULT now();
ALTER TABLE online_rooms ADD COLUMN IF NOT EXISTS turn_key TEXT NOT NULL DEFAULT '';
ALTER TABLE online_rooms ADD COLUMN IF NOT EXISTS timeout_seat SMALLINT;
