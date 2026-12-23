//! Conversa com o servidor. Cada pedido roda numa thread própria e a resposta
//! volta para a tela por um canal.

use std::{fs, path::Path, sync::mpsc::Sender, time::Duration};

use eframe::egui;
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};

use crate::data::{Comment, Note, Post, User};

const MAX_MEDIA: u64 = 25 * 1024 * 1024;

#[derive(Clone)]
pub struct Api {
    base: String,
    token: String,
}

pub struct NetError {
    pub status: u16,
    pub message: String,
}

#[derive(Deserialize)]
pub struct Incoming {
    pub id: i64,
    pub from: String,
    pub to: String,
    pub text: String,
    pub ts: i64,
}

#[derive(Deserialize)]
pub struct SyncData {
    pub me: User,
    pub messages: Vec<Incoming>,
    pub users: Vec<User>,
    pub more: bool,
}

#[derive(Deserialize)]
pub struct Auth {
    pub token: String,
    pub me: User,
}

pub enum Reply {
    Auth(Auth),
    Synced(SyncData),
    Sent,
    Contact(User),
    Posts(Vec<Post>),
    Published,
    Comments(i64, Vec<Comment>),
    Changed,
    Notes(Vec<Note>),
    NoteCreated(Note),
    NoteSaved(Note),
    NoteDeleted(i64),
    Profile(User),
    Media(String),
    AccountGone,
}

/// De que parte do app veio o pedido (para saber o que liberar e onde avisar).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Job {
    Auth,
    Sync,
    Send,
    Contact,
    Feed,
    Publish,
    Comment,
    Notes,
    NoteWrite,
    Profile,
    Media,
    Account,
}

pub struct Event {
    pub epoch: u32,
    pub job: Job,
    pub media: Option<String>,
    pub result: Result<Reply, NetError>,
}

fn error(message: impl Into<String>) -> NetError {
    NetError { status: 0, message: message.into() }
}

/// Ajusta o endereço digitado. Só aceita HTTPS (HTTP apenas no próprio computador).
pub fn normalize_server(input: &str) -> Result<String, String> {
    let s = input.trim().trim_end_matches('/').to_lowercase();
    if s.is_empty() {
        return Err("Informe o endereço do servidor.".into());
    }
    let url = if s.contains("://") { s } else { format!("https://{s}") };
    let local = ["http://localhost", "http://127.0.0.1"].iter().any(|p| {
        url.strip_prefix(p).is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
    });
    if url.starts_with("https://") || local {
        Ok(url)
    } else {
        Err("O servidor precisa usar https://".into())
    }
}

impl Api {
    pub fn new(base: &str, token: &str) -> Self {
        Self { base: base.into(), token: token.into() }
    }

