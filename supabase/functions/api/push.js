// Notificações pelo Firebase Cloud Messaging (HTTP v1).
// Precisa do secret FCM_SERVICE_ACCOUNT (o JSON da conta de serviço do Firebase).
const b64url = (data) =>
  btoa(typeof data === "string" ? String.fromCharCode(...new TextEncoder().encode(data)) : String.fromCharCode(...data))
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/, "");

let cached = { token: null, until: 0 };

async function accessToken(account) {
  const now = Math.floor(Date.now() / 1000);
  if (cached.token && cached.until > now + 60) return cached.token;
  const unsigned = [
    { alg: "RS256", typ: "JWT" },
    {
      iss: account.client_email,
      scope: "https://www.googleapis.com/auth/firebase.messaging",
      aud: "https://oauth2.googleapis.com/token",
      iat: now,
      exp: now + 3600,
    },
  ]
    .map((part) => b64url(JSON.stringify(part)))
    .join(".");
  const der = Uint8Array.from(atob(account.private_key.replace(/-----[^-]+-----|\s/g, "")), (c) => c.charCodeAt(0));
  const key = await crypto.subtle.importKey("pkcs8", der, { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" }, false, [
    "sign",
  ]);
  const signature = await crypto.subtle.sign("RSASSA-PKCS1-v1_5", key, new TextEncoder().encode(unsigned));
  const res = await fetch("https://oauth2.googleapis.com/token", {
    method: "POST",
    body: new URLSearchParams({
      grant_type: "urn:ietf:params:oauth:grant-type:jwt-bearer",
      assertion: `${unsigned}.${b64url(new Uint8Array(signature))}`,
    }),
  });
  if (!res.ok) throw new Error(`login no Firebase falhou (${res.status})`);
  const data = await res.json();
  cached = { token: data.access_token, until: now + data.expires_in };
  return cached.token;
}

export async function notify(env, userId, from, text) {
  if (!env.FCM_SERVICE_ACCOUNT) return;
  const { results } = await env.DB.prepare("SELECT token FROM push_tokens WHERE user_id = ?").bind(userId).all();
  if (!results.length) return;
  const account = JSON.parse(env.FCM_SERVICE_ACCOUNT);
  const bearer = await accessToken(account);
  const body = text.startsWith("🎤 Áudio #") ? "🎤 Áudio" : [...text].slice(0, 200).join("");
  await Promise.all(
    results.map(async ({ token }) => {
      const res = await fetch(`https://fcm.googleapis.com/v1/projects/${account.project_id}/messages:send`, {
        method: "POST",
        headers: { authorization: `Bearer ${bearer}`, "content-type": "application/json" },
        body: JSON.stringify({
          message: { token, data: { title: from.name, body, from: from.username }, android: { priority: "HIGH" } },
        }),
      });
      // 404 = app desinstalado ou token trocado.
      if (res.status === 404) await env.DB.prepare("DELETE FROM push_tokens WHERE token = ?").bind(token).run();
    }),
  );
}
