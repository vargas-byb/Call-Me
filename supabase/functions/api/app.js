// API do Call-Me (Supabase Edge Function "api"): contas, mensagens, mídias e anotações, usada pela web e pelo app.
const MAX_MEDIA = 25 * 1024 * 1024;
const MIMES = ["image/jpeg", "image/png", "image/gif", "video/mp4", "audio/mp4"];
const ITERATIONS = 1e5;
const SESSION_TTL = 180 * 86400;
const AUDIO = /^🎤 Áudio #([0-9a-f]{32})$/;
class HttpError extends Error {
  constructor(status, message) {
    super(message);
    this.status = status;
  }
}
const fail = (status, message) => {
  throw new HttpError(status, message);
};
const json = (data, status = 200) => Response.json(data, { status });
const now = () => Math.floor(Date.now() / 1e3);
const hex = (buf) => [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, "0")).join("");
const random = (bytes) => hex(crypto.getRandomValues(new Uint8Array(bytes)));
const sha256 = async (s) => hex(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(s)));
async function hashPassword(password, salt) {
  const key = await crypto.subtle.importKey("raw", new TextEncoder().encode(password), "PBKDF2", false, ["deriveBits"]);
  const params = {
    name: "PBKDF2",
    hash: "SHA-256",
    salt: new TextEncoder().encode(salt),
    iterations: ITERATIONS,
  };
  return hex(await crypto.subtle.deriveBits(params, key, 256));
}
async function body(req) {
  const text = await req.text();
  if (text.length > 1e5) fail(413, "Pedido grande demais.");
  try {
    const data = JSON.parse(text || "{}");
    if (data && typeof data === "object") return data;
  } catch {}
  return fail(400, "Pedido inválido.");
}
function str(value, max, { required = false, label = "Campo" } = {}) {
  const s = typeof value === "string" ? value.trim() : "";
  if (required && !s) fail(400, `${label} é obrigatório.`);
  if ([...s].length > max) fail(400, `${label} passa de ${max} caracteres.`);
  return s;
}
const username = (value) =>
  String(value ?? "")
    .trim()
    .replace(/^@/, "")
    .toLowerCase();
