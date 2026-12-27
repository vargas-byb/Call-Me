//! Teste de ponta a ponta contra o servidor local (`o servidor local, ver supabase/local.mjs).

use super::*;

fn wait<T>(net: &Net, mut pick: impl FnMut(Event) -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let e = net.events.recv_timeout(end.saturating_duration_since(Instant::now())).expect("sem resposta");
        if let Some(v) = pick(e) {
            return v;
        }
    }
}

fn account(server: &str, name: &str, dir: &Path) -> Net {
    let dir = dir.join(name);
    fs::create_dir_all(&dir).unwrap();
    let net = Net::start_at(server.to_string(), &dir, Session::default(), || {}).unwrap();
    let (username, password) = (name.to_string(), "senha-de-teste".to_string());
    net.send(Command::Auth { register: true, username, password, name: name.into(), invite: String::new() });
    wait(&net, |e| match e {
        Event::LoggedIn { .. } => Some(()),
        Event::AuthError(e) => panic!("{e}"),
        _ => None,
    });
    wait(&net, |e| matches!(e, Event::Status(None)).then_some(()));
    net
}

#[test]
#[ignore = "precisa de CALL_ME_TEST_SERVER"]
fn conta_mensagens_midias_e_anotacoes() {
    let server = std::env::var("CALL_ME_TEST_SERVER").unwrap();
    let dir = std::env::temp_dir().join(format!("callme-{}", crate::data::now_nanos()));
    fs::create_dir_all(&dir).unwrap();
    let n = crate::data::now_nanos() % 1_000_000;
    let (ana, bia) = (format!("ana{n}"), format!("bia{n}"));
    let a = account(&server, &ana, &dir);
    let b = account(&server, &bia, &dir);
    let got = |net: &Net, text: &str| {
        wait(net, |e| match e {
            Event::Sync(s) => s.messages.iter().find(|m| m.text == text).map(|m| m.id),
            _ => None,
        })
    };

    a.send(Command::Send { local: "1".into(), to: bia.clone(), text: "oi".into() });
    let id = got(&b, "oi");
    a.send(Command::Edit { id, to: bia.clone(), text: "olá".into() });
    wait(&b, |e| match e {
        Event::Sync(s) => s.changes.iter().any(|c| c.id == id && c.text == "olá" && c.edited == 1).then_some(()),
        _ => None,
    });
    a.send(Command::Delete(id, String::new()));
    wait(&b, |e| match e {
        Event::Sync(s) => s.changes.iter().any(|c| c.id == id && c.deleted == 1).then_some(()),
        _ => None,
    });

    let gif = dir.join("x.gif");
    fs::write(&gif, b"GIF89a-teste").unwrap();
    let file = Some(gif.to_string_lossy().into_owned());
    a.send(Command::Publish { title: format!("t{n}"), caption: String::new(), file });
    wait(&a, |e| match e {
        Event::Published(r) => Some(r.unwrap()),
        _ => None,
    });
    b.send(Command::Feed);
    let post = wait(&b, |e| match e {
        Event::Feed(p) => p.into_iter().find(|p| p.title == format!("t{n}")),
        _ => None,
    });
    let path = dir.join("baixado");
    b.send(Command::Fetch { media: post.media.clone().unwrap(), path: path.clone(), key: String::new() });
    wait(&b, |e| matches!(e, Event::Fetched(_)).then_some(()));
    assert_eq!(fs::read(path).unwrap(), b"GIF89a-teste");
    b.send(Command::Like { id: post.id, liked: true });
    b.send(Command::AddComment { post: post.id, text: "boa".into() });
    wait(&b, |e| match e {
        Event::Comments(_, c) => c.iter().any(|c| c.text == "boa").then_some(()),
        _ => None,
    });

    a.send(Command::NewNote);
    let note = wait(&a, |e| match e {
        Event::NoteCreated(n) => Some(n),
        _ => None,
    });
    a.send(Command::SaveNote { id: note.id, title: "lista".into(), body: "pão".into(), version: note.version });
    wait(&a, |e| matches!(e, Event::NoteSaved(_)).then_some(()));
    b.send(Command::SaveNote { id: note.id, title: "x".into(), body: "x".into(), version: note.version });
    wait(&b, |e| matches!(e, Event::NoteError(_)).then_some(()));
    let _ = fs::remove_dir_all(dir);
}

#[test]
#[ignore = "precisa de CALL_ME_TEST_SERVER"]
fn grupos() {
    let server = std::env::var("CALL_ME_TEST_SERVER").unwrap();
    let dir = std::env::temp_dir().join(format!("callme-g{}", crate::data::now_nanos()));
    fs::create_dir_all(&dir).unwrap();
    let n = crate::data::now_nanos() % 1_000_000;
    let (ana, bia) = (format!("gana{n}"), format!("gbia{n}"));
    let a = account(&server, &ana, &dir);
    let b = account(&server, &bia, &dir);
    let body = Some(json!({ "name": "Turma", "members": [bia] }));
    a.send(Command::Group { method: "POST", path: "/groups".into(), body, photo: None });
    let group = wait(&a, |e| match e {
        Event::Group(g) => Some(g.unwrap().unwrap()),
        _ => None,
    });
    assert!(group.admin && group.members.len() == 2);
    a.send(Command::Send { local: "1".into(), to: format!("#{}", group.id), text: "oi turma".into() });
    wait(&b, |e| match e {
        Event::Sync(s) => s.messages.iter().any(|m| m.text == "oi turma" && m.group == Some(group.id)).then_some(()),
        _ => None,
    });
}
