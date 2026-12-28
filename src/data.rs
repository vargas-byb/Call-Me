//! Modelos de dados e armazenamento local (JSON no diretório do app).

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

/// Conta, como o servidor devolve. `photo` é o id da mídia.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Profile {
    pub username: String,
    pub name: String,
    pub bio: String,
    pub photo: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Member {
    pub username: String,
    pub name: String,
    pub photo: Option<String>,
    pub admin: bool,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub id: u64,
    pub name: String,
    pub about: String,
    pub photo: Option<String>,
    pub creator: String,
    /// Saiu ou foi removido.
    pub out: bool,
    pub admin: bool,
    pub edit_admins: bool,
    pub send_admins: bool,
    pub members: Vec<Member>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Message {
    /// Número no servidor; 0 enquanto não foi enviada.
    pub sid: u64,
    /// Identificador neste aparelho.
    pub id: String,
    pub from_me: bool,
    pub text: String,
    pub ts: i64,
    #[serde(default)]
    pub edited: bool,
    #[serde(default)]
    pub audio: Option<Audio>,
    /// Caminho local da foto enviada na conversa.
    #[serde(default)]
    pub photo: Option<String>,
    /// @usuário de quem enviou (usado nos grupos).
    #[serde(default)]
    pub author: String,
    /// Aviso do grupo ("fulano saiu").
    #[serde(default)]
    pub system: bool,
    /// Na fila, ainda não entregue ao servidor.
    #[serde(default)]
    pub pending: bool,
    /// O servidor recusou.
    #[serde(default)]
    pub failed: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Audio {
    pub path: String,
    /// 0 quando a duração não é conhecida (áudio recebido).
    pub secs: u32,
    /// Alturas das ondas (0 a 100).
    pub levels: Vec<u8>,
    /// Id da mídia no servidor, para baixar.
    #[serde(default)]
    pub media: String,
}

/// Texto que representa um áudio (o mesmo que a web usa).
pub const AUDIO_PREFIX: &str = "🎤 Áudio #";
pub const PHOTO_PREFIX: &str = "📷 Foto #";

pub fn photo_id(text: &str) -> Option<&str> {
    text.strip_prefix(PHOTO_PREFIX).filter(|id| crate::net::valid_media_id(id))
}

pub fn audio_id(text: &str) -> Option<&str> {
    text.strip_prefix(AUDIO_PREFIX).filter(|id| crate::net::valid_media_id(id))
}

/// Mensagens somem do aparelho depois de 7 dias.
const MESSAGE_TTL: i64 = 7 * 24 * 60 * 60;

#[derive(Serialize, Deserialize, Clone)]
pub struct Chat {
    pub id: u64,
    pub name: String,
    pub messages: Vec<Message>,
    /// @usuário do contato.
    pub peer: String,
    #[serde(default)]
    pub photo: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Video,
}

/// Arquivo escolhido no aparelho, ainda não publicado.
#[derive(Serialize, Deserialize, Clone)]
pub struct MediaRef {
    pub path: String,
    pub kind: MediaKind,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Post {
    pub id: u64,
    pub author: String,
    pub author_name: String,
    pub author_photo: Option<String>,
    pub title: String,
    pub caption: String,
    pub media: Option<String>,
    pub video: bool,
    pub likes: u32,
    pub comments: u32,
    pub liked: bool,
    pub ts: i64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Comment {
    pub id: u64,
    pub author: String,
    pub author_name: String,
    pub text: String,
    pub ts: i64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Note {
    pub id: u64,
    pub owner: String,
    pub title: String,
    pub body: String,
    pub version: u64,
    /// Pessoas, além do dono, que também podem editar.
    pub editors: Vec<String>,
    pub ts: i64,
}

impl Note {
    /// Todos podem ler; só o dono e os editores adicionados podem alterar.
    pub fn can_edit(&self, who: &str) -> bool {
        same_name(&self.owner, who) || self.editors.iter().any(|e| same_name(e, who))
    }
}

pub fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Store {
    pub profile: Option<Profile>,
    /// Sessão na conta (o arquivo fica na área privada do app).
    pub token: Option<String>,
    /// Última mensagem e última alteração já recebidas.
    pub last: u64,
    pub rev: u64,
    pub chats: Vec<Chat>,
    pub groups: Vec<Group>,
    pub posts: Vec<Post>,
    pub notes: Vec<Note>,
    pub text_scale: f32,
    pub next_id: u64,
    /// Emojis usados há pouco, do mais novo para o mais antigo.
    pub recent_emojis: Vec<String>,
}

impl Store {
    pub fn scale(&self) -> f32 {
        if self.text_scale < 0.5 {
            1.0
        } else {
            self.text_scale
        }
    }

    pub fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Meu @usuário.
    pub fn me(&self) -> &str {
        self.profile.as_ref().map(|p| p.username.as_str()).unwrap_or("")
    }

    /// Apaga mensagens vencidas (e seus áudios). Devolve `true` se apagou algo.
    pub fn expire(&mut self) -> bool {
        let limit = now() - MESSAGE_TTL;
        let mut changed = false;
        for chat in &mut self.chats {
            chat.messages.retain(|m| {
                let keep = m.ts > limit;
                if !keep {
                    changed = true;
                    if let Some(a) = &m.audio {
                        remove_media_file(&a.path);
                    }
                    if let Some(p) = &m.photo {
                        remove_media_file(p);
                    }
                }
                keep
            });
        }
        changed
    }

    fn file(dir: &Path) -> PathBuf {
        dir.join("call_me.json")
    }

    pub fn load(dir: &Path) -> Store {
        let path = Self::file(dir);
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
                log::error!("dados corrompidos ({e}); guardando cópia e recomeçando");
                let _ = fs::rename(&path, dir.join("call_me.json.bad"));
                Store::default()
            }),
            Err(_) => Store::default(),
        }
    }

    pub fn save(&self, dir: &Path) {
        let _ = fs::create_dir_all(dir);
        let path = Self::file(dir);
        let tmp = dir.join("call_me.json.tmp");
        match serde_json::to_string(self) {
            Ok(text) => {
                if fs::write(&tmp, text).and_then(|_| fs::rename(&tmp, &path)).is_err() {
                    log::error!("não foi possível salvar os dados");
                }
            }
            Err(e) => log::error!("falha ao serializar: {e}"),
        }
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn now_nanos() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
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
