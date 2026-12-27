import postgres from "npm:postgres@3.4.5";
import api from "./app.js";
import { d1 } from "./d1.js";

const env = (name: string) => Deno.env.get(name);
const sql = postgres(env("SUPABASE_DB_URL")!, {
  prepare: false,
  max: 3,
  types: { bigint: { to: 20, from: [20], serialize: String, parse: Number } },
});
const runner = (s: any) => async (q: string, a: any[]) => {
  const rows = await s.unsafe(q, a);
  return { rows: [...rows], count: rows.count };
};
const DB = d1(runner(sql), (fn: any) => sql.begin((tx: any) => fn(runner(tx))));

// Mídias no bucket privado "media" (mesma interface do KV usado antes).
const KEY = env("SUPABASE_SERVICE_ROLE_KEY")!;
const storage = (id: string, init: RequestInit = {}) =>
  fetch(`${env("SUPABASE_URL")}/storage/v1/object/media/${id}`, {
    ...init,
    headers: { authorization: `Bearer ${KEY}`, apikey: KEY, ...init.headers },
  });
const MEDIA = {
  async put(id: string, bytes: ArrayBuffer, { metadata }: any) {
    const res = await storage(id, { method: "POST", body: bytes, headers: { "content-type": metadata.mime } });
    if (!res.ok) throw new Error(`storage ${res.status}`);
  },
  async getWithMetadata(id: string) {
    const res = await storage(id);
    return { value: res.ok ? res.body : null, metadata: { mime: res.headers.get("content-type") } };
  },
  async delete(id: string) {
    await storage(id, { method: "DELETE" });
  },
};

Deno.serve(async (req: Request) => {
  // Com proxy_key na tabela config, só o domínio call-me.app.br chama a API, e o IP informado por ele é confiável.
  const [row] = await sql`SELECT value FROM config WHERE key = 'proxy_key'`;
  const key = row?.value;
  if (key && req.headers.get("x-proxy-key") !== key) return Response.json({ error: "Acesso negado." }, { status: 403 });
  const ip = (key && req.headers.get("x-client-ip")) || (req.headers.get("x-forwarded-for")?.split(",")[0] ?? "local");
  const vars = { DB, MEDIA, FCM_SERVICE_ACCOUNT: env("FCM_SERVICE_ACCOUNT"), INVITE_CODE: env("INVITE_CODE") };
  // @ts-ignore EdgeRuntime existe no Supabase
  return api(req, vars, { waitUntil: (p: Promise<unknown>) => EdgeRuntime.waitUntil(p) }, ip);
});
