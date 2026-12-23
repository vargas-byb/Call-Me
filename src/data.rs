//! Modelos de dados e cópia local (JSON no diretório do app) do que veio do servidor.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct User {
    pub username: String,
    pub name: String,
    #[serde(default)]
    pub bio: String,
    /// Identificador da foto no servidor.
    #[serde(default)]
    pub photo: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Session {
    pub token: String,
    pub me: User,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Message {
    pub id: i64,
    pub from_me: bool,
    pub text: String,
    pub ts: i64,
}

impl Message {
    /// Mensagem de voz: `[voz:<id do áudio>:<segundos>]`.
    pub fn voice(&self) -> Option<(&str, u32)> {
        let (id, secs) = self.text.strip_prefix("[voz:")?.strip_suffix(']')?.split_once(':')?;
        Some((id, secs.parse().ok()?))
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Comment {
    pub id: i64,
    pub author: String,
    pub author_name: String,
    pub text: String,
    pub ts: i64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Chat {
    pub peer: User,
    pub messages: Vec<Message>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Post {
    pub id: i64,
    pub author: String,
    pub author_name: String,
    pub author_photo: Option<String>,
    pub title: String,
    pub caption: String,
    pub media: Option<String>,
    pub video: bool,
    pub likes: u32,
    pub liked: bool,
    #[serde(default)]
    pub comments: u32,
    pub ts: i64,
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Note {
    pub id: i64,
    pub owner: String,
    pub title: String,
    pub body: String,
    /// Pessoas, além do dono, que também podem editar.
    pub editors: Vec<String>,
    pub version: i64,
    pub ts: i64,
}

impl Note {
    /// Só para a interface: quem decide de verdade é o servidor.
    pub fn can_edit(&self, username: &str) -> bool {
        self.owner == username || self.editors.iter().any(|e| e == username)
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Store {
    pub server: String,
    pub session: Option<Session>,
    pub chats: Vec<Chat>,
    /// Última mensagem já recebida pela sincronização.
    pub last_message: i64,
    pub posts: Vec<Post>,
    pub notes: Vec<Note>,
    pub text_scale: f32,
}

impl Store {
    pub fn scale(&self) -> f32 {
        if self.text_scale < 0.5 {
            1.0
        } else {
            self.text_scale
        }
    }

    pub fn me(&self) -> User {
        self.session.as_ref().map(|s| s.me.clone()).unwrap_or_default()
    }

    /// Posição da conversa com `peer`, criando-a se ainda não existir.
    pub fn chat_with(&mut self, peer: &User) -> usize {
        if let Some(i) = self.chats.iter().position(|c| c.peer.username == peer.username) {
            self.chats[i].peer = peer.clone();
            i
        } else {
            self.chats.push(Chat { peer: peer.clone(), messages: Vec::new() });
            self.chats.len() - 1
        }
    }

    fn file(dir: &Path) -> PathBuf {
        dir.join("call_me_v2.json")
    }

    pub fn load(dir: &Path) -> Store {
        fs::read_to_string(Self::file(dir))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) {
        let _ = fs::create_dir_all(dir);
        let tmp = dir.join("call_me_v2.json.tmp");
        let saved = serde_json::to_string(self)
            .map_err(std::io::Error::other)
            .and_then(|t| fs::write(&tmp, t))
            .and_then(|_| fs::rename(&tmp, Self::file(dir)));
        if let Err(e) = saved {
            log::error!("não foi possível salvar os dados: {e}");
        }
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// "agora", "há 5 min", "há 2 h", "há 3 d"…
pub fn time_ago(ts: i64) -> String {
    let d = (now() - ts).max(0);
    match d {
        0..=59 => "agora".into(),
        60..=3599 => format!("há {} min", d / 60),
        3600..=86399 => format!("há {} h", d / 3600),
        _ => format!("há {} d", d / 86400),
    }
}

/// Apaga um arquivo de mídia, mas só se estiver na pasta de mídia do app.
pub fn remove_media_file(path: &str) {
    if path.contains("/media/") {
        let _ = fs::remove_file(path);
    }
}
