// Call-Me Web. Todo texto vindo do servidor entra como nó de texto (nunca innerHTML).
import { SEALED, UNREADABLE, loadKey, seal, open } from "./e2ee.js";
const app = document.getElementById("app");
const local = {
  get: (k) => { try { return localStorage.getItem(k); } catch { return null; } },
  set: (k, v) => { try { v == null ? localStorage.removeItem(k) : localStorage.setItem(k, v); } catch {} },
};
const touch = matchMedia("(pointer: coarse)").matches;
const MAX_MEDIA = 25 * 1024 * 1024;

let token = local.get("token"), me = null, epoch = 0, last = 0;
let rev = 0, editing = null, messages = [], users = new Map(), media = new Map(), read = {};
let device = null, directory = new Map();
let pending = [], drafts = new Map(), sequence = 0;
let dirty = false, shownHash = "", polling = false, failures = 0;

function el(tag, props = {}, ...kids) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...kids.filter((k) => k != null && k !== false));
  return node;
}
/** Botão que fica desativado enquanto a ação roda, para não repetir o envio. */
function button(text, onclick, className = "btn") {
  const b = el("button", { type: "button", textContent: text, className });
  b.onclick = () => busy(b, onclick);
  return b;
}
async function busy(b, fn) {
  if (b.disabled) return;
  b.disabled = true;
  try { await fn(); } catch (e) { toast(e.message); } finally { b.disabled = false; }
}
async function run(fn) { try { await fn(); } catch (e) { toast(e.message); } }

const PATHS = {
  Conversas: "M21 11.5a8.4 8.4 0 0 1-12.3 7.4L3 21l2.1-5.7A8.4 8.4 0 1 1 21 11.5z",
  "Mídias": "M3 6a3 3 0 0 1 3-3h12a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3zM21 15l-5-5L5 21M8.5 7a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3z",
  "Anotações": "M5 5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2zM9 8h6M9 12h6M9 16h3",
  "Você": "M12 4a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM4 21a8 8 0 0 1 16 0",
  send: "M4 12 20 4l-6 16-3-7z", back: "M15 5l-7 7 7 7", search: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM20 20l-4-4",
  heart: "M12 20S4 15 4 9a4 4 0 0 1 8-1 4 4 0 0 1 8 1c0 6-8 11-8 11z", plus: "M12 5v14M5 12h14",
  comment: "M4 5h16v11H10l-6 4z",
};
function icon(name) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg"), path = document.createElementNS(ns, "path");
  svg.setAttribute("viewBox", "0 0 24 24"); svg.setAttribute("aria-hidden", "true");
  path.setAttribute("d", PATHS[name]); svg.append(path);
  return svg;
}
function iconButton(name, label, onclick, className = "icon") {
  const b = button("", onclick, className);
  b.ariaLabel = b.title = label; b.append(icon(name));
  return b;
}
function avatar(name, photo) {
  const box = el("span", { className: "avatar", textContent: (name || "?").trim().charAt(0).toUpperCase() });
  if (photo) box.append(mediaNode(photo));
  return box;
}
const person = (name, username, photo) => el("div", { className: "by" }, avatar(name, photo),
  el("div", { className: "who" }, el("b", { textContent: name }), el("small", { textContent: `@${username}` })));
const field = (label, control) => el("label", { className: "field" }, el("span", { textContent: label }), control);
const note = (text) => el("p", { className: "hint", textContent: text });

