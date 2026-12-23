//! Mensagens entre aparelhos, em segundo plano para não travar a tela.

mod client;
mod wire;

#[cfg(test)]
mod tests;

use std::{
    path::Path,
    sync::{
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

use eframe::egui;

pub use client::Incoming;
use client::Client;

/// Endereço do servidor: definido na compilação, ou pela variável de ambiente
/// (útil para desenvolver no computador).
fn server_url() -> Option<String> {
    std::env::var("CALL_ME_SERVER")
        .ok()
        .or_else(|| option_env!("CALL_ME_SERVER").map(str::to_string))
        .filter(|s| !s.trim().is_empty())
}

pub enum Command {
    Send { id: String, to: String, name: String, text: String, ts: i64 },
    /// A tela já gravou o que recebeu.
    Confirm { incoming: Vec<String>, delivered: Vec<String> },
    /// A janela ganhou ou perdeu o foco.
    Active(bool),
    Wipe,
    Name(String),
    Find(String),
}

pub enum Event {
    Ready { code: String },
    Received(Vec<Incoming>),
    Delivered(Vec<String>),
    /// `None` quando está tudo certo.
    Status(Option<String>),
    Found(Result<Option<String>, String>),
}

pub struct Net {
    tx: Sender<Command>,
    pub events: Receiver<Event>,
    alive: Arc<Mutex<bool>>,
}

impl Net {
    pub fn start(data_dir: &Path, ctx: egui::Context) -> Option<Net> {
        let server = server_url()?;
        let file = data_dir.join("secure.json");
        let alive = Arc::new(Mutex::new(true));
        let (tx, commands) = channel();
        let (events_tx, events) = channel();
        let flag = alive.clone();
        thread::Builder::new()
            .name("call-me-net".into())
            .spawn(move || {
                let emit = |e: Event| {
                    let _ = events_tx.send(e);
                    ctx.request_repaint();
                };
                match Client::open(&server, file, flag) {
                    Ok(client) => run(client, commands, emit),
                    Err(e) => emit(Event::Status(Some(e))),
                }
            })
            .ok()?;
        Some(Net { tx, events, alive })
    }

    pub fn send(&self, command: Command) {
        let _ = self.tx.send(command);
    }

    /// Impede qualquer gravação futura e pede a exclusão no servidor.
    pub fn wipe(self) {
        if let Ok(mut alive) = self.alive.lock() {
            *alive = false;
        }
        self.send(Command::Wipe);
    }
}

fn run(mut client: Client, commands: Receiver<Command>, emit: impl Fn(Event)) {
    emit(Event::Ready { code: client.code() });
    let mut active = true;
    let mut next = Instant::now();
    let mut name: Option<String> = None;
    let mut name_error: Option<String> = None;
    loop {
        match commands.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(Command::Send { id, to, name, text, ts }) => {
                if let Err(e) = client.queue(&id, &to, &name, &text, ts) {
                    emit(Event::Status(Some(e)));
                }
                next = Instant::now();
            }
            Ok(Command::Confirm { incoming, delivered }) => {
                if let Err(e) = client.confirm(&incoming, &delivered) {
                    log::error!("{e}");
                }
            }
            Ok(Command::Active(a)) => {
                if a && !active {
                    next = Instant::now();
                }
                active = a;
            }
            Ok(Command::Name(n)) => {
                name = Some(n);
                next = Instant::now();
            }
            Ok(Command::Find(n)) => emit(Event::Found(client.find(&n))),
            Ok(Command::Wipe) => {
                client.delete_account();
                return;
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                let result = client.sync();
                let failed = result.is_err();
                if let Some(n) = &name {
                    if let Ok(free) = client.claim(n) {
                        name_error = (!free).then(|| "Esse nome já está em uso. Troque na aba Você.".into());
                        name = None;
                    }
                }
                emit(Event::Status(result.err().or_else(|| name_error.clone())));
                let incoming = client.pending_inbox();
                if !incoming.is_empty() {
                    emit(Event::Received(incoming));
                }
                let delivered = client.pending_delivered();
                if !delivered.is_empty() {
                    emit(Event::Delivered(delivered));
                }
                let wait = if !active { 60 } else if failed { 10 } else { 3 };
                next = Instant::now() + Duration::from_secs(wait);
            }
        }
    }
}
