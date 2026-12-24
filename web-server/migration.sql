ALTER TABLE messages ADD COLUMN edited INTEGER NOT NULL DEFAULT 0;
ALTER TABLE messages ADD COLUMN deleted INTEGER NOT NULL DEFAULT 0;
ALTER TABLE messages ADD COLUMN changed INTEGER NOT NULL DEFAULT 0;
CREATE INDEX messages_changed ON messages (changed);
CREATE TABLE push_tokens (token TEXT PRIMARY KEY, user_id INTEGER NOT NULL, session_hash TEXT NOT NULL);
CREATE INDEX push_tokens_user ON push_tokens (user_id);