const hour = (ts) => new Date(ts * 1000).toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });
function day(ts) {
  const d = new Date(ts * 1000);
  const yesterday = new Date(); yesterday.setDate(yesterday.getDate() - 1);
  if (d.toDateString() === new Date().toDateString()) return "Hoje";
  if (d.toDateString() === yesterday.toDateString()) return "Ontem";
  return d.toLocaleDateString("pt-BR");
}
/** Transforma endereços http(s) em links; o resto continua sendo texto puro. */
function linkify(text) {
  return text.split(/(https?:\/\/[^\s<>"']+[^\s<>"'.,;:!?)\]])/g).map((part, i) =>
    i % 2 ? el("a", { href: part, textContent: part, target: "_blank", rel: "noopener noreferrer" }) : part);
}

function toast(text, ok = false) {
  document.querySelector(".toast")?.remove();
  const t = el("div", { className: ok ? "toast ok" : "toast", role: ok ? "status" : "alert", textContent: text });
  document.body.append(t);
  setTimeout(() => t.remove(), 4000);
}

async function request(path, method = "GET", data, type) {
  const headers = {}, mine = epoch;
  if (token) headers.authorization = `Bearer ${token}`;
  if (data !== undefined) headers["content-type"] = type ?? "application/json";
  let res;
  try {
    res = await fetch(path, { method, headers, body: data === undefined || type ? data : JSON.stringify(data) });
  } catch {
    throw new Error("Sem conexão. Confira a internet e tente de novo.");
  }
  if (res.ok) return res;
  const error = (await res.json().catch(() => ({}))).error ?? `Erro ${res.status}.`;
  if (res.status === 401 && token && mine === epoch) { reset(); authScreen(); }
  throw Object.assign(new Error(error), { status: res.status });
}
const api = async (...args) => (await request(...args)).json();

function reset() {
  epoch++; token = null; me = null; last = 0; rev = 0; editing = null; dirty = false; failures = 0;
  device = null; directory = new Map(); messages = []; pending = []; users = new Map(); drafts = new Map(); read = {};
  media.forEach((p) => p.then(URL.revokeObjectURL, () => {})); media = new Map();
  local.set("token", null);
  history.replaceState(null, "", location.pathname);
  document.title = "Call-Me Web";
}

/* ------------------------------------------------------------ Ponta a ponta -- */

async function keysOf(peer, fresh = false) {
  if (fresh || !directory.has(peer)) directory.set(peer, (await api(`/keys?peer=${encodeURIComponent(peer)}`)).users);
  return directory.get(peer);
}
/** Cifra para todos os aparelhos da conversa (e os meus outros). */
async function sealFor(peer, text) {
  const users = await keysOf(peer, true);
  const keys = Object.values(users).flatMap((u) => (u.active.length ? u.active : u.all));
  if (!peer.startsWith("#") && !users[peer]?.all.length) throw new Error(`@${peer} precisa abrir o Call-Me atualizado antes de receber mensagens.`);
  return seal(device, keys, text, `${me.username}|${peer}`);
}
/** Troca o texto cifrado pelo original; mensagens antigas, sem cifra, passam direto. */
async function unseal(m) {
  if (m.sys || !m.text?.startsWith(SEALED)) return;
  const conversation = m.group ? groupKey(m.group) : m.to;
  const peer = m.group ? conversation : m.from === me.username ? m.to : m.from;
  const aad = `${m.from}|${conversation}`;
  try {
    let trusted = (await keysOf(peer))[m.from]?.all;
    try { m.text = await open(device, trusted ?? [], m.text, aad); } catch {
      // Aparelho novo do outro lado: atualiza a lista de chaves uma vez.
      trusted = (await keysOf(peer, true))[m.from]?.all ?? [];
      m.text = await open(device, trusted, m.text, aad);
    }
  } catch { m.text = UNREADABLE; }
}
addEventListener("callme-audio", async (e) => {
  const { to, text } = e.detail;
  deliver({ key: ++sequence, to, text });
});

/* ------------------------------------------------------------------ Mídia -- */

/** Mídias exigem o cabeçalho de acesso, então viram blob; só baixa ao chegar perto da tela. */
const observer = new IntersectionObserver((entries) => entries.forEach((entry) => {
  if (!entry.isIntersecting) return;
  observer.unobserve(entry.target);
  const node = entry.target, id = node.dataset.media;
  if (!media.has(id)) media.set(id, request(`/media/${id}`).then((r) => r.blob()).then((b) => URL.createObjectURL(b)));
  media.get(id).then((url) => (node.src = url)).catch(() => { media.delete(id); node.classList.add("broken"); });
}), { rootMargin: "400px" });

function mediaNode(id, video) {
  const node = el(video ? "video" : "img", video ? { controls: true, playsInline: true, preload: "metadata" } : { alt: "" });
  node.dataset.media = id;
  observer.observe(node);
  return node;
}

/** Reduz fotos grandes (e converte outros formatos que o navegador abra) para JPEG. */
async function shrink(file, side) {
  if (file.type === "image/gif" && file.size <= MAX_MEDIA) return file;
  const simple = file.type === "image/jpeg" || file.type === "image/png";
  let bitmap;
  try { bitmap = await createImageBitmap(file); } catch {
    if (simple && file.size <= MAX_MEDIA) return file;
    throw new Error("Não consegui abrir essa foto. Tente em JPG ou PNG.");
  }
  const scale = Math.min(1, side / Math.max(bitmap.width, bitmap.height));
  if (simple && scale === 1 && file.size < 1.5 * 1024 * 1024) return file;
  const canvas = el("canvas", { width: Math.round(bitmap.width * scale), height: Math.round(bitmap.height * scale) });
  const context = canvas.getContext("2d");
  context.fillStyle = "#fff";
  context.fillRect(0, 0, canvas.width, canvas.height);
  context.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
  bitmap.close();
  const blob = await new Promise((done) => canvas.toBlob(done, "image/jpeg", 0.86));
  if (!blob) throw new Error("Não consegui preparar essa foto.");
  return blob;
}
async function upload(file, side = 2048) {
  if (file.type.startsWith("image/")) file = await shrink(file, side);
  else if (file.type !== "video/mp4") throw new Error("Vídeo precisa ser MP4.");
  if (file.size > MAX_MEDIA) throw new Error("O arquivo passa de 25 MB.");
  return (await api("/media", "PUT", file, file.type)).id;
}

/* ------------------------------------------------------------------ Conta -- */

function authScreen(creating = false) {
  const user = el("input", { autocomplete: "username", required: true, autocapitalize: "none", spellcheck: false, maxLength: 21 });
  const pass = el("input", { type: "password", autocomplete: creating ? "new-password" : "current-password", required: true, maxLength: 100 });
  const name = creating && el("input", { maxLength: 30, autocomplete: "name" });
  const invite = creating && el("input", { autocapitalize: "none" });
  if (creating) pass.minLength = 8;
  const show = el("input", { type: "checkbox", onchange: () => (pass.type = show.checked ? "text" : "password") });
  const submit = el("button", { className: "btn", textContent: creating ? "Criar conta" : "Entrar" });
  const form = el("form", { className: "auth" },
    el("img", { src: "/img/icon.png", alt: "" }), el("h2", { textContent: creating ? "Criar conta" : "Entrar no Call-Me" }),
    field(creating ? "Usuário (3 a 20 letras, números, ponto ou _)" : "Usuário", user),
    creating && field("Seu nome", name),
    field(creating ? "Senha (pelo menos 8 caracteres)" : "Senha", pass),
    el("label", { className: "check" }, show, "Mostrar senha"),
    creating && field("Código de convite (se tiver)", invite),
    submit,
    button(creating ? "Já tenho conta" : "Criar uma conta", () => authScreen(!creating), "link"),
    el("a", { className: "link", href: "/", textContent: "Voltar ao site" }));
  form.onsubmit = (e) => {
    e.preventDefault();
    busy(submit, async () => {
      const data = { username: user.value, password: pass.value };
      if (creating) Object.assign(data, { name: name.value, invite: invite.value });
      const auth = await api(creating ? "/register" : "/login", "POST", data);
      token = auth.token; local.set("token", token);
      await start();
    });
  };
  app.replaceChildren(form);
}

/** Entra com o token salvo. Falha de rede não desconecta: oferece tentar de novo. */
async function start() {
  app.replaceChildren(el("div", { className: "empty", role: "status", textContent: "Carregando…" }));
  try {
    await sync();
  } catch (e) {
    if (!token) return;
    app.replaceChildren(el("div", { className: "empty" }, el("h2", { textContent: "Não deu para abrir" }),
      el("p", { textContent: e.message }), button("Tentar de novo", start)));
    return;
  }
  if (!me) return;
  const saved = local.get(`read:${me.username}`);
  try { read = JSON.parse(saved) ?? {}; } catch { read = {}; }
  // Primeira vez neste navegador: o histórico antigo não conta como não lido.
  if (!saved) { messages.forEach((m) => (read[other(m)] = m.id)); saveRead(); }
  render();
}

/* ------------------------------------------------------------ Mensagens -- */

let queue = Promise.resolve(), shownGroup = "";
/** As sincronizações rodam em fila, para uma não atropelar a outra. */
function sync() {
  const result = queue.then(pull);
  queue = result.catch(() => {});
  return result;
}
async function pull() {
  if (!token) return false;
  const mine = epoch;
  let changed = false, data;
  do {
    data = await api(`/sync?g=1&after=${last}&rev=${rev}`);
    if (mine !== epoch) return false;
    me = data.me;
    if (!device) {
      const key = await loadKey(me.username);
      await api("/keys", "PUT", { key: key.pub });
      device = key;
    }
    for (const m of data.messages) if (!m.deleted) await unseal(m);
    for (const c of data.changes ?? []) if (!c.deleted) await unseal(c);
    data.users.forEach((u) => {
      const old = users.get(u.username);
      if (old && (old.name !== u.name || old.photo !== u.photo)) changed = true;
      users.set(u.username, u);
    });
    if (setGroups(data.groups ?? [])) changed = true;
    if (data.messages.length) { messages.push(...data.messages.filter((m) => !m.deleted)); last = data.messages.at(-1).id; changed = true; }
    for (const c of data.changes ?? []) {
      const m = messages.find((x) => x.id === c.id);
      if (!m) continue;
      if (c.deleted) messages.splice(messages.indexOf(m), 1);
      else Object.assign(m, { text: c.text, edited: c.edited });
      changed = true;
    }
    rev = data.rev ?? rev;
  } while (data.more);
  return changed;
}
const other = (m) => (m.group ? groupKey(m.group) : m.from === me.username ? m.to : m.from);
const saveRead = () => local.set(`read:${me.username}`, JSON.stringify(read));
const unread = (name) => messages.filter((m) => other(m) === name && m.from !== me.username && !m.sys && m.id > (read[name] ?? 0)).length;

function markRead(peer) {
  if (document.hidden) return;
  const m = messages.findLast((x) => other(x) === peer);
  if (m && m.id > (read[peer] ?? 0)) { read[peer] = m.id; saveRead(); }
}
function updateBadges() {
  if (!me) return;
  const total = [...new Set(messages.map(other))].reduce((n, name) => n + unread(name), 0);
  document.title = total ? `(${total}) Call-Me Web` : "Call-Me Web";
  const badge = app.querySelector(".tabs .badge");
  if (badge) { badge.textContent = total > 99 ? "99+" : total; badge.hidden = !total; }
}

/* --------------------------------------------------------------- Rotas -- */

const TABS = { conversas: "Conversas", midias: "Mídias", anotacoes: "Anotações", voce: "Você" };
function route() {
  const [tab, arg] = location.hash.slice(1).split("/");
  let value = "";
  try { value = decodeURIComponent(arg ?? ""); } catch {}
  return { tab: TABS[tab] ? tab : "conversas", arg: value };
}
/** O endereço guarda a tela aberta, então o "voltar" do navegador e do celular funciona. */
function go(hash) {
  if (location.hash === `#${hash}`) return render();
  location.hash = hash;
  history.replaceState({ inApp: true }, "");
}
function back(fallback) {
  if (history.state?.inApp) history.back();
  else { history.replaceState(null, "", `#${fallback}`); onRoute(); }
}
function onRoute() {
  if (!me || location.hash === shownHash) return;
  if (dirty && !confirm("Há alterações não salvas. Sair mesmo assim?")) {
    history.pushState(null, "", shownHash);
    return;
  }
  dirty = false;
  render();
}
addEventListener("hashchange", onRoute);
addEventListener("beforeunload", (e) => { if (dirty) e.preventDefault(); });

function render() {
  if (!me) return;
  shownHash = location.hash;
  const { tab, arg } = route();
  observer.disconnect();
  const tabs = el("nav", { className: "tabs" }, ...Object.entries(TABS).map(([key, label]) => {
    const item = button("", () => go(key), key === tab ? "on" : "");
    if (key === tab) item.ariaCurrent = "page";
    item.append(icon(label), el("span", { textContent: label }));
    if (key === "conversas") item.append(el("i", { className: "badge", hidden: true }));
    return item;
  }));
  const shell = el("div", { className: "shell" }, tabs);
  app.replaceChildren(shell);
  if (tab === "conversas") {
    chats(shell, arg);
  } else {
    const col = el("div", { className: "col" }, el("h1", { textContent: TABS[tab] }));
    shell.append(el("div", { className: "page" }, col));
    if (tab === "midias") run(() => feed(col));
    else if (tab === "anotacoes") run(() => (arg ? openNote(col, Number(arg)) : notes(col)));
    else profile(col);
  }
  updateBadges();
}

/* ------------------------------------------------------------ Conversas -- */

function chats(shell, peer) {
  const search = el("input", { placeholder: "Buscar ou @usuário + Enter", ariaLabel: "Buscar conversa ou usuário", autocapitalize: "none", enterKeyHint: "search" });
  const form = el("form", { className: "search" }, icon("search"), search);
  const list = el("div", { className: "list" }, el("h1", { textContent: "Conversas" }), form, button("+ Novo grupo", newGroup, "btn ghost"));
  search.oninput = () => fillList(list, peer);
  form.onsubmit = (e) => {
    e.preventDefault();
    if (!search.value.trim()) return;
    run(async () => {
      const u = await api(`/users?q=${encodeURIComponent(search.value.trim())}`);
      users.set(u.username, u); go(`conversas/${u.username}`);
    });
  };
  const main = el("div", { className: "main chat" });
  shell.append(list, main);
  shownGroup = JSON.stringify(users.get(peer));
  shell.classList.toggle("open", !!peer);
  if (peer) markRead(peer);
  fillList(list, peer);
  if (!peer) {
    return main.append(el("div", { className: "empty" }, el("img", { src: "/img/icon.png", alt: "" }),
      el("h2", { textContent: "Call-Me Web" }), el("p", { textContent: "Escolha uma conversa ou procure alguém pelo @usuário." })));
  }
  const u = users.get(peer);
  if (!u && peer.startsWith("#")) return back("conversas");
  if (!u) {
    // Endereço aberto direto, sem conversa anterior com a pessoa.
    main.append(el("div", { className: "empty", textContent: "Carregando…" }));
    api(`/users?q=${encodeURIComponent(peer)}`).then((found) => {
      users.set(found.username, found);
      if (found.username !== peer) return go(`conversas/${found.username}`);
      if (main.isConnected) render();
    }).catch((e) => { toast(e.message); if (main.isConnected) back("conversas"); });
    return;
  }

  const box = el("div", { className: "msgs", role: "log", ariaLabel: `Conversa com ${u.name}` });
  const input = el("textarea", { placeholder: "Mensagem", ariaLabel: "Mensagem", maxLength: 2000, rows: 1, value: drafts.get(peer) ?? "" });
  if (!touch) input.enterKeyHint = "send";
  const grow = () => { input.style.height = "auto"; input.style.height = `${Math.min(input.scrollHeight + 2, 140)}px`; };
  input.oninput = () => { drafts.set(peer, input.value); grow(); };
  const send = el("form", { className: "send" }, input, el("button", { className: "round", ariaLabel: "Enviar", title: "Enviar" }, icon("send")));
  // Manter o foco no campo evita que o teclado do celular feche ao enviar.
  send.querySelector("button").onpointerdown = (e) => e.preventDefault();
  input.onkeydown = (e) => {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing && !touch) { e.preventDefault(); send.requestSubmit(); }
  };
  send.onsubmit = (e) => {
    e.preventDefault();
    const text = input.value.trim();
    if (!text) return;
    input.value = ""; drafts.delete(peer); grow();
    deliver({ key: ++sequence, to: peer, text });
  };
  const head = el("div", { className: "head" }, iconButton("back", "Voltar", () => back("conversas"), "icon back"));
  if (u.group) {
    const info = button("", () => groupInfo(peer), "group-head");
    info.append(avatar(u.name, u.photo), el("span", { className: "who" }, el("b", { textContent: u.name }),
      el("small", { textContent: u.group.out ? "Você saiu deste grupo" : u.group.members.map((m) => (m.username === me.username ? "Você" : m.name)).join(", ") })));
    head.append(info);
    if (u.group.out || (u.group.sendAdmins && !u.group.admin)) {
      send.replaceChildren(note(u.group.out ? "Você não participa mais deste grupo." : "Só admins podem enviar mensagens."));
    }
  } else head.append(person(u.name, u.username, u.photo));
  main.append(head, box, send);
  fillMessages(box, peer, true);
  grow();
  if (!touch) input.focus();
}

function messageActions(m) {
  const change = async (method, data) => {
    const audio = m.text.match(/^🎤 Áudio #([0-9a-f]{32})/)?.[1];
    const peer = other(m);
    await api(`/messages/${m.id}${method === "DELETE" && audio ? `?media=${audio}` : ""}`, method, data && { text: await sealFor(peer, data.text) });
    editing = null;
    await sync();
    redraw();
  };
  return el("div", { className: "msg-actions" },
    !/^🎤 Áudio #/.test(m.text) && m.text !== UNREADABLE && button("Editar", async () => {
      const text = prompt("Editar mensagem", m.text)?.trim();
      if (text && text !== m.text) await change("PUT", { text });
    }, "link"),
    button("Apagar", async () => {
      if (confirm("Apagar esta mensagem para os dois?")) await change("DELETE");
    }, "link"));
}