const publicUser = (u) => ({ username: u.username, name: u.name, bio: u.bio, photo: u.photo ?? null });
async function userByName(db, name) {
  const u = await db.prepare("SELECT * FROM users WHERE username = ?").bind(username(name)).first();
  return u ?? fail(404, "Pessoa não encontrada.");
}
async function limit(db, key, max, seconds) {
  const since = now() - seconds;
  const { n } = await db
    .prepare("SELECT COUNT(*) AS n FROM attempts WHERE key = ? AND ts > ?")
    .bind(key, since)
    .first();
  if (n >= max) fail(429, "Muitas tentativas. Espere alguns minutos.");
}
const attempt = (db, key) => db.prepare("INSERT INTO attempts (key, ts) VALUES (?, ?)").bind(key, now()).run();
async function newSession(db, user) {
  const token = random(32);
  await db
    .prepare("INSERT INTO sessions (token_hash, user_id, created) VALUES (?, ?, ?)")
    .bind(await sha256(token), user.id, now())
    .run();
  return json({ token, me: publicUser(user) });
}
async function register({ req, db, env, ip }) {
  const data = await body(req);
  const user = username(data.username);
  if (!/^[a-z0-9_.]{3,20}$/.test(user)) fail(400, "Usuário: de 3 a 20 letras, números, ponto ou _.");
  const password = String(data.password ?? "");
  if (password.length < 8 || password.length > 100) fail(400, "A senha precisa de pelo menos 8 caracteres.");
  const name = str(data.name, 30) || user;
  await limit(db, `reg:${ip}`, 5, 3600);
  await attempt(db, `reg:${ip}`);
  if (env.INVITE_CODE && String(data.invite ?? "").trim() !== env.INVITE_CODE) {
    fail(403, "Código de convite inválido.");
  }
  const salt = random(16);
  const row = await db
    .prepare(
      "INSERT INTO users (username, name, pass_hash, pass_salt, created) VALUES (?, ?, ?, ?, ?) ON CONFLICT (username) DO NOTHING RETURNING *",
    )
    .bind(user, name, await hashPassword(password, salt), salt, now())
    .first();
  if (!row) fail(409, "Esse usuário já existe.");
  return newSession(db, row);
}
async function checkPassword(db, user, password, key) {
  await limit(db, key, 10, 900);
  const ok = user && (await hashPassword(String(password ?? ""), user.pass_salt)) === user.pass_hash;
  if (!ok) {
    await attempt(db, key);
    fail(401, "Usuário ou senha incorretos.");
  }
}
async function login({ req, db, ip }) {
  const data = await body(req);
  const name = username(data.username);
  const user = await db.prepare("SELECT * FROM users WHERE username = ?").bind(name).first();
  await checkPassword(db, user, data.password, `login:${ip}:${name}`);
  return newSession(db, user);
}
async function authenticate(req, db) {
  const token = (req.headers.get("authorization") ?? "").replace(/^Bearer /, "");
  if (!token) fail(401, "Entre na sua conta.");
  const tokenHash = await sha256(token);
  const user = await db
    .prepare("SELECT u.* FROM sessions s JOIN users u ON u.id = s.user_id WHERE s.token_hash = ? AND s.created > ?")
    .bind(tokenHash, now() - SESSION_TTL)
    .first();
  if (!user) fail(401, "Sessão encerrada. Entre de novo.");
  return { user, tokenHash };
}
async function logout({ db, tokenHash }) {
  await db.prepare("DELETE FROM push_tokens WHERE session_hash = ?").bind(tokenHash).run();
  await db.prepare("DELETE FROM sessions WHERE token_hash = ?").bind(tokenHash).run();
  return json({});
}
async function ownMedia(db, user, id, kinds) {
  const m = await db.prepare("SELECT * FROM media WHERE id = ? AND owner_id = ?").bind(id, user.id).first();
  if (!m || !kinds.some((k) => m.mime.startsWith(k))) fail(400, "Arquivo inválido.");
  return m.id;
}
async function updateMe({ req, db, env, user }) {
  const data = await body(req);
  const name = str(data.name, 30, { required: true, label: "Nome" });
  const bio = str(data.bio, 300, { label: "Bio" });
  let photo = user.photo;
  if (data.photo !== void 0 && data.photo !== user.photo) {
    photo = data.photo === null ? null : await ownMedia(db, user, data.photo, ["image/"]);
  }
  await db.prepare("UPDATE users SET name = ?, bio = ?, photo = ? WHERE id = ?").bind(name, bio, photo, user.id).run();
  if (user.photo && user.photo !== photo) await dropMedia(env, user.photo);
  return json(publicUser({ ...user, name, bio, photo }));
}
async function deleteMe({ req, db, env, user }) {
  const data = await body(req);
  await checkPassword(db, user, data.password, `delete:${user.id}`);
  const files = await db.prepare("SELECT id FROM media WHERE owner_id = ?").bind(user.id).all();
  await Promise.all(files.results.map((m) => env.MEDIA.delete(m.id)));
  const id = user.id;
  const run = (sql, ...args) => db.prepare(sql).bind(...args);
  await db.batch([
    run("DELETE FROM likes WHERE user_id = ? OR post_id IN (SELECT id FROM posts WHERE author_id = ?)", id, id),
    run("DELETE FROM comments WHERE author_id = ? OR post_id IN (SELECT id FROM posts WHERE author_id = ?)", id, id),
    run("DELETE FROM posts WHERE author_id = ?", id),
    run("DELETE FROM note_editors WHERE user_id = ? OR note_id IN (SELECT id FROM notes WHERE owner_id = ?)", id, id),
    run("DELETE FROM notes WHERE owner_id = ?", id),
    run("DELETE FROM messages WHERE from_id = ? OR to_id = ?", id, id),
    run("DELETE FROM media WHERE owner_id = ?", id),
    run("DELETE FROM sessions WHERE user_id = ?", id),
    run("DELETE FROM device_keys WHERE user_id = ?", id),
    run("DELETE FROM push_tokens WHERE user_id = ?", id),
    run("DELETE FROM users WHERE id = ?", id),
  ]);
  return json({});
}
async function findUser({ db, url }) {
  const u = await userByName(db, url.searchParams.get("q"));
  return json(publicUser(u));
}
async function sync({ db, url, user }) {
  const after = Number(url.searchParams.get("after")) || 0;
  const { results } = await db
    .prepare(
      `SELECT m.id, f.username AS "from", t.username AS "to", m.text, m.ts, m.edited, m.deleted
         FROM messages m JOIN users f ON f.id = m.from_id JOIN users t ON t.id = m.to_id
        WHERE (m.from_id = ?1 OR m.to_id = ?1) AND m.id > ?2
        ORDER BY m.id LIMIT 500`,
    )
    .bind(user.id, after)
    .all();
  const peers = await db
    .prepare(
      `SELECT username, name, bio, photo FROM users WHERE id IN (
         SELECT to_id FROM messages WHERE from_id = ?1
         UNION SELECT from_id FROM messages WHERE to_id = ?1)`,
    )
    .bind(user.id)
    .all();
  const rev = Number(url.searchParams.get("rev")) || 0;
  const changes = await db
    .prepare(
      `SELECT m.id, f.username AS "from", t.username AS "to", m.text, m.edited, m.deleted, m.changed
         FROM messages m JOIN users f ON f.id = m.from_id JOIN users t ON t.id = m.to_id
        WHERE (m.from_id = ?1 OR m.to_id = ?1) AND m.changed > ?2 ORDER BY m.changed LIMIT 500`,
    )
    .bind(user.id, rev)
    .all();
  return json({
    changes: changes.results,
    rev: changes.results.at(-1)?.changed ?? rev,
    me: publicUser(user),
    messages: results,
    users: peers.results,
    more: results.length === 500,
  });
}
async function sendMessage({ req, db, env, user, ctx }) {
  const data = await body(req);
  const text = sealed(fail, data.text);
  const to = await userByName(db, data.to);
  await limit(db, `msg:${user.id}`, 60, 60);
  await attempt(db, `msg:${user.id}`);
  const row = await db
    .prepare("INSERT INTO messages (from_id, to_id, text, ts) VALUES (?, ?, ?, ?) RETURNING id, ts")
    .bind(user.id, to.id, text, now())
    .first();
  ctx?.waitUntil(notify(env, to.id, user, text).catch((e) => console.error("push", e)));
  return json({ id: row.id, from: user.username, to: to.username, text, ts: row.ts });
}
/** Só quem enviou pode editar ou apagar; a mudança vale para os dois lados. */
async function ownMessage(db, id, user) {
  const m = await db.prepare("SELECT * FROM messages WHERE id = ? AND from_id = ?").bind(id, user.id).first();
  if (!m || m.deleted) fail(404, "Mensagem não encontrada.");
  return m;
}
const NEXT_CHANGE = "(SELECT COALESCE(MAX(changed), 0) + 1 FROM messages)";
async function editMessage({ req, db, user, params }) {
  const text = sealed(fail, (await body(req)).text);
  const m = await ownMessage(db, Number(params[0]), user);
  await db
    .prepare(`UPDATE messages SET text = ?, edited = 1, changed = ${NEXT_CHANGE} WHERE id = ?`)
    .bind(text, m.id)
    .run();
  return json({});
}
async function deleteMessage({ db, env, url, user, params }) {
  const m = await ownMessage(db, Number(params[0]), user);
  await db
    .prepare(`UPDATE messages SET text = '', deleted = 1, changed = ${NEXT_CHANGE} WHERE id = ?`)
    .bind(m.id)
    .run();
  // Cifrada, só quem enviou sabe qual era o áudio.
  const audio = url.searchParams.get("media") ?? m.text.match(AUDIO)?.[1];
  if (audio && (await db.prepare("SELECT 1 FROM media WHERE id = ? AND owner_id = ?").bind(audio, user.id).first())) {
    await dropMedia(env, audio);
  }
  return json({});
}
async function registerPush({ req, db, user, tokenHash }) {
  const token = str((await body(req)).token, 4096, { required: true, label: "Token" });
  await db
    .prepare("INSERT INTO push_tokens (token, user_id, session_hash) VALUES (?, ?, ?) ON CONFLICT (token) DO UPDATE SET user_id = excluded.user_id, session_hash = excluded.session_hash")
    .bind(token, user.id, tokenHash)
    .run();
  return json({});
}
async function upload({ req, db, env, user }) {
  const mime = req.headers.get("content-type") ?? "";
  if (!MIMES.includes(mime)) fail(415, "Só fotos (JPG/PNG) e vídeos MP4.");
  const length = Number(req.headers.get("content-length"));
  if (!length) fail(411, "Tamanho do arquivo não informado.");
  if (length > MAX_MEDIA) fail(413, "O arquivo passa de 25 MB.");
  await limit(db, `up:${user.id}`, 40, 3600);
  await attempt(db, `up:${user.id}`);
  const id = random(16);
  const bytes = await req.arrayBuffer();
  if (bytes.byteLength > MAX_MEDIA) fail(413, "O arquivo passa de 25 MB.");
  await env.MEDIA.put(id, bytes, {
    metadata: {
      mime,
    },
  });
  await db
    .prepare("INSERT INTO media (id, owner_id, mime, created) VALUES (?, ?, ?, ?)")
    .bind(id, user.id, mime, now())
    .run();
  return json({ id });
}
async function download({ env, params }) {
  const { value, metadata } = await env.MEDIA.getWithMetadata(params[0], "stream");
  if (!value) fail(404, "Arquivo não encontrado.");
  return new Response(value, {
    headers: { "content-type": metadata?.mime ?? "application/octet-stream", "x-content-type-options": "nosniff" },
  });
}
async function dropMedia(env, id) {
  await env.MEDIA.delete(id);
  await env.DB.prepare("DELETE FROM media WHERE id = ?").bind(id).run();
}
async function listPosts({ db, user }) {
  const { results } = await db
    .prepare(
      `SELECT p.id, u.username AS author, u.name AS author_name, u.photo AS author_photo,
              p.title, p.caption, p.media_id AS media, m.mime, p.ts,
              (SELECT COUNT(*) FROM likes l WHERE l.post_id = p.id) AS likes, (SELECT COUNT(*) FROM comments c WHERE c.post_id = p.id) AS comments,
              EXISTS (SELECT 1 FROM likes l WHERE l.post_id = p.id AND l.user_id = ?) AS liked
         FROM posts p JOIN users u ON u.id = p.author_id LEFT JOIN media m ON m.id = p.media_id
        ORDER BY p.id DESC LIMIT 50`,
    )
    .bind(user.id)
    .all();
  return json(results.map(({ mime, liked, ...p }) => ({ ...p, video: !!mime?.startsWith("video/"), liked: !!liked })));
}
async function createPost({ req, db, user }) {
  const data = await body(req);
  const title = str(data.title, 80, { label: "Título" });
  const caption = str(data.caption, 2e3, { label: "Legenda" });
  const media = data.media ? await ownMedia(db, user, data.media, ["image/", "video/"]) : null;
  if (!title && !caption && !media) fail(400, "A publicação está vazia.");
  const row = await db
    .prepare("INSERT INTO posts (author_id, title, caption, media_id, ts) VALUES (?, ?, ?, ?, ?) RETURNING id")
    .bind(user.id, title, caption, media, now())
    .first();
  return json(row);
}
async function likePost({ req, db, user, params }) {
  const { liked } = await body(req);
  const id = Number(params[0]);
  if (!(await db.prepare("SELECT 1 FROM posts WHERE id = ?").bind(id).first())) fail(404, "Publicação não encontrada.");
  const sql = liked
    ? "INSERT INTO likes (post_id, user_id) VALUES (?, ?) ON CONFLICT DO NOTHING"
    : "DELETE FROM likes WHERE post_id = ? AND user_id = ?";
  await db.prepare(sql).bind(id, user.id).run();
  return json({});
}
async function deletePost({ db, env, user, params }) {
  const id = Number(params[0]);
  const post = await db.prepare("SELECT * FROM posts WHERE id = ?").bind(id).first();
  if (!post) fail(404, "Publicação não encontrada.");
  if (post.author_id !== user.id) fail(403, "Só quem publicou pode apagar.");
  await db.batch([
    db.prepare("DELETE FROM comments WHERE post_id = ?").bind(id),
    db.prepare("DELETE FROM likes WHERE post_id = ?").bind(id),
    db.prepare("DELETE FROM posts WHERE id = ?").bind(id),
  ]);
  if (post.media_id) {
    const used = await db
      .prepare("SELECT 1 FROM posts WHERE media_id = ?1 UNION SELECT 1 FROM users WHERE photo = ?1")
      .bind(post.media_id)
      .first();
    if (!used) await dropMedia(env, post.media_id);
  }
  return json({});
}
const NOTE_SQL = `SELECT n.id, u.username AS owner, n.title, n.body, n.version, n.ts,
    (SELECT COALESCE(json_agg(e.username), '[]')::text FROM note_editors ne JOIN users e ON e.id = ne.user_id
      WHERE ne.note_id = n.id) AS editors
  FROM notes n JOIN users u ON u.id = n.owner_id`;
