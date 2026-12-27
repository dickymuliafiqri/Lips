
-- v7: application log ring buffer (RFC 5424 severities, JSONL export).
CREATE TABLE IF NOT EXISTS app_logs (
  id         INTEGER PRIMARY KEY,
  ts_ms      INTEGER NOT NULL,
  level      TEXT NOT NULL,
  severity   INTEGER NOT NULL,
  source     TEXT NOT NULL,
  target     TEXT NOT NULL,
  message    TEXT NOT NULL,
  context    TEXT,
  session_id TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_app_logs_ts ON app_logs(ts_ms);
CREATE INDEX IF NOT EXISTS idx_app_logs_level ON app_logs(level, ts_ms);