/** Mostra a mensagem na hora e confirma quando o servidor responder. */
async function deliver(item) {
  const mine = epoch;
  item.failed = false;
  if (!pending.includes(item)) pending.push(item);
  redraw(true);
  try {
    const text = await sealFor(item.to, item.text);
    await api("/messages", "POST", item.to.startsWith("#") ? { group: Number(item.to.slice(1)), text } : { to: item.to, text });
  } catch (e) {
    if (mine !== epoch) return;
    item.failed = true; redraw(); toast(e.message);
    return;
  }
  await sync().catch(() => {});
  if (mine !== epoch) return;
  pending = pending.filter((p) => p !== item);
  redraw(true);
}

function redraw(toBottom = false) {
  const { tab, arg } = route();
  // Nome, foto ou permissões do grupo aberto mudaram: refaz a tela (o rascunho fica guardado).
  if (tab === "conversas" && arg.startsWith("#") && JSON.stringify(users.get(arg)) !== shownGroup) return render();
  if (tab === "conversas") {
    const list = app.querySelector(".list"), box = app.querySelector(".msgs");
    if (arg) markRead(arg);
    if (list) fillList(list, arg);
    if (box) fillMessages(box, arg, toBottom);
  }
  updateBadges();
}

function fillList(list, peer) {
  list.querySelectorAll(".row, .hint").forEach((r) => r.remove());
  const latest = new Map();
  messages.forEach((m) => latest.set(other(m), m));
  let names = [...latest.keys()].sort((a, b) => latest.get(b).id - latest.get(a).id);
  for (const key of users.keys()) if (key.startsWith("#") && !latest.has(key)) names.unshift(key);
  if (peer && !peer.startsWith("#") && users.has(peer) && !latest.has(peer)) names.unshift(peer);
  const term = list.querySelector("input").value.trim().replace(/^@/, "").toLowerCase();
  if (term) names = names.filter((n) => n.includes(term) || users.get(n)?.name.toLowerCase().includes(term));
  if (!names.length) list.append(note(term ? "Aperte Enter para procurar esse @usuário." : "Nenhuma conversa ainda."));
  names.forEach((n) => {
    const row = button("", () => go(`conversas/${n}`), n === peer ? "row on" : "row");
    const u = users.get(n), m = latest.get(n), count = unread(n);
    row.append(avatar(u?.name ?? n, u?.photo), el("span", { className: "who" }, el("b", { textContent: u?.name ?? n }),
      el("small", { textContent: m ? m.sys ? sysText(m) : (m.from === me.username ? "Você: " : m.group ? `${nameOf(m.from)}: ` : "") + m.text : "" })),
      el("span", { className: "meta" }, el("time", { textContent: m ? (day(m.ts) === "Hoje" ? hour(m.ts) : day(m.ts)) : "" }),
        count > 0 && el("i", { className: "badge", textContent: count > 99 ? "99+" : count, ariaLabel: `${count} não lidas` })));
    list.append(row);
  });
}

