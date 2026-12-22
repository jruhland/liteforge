-- V013: Content-addressed Tigris raw log pointers and multi-instance session grouping.
-- Enables splitting a single uploaded WoWCombatLog.txt across multiple raid/dungeon
-- reports while storing the compressed raw log ONCE in Tigris and keeping only a
-- lightweight pointer (`raw_object_key`) in Postgres.

ALTER TABLE log_reports
    ADD COLUMN IF NOT EXISTS raw_object_key TEXT NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS session_group  TEXT NOT NULL DEFAULT '';

CREATE INDEX IF NOT EXISTS idx_log_reports_session_group
    ON log_reports (session_group)
    WHERE session_group <> '';
