//! Ponta a ponta (mesmo formato de web/web/e2ee.js): X25519 + HKDF-SHA256 + AES-256-GCM.
//! A chave privada é criada neste aparelho e nunca sai dele.

use std::{collections::BTreeMap, fs, path::Path};

use aes_gcm::{
    aead::{Aead, Payload},
    Aes256Gcm, KeyInit, Nonce,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::{Deserialize, Serialize};
use x25519_dalek::{PublicKey, StaticSecret};

pub const SEALED: &str = "🔒1:";
pub const UNREADABLE: &str = "🔒 Mensagem cifrada para outro aparelho";

#[derive(Serialize, Deserialize)]
struct Envelope {
    s: String,
    c: String,
    k: BTreeMap<String, String>,
}

pub struct Identity {
    secret: StaticSecret,
    pub public: String,
}

fn random<const N: usize>() -> Option<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).ok()?;
    Some(b)
}

fn gcm(key: &[u8; 32], data: &[u8], aad: &str) -> Option<Vec<u8>> {
    let iv = random::<12>()?;
    let cipher = Aes256Gcm::new(key.into());
    let out = cipher.encrypt(Nonce::from_slice(&iv), Payload { msg: data, aad: aad.as_bytes() }).ok()?;
    Some([&iv[..], &out].concat())
}

fn ungcm(key: &[u8; 32], data: &[u8], aad: &str) -> Option<Vec<u8>> {
    let (iv, body) = data.split_at_checked(12)?;
    let cipher = Aes256Gcm::new(key.into());
    cipher.decrypt(Nonce::from_slice(iv), Payload { msg: body, aad: aad.as_bytes() }).ok()
}

impl Identity {
    /// Lê a chave guardada em `file`, ou cria uma na primeira vez.
    pub fn load(file: &Path) -> Option<Identity> {
        let saved = fs::read(file).ok().and_then(|b| <[u8; 32]>::try_from(b).ok());
        let bytes = match saved {
            Some(b) => b,
            None => {
                let b = random::<32>()?;
                fs::write(file, b).ok()?;
                b
            }
        };
        let secret = StaticSecret::from(bytes);
        let public = B64.encode(PublicKey::from(&secret).as_bytes());
        Some(Identity { secret, public })
    }

    fn shared(&self, public: &str) -> Option<[u8; 32]> {
        let other: [u8; 32] = B64.decode(public).ok()?.try_into().ok()?;
        let dh = self.secret.diffie_hellman(&PublicKey::from(other));
        if !dh.was_contributory() {
            return None;
        }
        let mut out = [0u8; 32];
        hkdf::Hkdf::<sha2::Sha256>::new(None, dh.as_bytes()).expand(b"callme-e2ee-1", &mut out).ok()?;
        Some(out)
    }

    /// `aad` amarra a mensagem a quem enviou e à conversa: "de|para" ou "de|#grupo".
    pub fn seal(&self, keys: &[String], text: &str, aad: &str) -> Option<String> {
        let secret = random::<32>()?;
        let mut k = BTreeMap::new();
        for public in keys.iter().chain([&self.public]) {
            k.insert(public.clone(), B64.encode(gcm(&self.shared(public)?, &secret, "")?));
        }
        let c = B64.encode(gcm(&secret, text.as_bytes(), aad)?);
        let envelope = serde_json::to_vec(&Envelope { s: self.public.clone(), c, k }).ok()?;
        Some(format!("{SEALED}{}", B64.encode(envelope)))
    }

    /// `trusted`: chaves publicadas por quem diz ter enviado.
    pub fn open(&self, trusted: &[String], text: &str, aad: &str) -> Option<String> {
        let bytes = B64.decode(text.strip_prefix(SEALED)?).ok()?;
        let envelope: Envelope = serde_json::from_slice(&bytes).ok()?;
        if !trusted.contains(&envelope.s) {
            return None;
        }
        let wrapped = B64.decode(envelope.k.get(&self.public)?).ok()?;
        let secret: [u8; 32] = ungcm(&self.shared(&envelope.s)?, &wrapped, "")?.try_into().ok()?;
        String::from_utf8(ungcm(&secret, &B64.decode(envelope.c).ok()?, aad)?).ok()
    }
}

/// Cifra um arquivo (áudio) com uma chave própria, que viaja dentro da mensagem.
pub fn seal_file(bytes: &[u8]) -> Option<(String, Vec<u8>)> {
    let key = random::<32>()?;
    let hex = key.iter().map(|b| format!("{b:02x}")).collect();
    Some((hex, gcm(&key, bytes, "")?))
}

pub fn open_file(key: &str, bytes: &[u8]) -> Option<Vec<u8>> {
    if key.len() != 64 || !key.is_ascii() {
        return None;
    }
    let mut raw = [0u8; 32];
    for (i, b) in raw.iter_mut().enumerate() {
        *b = u8::from_str_radix(&key[i * 2..i * 2 + 2], 16).ok()?;
    }
    ungcm(&raw, bytes, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_o_destinatario_abre() {
        let dir = std::env::temp_dir().join(format!("e2ee-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let [ana, bia, eva] = ["a", "b", "e"].map(|n| Identity::load(&dir.join(n)).unwrap());
        let sealed = ana.seal(&[bia.public.clone()], "segredo", "ana|bia").unwrap();
        let trusted = [ana.public.clone()];
        assert_eq!(bia.open(&trusted, &sealed, "ana|bia").as_deref(), Some("segredo"));
        assert_eq!(eva.open(&trusted, &sealed, "ana|bia"), None);
        assert_eq!(bia.open(&trusted, &sealed, "ana|eva"), None);
        assert_eq!(bia.open(&[eva.public.clone()], &sealed, "ana|bia"), None);
        let (key, file) = seal_file(b"audio").unwrap();
        assert_eq!(open_file(&key, &file).unwrap(), b"audio");
        let _ = fs::remove_dir_all(dir);
    }
}