function fillMessages(box, peer, toBottom) {
  // Só desce sozinho se a pessoa já estava no fim; lendo o histórico, fica onde está.
  const stick = toBottom || box.scrollHeight - box.scrollTop - box.clientHeight < 80;
  const top = box.scrollTop;
  let previous = "";
  const nodes = messages.filter((m) => other(m) === peer).flatMap((m) => {
    const d = day(m.ts), sep = d !== previous && el("div", { className: "day", textContent: d });
    previous = d;
    if (m.sys) { const line = el("div", { className: "day", textContent: sysText(m) }); return sep ? [sep, line] : [line]; }
    const mine = m.from === me.username;
    const bubble = el("div", { className: mine ? "msg me" : "msg" }, m.group && !mine && el("b", { className: "author", textContent: nameOf(m.from) }), ...linkify(m.text),
      el("time", { textContent: `${m.edited ? "editada · " : ""}${hour(m.ts)}` }));
    if (mine) {
      // Toque (ou clique) na própria mensagem mostra Editar e Apagar.
      bubble.onclick = (e) => {
        if (e.target.closest("a, audio, button") || getSelection().toString()) return;
        editing = editing === m.id ? null : m.id;
        redraw();
      };
      if (editing === m.id) bubble.append(messageActions(m));
    }
    return sep ? [sep, bubble] : [bubble];
  });
  pending.filter((p) => p.to === peer).forEach((p) => {
    if (p.text.startsWith("🎤 Áudio #")) p = Object.assign(p, { label: "🎤 Áudio" });
    const status = p.failed
      ? button("Não enviada. Tentar de novo", () => { deliver(p); }, "retry")
      : el("time", { textContent: "Enviando…" });
    nodes.push(el("div", { className: "msg me waiting" }, ...linkify(p.label ?? p.text), status));
  });
  if (!nodes.length) nodes.push(note("Mande a primeira mensagem."));
  box.replaceChildren(...nodes);
  box.scrollTop = stick ? box.scrollHeight : top;
}

