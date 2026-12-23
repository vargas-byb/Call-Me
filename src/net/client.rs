//! Cliente do protocolo: identidade, sessões Olm (Double Ratchet, via
//! `vodozemac`), fila de saída e conversa com o servidor.
//!
//! Regra de ouro: o estado das chaves é gravado em disco *antes* de enviar um
//! texto cifrado ou de confirmar ao servidor que uma mensagem chegou.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use vodozemac::olm::{Account, AccountPickle, OlmMessage, Session, SessionConfig, SessionPickle};

use super::wire::*;
use crate::data::now;

/// Sessões guardadas por contato (duas pessoas podem começar ao mesmo tempo).
const MAX_SESSIONS: usize = 5;
const MIN_ONE_TIME_KEYS: usize = 20;
const UPLOAD_BATCH: usize = 40;

#[derive(Serialize, Deserialize, Clone)]
struct Outgoing {
    id: String,
    to: String,
    name: String,
    text: String,
    ts: i64,
    /// Cifrado uma única vez; novas tentativas reenviam o mesmo conteúdo.
    envelope: Option<Envelope>,
}

/// Mensagem decifrada que a tela ainda não confirmou ter guardado.
#[derive(Serialize, Deserialize, Clone)]
pub struct Incoming {
    pub from: String,
    pub id: String,
    pub name: String,
    pub text: String,
    pub ts: i64,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    account: AccountPickle,
    sessions: BTreeMap<String, Vec<SessionPickle>>,
    outbox: VecDeque<Outgoing>,
    inbox: Vec<Incoming>,
    delivered: BTreeSet<String>,
}

pub struct Client {
    server: String,
    file: PathBuf,
    /// Falso depois que a pessoa apaga os dados: nada mais é gravado.
    alive: Arc<Mutex<bool>>,
    http: ureq::Agent,
    account: Account,
    sessions: HashMap<String, Vec<Session>>,
    outbox: VecDeque<Outgoing>,
    inbox: Vec<Incoming>,
    /// Envios concluídos que a tela ainda não confirmou.
    delivered: BTreeSet<String>,
}

enum Failure {
    /// Sem rede ou servidor fora do ar: vale tentar de novo.
    Temporary(String),
    Rejected(u16),
}

impl From<Failure> for String {
    fn from(f: Failure) -> String {
        match f {
            Failure::Temporary(e) => e,
            Failure::Rejected(code) => format!("o servidor recusou o pedido ({code})"),
        }
    }
}

impl Client {
    pub fn open(server: &str, file: PathBuf, alive: Arc<Mutex<bool>>) -> Result<Client, String> {
        let server = server.trim_end_matches('/').to_string();
        // Sem HTTPS só em testes no próprio computador.
        if !(server.starts_with("https://") || server.starts_with("http://127.0.0.1")) {
            return Err("o endereço do servidor precisa usar https".into());
        }
        let http: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .max_redirects(0)
            .build()
            .into();
        let saved = match fs::read_to_string(&file) {
            // Um arquivo ilegível não é substituído: trocar a identidade em
            // silêncio faria os contatos perderem a pessoa.
            Ok(text) => Some(serde_json::from_str::<Saved>(&text).map_err(|e| format!("chaves ilegíveis: {e}"))?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("não foi possível ler as chaves: {e}")),
        };
        let mut client = match saved {
            Some(s) => Client {
                server,
                file,
                alive,
                http,
                account: Account::from_pickle(s.account),
                sessions: s
                    .sessions
                    .into_iter()
                    .map(|(k, v)| (k, v.into_iter().map(Session::from_pickle).collect()))
                    .collect(),
                outbox: s.outbox,
                inbox: s.inbox,
                delivered: s.delivered,
            },
            None => Client {
                server,
                file,
                alive,
                http,
                account: Account::new(),
                sessions: HashMap::new(),
                outbox: VecDeque::new(),
                inbox: Vec::new(),
                delivered: BTreeSet::new(),
            },
        };
        client.save()?;
        Ok(client)
    }

    pub fn code(&self) -> String {
        code_of(&self.account.ed25519_key())
    }

