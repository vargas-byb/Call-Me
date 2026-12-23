use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use vodozemac::olm::Account;

use super::{client::Client, wire::*};

#[test]
fn codigo_aceita_digitacao_solta() {
    let code = code_of(&Account::new().ed25519_key());
    assert_eq!(code.len(), 32);
    assert_eq!(parse_code(&pretty_code(&code).to_lowercase()), Some(code));
    assert_eq!(parse_code("abc"), None);
}

#[test]
fn servidor_nao_consegue_trocar_as_chaves() {
    let alice = Account::new();
    let intruder = Account::new();
    let sign = |a: &Account, key: String| {
        let sig = a.sign(format!("{IDENTITY_CONTEXT}\n{key}")).to_base64();
        SignedKey { key, sig }
    };
    let code = code_of(&alice.ed25519_key());
    let real = Bundle {
        signing_key: alice.ed25519_key().to_base64(),
        identity: sign(&alice, alice.curve25519_key().to_base64()),
        one_time: None,
    };
    assert!(real.identity_for(&code).is_ok());
    // Trocando tudo pelas chaves do intruso, o código não bate.
    let fake = Bundle {
        signing_key: intruder.ed25519_key().to_base64(),
        identity: sign(&intruder, intruder.curve25519_key().to_base64()),
        one_time: None,
    };
    assert!(fake.identity_for(&code).is_err());
    // Trocando só a chave de cifragem, a assinatura não bate.
    let mixed = Bundle { identity: sign(&intruder, intruder.curve25519_key().to_base64()), ..real };
    assert!(mixed.identity_for(&code).is_err());
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("callme-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("secure.json")
}

fn open(server: &str, file: &PathBuf) -> Client {
    Client::open(server, file.clone(), Arc::new(Mutex::new(true))).unwrap()
}

/// Precisa do servidor rodando: `cd server && npx wrangler dev`, depois
/// `CALL_ME_TEST_SERVER=http://127.0.0.1:8787 cargo test -- --ignored`.
#[test]
#[ignore]
fn conversa_de_ponta_a_ponta() {
    let server = std::env::var("CALL_ME_TEST_SERVER").expect("CALL_ME_TEST_SERVER");
    let (fa, fb) = (temp("a"), temp("b"));
    let mut a = open(&server, &fa);
    let mut b = open(&server, &fb);
    a.sync().unwrap();
    b.sync().unwrap();

    // Várias mensagens antes de qualquer resposta.
    a.queue("1", &b.code(), "Ana", "segredo número um", 100).unwrap();
    a.queue("2", &b.code(), "Ana", "segredo número dois", 101).unwrap();
    a.sync().unwrap();
    assert_eq!(a.pending_delivered(), ["1", "2"]);
    // O que ficou em disco na fila não é o que viaja: confira que nada sobrou.
    a.confirm(&[], &["1".into(), "2".into()]).unwrap();

    b.sync().unwrap();
    let got = b.pending_inbox();
    assert_eq!(got.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["segredo número um", "segredo número dois"]);
    assert!(got.iter().all(|m| m.from == a.code() && m.name == "Ana"));
    b.confirm(&["1".into(), "2".into()], &[]).unwrap();

    // Resposta, depois de reabrir os dois apps.
    drop((a, b));
    let mut a = open(&server, &fa);
    let mut b = open(&server, &fb);
    b.queue("3", &a.code(), "Bia", "resposta", 102).unwrap();
    b.sync().unwrap();
    a.sync().unwrap();
    assert_eq!(a.pending_inbox()[0].text, "resposta");
    a.confirm(&["3".into()], &[]).unwrap();

    // Os dois começam ao mesmo tempo com uma terceira pessoa.
    let fc = temp("c");
    let mut c = open(&server, &fc);
    c.sync().unwrap();
    a.queue("4", &c.code(), "Ana", "oi c", 103).unwrap();
    c.queue("5", &a.code(), "Caio", "oi a", 103).unwrap();
    // Envia sem receber antes, forçando duas sessões.
    a.sync().unwrap();
    c.sync().unwrap();
    a.sync().unwrap();
    a.queue("6", &c.code(), "Ana", "ainda funciona", 104).unwrap();
    a.sync().unwrap();
    c.sync().unwrap();
    assert!(a.pending_inbox().iter().any(|m| m.text == "oi a"));
    assert!(c.pending_inbox().iter().any(|m| m.text == "ainda funciona"));

    // Código que não existe.
    let ghost = code_of(&Account::new().ed25519_key());
    a.queue("7", &ghost, "Ana", "?", 105).unwrap();
    assert!(a.sync().unwrap_err().contains("não encontrado"));

    for client in [a, b, c] {
        client.delete_account();
    }
}