/* ------------------------------------------------------------- Grupos -- */

// A conversa de um grupo usa a chave "#id".
const groupKey = (id) => `#${id}`;

function setGroups(list) {
  let changed = false;
  const keys = new Set(list.map((g) => groupKey(g.id)));
  for (const key of users.keys()) if (key.startsWith("#") && !keys.has(key)) { users.delete(key); changed = true; }
  for (const g of list) {
    const key = groupKey(g.id);
    const entry = { username: key, name: g.name, photo: g.photo, group: g };
    if (JSON.stringify(users.get(key)) !== JSON.stringify(entry)) { users.set(key, entry); changed = true; }
  }
  return changed;
}

/** "adicionou @bia" vira "Ana adicionou Bia". */
const nameOf = (u) => (u === me.username ? "Você" : users.get(u)?.name ?? `@${u}`);
const sysText = (m) => `${nameOf(m.from)} ${m.text.replace(/@([a-z0-9_.]{3,20})/g, (_, u) => (u === me.username ? "você" : nameOf(u)))}`;

function modal(title) {
  document.querySelector("dialog.group")?.remove();
  const body = el("div", { className: "modal-body" });
  const d = el("dialog", { className: "group" },
    el("div", { className: "modal-head" }, el("h2", { textContent: title }), button("Fechar", () => d.close(), "link")), body);
  d.onclose = () => d.remove();
  document.body.append(d);
  d.showModal();
  return { d, body };
}