    fn save(&mut self) -> Result<(), String> {
        let saved = Saved {
            account: self.account.pickle(),
            sessions: self
                .sessions
                .iter()
                .map(|(k, v)| (k.clone(), v.iter().map(Session::pickle).collect()))
                .collect(),
            outbox: self.outbox.clone(),
            inbox: self.inbox.clone(),
            delivered: self.delivered.clone(),
        };
        let text = serde_json::to_string(&saved).map_err(|e| e.to_string())?;
        let alive = self.alive.lock().map_err(|_| "estado indisponível")?;
        if !*alive {
            return Err("dados apagados".into());
        }
        let tmp = self.file.with_extension("tmp");
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        fs::write(&tmp, text)
            .and_then(|_| fs::rename(&tmp, &self.file))
            .map_err(|e| format!("não foi possível salvar as chaves: {e}"))
    }

    // ------------------------------------------------------------- Servidor --

    /// Cada pedido é assinado; o servidor confirma quem é sem senha nenhuma.
    fn call(&self, method: &str, path: &str, body: &str) -> Result<String, Failure> {
        let ts = now().to_string();
        let digest = hex(&Sha256::digest(body.as_bytes()));
        let sig = self.account.sign(format!("callme-v1\n{method}\n{path}\n{ts}\n{digest}"));
        let url = format!("{}{path}", self.server);
        let key = self.account.ed25519_key().to_base64();
        let sig = sig.to_base64();
        let net = |e: ureq::Error| Failure::Temporary(format!("sem conexão: {e}"));
        let mut resp = match method {
            "GET" => self
                .http
                .get(&url)
                .header("x-callme-key", &key)
                .header("x-callme-time", &ts)
                .header("x-callme-sig", &sig)
                .call()
                .map_err(net)?,
            "DELETE" => self
                .http
                .delete(&url)
                .header("x-callme-key", &key)
                .header("x-callme-time", &ts)
                .header("x-callme-sig", &sig)
                .call()
                .map_err(net)?,
            _ => self
                .http
                .post(&url)
                .header("x-callme-key", &key)
                .header("x-callme-time", &ts)
                .header("x-callme-sig", &sig)
                .header("content-type", "application/json")
                .send(body)
                .map_err(net)?,
        };
        let status = resp.status().as_u16();
        match status {
            200..=299 => resp.body_mut().read_to_string().map_err(net),
            401 | 408 | 429 | 500..=599 => Err(Failure::Temporary(match status {
                401 => "confira se a data e a hora do aparelho estão certas".into(),
                _ => format!("servidor indisponível ({status})"),
            })),
            _ => Err(Failure::Rejected(status)),
        }
    }

    fn signed(&self, context: &str, key: String) -> SignedKey {
        let sig = self.account.sign(format!("{context}\n{key}")).to_base64();
        SignedKey { key, sig }
    }

    /// Publica a identidade e repõe as chaves de uso único.
    fn publish(&mut self, available: usize) -> Result<(), String> {
        if self.account.fallback_key().is_empty() && available == 0 {
            self.account.generate_fallback_key();
        }
        let missing = UPLOAD_BATCH.saturating_sub(available + self.account.one_time_keys().len());
        self.account.generate_one_time_keys(missing);
        // As partes privadas precisam estar salvas antes de publicar as públicas.
        self.save()?;
        let upload = Upload {
            identity: self.signed(IDENTITY_CONTEXT, self.account.curve25519_key().to_base64()),
            fallback: self.account.fallback_key().values().next().map(|k| self.signed(OTK_CONTEXT, k.to_base64())),
            one_time: self.account.one_time_keys().values().map(|k| self.signed(OTK_CONTEXT, k.to_base64())).collect(),
        };
        let body = serde_json::to_string(&upload).map_err(|e| e.to_string())?;
        self.call("POST", "/v1/keys", &body)?;
        self.account.mark_keys_as_published();
        self.save()
    }

    fn bundle(&self, code: &str, with_one_time: bool) -> Result<Bundle, Failure> {
        let what = if with_one_time { "bundle" } else { "identity" };
        let text = self.call("GET", &format!("/v1/users/{code}/{what}"), "")?;
        serde_json::from_str(&text).map_err(|_| Failure::Temporary("resposta inválida".into()))
    }

