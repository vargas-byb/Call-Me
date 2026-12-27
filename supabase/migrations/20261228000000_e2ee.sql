-- Chave pública de cada aparelho (a privada nunca sai dele).
CREATE TABLE IF NOT EXISTS device_keys (pub TEXT PRIMARY KEY, user_id BIGINT NOT NULL, session_hash TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS device_keys_user ON device_keys (user_id);
ALTER TABLE device_keys ENABLE ROW LEVEL SECURITY;