/** Escolhe pessoas digitando o @usuário, como ao começar uma conversa. */
function picker(skip = []) {
  const chosen = new Map();
  const input = el("input", { placeholder: "@usuário + Enter", autocapitalize: "none", spellcheck: false, ariaLabel: "Adicionar pessoa" });
  const chips = el("div", { className: "chips" }), found = el("div", { className: "found" });
  const blocked = new Set([me.username, ...skip]);
  const draw = () => {
    chips.replaceChildren(...[...chosen.values()].map((u) => button(`@${u.username} ✕`, () => { chosen.delete(u.username); draw(); }, "chip")));
    const term = input.value.trim().replace(/^@/, "").toLowerCase();
    found.replaceChildren(...[...users.values()]
      .filter((u) => !u.group && !blocked.has(u.username) && !chosen.has(u.username) && (u.username.includes(term) || u.name.toLowerCase().includes(term)))
      .slice(0, 6).map((u) => {
        const row = button("", () => add(u), "row");
        row.append(avatar(u.name, u.photo), el("span", { className: "who" }, el("b", { textContent: u.name }), el("small", { textContent: `@${u.username}` })));
        return row;
      }));
  };
  const add = (u) => {
    if (blocked.has(u.username)) return toast("Essa pessoa já está no grupo.");
    chosen.set(u.username, u); input.value = ""; draw(); input.focus();
  };
  input.oninput = draw;
  input.onkeydown = (e) => {
    if (e.key !== "Enter") return;
    e.preventDefault();
    if (input.value.trim()) run(async () => add(await api(`/users?q=${encodeURIComponent(input.value.trim())}`)));
  };
  draw();
  return { node: el("div", { className: "picker" }, chips, input, found), names: () => [...chosen.keys()] };
}

async function saveGroup(path, method, data) {
  const g = await api(path, method, data);
  await sync();
  redraw();
  return g;
}

function newGroup() {
  const { d, body } = modal("Novo grupo");
  const name = el("input", { maxLength: 50 }), file = el("input", { type: "file", accept: "image/*" }), who = picker();
  body.append(field("Nome do grupo", name), field("Foto do grupo (opcional)", file), who.node,
    button("Criar grupo", async () => {
      if (!name.value.trim()) throw new Error("Dê um nome ao grupo.");
      if (!who.names().length) throw new Error("Adicione pelo menos uma pessoa.");
      const data = { name: name.value, members: who.names() };
      if (file.files[0]) data.photo = await upload(file.files[0], 640);
      const g = await saveGroup("/groups", "POST", data);
      d.close(); go(`conversas/${groupKey(g.id)}`);
    }));
}

function groupInfo(key) {
  const g = users.get(key)?.group;
  if (!g) return;
  const { d, body } = modal("Dados do grupo");
  const path = `/groups/${g.id}`;
  const change = async (p, method, data) => { await saveGroup(p, method, data); groupInfo(key); };
  const canEdit = !g.out && (g.admin || !g.editAdmins);
  body.append(el("div", { className: "profile" }, avatar(g.name, g.photo), el("h2", { textContent: g.name }),
    note(g.out ? "Você não participa mais deste grupo." : `${g.members.length} participantes`)));
  if (canEdit) {
    const name = el("input", { value: g.name, maxLength: 50 }), about = el("textarea", { value: g.about, maxLength: 500, rows: 2 });
    const file = el("input", { type: "file", accept: "image/*" });
    body.append(field("Nome do grupo", name), field("Descrição", about), field("Trocar foto", file),
      button("Salvar", async () => {
        const data = { name: name.value, about: about.value };
        if (file.files[0]) data.photo = await upload(file.files[0], 640);
        await change(path, "PUT", data); toast("Salvo.", true);
      }),
      g.photo && button("Remover foto", () => change(path, "PUT", { photo: null }), "link"));
  } else if (g.about) body.append(el("p", { textContent: g.about }));
  if (g.admin) {
    const toggle = (label, flag) => {
      const box = el("input", { type: "checkbox", checked: g[flag], onchange: () => run(() => change(path, "PUT", { [flag]: box.checked })) });
      return el("label", { className: "check" }, box, label);
    };
    const who = picker(g.members.map((m) => m.username));
    body.append(toggle("Só admins editam os dados do grupo", "editAdmins"), toggle("Só admins enviam mensagens", "sendAdmins"),
      el("h3", { textContent: "Adicionar participantes" }), who.node,
      button("Adicionar", async () => { if (who.names().length) await change(`${path}/members`, "POST", { members: who.names() }); }));
  }
  for (const m of g.members) {
    const mine = m.username === me.username, owner = m.username === g.creator;
    body.append(el("div", { className: "member" },
      person(mine ? "Você" : m.name, m.username, m.photo),
      m.admin && el("i", { className: "tag", textContent: "Admin" }),
      !mine && button("Conversar", () => { users.set(m.username, m); d.close(); go(`conversas/${m.username}`); }, "link"),
      g.admin && !mine && !owner && button(m.admin ? "Tirar admin" : "Tornar admin", () => change(`${path}/members/${m.username}`, "PUT", { admin: !m.admin }), "link"),
      g.admin && !mine && !owner && button("Remover", async () => {
        if (confirm(`Remover ${m.name} do grupo?`)) await change(`${path}/members/${m.username}`, "DELETE");
      }, "link danger")));
  }
  body.append(g.out
    ? button("Apagar grupo da lista", async () => { await saveGroup(path, "DELETE"); d.close(); go("conversas"); }, "link danger")
    : button("Sair do grupo", async () => {
      if (confirm("Sair do grupo?")) await change(`${path}/members/${me.username}`, "DELETE");
    }, "link danger"));
}

