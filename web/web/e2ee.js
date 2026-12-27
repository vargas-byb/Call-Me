// Ponta a ponta (mesmo formato de src/e2ee.rs): X25519 + HKDF-SHA256 + AES-256-GCM.
export const SEALED = "🔒1:";
export const UNREADABLE = "🔒 Mensagem cifrada para outro aparelho";
const enc = new TextEncoder(), dec = new TextDecoder();
const b64 = (b) => { let s = ""; for (const x of new Uint8Array(b)) s += String.fromCharCode(x); return btoa(s); };
const un64 = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
const hex = (b) => [...b].map((x) => x.toString(16).padStart(2, "0")).join("");
const unhex = (s) => Uint8Array.from(s.match(/../g), (x) => parseInt(x, 16));
const random = (n) => crypto.getRandomValues(new Uint8Array(n));
const aes = (raw) => crypto.subtle.importKey("raw", raw, "AES-GCM", false, ["encrypt", "decrypt"]);

async function gcm(raw, data, aad = "") {
  const iv = random(12);
  const out = await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: enc.encode(aad) }, await aes(raw), data);
  const all = new Uint8Array(12 + out.byteLength);
  all.set(iv); all.set(new Uint8Array(out), 12);
  return all;
}
const ungcm = async (raw, all, aad = "") => new Uint8Array(await crypto.subtle.decrypt(
  { name: "AES-GCM", iv: all.slice(0, 12), additionalData: enc.encode(aad) }, await aes(raw), all.slice(12)));

/** Chave deste aparelho; fica guardada mesmo depois de sair, para reabrir as conversas. */
export async function loadKey(username) {
  const slot = `e2ee:${username}`;
  let saved = null;
  try { saved = JSON.parse(localStorage.getItem(slot)); } catch {}
  if (!saved) {
    const pair = await crypto.subtle.generateKey({ name: "X25519" }, true, ["deriveBits"]);
    saved = {
      pub: b64(await crypto.subtle.exportKey("raw", pair.publicKey)),
      priv: b64(await crypto.subtle.exportKey("pkcs8", pair.privateKey)),
    };
    localStorage.setItem(slot, JSON.stringify(saved));
  }
  return { pub: saved.pub, priv: await crypto.subtle.importKey("pkcs8", un64(saved.priv), { name: "X25519" }, false, ["deriveBits"]) };
}

async function shared(me, pub) {
  const other = await crypto.subtle.importKey("raw", un64(pub), { name: "X25519" }, false, []);
  const bits = await crypto.subtle.deriveBits({ name: "X25519", public: other }, me.priv, 256);
  const base = await crypto.subtle.importKey("raw", bits, "HKDF", false, ["deriveBits"]);
  return crypto.subtle.deriveBits({ name: "HKDF", hash: "SHA-256", salt: new Uint8Array(), info: enc.encode("callme-e2ee-1") }, base, 256);
}

/** `aad` amarra a mensagem a quem enviou e à conversa: "de|para" ou "de|#grupo". */
export async function seal(me, keys, text, aad) {
  const secret = random(32), k = {};
  for (const pub of new Set([...keys, me.pub])) k[pub] = b64(await gcm(await shared(me, pub), secret));
  const c = b64(await gcm(secret, enc.encode(text), aad));
  return SEALED + b64(enc.encode(JSON.stringify({ s: me.pub, c, k })));
}

/** `trusted`: chaves publicadas por quem diz ter enviado. */
export async function open(me, trusted, text, aad) {
  const box = JSON.parse(dec.decode(un64(text.slice(SEALED.length))));
  if (!trusted.includes(box.s) || !box.k[me.pub]) throw new Error("chave");
  const secret = await ungcm(await shared(me, box.s), un64(box.k[me.pub]));
  return dec.decode(await ungcm(secret, un64(box.c), aad));
}

export async function sealFile(bytes) {
  const key = random(32);
  return { key: hex(key), data: await gcm(key, bytes) };
}
export const openFile = (key, bytes) => ungcm(unhex(key), new Uint8Array(bytes));
