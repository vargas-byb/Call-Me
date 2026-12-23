// Testes contra um servidor local: `npm run db:local && npm run dev`, depois `npm test`.
// Com convite: `npm run dev -- --var INVITE_CODE:teste` e `INVITE_CODE=teste npm test`.
import test from "node:test";
import assert from "node:assert/strict";

const invite = process.env.INVITE_CODE;
const BASE = process.env.CALLME_URL ?? "http://127.0.0.1:8787";

async function call(method, path, { token, body, raw, type } = {}) {
  if (path === "/register" && invite) body = { invite, ...body };
  const headers = {};
  if (token) headers.authorization = `Bearer ${token}`;
  if (type) headers["content-type"] = type;
  const res = await fetch(BASE + path, { method, headers, body: raw ?? (body && JSON.stringify(body)) });
  const isJson = res.headers.get("content-type")?.includes("json");
  return { status: res.status, data: isJson ? await res.json() : new Uint8Array(await res.arrayBuffer()) };
}

const id = Date.now().toString(36).slice(-6);
const ana = `ana${id}`;
const bia = `bia${id}`;
let a, b;

test("contas", async () => {
  assert.equal((await call("POST", "/register", { body: { username: "a b", password: "12345678" } })).status, 400);
  assert.equal((await call("POST", "/register", { body: { username: ana, password: "curta" } })).status, 400);
  a = (await call("POST", "/register", { body: { username: ana, password: "senha-da-ana", name: "Ana" } })).data.token;
  b = (await call("POST", "/register", { body: { username: bia, password: "senha-da-bia" } })).data.token;
  assert.ok(a && b);
  if (invite) {
    const semConvite = { username: `x${id}`, password: "12345678", invite: "errado" };
    assert.equal((await call("POST", "/register", { body: semConvite })).status, 403);
  }
  assert.equal((await call("POST", "/register", { body: { username: ana.toUpperCase(), password: "12345678" } })).status, 409);
  assert.equal((await call("POST", "/login", { body: { username: ana, password: "errada123" } })).status, 401);
  assert.equal((await call("POST", "/login", { body: { username: `@${ana}`, password: "senha-da-ana" } })).status, 200);
  assert.equal((await call("GET", "/sync")).status, 401);
  assert.equal((await call("GET", "/sync", { token: "invalido" })).status, 401);
});

test("conversas", async () => {
  assert.equal((await call("GET", `/users?q=${bia}`, { token: a })).data.username, bia);
  assert.equal((await call("GET", "/users?q=ninguem_aqui", { token: a })).status, 404);
  const sent = await call("POST", "/messages", { token: a, body: { to: bia, text: "oi" } });
  assert.equal(sent.status, 200);
  const got = (await call("GET", "/sync?after=0", { token: b })).data;
  assert.deepEqual(got.messages.map((m) => [m.from, m.to, m.text]), [[ana, bia, "oi"]]);
  assert.equal(got.users[0].name, "Ana");
  assert.equal((await call("GET", `/sync?after=${sent.data.id}`, { token: b })).data.messages.length, 0);
});

test("mídias", async () => {
  const bytes = new Uint8Array([0xff, 0xd8, 0xff, 1, 2, 3]);
  assert.equal((await call("PUT", "/media", { token: a, raw: bytes, type: "text/html" })).status, 415);
  const media = (await call("PUT", "/media", { token: a, raw: bytes, type: "image/jpeg" })).data.id;
  assert.deepEqual((await call("GET", `/media/${media}`, { token: b })).data, bytes);
  assert.equal((await call("GET", `/media/${media}`)).status, 401);
  assert.equal((await call("POST", "/posts", { token: b, body: { media } })).status, 400, "arquivo de outra pessoa");
  const post = (await call("POST", "/posts", { token: a, body: { title: "Praia", media } })).data.id;
  await call("POST", `/posts/${post}/like`, { token: b, body: { liked: true } });
  await call("POST", `/posts/${post}/like`, { token: b, body: { liked: true } });
  const seen = (await call("GET", "/posts", { token: b })).data.find((p) => p.id === post);
  assert.deepEqual([seen.likes, seen.liked, seen.video, seen.author], [1, true, false, ana]);
  assert.equal((await call("DELETE", `/posts/${post}`, { token: b })).status, 403);
  assert.equal((await call("DELETE", `/posts/${post}`, { token: a })).status, 200);
  assert.equal((await call("GET", `/media/${media}`, { token: a })).status, 404);
});

test("anotações: só dono e editores alteram", async () => {
  const n = (await call("POST", "/notes", { token: a })).data;
  const path = `/notes/${n.id}`;
  const saved = (await call("PUT", path, { token: a, body: { title: "Lista", body: "pão", version: n.version } })).data;
  assert.ok((await call("GET", "/notes", { token: b })).data.some((x) => x.id === n.id && x.title === "Lista"));
  assert.equal((await call("PUT", path, { token: b, body: { title: "x", version: saved.version } })).status, 403);
  assert.equal((await call("POST", `${path}/editors`, { token: b, body: { username: bia } })).status, 403);
  const shared = (await call("POST", `${path}/editors`, { token: a, body: { username: bia } })).data;
  assert.deepEqual(shared.editors, [bia]);
  assert.equal((await call("PUT", path, { token: b, body: { title: "Lista", body: "leite", version: saved.version } })).status, 200);
  assert.equal((await call("PUT", path, { token: a, body: { body: "velho", version: saved.version } })).status, 409);
  assert.equal((await call("DELETE", path, { token: b })).status, 403);
  assert.deepEqual((await call("DELETE", `${path}/editors/${bia}`, { token: a })).data.editors, []);
  assert.equal((await call("DELETE", path, { token: a })).status, 200);
});

test("perfil, sair e apagar conta", async () => {
  const me = (await call("PUT", "/me", { token: a, body: { name: "Ana Maria", bio: "oi" } })).data;
  assert.equal(me.name, "Ana Maria");
  assert.equal((await call("DELETE", "/me", { token: a, body: { password: "errada123" } })).status, 401);
  assert.equal((await call("DELETE", "/me", { token: a, body: { password: "senha-da-ana" } })).status, 200);
  assert.equal((await call("GET", "/sync", { token: a })).status, 401);
  assert.equal((await call("GET", "/sync", { token: b })).data.messages.length, 0);
  await call("POST", "/logout", { token: b });
  assert.equal((await call("GET", "/sync", { token: b })).status, 401);
});

test("comentários e áudio", async () => {
  const token = async (u) => (await call("POST", "/register", { body: { username: u, password: "12345678" } })).data.token;
  const [x, y] = [await token(`cx${id}`), await token(`cy${id}`)];
  const post = (await call("POST", "/posts", { token: x, body: { title: "oi" } })).data.id;
  assert.equal((await call("POST", `/posts/${post}/comments`, { token: y, body: { text: "legal" } })).status, 200);
  const list = (await call("GET", `/posts/${post}/comments`, { token: x })).data;
  assert.equal(list[0].text, "legal");
  assert.equal((await call("GET", "/posts", { token: x })).data.find((p) => p.id === post).comments, 1);
  assert.equal((await call("DELETE", `/comments/${list[0].id}`, { token: x })).status, 200);
  assert.equal((await call("PUT", "/media", { token: x, raw: new Uint8Array(10), type: "audio/mp4" })).status, 200);
});