/* --------------------------------------------------------------- Mídias -- */

async function feed(col) {
  const loading = note("Carregando…");
  col.append(loading);
  let posts;
  try { posts = await api("/posts"); } catch (e) {
    loading.textContent = e.message;
    col.append(button("Tentar de novo", render, "btn ghost"));
    return;
  }
  if (!col.isConnected) return;
  loading.remove();

  const title = el("input", { placeholder: "Título", ariaLabel: "Título", maxLength: 80 });
  const caption = el("textarea", { placeholder: "Legenda", ariaLabel: "Legenda", maxLength: 2000 });
  const file = el("input", { type: "file", accept: "image/*,video/mp4", ariaLabel: "Foto ou vídeo" });
  col.append(el("details", { className: "card new" }, el("summary", {}, icon("plus"), "Nova publicação"),
    title, caption, file, button("Publicar", async () => {
      if (!title.value.trim() && !caption.value.trim() && !file.files[0]) throw new Error("A publicação está vazia.");
      const id = file.files[0] ? await upload(file.files[0]) : null;
      await api("/posts", "POST", { title: title.value, caption: caption.value, media: id });
      render(); toast("Publicado.", true);
    })));
  if (!posts.length) col.append(note("Nenhuma publicação ainda. Faça a primeira."));
  posts.forEach((p) => col.append(postCard(p)));
}

function postCard(p) {
  const like = button("", async () => {
    await api(`/posts/${p.id}/like`, "POST", { liked: !p.liked });
    p.likes += p.liked ? -1 : 1; p.liked = !p.liked; labelLike();
  });
  const labelLike = () => {
    like.className = p.liked ? "like on" : "like";
    like.ariaPressed = String(p.liked); like.ariaLabel = `Curtir, ${p.likes}`;
    like.replaceChildren(icon("heart"), String(p.likes));
  };
  labelLike();

  const thread = el("div", { className: "comments", hidden: true });
  let count = p.comments ?? 0;
  const toggle = button("", async () => {
    thread.hidden = !thread.hidden;
    toggle.ariaExpanded = String(!thread.hidden);
    if (!thread.hidden) await loadComments();
  }, "like");
  const labelToggle = () => { toggle.ariaLabel = `Comentários, ${count}`; toggle.replaceChildren(icon("comment"), String(count)); };
  labelToggle();

  const list = el("div", {});
  const input = el("input", { placeholder: "Comentar", ariaLabel: "Comentar", maxLength: 500 });
  const submit = el("button", { className: "round", ariaLabel: "Enviar comentário", title: "Enviar comentário" }, icon("send"));
  const form = el("form", { className: "reply" }, input, submit);
  thread.append(list, form);
  form.onsubmit = (e) => {
    e.preventDefault();
    if (!input.value.trim()) return;
    busy(submit, async () => {
      await api(`/posts/${p.id}/comments`, "POST", { text: input.value });
      input.value = "";
      await loadComments();
    });
  };
  async function loadComments() {
    const all = await api(`/posts/${p.id}/comments`);
    count = all.length; labelToggle();
    list.replaceChildren(...all.map((c) => el("div", { className: "comment" },
      el("p", {}, el("b", { textContent: `${c.author_name} ` }), ...linkify(c.text)),
      el("small", { textContent: day(c.ts) === "Hoje" ? hour(c.ts) : day(c.ts) }),
      (c.author === me.username || p.author === me.username) && button("Apagar", async () => {
        if (confirm("Apagar este comentário?")) { await api(`/comments/${c.id}`, "DELETE"); await loadComments(); }
      }, "link"))));
    if (!all.length) list.append(note("Sem comentários ainda."));
  }

  return el("article", { className: "card post" },
    person(p.author_name, p.author, p.author_photo),
    p.title && el("h3", { textContent: p.title }),
    p.caption && el("p", {}, ...linkify(p.caption)),
    p.media && mediaNode(p.media, p.video),
    el("div", { className: "actions" }, like, toggle,
      el("small", { textContent: day(p.ts) === "Hoje" ? hour(p.ts) : day(p.ts) }),
      p.author === me.username && button("Apagar", async () => {
        if (confirm("Apagar esta publicação?")) { await api(`/posts/${p.id}`, "DELETE"); render(); }
      }, "link")),
    thread);
}

/* ------------------------------------------------------------- Anotações -- */

async function notes(col) {
  const create = button("Nova anotação", async () => go(`anotacoes/${(await api("/notes", "POST", {})).id}`));
  const loading = note("Carregando…");
  col.append(create, loading);
  const all = await api("/notes").catch((e) => { loading.textContent = e.message; throw e; });
  if (!col.isConnected) return;
  loading.remove();
  if (!all.length) col.append(note("Nenhuma anotação ainda."));
  all.forEach((n) => {
    const row = button("", () => go(`anotacoes/${n.id}`), "row card");
    row.append(el("b", { textContent: n.title || "Sem título" }), el("small", { textContent: `@${n.owner} · ${n.body}` }));
    col.append(row);
  });
}

async function openNote(col, id) {
  const all = await api("/notes");
  if (!col.isConnected) return;
  const found = all.find((n) => n.id === id);
  if (!found) { toast("Anotação não encontrada."); return back("anotacoes"); }
  editNote(col, found);
}

