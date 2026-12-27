//! Cliente da API do Call-Me (a mesma da web), em segundo plano para não travar a tela.

#[cfg(test)]
mod tests;

use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};

use crate::data::{Comment, Group, Note, Post, Profile};
use crate::e2ee::{self, Identity, SEALED, UNREADABLE};

const DEFAULT_SERVER: &str = "https://call-me.app.br";
const MAX_MEDIA: u64 = 25 * 1024 * 1024;

fn server_url() -> String {
    std::env::var("CALL_ME_SERVER")
        .ok()
        .or_else(|| option_env!("CALL_ME_SERVER").map(str::to_string))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_SERVER.to_string())
}

#[derive(Deserialize, Clone)]
pub struct WireMessage {
    pub id: u64,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub group: Option<u64>,
    #[serde(default)]
    pub sys: u8,
    pub text: String,
    pub ts: i64,
    #[serde(default)]
    pub edited: u8,
    #[serde(default)]
    pub deleted: u8,
}

#[derive(Deserialize)]
pub struct Change {
    pub id: u64,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub group: Option<u64>,
    pub text: String,
    pub edited: u8,
    pub deleted: u8,
}

#[derive(Deserialize)]
pub struct Sync {
    pub me: Profile,
    #[serde(default)]
    pub groups: Vec<Group>,
    pub users: Vec<Profile>,
    pub messages: Vec<WireMessage>,
    #[serde(default)]
    pub changes: Vec<Change>,
    #[serde(default)]
    pub rev: u64,
    #[serde(default)]
    more: bool,
}

#[derive(Clone)]
pub enum Command {
    Auth { register: bool, username: String, password: String, name: String, invite: String },
    Logout,
    Active(bool),
    Find(String),
    Send { local: String, to: String, text: String },
    SendAudio { local: String, to: String, path: String },
    Edit { id: u64, to: String, text: String },
    /// `media` é o áudio da mensagem, se houver.
    Delete(u64, String),
    /// Desiste de uma mensagem que ainda não saiu.
    Cancel(String),
    /// Criar ou alterar um grupo; `photo` é um arquivo a enviar antes.
    Group { method: &'static str, path: String, body: Option<Value>, photo: Option<String> },
    Feed,
    Publish { title: String, caption: String, file: Option<String> },
    Like { id: u64, liked: bool },
    DeletePost(u64),
    Comments(u64),
    AddComment { post: u64, text: String },
    DeleteComment { post: u64, id: u64 },
    Notes,
    NewNote,
    SaveNote { id: u64, title: String, body: String, version: u64 },
    DeleteNote(u64),
    AddEditor { id: u64, username: String },
    RemoveEditor { id: u64, username: String },
    SaveProfile { name: String, bio: String, photo: Option<String> },
    Fetch { media: String, path: PathBuf, key: String },
}

pub enum Event {
    LoggedIn { token: String, me: Profile },
    AuthError(String),
    /// A sessão acabou: voltar para a tela de entrada.
    Expired,
    Sync(Sync),
    /// `None` quando está tudo certo.
    Status(Option<String>),
    Found(Result<Profile, String>),
    /// Id, horário e, se for áudio, a mídia enviada.
    Sent { local: String, result: Result<(u64, i64, String), String> },
    /// `None` quando o grupo foi apagado da lista.
    Group(Result<Option<Group>, String>),
    Feed(Vec<Post>),
    Published(Result<(), String>),
    Comments(u64, Vec<Comment>),
    Notes(Vec<Note>),
    NoteCreated(Note),
    NoteSaved(Note),
    NoteError(String),
    ProfileSaved(Result<Profile, String>),
    Fetched(String),
    Error(String),
}

/// Onde a sincronização parou.
#[derive(Clone, Default)]
pub struct Session {
    pub token: Option<String>,
    pub last: u64,
    pub rev: u64,
}

pub struct Net {
    tx: Sender<Command>,
    pub events: Receiver<Event>,
}

#[derive(Debug)]
enum Failure {
    /// Sem rede ou servidor fora do ar: vale tentar de novo.
    Temporary,
    Rejected(u16, String),
}

impl Failure {
    fn text(&self) -> String {
        match self {
            Failure::Temporary => "Sem conexão. Tente de novo.".into(),
            Failure::Rejected(_, e) => e.clone(),
        }
    }
}

#[derive(Clone)]
struct Api {
    server: String,
    token: Option<String>,
    http: ureq::Agent,
}

fn mime_of(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "png" => "image/png",
        "gif" => "image/gif",
        "mp4" => "video/mp4",
        "m4a" => "audio/mp4",
        _ => "image/jpeg",
    }
}

