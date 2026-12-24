CREATE TABLE grupos (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, about TEXT NOT NULL DEFAULT '', photo TEXT, created_by INTEGER NOT NULL, edit_admins INTEGER NOT NULL DEFAULT 0, send_admins INTEGER NOT NULL DEFAULT 0, ts INTEGER NOT NULL);
CREATE TABLE grupo_membros (group_id INTEGER NOT NULL, user_id INTEGER NOT NULL, admin INTEGER NOT NULL DEFAULT 0, since INTEGER NOT NULL, until INTEGER, PRIMARY KEY (group_id, user_id));
CREATE INDEX grupo_membros_user ON grupo_membros (user_id);
ALTER TABLE messages ADD COLUMN group_id INTEGER;
ALTER TABLE messages ADD COLUMN sys INTEGER NOT NULL DEFAULT 0;
CREATE INDEX messages_group ON messages (group_id, id);