/** `keep` preserva o que foi digitado quando só a lista de editores muda. */
function editNote(col, n, keep) {
  const owner = n.owner === me.username, can = owner || n.editors.includes(me.username);
  const title = el("input", { value: keep?.title ?? n.title, placeholder: "Título", ariaLabel: "Título", maxLength: 120, readOnly: !can });
  const body = el("textarea", { value: keep?.body ?? n.body, ariaLabel: "Texto", rows: 14, maxLength: 50000, readOnly: !can });
  const who = el("input", { placeholder: "Adicionar editor: @usuário", ariaLabel: "Adicionar editor", autocapitalize: "none" });
  dirty = !!keep;
  title.oninput = body.oninput = () => (dirty = true);
  const typed = () => (dirty ? { title: title.value, body: body.value } : undefined);
  const conflict = el("div", { className: "card", hidden: true });
  const save = button("Salvar", async () => {
    try {
      const saved = await api(`/notes/${n.id}`, "PUT", { title: title.value, body: body.value, version: n.version });
      if (col.isConnected) editNote(col, saved);
      toast("Salvo.", true);
    } catch (e) {
      if (e.status !== 409) throw e;
      conflict.hidden = false;
      conflict.replaceChildren(el("p", { textContent: "Outra pessoa salvou antes. Seu texto continua aqui: copie o que precisar ou escolha uma opção." }),
        button("Manter o meu texto", async () => {
          const fresh = (await api("/notes")).find((x) => x.id === n.id);
          if (!fresh) throw new Error("A anotação foi apagada.");
          n.version = fresh.version; conflict.hidden = true;
          save.click();
        }, "btn ghost"),
        button("Carregar a versão nova", () => { dirty = false; render(); }, "link"));
    }
  });
  col.replaceChildren(
    button("← Anotações", () => back("anotacoes"), "link start"), title, body,
    el("small", { textContent: `Dono: @${n.owner} · Editores: ${n.editors.map((e) => "@" + e).join(", ") || "nenhum"}` }),
    conflict,
    ...(can ? [save] : []),
    ...(owner ? [who,
      button("Adicionar editor", async () => {
        if (!who.value.trim()) throw new Error("Digite o @usuário.");
        editNote(col, await api(`/notes/${n.id}/editors`, "POST", { username: who.value }), typed());
      }, "btn ghost"),
      ...n.editors.map((e) => button(`Remover @${e}`, async () => editNote(col, await api(`/notes/${n.id}/editors/${e}`, "DELETE"), typed()), "link")),
      button("Apagar anotação", async () => {
        if (confirm("Apagar esta anotação?")) { await api(`/notes/${n.id}`, "DELETE"); dirty = false; back("anotacoes"); }
      }, "link danger")] : []));
}

/* ----------------------------------------------------------------- Você -- */

function profile(col) {
  const name = el("input", { value: me.name, maxLength: 30 });
  const bio = el("textarea", { value: me.bio, maxLength: 300, rows: 3 });
  const file = el("input", { type: "file", accept: "image/*" });
  const pass = el("input", { type: "password", autocomplete: "current-password" });
  col.append(el("div", { className: "profile" }, avatar(me.name, me.photo), el("h2", { textContent: `@${me.username}` })),
    field("Nome", name), field("Bio", bio), field("Foto de perfil", file),
    button("Salvar", async () => {
      const data = { name: name.value, bio: bio.value };
      if (file.files[0]) data.photo = await upload(file.files[0], 640);
      me = await api("/me", "PUT", data); render(); toast("Salvo.", true);
    }),
    button("Sair", async () => {
      // Sai deste aparelho mesmo se o servidor não responder.
      await api("/logout", "POST", {}).catch(() => {});
      reset(); authScreen();
    }, "btn ghost"),
    el("details", { className: "card danger-zone" }, el("summary", { textContent: "Apagar minha conta" }),
      field("Confirme com a sua senha", pass),
      button("Apagar para sempre", async () => {
        if (!pass.value) throw new Error("Digite a senha.");
        if (!confirm("Apagar a conta e tudo o que ela publicou? Não dá para desfazer.")) return;
        await api("/me", "DELETE", { password: pass.value }); reset(); authScreen();
      }, "link danger")));
}

/* --------------------------------------------------------------- Início -- */

function offline(state) {
  document.querySelector(".offline")?.remove();
  if (state) document.body.append(el("div", { className: "offline", role: "status", textContent: "Sem conexão. Tentando de novo…" }));
}
async function poll() {
  if (polling || !me || document.hidden) return;
  polling = true;
  try {
    const changed = await sync();
    failures = 0; offline(false);
    if (changed) redraw();
    else if (route().tab === "conversas" && route().arg && unread(route().arg)) redraw();
  } catch {
    if (++failures >= 2 && me) offline(true);
  } finally { polling = false; }
}
setInterval(poll, 4000);
document.addEventListener("visibilitychange", poll);
addEventListener("online", poll);

// iPhone: o teclado cobre a página, então a altura acompanha a área visível.
const viewport = window.visualViewport;
viewport?.addEventListener("resize", () => {
  if (viewport.scale > 1.01) return;
  const box = app.querySelector(".msgs");
  const stick = box && box.scrollHeight - box.scrollTop - box.clientHeight < 80;
  const keyboard = window.innerHeight - viewport.height > 120;
  app.style.height = keyboard ? `${viewport.height}px` : "";
  if (keyboard) window.scrollTo(0, 0);
  if (stick) box.scrollTop = box.scrollHeight;
});

if (token) start();
else authScreen();