impl Api {
    fn new(server: String, token: Option<String>) -> Api {
        let http = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(120)))
            .http_status_as_error(false)
            .max_redirects(0)
            .build()
            .into();
        Api { server, token, http }
    }

    fn call(&self, method: &str, path: &str, mime: &str, body: Option<&[u8]>) -> Result<Vec<u8>, Failure> {
        // O token nunca viaja sem HTTPS (exceto em testes no próprio computador).
        if !(self.server.starts_with("https://") || self.server.starts_with("http://127.0.0.1")) {
            return Err(Failure::Rejected(0, "O servidor precisa usar https.".into()));
        }
        let mut request = ureq::http::Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.server))
            .header("content-type", mime);
        if let Some(t) = &self.token {
            request = request.header("authorization", format!("Bearer {t}"));
        }
        let request = request
            .body(body.unwrap_or_default().to_vec())
            .map_err(|_| Failure::Rejected(0, "Pedido inválido.".into()))?;
        let mut response = self.http.run(request).map_err(|_| Failure::Temporary)?;
        let status = response.status().as_u16();
        let mut bytes = Vec::new();
        response
            .body_mut()
            .with_config()
            .limit(MAX_MEDIA + 1024)
            .reader()
            .read_to_end(&mut bytes)
            .map_err(|_| Failure::Temporary)?;
        match status {
            200..=299 => Ok(bytes),
            500.. => Err(Failure::Temporary),
            _ => {
                let error = serde_json::from_slice::<Value>(&bytes)
                    .ok()
                    .and_then(|v| v["error"].as_str().map(str::to_string))
                    .unwrap_or_else(|| format!("Erro {status}."));
                Err(Failure::Rejected(status, error))
            }
        }
    }

    fn json<T: DeserializeOwned>(&self, method: &str, path: &str, data: Option<Value>) -> Result<T, Failure> {
        let body = data.map(|d| d.to_string().into_bytes());
        let bytes = self.call(method, path, "application/json", body.as_deref())?;
        serde_json::from_slice(&bytes).map_err(|_| Failure::Rejected(0, "Resposta inesperada do servidor.".into()))
    }

    fn upload(&self, path: &str) -> Result<String, Failure> {
        self.upload_bytes(mime_of(path), read_file(path)?)
    }

    fn upload_bytes(&self, mime: &str, bytes: Vec<u8>) -> Result<String, Failure> {
        if bytes.len() as u64 > MAX_MEDIA {
            return Err(Failure::Rejected(413, "O arquivo passa de 25 MB.".into()));
        }
        let answer = self.call("PUT", "/media", mime, Some(&bytes))?;
        serde_json::from_slice::<Value>(&answer)
            .ok()
            .and_then(|v| v["id"].as_str().map(str::to_string))
            .ok_or_else(|| Failure::Rejected(0, "Resposta inesperada do servidor.".into()))
    }
}

fn read_file(path: &str) -> Result<Vec<u8>, Failure> {
    fs::read(path).map_err(|_| Failure::Rejected(0, "Não foi possível ler o arquivo.".into()))
}

#[derive(Deserialize)]
struct Keys {
    active: Vec<String>,
    all: Vec<String>,
}

#[derive(Deserialize)]
struct Directory {
    users: HashMap<String, Keys>,
}

