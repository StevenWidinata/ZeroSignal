-- Index the foreign keys that had none. Deleting a user (daily guest
-- cleanup, account deletion) or a room otherwise scans these tables in full
-- for every row deleted; the user ones also serve the per-player stats.
CREATE INDEX IF NOT EXISTS idx_online_results_host ON online_results (host_id, game);
CREATE INDEX IF NOT EXISTS idx_online_results_guest ON online_results (guest_id, game) WHERE guest_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_online_results_room ON online_results (room_id);
CREATE INDEX IF NOT EXISTS idx_memory_games_room ON memory_games (room_id);
