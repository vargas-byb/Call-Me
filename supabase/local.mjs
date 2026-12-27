// Servidor local para testes: a mesma API sobre PGlite (Postgres em memória).
// Uso: npm i --no-save @electric-sql/pglite && node supabase/local.mjs
import { createServer } from "node:http";
import { readFile, readdir } from "node:fs/promises";
import { PGlite } from "@electric-sql/pglite";
import api from "./functions/api/app.js";
import { d1 } from "./functions/api/d1.js";

const pg = new PGlite();
for (const f of (await readdir("supabase/migrations")).sort()) {
  const sql = await readFile(`supabase/migrations/${f}`, "utf8");
  await pg.exec(sql.replace(/^INSERT INTO storage\..*$/m, ""));
}
const runner = (db) => async (q, a) => {
  const r = await db.query(q, a);
  return { rows: r.rows, count: r.affectedRows };
};
const files = new Map();
const env = {
  DB: d1(runner(pg), (fn) => pg.transaction((tx) => fn(runner(tx)))),
  MEDIA: {
    put: async (id, bytes, { metadata }) => files.set(id, { bytes, mime: metadata.mime }),
    getWithMetadata: async (id) => ({ value: files.get(id)?.bytes ?? null, metadata: { mime: files.get(id)?.mime } }),
    delete: async (id) => files.delete(id),
  },
};
const types = { js: "text/javascript", css: "text/css", html: "text/html", png: "image/png" };
createServer(async (req, res) => {
  const path = new URL(req.url, "http://x").pathname;
  const file = path === "/" || path.endsWith("/") ? `${path}index.html` : path;
  if (req.method === "GET" && /\.(js|css|html|png|webmanifest)$/.test(file) && !file.includes("..")) {
    const data = await readFile(`web${file}`).catch(() => null);
    if (data) return res.writeHead(200, { "content-type": types[file.split(".").pop()] ?? "application/json" }).end(data);
  }
  const chunks = [];
  for await (const c of req) chunks.push(c);
  const request = new Request(`http://127.0.0.1${req.url}`, {
    method: req.method, headers: req.headers,
    body: ["GET", "HEAD"].includes(req.method) ? undefined : Buffer.concat(chunks),
  });
  const out = await api(request, env, { waitUntil() {} }, "local");
  res.writeHead(out.status, Object.fromEntries(out.headers)).end(Buffer.from(await out.arrayBuffer()));
}).listen(8787, "127.0.0.1");
// Só no teste local: o que o administrador do servidor enxergaria.
createServer(async (_, res) => res.end(JSON.stringify((await pg.query("SELECT text FROM messages WHERE sys = 0")).rows)))
  .listen(8788, "127.0.0.1");