/// Ids de mídia vêm do servidor e viram nome de arquivo: só hexadecimal.
pub fn valid_media_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Net {
    pub fn start(data_dir: &Path, session: Session, wake: impl Fn() + Send + std::marker::Sync + 'static) -> Option<Net> {
        Self::start_at(server_url(), data_dir, session, wake)
    }

    fn start_at(
        server: String,
        data_dir: &Path,
        session: Session,
        wake: impl Fn() + Send + std::marker::Sync + 'static,
    ) -> Option<Net> {
        let (tx, commands) = channel();
        let (events_tx, events) = channel();
        let wake = Arc::new(wake);
        let emit = move |e: Event| {
            let _ = events_tx.send(e);
            wake();
        };
        let worker = Worker {
            api: Api::new(server.trim_end_matches('/').to_string(), session.token),
            last: session.last,
            rev: session.rev,
            outbox: VecDeque::new(),
            tx: tx.clone(),
            emit: Arc::new(emit),
            push_file: data_dir.join("fcm_token"),
            push_sent: String::new(),
            data_dir: data_dir.to_path_buf(),
            me: String::new(),
            identity: None,
            directory: HashMap::new(),
        };
        thread::Builder::new().name("call-me-net".into()).spawn(move || worker.run(commands)).ok()?;
        Some(Net { tx, events })
    }

    pub fn send(&self, command: Command) {
        let _ = self.tx.send(command);
    }
}

type Emit = Arc<dyn Fn(Event) + Send + std::marker::Sync>;

struct Worker {
    api: Api,
    last: u64,
    rev: u64,
    /// Mensagens, edições e exclusões esperando a rede voltar.
    outbox: VecDeque<Command>,
    tx: Sender<Command>,
    emit: Emit,
    push_file: PathBuf,
    push_sent: String,
    data_dir: PathBuf,
    me: String,
    identity: Option<Identity>,
    directory: HashMap<String, Directory>,
}