    /// Apaga do servidor as chaves e as mensagens pendentes.
    /// Registra o nome no servidor. `false` se já é de outra pessoa.
    pub fn claim(&self, name: &str) -> Result<bool, String> {
        match self.call("POST", "/v1/name", &serde_json::json!({ "name": name }).to_string()) {
            Ok(_) => Ok(true),
            Err(Failure::Rejected(409)) => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    pub fn find(&self, name: &str) -> Result<Option<String>, String> {
        match self.call("POST", "/v1/find", &serde_json::json!({ "name": name }).to_string()) {
            Ok(text) => serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|v| v["code"].as_str().map(|c| Some(c.to_string())))
                .ok_or_else(|| "resposta inválida do servidor".into()),
            Err(Failure::Rejected(404)) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn delete_account(&self) {
        if let Err(e) = self.call("DELETE", "/v1/me", "") {
            log::warn!("não foi possível apagar no servidor: {}", String::from(e));
        }
    }

    // ---------------------------------------------------------------- Envio --

    /// Coloca uma mensagem na fila. Repetir o mesmo `id` não duplica.
    pub fn queue(&mut self, id: &str, to: &str, name: &str, text: &str, ts: i64) -> Result<(), String> {
        if self.delivered.contains(id) || self.outbox.iter().any(|m| m.id == id) {
            return Ok(());
        }
        self.outbox.push_back(Outgoing {
            id: id.into(),
            to: to.into(),
            name: name.into(),
            text: text.into(),
            ts,
            envelope: None,
        });
        self.save()
    }

    fn encrypt(&mut self, msg: &Outgoing) -> Result<Envelope, Failure> {
        let bad = |e: String| Failure::Temporary(e);
        if self.sessions.get(&msg.to).is_none_or(|s| s.is_empty()) {
            let bundle = self.bundle(&msg.to, true)?;
            let identity = bundle.identity_for(&msg.to).map_err(bad)?;
            let one_time = bundle.one_time_for(&msg.to).map_err(bad)?;
            let session = self
                .account
                .create_outbound_session(SessionConfig::version_1(), identity, one_time)
                .map_err(|e| bad(e.to_string()))?;
            self.sessions.insert(msg.to.clone(), vec![session]);
        }
        let payload = Payload {
            id: msg.id.clone(),
            to: msg.to.clone(),
            name: msg.name.clone(),
            text: msg.text.clone(),
            ts: msg.ts,
        };
        let plain = serde_json::to_vec(&payload).map_err(|e| bad(e.to_string()))?;
        let session = self.sessions.get_mut(&msg.to).and_then(|s| s.first_mut()).ok_or_else(|| bad("sem sessão".into()))?;
        let (kind, bytes) = session.encrypt(plain).map_err(|e| bad(e.to_string()))?.to_parts();
        Ok(Envelope { kind, body: b64(&bytes) })
    }

    /// Tenta enviar tudo que está na fila. Um contato com problema não trava os outros.
    fn flush(&mut self) -> Result<(), String> {
        let mut problem = None;
        let mut blocked = BTreeSet::new();
        let ids: Vec<String> = self.outbox.iter().map(|m| m.id.clone()).collect();
        for id in ids {
            let Some(i) = self.outbox.iter().position(|m| m.id == id) else { continue };
            let msg = self.outbox[i].clone();
            if blocked.contains(&msg.to) {
                continue;
            }
            let result = match msg.envelope.clone() {
                Some(e) => Ok(e),
                None => self.encrypt(&msg).inspect(|e| self.outbox[i].envelope = Some(e.clone())),
            }
            .and_then(|envelope| {
                self.save().map_err(Failure::Temporary)?;
                let body = serde_json::to_string(&envelope).map_err(|e| Failure::Temporary(e.to_string()))?;
                self.call("POST", &format!("/v1/users/{}/messages", msg.to), &body)
            });
            match result {
                Ok(_) => {
                    self.outbox.remove(i);
                    self.delivered.insert(msg.id);
                    self.save()?;
                }
                Err(Failure::Rejected(404)) => {
                    blocked.insert(msg.to);
                    problem = Some("Código não encontrado. A pessoa precisa abrir o app uma vez.".to_string());
                }
                Err(e) => {
                    blocked.insert(msg.to);
                    problem = Some(e.into());
                }
            }
        }
        problem.map_or(Ok(()), Err)
    }

    // ---------------------------------------------------------- Recebimento --

    /// Ok(None) significa que a mensagem não pôde ser aceita e será descartada.
    fn decrypt(&mut self, d: &Delivery) -> Result<Option<Incoming>, Failure> {
        let Some(message) = unb64(&d.envelope.body).and_then(|b| OlmMessage::from_parts(d.envelope.kind, &b).ok()) else {
            return Ok(None);
        };
        let mut plain = None;
        let sessions = self.sessions.entry(d.from.clone()).or_default();
        for i in 0..sessions.len() {
            if let Ok(p) = sessions[i].decrypt(&message) {
                // A sessão em uso passa a ser a preferida para responder.
                let s = sessions.remove(i);
                sessions.insert(0, s);
                plain = Some(p);
                break;
            }
        }
        if plain.is_none() {
            if let OlmMessage::PreKey(pre_key) = &message {
                let identity = match self.bundle(&d.from, false) {
                    Ok(b) => b.identity_for(&d.from),
                    Err(Failure::Rejected(_)) => return Ok(None),
                    Err(e) => return Err(e),
                };
                let Ok(identity) = identity else { return Ok(None) };
                if let Ok(r) = self.account.create_inbound_session(SessionConfig::version_1(), identity, pre_key) {
                    let sessions = self.sessions.entry(d.from.clone()).or_default();
                    sessions.insert(0, r.session);
                    sessions.truncate(MAX_SESSIONS);
                    plain = Some(r.plaintext);
                }
            }
        }
        let Some(p) = plain.and_then(|p| serde_json::from_slice::<Payload>(&p).ok()) else {
            return Ok(None);
        };
        if p.to != self.code() {
            return Ok(None);
        }
        Ok(Some(Incoming {
            from: d.from.clone(),
            id: p.id,
            name: p.name.chars().take(30).collect(),
            text: p.text,
            ts: p.ts.min(now()),
        }))
    }

    fn receive(&mut self) -> Result<(), String> {
        let text = self.call("GET", "/v1/inbox", "")?;
        let inbox: Inbox = serde_json::from_str(&text).map_err(|_| "resposta inválida")?;
        if !inbox.registered || inbox.one_time_count < MIN_ONE_TIME_KEYS {
            self.publish(if inbox.registered { inbox.one_time_count } else { 0 })?;
        }
        let mut done = Vec::new();
        let mut problem = None;
        for d in &inbox.messages {
            match self.decrypt(d) {
                Ok(found) => {
                    match found {
                        Some(m) => self.inbox.push(m),
                        None => log::warn!("mensagem descartada: não passou na verificação"),
                    }
                    done.push(d.seq);
                }
                Err(e) => {
                    problem = Some(String::from(e));
                    break;
                }
            }
        }
        if !done.is_empty() {
            self.save()?;
            let body = serde_json::json!({ "seqs": done }).to_string();
            self.call("POST", "/v1/inbox/ack", &body)?;
        }
        problem.map_or(Ok(()), Err)
    }

    /// Uma rodada completa: recebe e depois envia.
    pub fn sync(&mut self) -> Result<(), String> {
        let received = self.receive();
        let sent = self.flush();
        received.and(sent)
    }

    // ------------------------------------------------------------- Para a tela --

    pub fn pending_inbox(&self) -> Vec<Incoming> {
        self.inbox.clone()
    }

    pub fn pending_delivered(&self) -> Vec<String> {
        self.delivered.iter().cloned().collect()
    }

    /// A tela já gravou estes dados; podem sair do arquivo das chaves.
    pub fn confirm(&mut self, incoming: &[String], delivered: &[String]) -> Result<(), String> {
        self.inbox.retain(|m| !incoming.contains(&m.id));
        for id in delivered {
            self.delivered.remove(id);
        }
        self.save()
    }
}
