// Ponta a ponta: o servidor só guarda chaves públicas e repassa o texto já cifrado.
export const SEALED = "🔒1:";

export function sealed(fail, value) {
  if (typeof value !== "string" || !value.startsWith(SEALED)) fail(426, "Atualize o Call-Me para enviar mensagens.");
  if (value.length > 9e4 || !/^[A-Za-z0-9+/=]+$/.test(value.slice(SEALED.length))) fail(400, "Mensagem inválida.");
  return value;
}

export default function wire(routes, { json, fail, body, userByName }) {
  async function publish({ req, db, user, tokenHash }) {
    const key = String((await body(req)).key ?? "");
    if (!/^[A-Za-z0-9+/]{43}=$/.test(key)) fail(400, "Chave inválida.");
    await db.prepare(`INSERT INTO device_keys (pub, user_id, session_hash) VALUES (?, ?, ?)
      ON CONFLICT (pub) DO UPDATE SET session_hash = excluded.session_hash WHERE device_keys.user_id = excluded.user_id`)
      .bind(key, user.id, tokenHash).run();
    return json({});
  }
  /** `peer` é um @usuário ou "#id" de um grupo de que a pessoa participa ou participou. */
  async function list({ db, url, user }) {
    const peer = url.searchParams.get("peer") ?? "";
    let ids;
    if (peer.startsWith("#")) {
      const gid = Number(peer.slice(1)) || 0;
      if (!(await db.prepare("SELECT 1 FROM grupo_membros WHERE group_id = ? AND user_id = ?").bind(gid, user.id).first())) {
        fail(403, "Você não participa deste grupo.");
      }
      ids = (await db.prepare("SELECT user_id AS id FROM grupo_membros WHERE group_id = ? AND until IS NULL").bind(gid).all()).results;
    } else ids = [await userByName(db, peer)];
    const users = {};
    for (const id of new Set([user.id, ...ids.map((u) => u.id)])) {
      const { results } = await db.prepare(`SELECT u.username, k.pub,
          (SELECT COUNT(*) FROM sessions s WHERE s.token_hash = k.session_hash) AS live
        FROM users u LEFT JOIN device_keys k ON k.user_id = u.id WHERE u.id = ?`).bind(id).all();
      if (!results.length) continue;
      const all = results.filter((r) => r.pub);
      users[results[0].username] = { all: all.map((r) => r.pub), active: all.filter((r) => Number(r.live)).map((r) => r.pub) };
    }
    return json({ users });
  }
  routes.push(["PUT", /^\/keys$/, publish], ["GET", /^\/keys$/, list]);
}
