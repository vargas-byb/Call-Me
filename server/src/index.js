// Retransmissor do Call-Me. Guarda chaves públicas e mensagens JÁ CIFRADAS até
// o destinatário buscar. Não tem como ler o conteúdo de nenhuma mensagem.
import { DurableObject } from "cloudflare:workers";

const MAX_BODY = 64 * 1024;
const MAX_SKEW = 300; // segundos
const MAX_MAILBOX = 1000;
const MAX_PER_SENDER = 200;
const MAX_ONE_TIME = 100;
const TTL = 30 * 24 * 3600;
const ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

const enc = new TextEncoder();
const reply = (data, status = 200) => Response.json(data, { status });
const fail = (status) => reply({ error: status }, status);
const unb64 = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
const hex = (buf) => [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, "0")).join("");

async function codeOf(keyBytes) {
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", keyBytes));
  let acc = 0, bits = 0, out = "";
  for (const byte of hash.slice(0, 20)) {
    acc = ((acc << 8) | byte) & 0x1fff;
    bits += 8;
    while (bits >= 5) {
      bits -= 5;
      out += ALPHABET[(acc >> bits) & 31];
    }
  }
  return out;
}

/** Confere a assinatura do pedido e devolve quem pediu. */
async function authenticate(request, path, body) {
  const key = request.headers.get("x-callme-key");
  const time = request.headers.get("x-callme-time");
  const sig = request.headers.get("x-callme-sig");
  if (!key || !time || !sig) return null;
  if (!(Math.abs(Date.now() / 1000 - Number(time)) <= MAX_SKEW)) return null;
  try {
    const raw = unb64(key);
    const pub = await crypto.subtle.importKey("raw", raw, { name: "Ed25519" }, false, ["verify"]);
    const digest = hex(await crypto.subtle.digest("SHA-256", body));
    const text = `callme-v1\n${request.method}\n${path}\n${time}\n${digest}`;
    const ok = await crypto.subtle.verify("Ed25519", pub, unb64(sig), enc.encode(text));
    return ok ? { code: await codeOf(raw), key } : null;
  } catch {
    return null;
  }
}

async function readBody(request) {
  if (Number(request.headers.get("content-length") ?? 0) > MAX_BODY) return null;
  const body = await request.arrayBuffer();
  return body.byteLength > MAX_BODY ? null : body;
}

const isSigned = (k) =>
  k && typeof k.key === "string" && typeof k.sig === "string" && k.key.length <= 64 && k.sig.length <= 128;

export default {
  async fetch(request, env) {
    const path = new URL(request.url).pathname;
    const body = await readBody(request);
    if (!body) return fail(413);
    const me = await authenticate(request, path, body);
    if (!me) return fail(401);

    let data = null;
    if (request.method === "POST") {
      try {
        data = JSON.parse(new TextDecoder().decode(body));
      } catch {
        return fail(400);
      }
      if (!data || typeof data !== "object") return fail(400);
    }
    const box = (code) => env.MAILBOX.get(env.MAILBOX.idFromName(code));
    const route = `${request.method} ${path}`;

    // Diretório de nomes: cada nome é de quem registrou primeiro.
    const norm = (n) => (typeof n === "string" ? n.trim().replace(/\s+/g, " ").toLowerCase().slice(0, 40) : "");
    if (route === "POST /v1/name" || route === "POST /v1/find") {
      const name = norm(data.name);
      if (!name) return fail(400);
      if (route === "POST /v1/find") {
        const code = await box("@" + name).holder();
        return code ? reply({ code }) : fail(404);
      }
      if (!(await box("@" + name).claim(me.code))) return fail(409);
      const old = await box(me.code).rename(name);
      if (old && old !== name) await box("@" + old).release(me.code);
      return reply({});
    }
    if (route === "DELETE /v1/me") {
      const old = await box(me.code).rename(null);
      if (old) await box("@" + old).release(me.code);
    }

    if (route === "POST /v1/keys") {
      const list = data.one_time;
      if (!isSigned(data.identity) || !Array.isArray(list) || list.length > MAX_ONE_TIME || !list.every(isSigned)) {
        return fail(400);
      }
      if (data.fallback && !isSigned(data.fallback)) return fail(400);
      await box(me.code).publish(me.key, data.identity, data.fallback ?? null, list);
      return reply({});
    }
    if (route === "GET /v1/inbox") return reply(await box(me.code).inbox());
    if (route === "POST /v1/inbox/ack") {
      if (!Array.isArray(data.seqs) || !data.seqs.every(Number.isInteger)) return fail(400);
      await box(me.code).ack(data.seqs.slice(0, MAX_MAILBOX));
      return reply({});
    }
    if (route === "DELETE /v1/me") {
      await box(me.code).wipe();
      return reply({});
    }

    const match = path.match(/^\/v1\/users\/([0-9A-HJKMNP-TV-Z]{32})\/(bundle|identity|messages)$/);
    if (!match) return fail(404);
    const [, code, what] = match;
    if (request.method === "GET" && what !== "messages") {
      const found = await box(code).bundle(what === "bundle");
      return found ? reply(found) : fail(404);
    }
    if (request.method === "POST" && what === "messages") {
      if (![0, 1].includes(data.type) || typeof data.body !== "string") return fail(400);
      const status = await box(code).deliver(me.code, { type: data.type, body: data.body });
      return status === 200 ? reply({}) : fail(status);
    }
    return fail(405);
  },
};

