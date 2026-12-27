import { sealFile, openFile } from "./e2ee.js";
// Áudio no Call-Me Web: grava em MP4, envia como mídia e mostra um player.
const RE = /🎤 Áudio #([0-9a-f]{32})(?::([0-9a-f]{64}))?/, players = new Map();
const token = () => { try { return localStorage.getItem("token"); } catch { return null; } };
async function send(path, method, body, type) {
  const r = await fetch(path, { method, body, headers: { authorization: `Bearer ${token()}`, "content-type": type } });
  if (!r.ok) throw new Error((await r.json().catch(() => ({}))).error ?? `Erro ${r.status}.`);
  return r.json();
}
function player(id, key) {
  if (players.has(id)) return players.get(id);
  const a = document.createElement("audio");
  a.controls = true; a.preload = "none"; a.style.cssText = "display:block;width:230px;max-width:100%";
  fetch(`/media/${id}`, { headers: { authorization: `Bearer ${token()}` } })
    .then((r) => { if (!r.ok) throw 0; return r.arrayBuffer(); })
    .then(async (b) => new Blob([key ? await openFile(key, b) : b], { type: "audio/mp4" }))
    .then((b) => (a.src = URL.createObjectURL(b)))
    .catch(() => players.delete(id));
  players.set(id, a);
  return a;
}
function setup(form) {
  const mic = document.createElement("button"), cancel = document.createElement("button");
  mic.type = cancel.type = "button";
  mic.className = cancel.className = "round mic";
  const idle = () => { mic.textContent = "🎤"; mic.ariaLabel = "Gravar áudio"; mic.disabled = false; cancel.hidden = true; };
  cancel.textContent = "✕"; cancel.ariaLabel = "Cancelar áudio";
  let rec = null, discard = false;
  cancel.onclick = () => { discard = true; rec?.stop(); };
  mic.onclick = async () => {
    if (rec) return rec.stop();
    const to = decodeURIComponent(location.hash.split("/")[1] ?? "");
    const type = ["audio/mp4;codecs=mp4a.40.2", "audio/mp4"].find((t) => window.MediaRecorder?.isTypeSupported(t));
    if (!type) return alert("Este navegador não grava áudio em MP4. Atualize o Chrome ou o Safari.");
    mic.disabled = true;
    let stream;
    try { stream = await navigator.mediaDevices.getUserMedia({ audio: true }); }
    catch { idle(); return alert("Permita o uso do microfone para gravar."); }
    const parts = [];
    discard = false;
    rec = new MediaRecorder(stream, { mimeType: type, audioBitsPerSecond: 64000 });
    rec.ondataavailable = (e) => parts.push(e.data);
    const limit = setTimeout(() => rec?.stop(), 300000);
    const watch = setInterval(() => { if (!form.isConnected) { discard = true; rec?.stop(); } }, 500);
    rec.onstop = async () => {
      clearTimeout(limit); clearInterval(watch);
      stream.getTracks().forEach((t) => t.stop());
      rec = null;
      if (discard) return idle();
      mic.textContent = "…"; mic.disabled = true; cancel.hidden = true;
      try {
        const { key, data } = await sealFile(await new Blob(parts).arrayBuffer());
        const { id } = await send("/media", "PUT", new Blob([data], { type: "audio/mp4" }), "audio/mp4");
        dispatchEvent(new CustomEvent("callme-audio", { detail: { to, text: `🎤 Áudio #${id}:${key}` } }));
      } catch (e) { alert(`Áudio não enviado. ${e.message}`); }
      idle();
    };
    rec.start();
    mic.disabled = false; mic.textContent = "⏹"; mic.ariaLabel = "Parar e enviar"; cancel.hidden = false;
  };
  idle();
  form.lastElementChild.before(cancel, mic);
}
function scan() {
  document.querySelectorAll("form.send:has(textarea):not(:has(.mic))").forEach(setup);
  document.querySelectorAll(".msg").forEach((m) => {
    const t = [...m.childNodes].find((n) => n.nodeType === 3), found = t?.data.match(RE);
    if (found && found[0] === t.data) t.replaceWith(player(found[1], found[2]));
  });
  document.querySelectorAll(".row small").forEach((s) => { if (RE.test(s.textContent)) s.textContent = s.textContent.replace(RE, "🎤 Áudio"); });
}
new MutationObserver(scan).observe(document.body, { childList: true, subtree: true });
scan();
