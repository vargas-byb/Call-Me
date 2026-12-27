// Grupos do Call-Me: membros, admins, permissões e mensagens. `wire` encaixa as rotas na API.
export default function wire(routes, h) {
  const { json, fail, body, str, username, userByName, ownMedia, dropMedia, limit, attempt, now, notify, sealed } = h;
  const MAX = 256;
  const LAST = "(SELECT COALESCE(MAX(id), 0) FROM messages)";
  const SEE = `EXISTS (SELECT 1 FROM grupo_membros g WHERE g.group_id = m.group_id AND g.user_id = ?1
    AND m.id > g.since AND (g.until IS NULL OR m.id <= g.until))`;
  const MSG = `SELECT m.id, f.username AS "from", COALESCE(t.username, '') AS "to", m.group_id AS "group", m.sys, m.text, m.ts, m.edited, m.deleted
    FROM messages m JOIN users f ON f.id = m.from_id LEFT JOIN users t ON t.id = m.to_id`;
  const all = async (db, sql, ...a) => (await db.prepare(sql).bind(...a).all()).results;
  const one = (db, sql, ...a) => db.prepare(sql).bind(...a).first();
  const run = (db, sql, ...a) => db.prepare(sql).bind(...a).run();

  async function view(db, gid, user) {
    const g = await one(db, "SELECT g.*, u.username AS creator FROM grupos g LEFT JOIN users u ON u.id = g.created_by WHERE g.id = ?", gid);
    const mine = await one(db, "SELECT * FROM grupo_membros WHERE group_id = ? AND user_id = ?", gid, user.id);
    const out = mine.until !== null;
    const members = out ? [] : await all(db, `SELECT u.username, u.name, u.bio, u.photo, m.admin FROM grupo_membros m
      JOIN users u ON u.id = m.user_id WHERE m.group_id = ? AND m.until IS NULL ORDER BY m.admin DESC, u.name`, gid);
    return {
      id: g.id, name: g.name, about: g.about, photo: g.photo, creator: g.creator ?? "", out,
      admin: !out && !!mine.admin, editAdmins: !!g.edit_admins, sendAdmins: !!g.send_admins,
      members: members.map((m) => ({ ...m, admin: !!m.admin })),
    };
  }
  async function member(db, gid, user, { admin = false } = {}) {
    const row = await one(db, `SELECT g.*, m.admin FROM grupos g JOIN grupo_membros m ON m.group_id = g.id
      WHERE g.id = ? AND m.user_id = ? AND m.until IS NULL`, gid, user.id);
    if (!row) fail(403, "Você não participa deste grupo.");
    if (admin && !row.admin) fail(403, "Só admins do grupo podem fazer isso.");
    return row;
  }
  const system = (db, gid, user, text) =>
    one(db, "INSERT INTO messages (from_id, to_id, group_id, sys, text, ts) VALUES (?, 0, ?, 1, ?, ?) RETURNING id", user.id, gid, text, now());
  async function people(db, list) {
    if (!Array.isArray(list) || list.length > MAX) fail(400, "Lista de pessoas inválida.");
    const found = [];
    for (const name of new Set(list.map(username))) found.push(await userByName(db, name));
    return found;
  }
  async function add(db, gid, user, list) {
    const { n } = await one(db, "SELECT COUNT(*) AS n FROM grupo_membros WHERE group_id = ? AND until IS NULL", gid);
    if (n + list.length > MAX) fail(400, `O grupo aceita até ${MAX} pessoas.`);
    for (const p of list) {
      const r = await run(db, `INSERT INTO grupo_membros (group_id, user_id, admin, since) VALUES (?, ?, 0, ${LAST})
        ON CONFLICT (group_id, user_id) DO UPDATE SET admin = 0, since = ${LAST}, until = NULL WHERE grupo_membros.until IS NOT NULL`, gid, p.id);
      if (r.meta.changes) await system(db, gid, user, `adicionou @${p.username}`);
    }
  }
  /** Grupo sem admin passa o cargo para o membro mais antigo. */
  const fixAdmins = (db) =>
    run(db, `UPDATE grupo_membros SET admin = 1 WHERE ctid IN (
      SELECT (SELECT ctid FROM grupo_membros x WHERE x.group_id = g.id AND x.until IS NULL ORDER BY since, user_id LIMIT 1)
      FROM grupos g WHERE NOT EXISTS (SELECT 1 FROM grupo_membros a WHERE a.group_id = g.id AND a.until IS NULL AND a.admin = 1))`);

  async function create({ req, db, user }) {
    const data = await body(req);
    const name = str(data.name, 50, { required: true, label: "Nome do grupo" });
    const list = (await people(db, data.members ?? [])).filter((p) => p.id !== user.id);
    if (!list.length) fail(400, "Adicione pelo menos uma pessoa.");
    const photo = data.photo ? await ownMedia(db, user, data.photo, ["image/"]) : null;
    await limit(db, `grp:${user.id}`, 20, 3600);
    await attempt(db, `grp:${user.id}`);
    const { id } = await one(db, "INSERT INTO grupos (name, photo, created_by, ts) VALUES (?, ?, ?, ?) RETURNING id", name, photo, user.id, now());
    await run(db, `INSERT INTO grupo_membros (group_id, user_id, admin, since) VALUES (?, ?, 1, ${LAST})`, id, user.id);
    await system(db, id, user, `criou o grupo “${name}”`);
    await add(db, id, user, list);
    return json(await view(db, id, user));
  }
  async function update({ req, db, env, user, params }) {
    const gid = Number(params[0]);
    const g = await member(db, gid, user);
    const data = await body(req);
    const flags = data.editAdmins !== undefined || data.sendAdmins !== undefined;
    if ((flags || g.edit_admins) && !g.admin) fail(403, "Só admins do grupo podem fazer isso.");
    const name = data.name === undefined ? g.name : str(data.name, 50, { required: true, label: "Nome do grupo" });
    const about = data.about === undefined ? g.about : str(data.about, 500, { label: "Descrição" });
    let photo = g.photo;
    if (data.photo !== undefined && data.photo !== g.photo) photo = data.photo === null ? null : await ownMedia(db, user, data.photo, ["image/"]);
    const edit = data.editAdmins === undefined ? g.edit_admins : Number(!!data.editAdmins);
    const send = data.sendAdmins === undefined ? g.send_admins : Number(!!data.sendAdmins);
    await run(db, "UPDATE grupos SET name = ?, about = ?, photo = ?, edit_admins = ?, send_admins = ? WHERE id = ?", name, about, photo, edit, send, gid);
    if (name !== g.name) await system(db, gid, user, `mudou o nome do grupo para “${name}”`);
    if (about !== g.about) await system(db, gid, user, "mudou a descrição do grupo");
    if (photo !== g.photo) await system(db, gid, user, "mudou a foto do grupo");
    if (edit !== g.edit_admins || send !== g.send_admins) await system(db, gid, user, "mudou as permissões do grupo");
    if (g.photo && g.photo !== photo) await dropMedia(env, g.photo);
    return json(await view(db, gid, user));
  }
  async function addMembers({ req, db, user, params }) {
    const gid = Number(params[0]);
    await member(db, gid, user, { admin: true });
    await add(db, gid, user, await people(db, (await body(req)).members));
    return json(await view(db, gid, user));
  }
  async function setAdmin({ req, db, user, params }) {
    const gid = Number(params[0]);
    const g = await member(db, gid, user, { admin: true });
    const other = await userByName(db, params[1]);
    const admin = Number(!!(await body(req)).admin);
    if (!admin && other.id === g.created_by) fail(403, "Quem criou o grupo continua admin.");
    const r = await run(db, "UPDATE grupo_membros SET admin = ?1 WHERE group_id = ?2 AND user_id = ?3 AND until IS NULL AND admin <> ?1", admin, gid, other.id);
    if (r.meta.changes) await system(db, gid, user, admin ? `tornou @${other.username} admin` : `tirou o admin de @${other.username}`);
    await fixAdmins(db);
    return json(await view(db, gid, user));
  }
  async function removeMember({ db, user, params }) {
    const gid = Number(params[0]);
    const other = await userByName(db, params[1]);
    const self = other.id === user.id;
    const g = await member(db, gid, user, { admin: !self });
    if (!self && other.id === g.created_by) fail(403, "Não dá para remover quem criou o grupo.");
    if (await one(db, "SELECT 1 FROM grupo_membros WHERE group_id = ? AND user_id = ? AND until IS NULL", gid, other.id)) {
      const { id } = await system(db, gid, user, self ? "saiu" : `removeu @${other.username}`);
      await run(db, "UPDATE grupo_membros SET until = ?, admin = 0 WHERE group_id = ? AND user_id = ?", id, gid, other.id);
      await fixAdmins(db);
    }
    return json(await view(db, gid, user));
  }
  /** Depois de sair, apaga o grupo da própria lista. */
  async function forget({ db, user, params }) {
    await run(db, "DELETE FROM grupo_membros WHERE group_id = ? AND user_id = ? AND until IS NOT NULL", Number(params[0]), user.id);
    return json({});
  }

  const find = (method, path) => routes.find((r) => r[0] === method && r[1].test(path));
  const wrap = (method, path, make) => {
    const route = find(method, path);
    route[2] = make(route[2]);
  };
  // Grupos só vão para quem pede (?g=1); versões antigas do app continuam funcionando.
  wrap("GET", "/sync", (base) => async (c) => {
    const data = await (await base(c)).json();
    const { db, url, user } = c;
    if (url.searchParams.get("g") !== "1") return json(data);
    const after = Number(url.searchParams.get("after")) || 0;
    const rev = Number(url.searchParams.get("rev")) || 0;
    const messages = await all(db, `${MSG} WHERE m.id > ?2 AND ((m.group_id IS NULL AND (m.from_id = ?1 OR m.to_id = ?1)) OR ${SEE}) ORDER BY m.id LIMIT 500`, user.id, after);
    const changes = await all(db, `SELECT m.id, f.username AS "from", COALESCE(t.username, '') AS "to", m.group_id AS "group", m.text, m.edited, m.deleted, m.changed
      FROM messages m JOIN users f ON f.id = m.from_id LEFT JOIN users t ON t.id = m.to_id
      WHERE m.changed > ?2 AND ((m.group_id IS NULL AND (m.from_id = ?1 OR m.to_id = ?1)) OR ${SEE}) ORDER BY m.changed LIMIT 500`, user.id, rev);
    const ids = await all(db, "SELECT group_id FROM grupo_membros WHERE user_id = ?", user.id);
    const groups = [];
    for (const { group_id } of ids) groups.push(await view(db, group_id, user));
    return json({ ...data, messages, changes, rev: changes.at(-1)?.changed ?? rev, more: messages.length === 500, groups });
  });
  wrap("POST", "/messages", (base) => async (c) => {
    const { req, db, env, user, ctx } = c;
    const data = await body(req.clone());
    if (data.group === undefined) return base(c);
    const gid = Number(data.group);
    const text = sealed(fail, data.text);
    const g = await member(db, gid, user);
    if (g.send_admins && !g.admin) fail(403, "Só admins podem enviar mensagens neste grupo.");
    await limit(db, `msg:${user.id}`, 60, 60);
    await attempt(db, `msg:${user.id}`);
    const row = await one(db, "INSERT INTO messages (from_id, to_id, group_id, text, ts) VALUES (?, 0, ?, ?, ?) RETURNING id, ts", user.id, gid, text, now());
    const others = await all(db, "SELECT user_id FROM grupo_membros WHERE group_id = ? AND user_id <> ? AND until IS NULL", gid, user.id);
    const shown = "🔒 Nova mensagem";
    ctx?.waitUntil(Promise.all(others.map((o) => notify(env, o.user_id, { name: g.name, username: `#${gid}` }, `${user.name}: ${shown}`))).catch((e) => console.error("push", e)));
    return json({ id: row.id, from: user.username, to: "", group: gid, text, ts: row.ts });
  });
  for (const method of ["PUT", "DELETE"]) {
    wrap(method, "/messages/1", (base) => async (c) => {
      if (await one(c.db, "SELECT 1 FROM messages WHERE id = ? AND sys = 1", Number(c.params[0]))) fail(403, "Aviso do grupo não pode ser alterado.");
      return base(c);
    });
  }
  wrap("DELETE", "/me", (base) => async (c) => {
    const res = await base(c);
    await c.db.batch([
      c.db.prepare("DELETE FROM grupo_membros WHERE user_id NOT IN (SELECT id FROM users)"),
      c.db.prepare("UPDATE grupos SET photo = NULL WHERE photo NOT IN (SELECT id FROM media)"),
    ]);
    await fixAdmins(c.db);
    return res;
  });
  routes.push(
    ["POST", /^\/groups$/, create],
    ["PUT", /^\/groups\/(\d+)$/, update],
    ["DELETE", /^\/groups\/(\d+)$/, forget],
    ["POST", /^\/groups\/(\d+)\/members$/, addMembers],
    ["PUT", /^\/groups\/(\d+)\/members\/([a-z0-9_.]+)$/, setAdmin],
    ["DELETE", /^\/groups\/(\d+)\/members\/([a-z0-9_.]+)$/, removeMember],
  );
}
