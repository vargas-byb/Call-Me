// Repassa call-me.app.br para a API no Supabase (supabase/functions/api).
export default {
  fetch(req, env) {
    const u = new URL(req.url);
    const headers = new Headers(req.headers);
    headers.set("x-proxy-key", env.PROXY_KEY);
    headers.set("x-client-ip", req.headers.get("cf-connecting-ip") ?? "local");
    return fetch("https://kpaksmitenzqnuykwbav.supabase.co/functions/v1/api" + u.pathname + u.search, {
      method: req.method, headers, redirect: "manual",
      body: req.method === "GET" || req.method === "HEAD" ? undefined : req.body,
    });
  },
};