    fn agent() -> ureq::Agent {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .timeout_connect(Some(Duration::from_secs(10)))
            .http_status_as_error(false)
            .build()
            .into()
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    fn auth(&self) -> String {
        format!("Bearer {}", self.token)
    }

    fn finish(
        response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<Vec<u8>, NetError> {
        let mut response = response.map_err(|_| error("Sem conexão com o servidor."))?;
        let status = response.status().as_u16();
        let bytes = response
            .body_mut()
            .with_config()
            .limit(MAX_MEDIA + 1024)
            .read_to_vec()
            .map_err(|_| error("A resposta do servidor foi interrompida."))?;
        if (200..300).contains(&status) {
            return Ok(bytes);
        }
        let message = serde_json::from_slice::<Value>(&bytes)
            .ok()
            .and_then(|v| v["error"].as_str().map(str::to_string))
            .unwrap_or_else(|| format!("Erro {status} no servidor."));
        Err(NetError { status, message })
    }

    fn parse<T: DeserializeOwned>(bytes: Vec<u8>) -> Result<T, NetError> {
        serde_json::from_slice(&bytes).map_err(|_| error("Resposta inesperada do servidor."))
    }

    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, NetError> {
        let req = Self::agent().get(self.url(path)).header("authorization", self.auth());
        Self::parse(Self::finish(req.call())?)
    }

    fn write<T: DeserializeOwned>(&self, method: &str, path: &str, body: Value) -> Result<T, NetError> {
        let url = self.url(path);
        let agent = Self::agent();
        let req = match method {
            "PUT" => agent.put(url),
            "DELETE" => agent.delete(url).force_send_body(),
            _ => agent.post(url),
        };
        let req = req.header("authorization", self.auth()).content_type("application/json");
        Self::parse(Self::finish(req.send(body.to_string()))?)
    }

    pub fn post<T: DeserializeOwned>(&self, path: &str, body: Value) -> Result<T, NetError> {
        self.write("POST", path, body)
    }

    pub fn put<T: DeserializeOwned>(&self, path: &str, body: Value) -> Result<T, NetError> {
        self.write("PUT", path, body)
    }

    pub fn delete<T: DeserializeOwned>(&self, path: &str, body: Value) -> Result<T, NetError> {
        self.write("DELETE", path, body)
    }

    /// Envia uma foto ou vídeo e devolve o identificador no servidor.
    pub fn upload(&self, path: &str, video: bool) -> Result<String, NetError> {
        self.upload_as(path, if video { "video/mp4" } else { "image/jpeg" })
    }

    pub fn upload_as(&self, path: &str, mime: &str) -> Result<String, NetError> {
        let file = fs::File::open(path).map_err(|_| error("Não foi possível ler o arquivo."))?;
        if file.metadata().map(|m| m.len()).unwrap_or(0) > MAX_MEDIA {
            return Err(error("O arquivo passa de 25 MB."));
        }
        let req = Self::agent()
            .put(self.url("/media"))
            .header("authorization", self.auth())
            .content_type(mime);
        let value: Value = Self::parse(Self::finish(req.send(file))?)?;
        value["id"].as_str().map(str::to_string).ok_or_else(|| error("Envio falhou."))
    }

    pub fn download(&self, id: &str, to: &Path) -> Result<(), NetError> {
        let req = Self::agent()
            .get(self.url(&format!("/media/{id}")))
            .header("authorization", self.auth());
        let bytes = Self::finish(req.call())?;
        let tmp = to.with_extension("tmp");
        if let Some(dir) = to.parent() {
            let _ = fs::create_dir_all(dir);
        }
        fs::write(&tmp, bytes)
            .and_then(|_| fs::rename(&tmp, to))
            .map_err(|_| error("Não foi possível salvar o arquivo."))
    }

    /// Roda `work` em segundo plano e avisa a tela quando terminar.
    pub fn spawn(
        &self,
        tx: &Sender<Event>,
        ctx: &egui::Context,
        epoch: u32,
        job: Job,
        media: Option<String>,
        work: impl FnOnce(&Api) -> Result<Reply, NetError> + Send + 'static,
    ) {
        let (api, tx, ctx) = (self.clone(), tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let result = work(&api);
            let _ = tx.send(Event { epoch, job, media, result });
            ctx.request_repaint();
        });
    }
}

pub fn login(api: &Api, register: bool, username: &str, password: &str, name: &str, invite: &str) -> Result<Reply, NetError> {
    let path = if register { "/register" } else { "/login" };
    api.post(path, json!({ "username": username, "password": password, "name": name, "invite": invite }))
        .map(Reply::Auth)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Precisa do servidor local ligado: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn fala_com_o_servidor_local() {
        let base = normalize_server("http://127.0.0.1:8787").unwrap();
        let user = format!("rs{}", std::process::id());
        let Ok(Reply::Auth(auth)) = login(&Api::new(&base, ""), true, &user, "senha-de-teste", "Teste", "") else {
            panic!("cadastro falhou");
        };
        let api = Api::new(&base, &auth.token);
        let dir = std::env::temp_dir().join(&user);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("foto.jpg");
        fs::write(&file, [7u8; 200_000]).unwrap();
        let id = api.upload(file.to_str().unwrap(), false).map_err(|e| e.message).unwrap();
        api.download(&id, &dir.join("baixada.jpg")).map_err(|e| e.message).unwrap();
        assert_eq!(fs::read(dir.join("baixada.jpg")).unwrap(), [7u8; 200_000]);
        let note: Note = api.post("/notes", json!({})).map_err(|e| e.message).unwrap();
        let _: Value = api.delete(&format!("/notes/{}", note.id), json!({})).map_err(|e| e.message).unwrap();
        let _: SyncData = api.get("/sync?after=0").map_err(|e| e.message).unwrap();
        let _: Value = api.delete("/me", json!({ "password": "senha-de-teste" })).map_err(|e| e.message).unwrap();
        let _ = fs::remove_dir_all(dir);
    }
}