/** Uma caixa por pessoa. */
export class Mailbox extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    this.sql = ctx.storage.sql;
    this.setup();
  }

  setup() {
    this.sql.exec(`
      CREATE TABLE IF NOT EXISTS owner (id INTEGER PRIMARY KEY, signing_key TEXT, identity TEXT, fallback TEXT);
      CREATE TABLE IF NOT EXISTS one_time (key TEXT PRIMARY KEY, sig TEXT);
      CREATE TABLE IF NOT EXISTS messages (seq INTEGER PRIMARY KEY AUTOINCREMENT, sender TEXT, envelope TEXT, at INTEGER);
    `);
  }

  owner() {
    return this.sql.exec("SELECT * FROM owner WHERE id = 1").toArray()[0];
  }

  count(query, ...args) {
    return this.sql.exec(query, ...args).one().n;
  }

  publish(signingKey, identity, fallback, oneTime) {
    const old = this.owner();
    this.sql.exec(
      "INSERT OR REPLACE INTO owner (id, signing_key, identity, fallback) VALUES (1, ?, ?, ?)",
      signingKey,
      JSON.stringify(identity),
      fallback ? JSON.stringify(fallback) : (old?.fallback ?? null),
    );
    for (const k of oneTime) {
      this.sql.exec("INSERT OR IGNORE INTO one_time (key, sig) VALUES (?, ?)", k.key, k.sig);
    }
    this.sql.exec(
      "DELETE FROM one_time WHERE rowid NOT IN (SELECT rowid FROM one_time ORDER BY rowid DESC LIMIT ?)",
      MAX_ONE_TIME,
    );
  }

  bundle(takeOneTime) {
    const owner = this.owner();
    if (!owner) return null;
    const out = { signing_key: owner.signing_key, identity: JSON.parse(owner.identity) };
    if (takeOneTime) {
      const next = this.sql.exec("SELECT key, sig FROM one_time ORDER BY rowid LIMIT 1").toArray()[0];
      if (next) {
        this.sql.exec("DELETE FROM one_time WHERE key = ?", next.key);
        out.one_time = next;
      } else if (owner.fallback) {
        out.one_time = JSON.parse(owner.fallback);
      }
    }
    return out;
  }

  deliver(sender, envelope) {
    if (!this.owner()) return 404;
    this.prune();
    if (this.count("SELECT COUNT(*) AS n FROM messages") >= MAX_MAILBOX) return 429;
    if (this.count("SELECT COUNT(*) AS n FROM messages WHERE sender = ?", sender) >= MAX_PER_SENDER) return 429;
    this.sql.exec(
      "INSERT INTO messages (sender, envelope, at) VALUES (?, ?, ?)",
      sender,
      JSON.stringify(envelope),
      Math.floor(Date.now() / 1000),
    );
    return 200;
  }

  prune() {
    this.sql.exec("DELETE FROM messages WHERE at < ?", Math.floor(Date.now() / 1000) - TTL);
  }

  async claim(code) {
    const holder = await this.ctx.storage.get("user");
    if (holder && holder !== code) return false;
    await this.ctx.storage.put("user", code);
    return true;
  }

  holder() {
    return this.ctx.storage.get("user");
  }

  async release(code) {
    if ((await this.ctx.storage.get("user")) === code) await this.ctx.storage.delete("user");
  }

  async rename(name) {
    const old = await this.ctx.storage.get("name");
    if (name) await this.ctx.storage.put("name", name);
    else await this.ctx.storage.delete("name");
    return old;
  }

  inbox() {
    this.prune();
    const messages = this.sql
      .exec("SELECT seq, sender, envelope FROM messages ORDER BY seq LIMIT 50")
      .toArray()
      .map((r) => ({ seq: r.seq, from: r.sender, envelope: JSON.parse(r.envelope) }));
    return {
      messages,
      one_time_count: this.count("SELECT COUNT(*) AS n FROM one_time"),
      registered: Boolean(this.owner()),
    };
  }

  ack(seqs) {
    for (const seq of seqs) this.sql.exec("DELETE FROM messages WHERE seq = ?", seq);
  }

  async wipe() {
    await this.ctx.storage.deleteAll();
    this.setup();
  }
}