const note = (row) => ({ ...row, editors: JSON.parse(row.editors) });
const loadNote = async (db, id) => note(await db.prepare(`${NOTE_SQL} WHERE n.id = ?`).bind(id).first());
async function listNotes({ db }) {
  const { results } = await db.prepare(`${NOTE_SQL} ORDER BY n.ts DESC LIMIT 100`).all();
  return json(results.map(note));
}
async function createNote({ db, user }) {
  const row = await db
    .prepare("INSERT INTO notes (owner_id, ts) VALUES (?, ?) RETURNING id")
    .bind(user.id, now())
    .first();
  return json(await loadNote(db, row.id));
}
async function noteFor(db, id, user, { ownerOnly = false } = {}) {
  const n = await db.prepare("SELECT * FROM notes WHERE id = ?").bind(id).first();
  if (!n) fail(404, "Anotação não encontrada.");
  if (n.owner_id === user.id) return n;
  if (!ownerOnly) {
    const editor = await db
      .prepare("SELECT 1 FROM note_editors WHERE note_id = ? AND user_id = ?")
      .bind(id, user.id)
      .first();
    if (editor) return n;
  }
  return fail(403, "Você não pode alterar esta anotação.");
}
async function updateNote({ req, db, user, params }) {
  const data = await body(req);
  const id = Number(params[0]);
  await noteFor(db, id, user);
  const title = str(data.title, 120, { label: "Título" });
  const text = String(data.body ?? "");
  if (text.length > 5e4) fail(400, "Anotação grande demais.");
  const done = await db
    .prepare("UPDATE notes SET title = ?, body = ?, version = version + 1, ts = ? WHERE id = ? AND version = ?")
    .bind(title, text, now(), id, Number(data.version))
    .run();
  if (!done.meta.changes) fail(409, "Outra pessoa alterou esta anotação. Abra de novo.");
  return json(await loadNote(db, id));
}
async function deleteNote({ db, user, params }) {
  const id = Number(params[0]);
  await noteFor(db, id, user, { ownerOnly: true });
  await db.batch([
    db.prepare("DELETE FROM note_editors WHERE note_id = ?").bind(id),
    db.prepare("DELETE FROM notes WHERE id = ?").bind(id),
  ]);
  return json({});
}
async function addEditor({ req, db, user, params }) {
  const id = Number(params[0]);
  await noteFor(db, id, user, { ownerOnly: true });
  const other = await userByName(db, (await body(req)).username);
  if (other.id !== user.id) {
    await db.prepare("INSERT INTO note_editors (note_id, user_id) VALUES (?, ?) ON CONFLICT DO NOTHING").bind(id, other.id).run();
  }
  return json(await loadNote(db, id));
}
async function removeEditor({ db, user, params }) {
  const id = Number(params[0]);
  await noteFor(db, id, user, { ownerOnly: true });
  const other = await userByName(db, params[1]);
  await db.prepare("DELETE FROM note_editors WHERE note_id = ? AND user_id = ?").bind(id, other.id).run();
  return json(await loadNote(db, id));
}
async function listComments({ db, params }) {
  const { results } = await db
    .prepare(
      "SELECT c.id, u.username AS author, u.name AS author_name, c.text, c.ts FROM comments c JOIN users u ON u.id = c.author_id WHERE c.post_id = ? ORDER BY c.id LIMIT 200",
    )
    .bind(Number(params[0]))
    .all();
  return json(results);
}
async function addComment({ req, db, user, params }) {
  const text = str((await body(req)).text, 500, { required: true, label: "Comentário" });
  const id = Number(params[0]);
  if (!(await db.prepare("SELECT 1 FROM posts WHERE id = ?").bind(id).first())) fail(404, "Publicação não encontrada.");
  await limit(db, "com:" + user.id, 20, 60);
  await attempt(db, "com:" + user.id);
  await db
    .prepare("INSERT INTO comments (post_id, author_id, text, ts) VALUES (?, ?, ?, ?)")
    .bind(id, user.id, text, now())
    .run();
  return json({});
}
async function deleteComment({ db, user, params }) {
  const id = Number(params[0]);
  const c = await db
    .prepare("SELECT c.author_id, p.author_id AS owner FROM comments c JOIN posts p ON p.id = c.post_id WHERE c.id = ?")
    .bind(id)
    .first();
  if (!c) fail(404, "Comentário não encontrado.");
  if (c.author_id !== user.id && c.owner !== user.id) fail(403, "Você não pode apagar este comentário.");
  await db.prepare("DELETE FROM comments WHERE id = ?").bind(id).run();
  return json({});
}
const PUBLIC = [
  ["POST", /^\/register$/, register],
  ["POST", /^\/login$/, login],
];
const PRIVATE = [
  ["POST", /^\/logout$/, logout],
  ["PUT", /^\/me$/, updateMe],
  ["DELETE", /^\/me$/, deleteMe],
  ["GET", /^\/users$/, findUser],
  ["GET", /^\/sync$/, sync],
  ["POST", /^\/messages$/, sendMessage],
  ["PUT", /^\/messages\/(\d+)$/, editMessage],
  ["DELETE", /^\/messages\/(\d+)$/, deleteMessage],
  ["POST", /^\/push$/, registerPush],
  ["PUT", /^\/media$/, upload],
  ["GET", /^\/media\/([0-9a-f]{32})$/, download],
  ["GET", /^\/posts$/, listPosts],
  ["POST", /^\/posts$/, createPost],
  ["POST", /^\/posts\/(\d+)\/like$/, likePost],
  ["DELETE", /^\/posts\/(\d+)$/, deletePost],
  ["GET", /^\/posts\/(\d+)\/comments$/, listComments],
  ["POST", /^\/posts\/(\d+)\/comments$/, addComment],
  ["DELETE", /^\/comments\/(\d+)$/, deleteComment],
  ["GET", /^\/notes$/, listNotes],
  ["POST", /^\/notes$/, createNote],
  ["PUT", /^\/notes\/(\d+)$/, updateNote],
  ["DELETE", /^\/notes\/(\d+)$/, deleteNote],
  ["POST", /^\/notes\/(\d+)\/editors$/, addEditor],
  ["DELETE", /^\/notes\/(\d+)\/editors\/([a-z0-9_.]+)$/, removeEditor],
];
import { notify } from "./push.js";
import wire from "./groups.js";
import e2ee, { sealed } from "./e2ee.js";

e2ee(PRIVATE, { json, fail, body, userByName });
wire(PRIVATE, { json, fail, body, str, username, userByName, ownMedia, dropMedia, limit, attempt, now, notify, sealed });

export default async function api(req, env, exec, ip) {
  const url = new URL(req.url);
  url.pathname = url.pathname.replace(/^\/api(?=\/)/, "");
  const ctx = { req, env, url, ctx: exec, db: env.DB, ip };
    try {
      for (const [list, isPublic] of [
        [PUBLIC, true],
        [PRIVATE, false],
      ]) {
        for (const [method, pattern, handler] of list) {
          const match = req.method === method && url.pathname.match(pattern);
          if (!match) continue;
          const auth = isPublic ? {} : await authenticate(req, env.DB);
          return await handler({ ...ctx, ...auth, params: match.slice(1) });
        }
      }
      return json({ error: "Não encontrado." }, 404);
    } catch (e) {
      if (e instanceof HttpError) return json({ error: e.message }, e.status);
      console.error(e);
      return json({ error: "Erro no servidor." }, 500);
    }
}