impl Worker {
    fn run(mut self, commands: Receiver<Command>) {
        let mut active = true;
        let mut next = Instant::now();
        loop {
            match commands.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(Command::Active(a)) => {
                    if a && !active {
                        next = Instant::now();
                    }
                    active = a;
                }
                Ok(Command::Logout) => {
                    let _ = self.api.call("POST", "/logout", "application/json", Some(b"{}"));
                    return;
                }
                Ok(command) => {
                    if self.handle(command) {
                        next = Instant::now();
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {
                    let wait = if self.api.token.is_none() {
                        3600
                    } else {
                        let ok = self.tick();
                        if !active { 60 } else if ok { 3 } else { 8 }
                    };
                    next = Instant::now() + Duration::from_secs(wait);
                }
            }
        }
    }

    fn emit(&self, e: Event) {
        (self.emit)(e)
    }

    /// Avisa a tela do erro; sessão vencida leva de volta à entrada.
    fn fail(&mut self, f: &Failure, event: impl FnOnce(String) -> Event) {
        if matches!(f, Failure::Rejected(401, _)) && self.api.token.is_some() {
            self.api.token = None;
            self.emit(Event::Expired);
        } else {
            self.emit(event(f.text()));
        }
    }

    fn tick(&mut self) -> bool {
        while let Some(command) = self.outbox.pop_front() {
            if !self.deliver(command) {
                break;
            }
        }
        loop {
            let path = format!("/sync?g=1&after={}&rev={}", self.last, self.rev);
            match self.api.json::<Sync>("GET", &path, None) {
                Ok(mut sync) => {
                    if let Err(f) = self.unlock(&mut sync) {
                        self.fail(&f, |e| Event::Status(Some(e)));
                        return false;
                    }
                    self.last = sync.messages.last().map_or(self.last, |m| m.id);
                    self.rev = sync.rev;
                    let more = sync.more;
                    self.emit(Event::Sync(sync));
                    if !more {
                        break;
                    }
                }
                Err(f) => {
                    self.fail(&f, |e| Event::Status(Some(e)));
                    return false;
                }
            }
        }
        self.emit(Event::Status(None));
        self.register_push();
        true
    }

    /// Cria a chave deste aparelho e publica a parte pública na conta.
    fn identify(&mut self, me: &str) -> Result<(), Failure> {
        if self.identity.is_some() && self.me == me {
            return Ok(());
        }
        let name: String = me.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.').collect();
        let identity = Identity::load(&self.data_dir.join(format!("e2ee_{name}")))
            .ok_or_else(|| Failure::Rejected(0, "Não foi possível criar a chave deste aparelho.".into()))?;
        self.api.json::<Value>("PUT", "/keys", Some(json!({ "key": identity.public })))?;
        (self.me, self.identity) = (me.to_string(), Some(identity));
        self.directory.clear();
        Ok(())
    }

    fn keys_of(&mut self, peer: &str, fresh: bool) -> Result<&Directory, Failure> {
        if fresh || !self.directory.contains_key(peer) {
            let path = format!("/keys?peer={}", peer.replace('#', "%23"));
            let found = self.api.json("GET", &path, None)?;
            self.directory.insert(peer.to_string(), found);
        }
        Ok(&self.directory[peer])
    }

    /// Cifra para todos os aparelhos da conversa (e os meus outros).
    fn seal_for(&mut self, peer: &str, text: &str) -> Result<String, Failure> {
        let users = &self.keys_of(peer, true)?.users;
        if !peer.starts_with('#') && users.get(peer).is_none_or(|k| k.all.is_empty()) {
            return Err(Failure::Rejected(0, format!("@{peer} precisa abrir o Call-Me atualizado antes de receber mensagens.")));
        }
        let keys: Vec<String> =
            users.values().flat_map(|k| if k.active.is_empty() { &k.all } else { &k.active }).cloned().collect();
        let aad = format!("{}|{peer}", self.me);
        self.identity
            .as_ref()
            .and_then(|i| i.seal(&keys, text, &aad))
            .ok_or_else(|| Failure::Rejected(0, "Não foi possível cifrar a mensagem.".into()))
    }

    /// Texto original de uma mensagem cifrada; as antigas, sem cifra, passam direto.
    fn unseal(&mut self, text: &str, from: &str, to: &str, group: Option<u64>) -> Result<String, Failure> {
        if !text.starts_with(SEALED) {
            return Ok(text.to_string());
        }
        let conversation = group.map_or_else(|| to.to_string(), |g| format!("#{g}"));
        let peer = if group.is_none() && from != self.me { from.to_string() } else { conversation.clone() };
        let aad = format!("{from}|{conversation}");
        // A segunda volta atualiza a lista de chaves (aparelho novo do outro lado).
        for fresh in [false, true] {
            let trusted = match self.keys_of(&peer, fresh) {
                Ok(d) => d.users.get(from).map(|k| k.all.clone()).unwrap_or_default(),
                Err(Failure::Temporary) => return Err(Failure::Temporary),
                Err(_) => break,
            };
            if let Some(plain) = self.identity.as_ref().and_then(|i| i.open(&trusted, text, &aad)) {
                return Ok(plain);
            }
        }
        Ok(UNREADABLE.to_string())
    }

    fn unlock(&mut self, sync: &mut Sync) -> Result<(), Failure> {
        self.identify(&sync.me.username)?;
        for m in &mut sync.messages {
            if m.sys == 0 && m.deleted == 0 {
                m.text = self.unseal(&m.text, &m.from, &m.to, m.group)?;
            }
        }
        for c in &mut sync.changes {
            if c.deleted == 0 {
                c.text = self.unseal(&c.text, &c.from, &c.to, c.group)?;
            }
        }
        Ok(())
    }

    /// O código Java grava o token do Firebase neste arquivo.
    fn register_push(&mut self) {
        let Ok(token) = fs::read_to_string(&self.push_file) else { return };
        if token.is_empty() || token == self.push_sent {
            return;
        }
        if self.api.json::<Value>("POST", "/push", Some(json!({ "token": token }))).is_ok() {
            self.push_sent = token;
        }
    }

    /// Envia, edita ou apaga. Devolve `false` se a rede falhou (fica na fila).
    fn deliver(&mut self, command: Command) -> bool {
        let result = match &command {
            Command::Send { to, text, .. } => self.seal_for(to, text).and_then(|text| {
                let data = match to.strip_prefix('#').and_then(|id| id.parse::<u64>().ok()) {
                    Some(group) => json!({ "group": group, "text": text }),
                    None => json!({ "to": to, "text": text }),
                };
                self.api.json::<Value>("POST", "/messages", Some(data))
            }),
            Command::Edit { id, to, text } => self.seal_for(to, text).and_then(|text| {
                self.api.json::<Value>("PUT", &format!("/messages/{id}"), Some(json!({ "text": text })))
            }),
            Command::Delete(id, media) => {
                let query = if valid_media_id(media) { format!("?media={media}") } else { String::new() };
                self.api.json::<Value>("DELETE", &format!("/messages/{id}{query}"), None)
            }
            _ => return true,
        };
        match result {
            Ok(v) => {
                if let Command::Send { local, text, .. } = command {
                    let media = crate::data::audio_id(&text).unwrap_or_default().to_string();
                    let sent = (v["id"].as_u64().unwrap_or(0), v["ts"].as_i64().unwrap_or(0), media);
                    self.emit(Event::Sent { local, result: Ok(sent) });
                }
                true
            }
            // 429 = muitas mensagens seguidas: espera e tenta de novo.
            Err(Failure::Temporary | Failure::Rejected(429, _)) => {
                self.outbox.push_front(command);
                false
            }
            Err(f) => {
                match command {
                    Command::Send { local, .. } => self.fail(&f, |e| Event::Sent { local, result: Err(e) }),
                    _ => self.fail(&f, Event::Error),
                }
                true
            }
        }
    }

    /// Tarefas demoradas (arquivos) rodam à parte para não parar a sincronização.
    fn spawn(&self, job: impl FnOnce(Api, Emit, Sender<Command>) + Send + 'static) {
        let (api, emit, tx) = (self.api.clone(), self.emit.clone(), self.tx.clone());
        thread::spawn(move || job(api, emit, tx));
    }

    /// Devolve `true` para sincronizar logo em seguida.
    fn handle(&mut self, command: Command) -> bool {
        match command {
            Command::Auth { register, username, password, name, invite } => {
                let data = json!({ "username": username, "password": password, "name": name, "invite": invite });
                let path = if register { "/register" } else { "/login" };
                #[derive(Deserialize)]
                struct Auth {
                    token: String,
                    me: Profile,
                }
                match self.api.json::<Auth>("POST", path, Some(data)) {
                    Ok(a) => {
                        self.api.token = Some(a.token.clone());
                        (self.last, self.rev) = (0, 0);
                        self.push_sent.clear();
                        self.emit(Event::LoggedIn { token: a.token, me: a.me });
                        return true;
                    }
                    Err(f) => self.emit(Event::AuthError(f.text())),
                }
            }
            c @ (Command::Send { .. } | Command::Edit { .. } | Command::Delete(..)) => {
                // Mantém a ordem: se já há fila, entra no fim.
                if self.outbox.is_empty() {
                    self.deliver(c);
                } else {
                    self.outbox.push_back(c);
                }
                return true;
            }
            Command::Cancel(id) => {
                self.outbox.retain(|c| !matches!(c, Command::Send { local, .. } if *local == id));
            }
            Command::SendAudio { local, to, path } => self.spawn(move |api, emit, tx| {
                let sent = read_file(&path).and_then(|bytes| {
                    let (key, sealed) = e2ee::seal_file(&bytes)
                        .ok_or_else(|| Failure::Rejected(0, "Não foi possível cifrar o áudio.".into()))?;
                    Ok((api.upload_bytes(mime_of(&path), sealed)?, key))
                });
                match sent {
                    Ok((id, key)) => {
                        let text = format!("{}{id}:{key}", crate::data::AUDIO_PREFIX);
                        let _ = tx.send(Command::Send { local, to, text });
                    }
                    Err(f) => emit(Event::Sent { local, result: Err(f.text()) }),
                }
            }),
            Command::Find(name) => {
                let name: String = name
                    .trim()
                    .trim_start_matches('@')
                    .to_lowercase()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.')
                    .collect();
                match self.api.json("GET", &format!("/users?q={name}"), None) {
                    Ok(u) => self.emit(Event::Found(Ok(u))),
                    Err(f) => self.fail(&f, |e| Event::Found(Err(e))),
                }
            }
            Command::Group { method, path, body, photo } => self.spawn(move |api, emit, _| {
                let result = photo.as_deref().map(|f| api.upload(f)).transpose().and_then(|id| {
                    let mut body = body;
                    if let (Some(data), Some(id)) = (body.as_mut(), id) {
                        data["photo"] = json!(id);
                    }
                    api.json::<Value>(method, &path, body)
                });
                // Apagar da lista devolve um objeto vazio.
                emit(Event::Group(result.map(|v| serde_json::from_value(v).ok()).map_err(|f| f.text())));
            }),
            Command::Feed => self.feed(),
            Command::Publish { title, caption, file } => self.spawn(move |api, emit, tx| {
                let result = file.as_deref().map(|f| api.upload(f)).transpose().and_then(|media| {
                    let data = json!({ "title": title, "caption": caption, "media": media });
                    api.json::<Value>("POST", "/posts", Some(data))
                });
                let ok = result.is_ok();
                emit(Event::Published(result.map(|_| ()).map_err(|f| f.text())));
                if ok {
                    let _ = tx.send(Command::Feed);
                }
            }),
            Command::Like { id, liked } => {
                self.simple("POST", &format!("/posts/{id}/like"), Some(json!({ "liked": liked })));
            }
            Command::DeletePost(id) => {
                self.simple("DELETE", &format!("/posts/{id}"), None);
                self.feed();
            }
            Command::Comments(post) => self.comments(post),
            Command::AddComment { post, text } => {
                self.simple("POST", &format!("/posts/{post}/comments"), Some(json!({ "text": text })));
                self.comments(post);
            }
            Command::DeleteComment { post, id } => {
                self.simple("DELETE", &format!("/comments/{id}"), None);
                self.comments(post);
            }
            Command::Notes => self.notes(),
            Command::NewNote => match self.api.json("POST", "/notes", Some(json!({}))) {
                Ok(n) => self.emit(Event::NoteCreated(n)),
                Err(f) => self.fail(&f, Event::NoteError),
            },
            Command::SaveNote { id, title, body, version } => {
                let data = json!({ "title": title, "body": body, "version": version });
                self.note("PUT", &format!("/notes/{id}"), Some(data));
            }
            Command::AddEditor { id, username } => {
                self.note("POST", &format!("/notes/{id}/editors"), Some(json!({ "username": username })));
            }
            Command::RemoveEditor { id, username } => {
                self.note("DELETE", &format!("/notes/{id}/editors/{username}"), None);
            }
            Command::DeleteNote(id) => {
                self.simple("DELETE", &format!("/notes/{id}"), None);
                self.notes();
            }
            Command::SaveProfile { name, bio, photo } => self.spawn(move |api, emit, _| {
                let result = photo.as_deref().map(|f| api.upload(f)).transpose().and_then(|photo| {
                    let mut data = json!({ "name": name, "bio": bio });
                    if let Some(id) = photo {
                        data["photo"] = json!(id);
                    }
                    api.json("PUT", "/me", Some(data))
                });
                emit(Event::ProfileSaved(result.map_err(|f| f.text())));
            }),
            Command::Fetch { media, path, key } => self.spawn(move |api, emit, _| {
                if !valid_media_id(&media) {
                    return;
                }
                let Ok(mut bytes) = api.call("GET", &format!("/media/{media}"), "application/json", None) else { return };
                if !key.is_empty() {
                    let Some(plain) = e2ee::open_file(&key, &bytes) else { return };
                    bytes = plain;
                }
                let tmp = path.with_extension("tmp");
                if let Some(dir) = path.parent() {
                    let _ = fs::create_dir_all(dir);
                }
                if fs::write(&tmp, bytes).and_then(|_| fs::rename(&tmp, &path)).is_ok() {
                    emit(Event::Fetched(media));
                }
            }),
            Command::Active(_) | Command::Logout => {}
        }
        false
    }

    fn simple(&mut self, method: &str, path: &str, data: Option<Value>) {
        if let Err(f) = self.api.json::<Value>(method, path, data) {
            self.fail(&f, Event::Error);
        }
    }

    fn feed(&mut self) {
        match self.api.json("GET", "/posts", None) {
            Ok(p) => self.emit(Event::Feed(p)),
            Err(f) => self.fail(&f, Event::Error),
        }
    }

    fn comments(&mut self, post: u64) {
        match self.api.json("GET", &format!("/posts/{post}/comments"), None) {
            Ok(c) => self.emit(Event::Comments(post, c)),
            Err(f) => self.fail(&f, Event::Error),
        }
    }

    fn notes(&mut self) {
        match self.api.json("GET", "/notes", None) {
            Ok(n) => self.emit(Event::Notes(n)),
            Err(f) => self.fail(&f, Event::NoteError),
        }
    }

    fn note(&mut self, method: &str, path: &str, data: Option<Value>) {
        match self.api.json(method, path, data) {
            Ok(n) => self.emit(Event::NoteSaved(n)),
            Err(f) => {
                self.fail(&f, Event::NoteError);
                self.notes();
            }
        }
    }
}
