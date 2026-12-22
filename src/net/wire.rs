//! Formatos trocados com o servidor e regras de identidade.
//!
//! O código de contato é o resumo (SHA-256) da chave de assinatura da pessoa.
//! Por isso o servidor não consegue trocar a chave de alguém sem ser notado:
//! uma chave diferente daria um código diferente.

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use vodozemac::{Curve25519PublicKey, Ed25519PublicKey, Ed25519Signature};

/// Alfabeto de Crockford: sem I, L, O e U, para não confundir na digitação.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CODE_LEN: usize = 32;

pub const IDENTITY_CONTEXT: &str = "callme-identity";
pub const OTK_CONTEXT: &str = "callme-otk";

/// Código de 32 caracteres (160 bits) derivado da chave de assinatura.
pub fn code_of(key: &Ed25519PublicKey) -> String {
    let hash = Sha256::digest(key.as_bytes());
    let (mut acc, mut bits, mut out) = (0u32, 0u32, String::with_capacity(CODE_LEN));
    for &byte in &hash[..20] {
        acc = ((acc << 8) | byte as u32) & 0x1fff;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((acc >> bits) & 31) as usize] as char);
        }
    }
    out
}

/// Aceita o código digitado com espaços, traços e letras minúsculas.
pub fn parse_code(input: &str) -> Option<String> {
    let mut out = String::with_capacity(CODE_LEN);
    for c in input.chars().filter(|c| !c.is_whitespace() && *c != '-') {
        let c = match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        if !c.is_ascii() || !ALPHABET.contains(&(c as u8)) {
            return None;
        }
        out.push(c);
    }
    (out.len() == CODE_LEN).then_some(out)
}

/// Divide o código em grupos de 4 para facilitar a leitura.
pub fn pretty_code(code: &str) -> String {
    let chars: Vec<char> = code.chars().collect();
    chars.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

#[derive(Serialize, Deserialize, Clone)]
pub struct SignedKey {
    pub key: String,
    pub sig: String,
}

/// Chaves públicas de uma pessoa, como o servidor as entrega.
#[derive(Serialize, Deserialize, Clone)]
pub struct Bundle {
    pub signing_key: String,
    pub identity: SignedKey,
    #[serde(default)]
    pub one_time: Option<SignedKey>,
}

#[derive(Serialize, Deserialize)]
pub struct Upload {
    pub identity: SignedKey,
    pub fallback: Option<SignedKey>,
    pub one_time: Vec<SignedKey>,
}

fn verify(signing: &Ed25519PublicKey, context: &str, signed: &SignedKey) -> Result<Curve25519PublicKey, String> {
    let sig = Ed25519Signature::from_base64(&signed.sig).map_err(|_| "assinatura inválida")?;
    signing
        .verify(format!("{context}\n{}", signed.key).as_bytes(), &sig)
        .map_err(|_| "assinatura não confere")?;
    Curve25519PublicKey::from_base64(&signed.key).map_err(|_| "chave inválida".to_string())
}

impl Bundle {
    /// Confere que as chaves pertencem mesmo ao dono do código.
    pub fn identity_for(&self, code: &str) -> Result<Curve25519PublicKey, String> {
        let signing = self.signing()?;
        if code_of(&signing) != code {
            return Err("a chave recebida não pertence a este código".into());
        }
        verify(&signing, IDENTITY_CONTEXT, &self.identity)
    }

    pub fn one_time_for(&self, code: &str) -> Result<Curve25519PublicKey, String> {
        self.identity_for(code)?;
        let signed = self.one_time.as_ref().ok_or("o contato não tem chaves disponíveis")?;
        verify(&self.signing()?, OTK_CONTEXT, signed)
    }

    fn signing(&self) -> Result<Ed25519PublicKey, String> {
        Ed25519PublicKey::from_base64(&self.signing_key).map_err(|_| "chave inválida".to_string())
    }
}

pub fn b64(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

pub fn unb64(text: &str) -> Option<Vec<u8>> {
    B64.decode(text).ok()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Conteúdo de uma mensagem. Só existe em claro nos dois aparelhos.
#[derive(Serialize, Deserialize, Clone)]
pub struct Payload {
    pub id: String,
    /// Destinatário, para o conteúdo não poder ser reaproveitado com outra pessoa.
    pub to: String,
    /// Nome que o remetente escolheu (não é verificado).
    pub name: String,
    pub text: String,
    pub ts: i64,
}

/// O que o servidor guarda: só o texto cifrado.
#[derive(Serialize, Deserialize, Clone)]
pub struct Envelope {
    #[serde(rename = "type")]
    pub kind: usize,
    pub body: String,
}

#[derive(Deserialize)]
pub struct Delivery {
    pub seq: u64,
    pub from: String,
    pub envelope: Envelope,
}

#[derive(Deserialize)]
pub struct Inbox {
    pub messages: Vec<Delivery>,
    /// Chaves de uso único ainda disponíveis no servidor.
    pub one_time_count: usize,
    pub registered: bool,
}
