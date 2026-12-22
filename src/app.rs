//! Estado global do app, respostas do servidor, navegação e barra inferior.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::mpsc::{channel, Receiver, Sender},
    time::{Duration, Instant},
};

use eframe::egui::{
    self, epaint::ClippedShape, vec2, Color32, Frame, Margin, Panel, Sense, Ui,
};

use crate::{
    anim,
    data::{self, Message, Note, Session, Store},
    net::{self, Api, Event, Job, NetError, Reply},
    platform::{self, Picked},
    theme::{self, Icon},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Chats,
    Media,
    Notes,
    Calls,
    Me,
}

/// Para quem é a foto/vídeo que acabou de ser escolhido.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PickFor {
    PostMedia,
    Avatar,
}

#[derive(Default)]
pub struct AuthUi {
    pub server: String,
    pub username: String,
    pub password: String,
    pub name: String,
    pub register: bool,
    pub invite: String,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct ChatUi {
    /// Nome de usuário da pessoa com quem a conversa está aberta.
    pub open: Option<String>,
    pub draft: String,
    pub new_dialog: bool,
    pub new_name: String,
    pub error: Option<String>,
    pub dialog_since: f64,
    /// Conversa e instante da última mensagem enviada (para animar o balão).
    pub sent: Option<(String, f64)>,
}

#[derive(Default)]
pub struct MediaUi {
    pub composing: bool,
    pub title: String,
    pub caption: String,
    /// Arquivo local escolhido e se é vídeo.
    pub attached: Option<(String, bool)>,
    pub status: Option<String>,
    /// Publicação e instante da última curtida.
    pub liked_at: Option<(i64, f64)>,
}

#[derive(Default)]
pub struct NotesUi {
    /// Cópia da anotação aberta, com o que a pessoa está digitando.
    pub draft: Option<Note>,
    pub changed: bool,
    pub closing: bool,
    pub editor_input: String,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct MeUi {
    pub editing: bool,
    pub name: String,
    pub bio: String,
    /// Foto nova, ainda não enviada.
    pub new_photo: Option<String>,
    pub status: Option<String>,
    pub confirm_logout: bool,
    pub confirm_delete: bool,
    pub password: String,
    pub dialog_since: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Screen {
    /// 0 = entrada, 1 = aba, 2 = tela de detalhe.
    level: u8,
    tab: Tab,
}

struct Transition {
    push: bool,
    start: f64,
    old: Vec<ClippedShape>,
}

pub struct CallMeApp {
    pub store: Store,
    pub data_dir: PathBuf,
    pub dirty: bool,
    pub tab: Tab,
    pub auth: AuthUi,
    pub chat: ChatUi,
    pub media: MediaUi,
    pub notes: NotesUi,
    pub me: MeUi,
    pub pick_for: Option<PickFor>,
    /// Pedidos em andamento, para não repetir.
    pub busy: HashSet<u8>,
    /// Vídeo que deve abrir assim que terminar de baixar.
    pub open_when_ready: Option<String>,
    media_loading: HashSet<String>,
    media_failed: HashMap<String, Instant>,
    last_poll: HashMap<u8, Instant>,
    ctx: egui::Context,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    /// Muda quando a conta sai, para ignorar respostas antigas.
    epoch: u32,
    applied_scale: f32,
    /// Instante em que a tela atual apareceu (entradas em cascata).
    pub entered: f64,
    transition: Option<Transition>,
    tab_fade: Option<f64>,
    nav_from: f32,
    nav_to: f32,
    nav_since: f64,
    welcome: Option<f64>,
    back_requested: bool,
}

impl CallMeApp {
    pub fn new(data_dir: PathBuf, ctx: egui::Context) -> Self {
        let mut store = Store::load(&data_dir);
        if store.server.is_empty() {
            store.server = option_env!("CALLME_SERVER").unwrap_or("").to_string();
        }
        let (tx, rx) = channel();
        Self {
            auth: AuthUi { server: store.server.clone(), register: true, ..Default::default() },
            store,
            data_dir,
            dirty: false,
            tab: Tab::Chats,
            chat: ChatUi::default(),
            media: MediaUi::default(),
            notes: NotesUi::default(),
            me: MeUi::default(),
            pick_for: None,
            busy: HashSet::new(),
            open_when_ready: None,
            media_loading: HashSet::new(),
            media_failed: HashMap::new(),
            last_poll: HashMap::new(),
            ctx,
            tx,
            rx,
            epoch: 0,
            applied_scale: 1.0,
            entered: 0.0,
            transition: None,
            tab_fade: None,
            nav_from: 0.0,
            nav_to: 0.0,
            nav_since: -10.0,
            welcome: None,
            back_requested: false,
        }
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn is_busy(&self, job: Job) -> bool {
        self.busy.contains(&(job as u8))
    }

    fn api(&self) -> Api {
        let token = self.store.session.as_ref().map(|s| s.token.as_str()).unwrap_or("");
        Api::new(&self.store.server, token)
    }

    /// Faz um pedido ao servidor, a menos que um do mesmo tipo já esteja em andamento.
    pub fn request(
        &mut self,
        job: Job,
        work: impl FnOnce(&Api) -> Result<Reply, NetError> + Send + 'static,
    ) -> bool {
        if !self.busy.insert(job as u8) {
            return false;
        }
        self.api().spawn(&self.tx, &self.ctx, self.epoch, job, None, work);
        true
    }

    pub fn media_path(&self, id: &str, video: bool) -> PathBuf {
        let ext = if video { "mp4" } else { "jpg" };
        self.data_dir.join("media").join("cache").join(format!("{id}.{ext}"))
    }

    /// Caminho local de uma mídia do servidor; começa a baixar se ainda não houver.
    pub fn media_file(&mut self, id: &str, video: bool) -> Option<String> {
        // O id vai para um caminho de arquivo: só aceita hexadecimal.
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let path = self.media_path(id, video);
        if path.exists() {
            return Some(path.to_string_lossy().into_owned());
        }
        let recently_failed = self
            .media_failed
            .get(id)
            .is_some_and(|t| t.elapsed() < Duration::from_secs(30));
        if !recently_failed && self.media_loading.len() < 4 && self.media_loading.insert(id.into()) {
            let key = id.to_string();
            self.api().spawn(&self.tx, &self.ctx, self.epoch, Job::Media, Some(key.clone()), move |api| {
                api.download(&key, &path).map(|_| Reply::Media(key.clone()))
            });
        }
        None
    }

    pub fn is_downloading(&self, id: &str) -> bool {
        self.media_loading.contains(id)
    }

    pub fn sync(&mut self) {
        let after = self.store.last_message;
        self.request(Job::Sync, move |api| api.get(&format!("/sync?after={after}")).map(Reply::Synced));
    }

    pub fn refresh_posts(&mut self) {
        self.request(Job::Feed, |api| api.get("/posts").map(Reply::Posts));
    }

    pub fn refresh_notes(&mut self) {
        self.request(Job::Notes, |api| api.get("/notes").map(Reply::Notes));
    }

    /// Busca novidades de tempos em tempos, conforme a tela aberta.
    fn poll(&mut self) {
        if self.store.session.is_none() {
            return;
        }
        let chat_every = if self.chat.open.is_some() { 3 } else { 15 };
        self.every(Job::Sync, chat_every, Self::sync);
        match self.tab {
            Tab::Media => self.every(Job::Feed, 20, Self::refresh_posts),
            Tab::Notes if self.notes.draft.is_none() => self.every(Job::Notes, 15, Self::refresh_notes),
            _ => {}
        }
        self.ctx.request_repaint_after(Duration::from_secs(chat_every));
    }

    fn every(&mut self, job: Job, seconds: u64, run: fn(&mut Self)) {
        let due = self
            .last_poll
            .get(&(job as u8))
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(seconds));
        if due {
            self.last_poll.insert(job as u8, Instant::now());
            run(self);
        }
    }

    fn receive(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            if event.epoch != self.epoch {
                continue;
            }
            if let Some(id) = &event.media {
                self.media_loading.remove(id);
                if event.result.is_err() {
                    self.media_failed.insert(id.clone(), Instant::now());
                }
            } else {
                self.busy.remove(&(event.job as u8));
            }
            match event.result {
                Ok(reply) => self.apply(reply),
                Err(e) => self.failed(event.job, e),
            }
        }
    }

    fn failed(&mut self, job: Job, e: NetError) {
        // 401 fora do login e da confirmação de senha significa sessão encerrada.
        if e.status == 401 && !matches!(job, Job::Auth | Job::Account) {
            self.sign_out();
            self.auth.error = Some(e.message);
            return;
        }
        let msg = Some(e.message);
        match job {
            Job::Auth => self.auth.error = msg,
            Job::Send | Job::Contact | Job::Sync => self.chat.error = msg,
            Job::Feed | Job::Publish | Job::Media => self.media.status = msg,
            Job::Notes | Job::NoteWrite => {
                self.notes.error = msg;
                self.notes.closing = false;
            }
            Job::Profile | Job::Account => self.me.status = msg,
        }
    }

    fn apply(&mut self, reply: Reply) {
        match reply {
            Reply::Auth(auth) => {
                self.store.session = Some(Session { token: auth.token, me: auth.me });
                self.auth.password.clear();
                self.auth.error = None;
                self.tab = Tab::Chats;
                self.last_poll.clear();
            }
            Reply::Synced(data) => {
                self.chat.error = None;
                let me = data.me.username.clone();
                if let Some(s) = &mut self.store.session {
                    s.me = data.me;
                }
                for peer in &data.users {
                    if let Some(c) = self.store.chats.iter_mut().find(|c| c.peer.username == peer.username) {
                        c.peer = peer.clone();
                    }
                }
                for m in data.messages {
                    let from_me = m.from == me;
                    let other = if from_me { &m.to } else { &m.from };
                    let Some(peer) = data.users.iter().find(|u| &u.username == other) else {
                        continue;
                    };
                    let i = self.store.chat_with(peer);
                    let list = &mut self.store.chats[i].messages;
                    if !list.iter().any(|x| x.id == m.id) {
                        list.push(Message { id: m.id, from_me, text: m.text, ts: m.ts });
                    }
                    self.store.last_message = self.store.last_message.max(m.id);
                }
                if data.more {
                    self.sync();
                }
            }
            Reply::Sent => {
                if let Some(peer) = &self.chat.open {
                    self.chat.sent = Some((peer.clone(), anim::now(&self.ctx)));
                }
                self.chat.draft.clear();
                self.chat.error = None;
                self.sync();
            }
            Reply::Contact(user) => {
                if user.username == self.store.me().username {
                    self.chat.error = Some("Esse é você.".into());
                } else {
                    self.store.chat_with(&user);
                    self.chat.open = Some(user.username);
                    self.chat.new_dialog = false;
                    self.chat.draft.clear();
                    self.chat.error = None;
                }
            }
            Reply::Posts(posts) => {
                self.store.posts = posts;
                self.media.status = None;
            }
            Reply::Published => {
                if let Some((path, _)) = self.media.attached.take() {
                    data::remove_media_file(&path);
                }
                self.media.composing = false;
                self.media.status = None;
                self.refresh_posts();
            }
            Reply::Changed => self.refresh_posts(),
            Reply::Notes(notes) => {
                self.store.notes = notes;
                self.notes.error = None;
            }
            Reply::NoteCreated(note) => {
                self.store.notes.insert(0, note.clone());
                self.notes.draft = Some(note);
                self.notes.changed = false;
                self.notes.closing = false;
                self.notes.editor_input.clear();
            }
            Reply::NoteSaved(note) => {
                if let Some(n) = self.store.notes.iter_mut().find(|n| n.id == note.id) {
                    *n = note.clone();
                }
                self.notes.error = None;
                if let Some(draft) = &mut self.notes.draft {
                    if draft.id == note.id {
                        // Mantém o texto se a pessoa continuou digitando.
                        draft.version = note.version;
                        draft.editors = note.editors.clone();
                        self.notes.changed = draft.title.trim() != note.title || draft.body != note.body;
                    }
                }
                if self.notes.closing && !self.notes.changed {
                    self.notes.draft = None;
                }
                self.notes.closing = false;
            }
            Reply::NoteDeleted(id) => {
                self.store.notes.retain(|n| n.id != id);
                self.notes.draft = None;
                self.notes.error = None;
            }
            Reply::Profile(user) => {
                if let Some(p) = self.me.new_photo.take() {
                    data::remove_media_file(&p);
                }
                if let Some(s) = &mut self.store.session {
                    s.me = user;
                }
                self.me.editing = false;
                self.me.status = None;
            }
            Reply::Media(id) => {
                if self.open_when_ready.as_deref() == Some(id.as_str()) {
                    self.open_when_ready = None;
                    let path = self.media_path(&id, true);
                    if let Err(e) = platform::open_media(&path.to_string_lossy(), true) {
                        self.media.status = Some(e);
                    }
                }
            }
            Reply::AccountGone => self.sign_out(),
        }
        self.mark_dirty();
    }

    /// Sai da conta e apaga o que estava guardado no aparelho.
    pub fn sign_out(&mut self) {
        let _ = std::fs::remove_dir_all(self.data_dir.join("media"));
        let (server, text_scale) = (self.store.server.clone(), self.store.text_scale);
        self.store = Store { server: server.clone(), text_scale, ..Default::default() };
        self.auth = AuthUi { server, ..Default::default() };
        self.chat = ChatUi::default();
        self.media = MediaUi::default();
        self.notes = NotesUi::default();
        self.me = MeUi::default();
        self.busy.clear();
        self.media_loading.clear();
        self.media_failed.clear();
        self.open_when_ready = None;
        self.epoch += 1;
        self.tab = Tab::Chats;
        self.save_now();
    }

    pub fn logout(&mut self) {
        // Avisa o servidor sem esperar a resposta: sair funciona mesmo sem internet.
        self.api().spawn(&self.tx, &self.ctx, self.epoch, Job::Account, None, |api| {
            api.post::<serde_json::Value>("/logout", serde_json::json!({})).map(|_| Reply::Changed)
        });
        self.sign_out();
    }

    pub fn login(&mut self) {
        match net::normalize_server(&self.auth.server) {
            Ok(server) => {
                self.store.server = server;
                self.auth.error = None;
                let (register, user, pass, name) = (
                    self.auth.register,
                    self.auth.username.trim().to_string(),
                    self.auth.password.clone(),
                    self.auth.name.trim().to_string(),
                );
                let invite = self.auth.invite.trim().to_string();
                self.request(Job::Auth, move |api| net::login(api, register, &user, &pass, &name, &invite));
            }
            Err(e) => self.auth.error = Some(e),
        }
    }

    pub fn save_now(&mut self) {
        self.store.save(&self.data_dir);
        self.dirty = false;
    }

    fn on_picked(&mut self, p: Picked) {
        let target = self.pick_for.take();
        if p.path.is_empty() {
            let msg = Some("Não foi possível importar o arquivo. Tente outro.".to_string());
            match target {
                Some(PickFor::Avatar) => self.me.status = msg,
                _ => self.media.status = msg,
            }
            return;
        }
        match target {
            Some(PickFor::PostMedia) if self.media.composing => {
                if let Some((old, _)) = self.media.attached.replace((p.path, p.is_video)) {
                    data::remove_media_file(&old);
                }
                self.media.status = None;
            }
            Some(PickFor::Avatar) if self.me.editing => {
                if let Some(old) = self.me.new_photo.replace(p.path) {
                    data::remove_media_file(&old);
                }
                self.me.status = None;
            }
            // A tela que pediu o arquivo já foi fechada.
            _ => data::remove_media_file(&p.path),
        }
    }

    pub fn close_profile_editor(&mut self) {
        // Descarta foto nova que não foi salva.
        if let Some(p) = self.me.new_photo.take() {
            data::remove_media_file(&p);
        }
        self.me.editing = false;
    }

    pub fn close_compose(&mut self) {
        if self.media.composing && !self.is_busy(Job::Publish) {
            if let Some((old, _)) = self.media.attached.take() {
                data::remove_media_file(&old);
            }
            self.media.composing = false;
        }
    }

    fn in_detail_view(&self) -> bool {
        match self.tab {
            Tab::Chats => self.chat.open.is_some(),
            Tab::Media => self.media.composing,
            Tab::Notes => self.notes.draft.is_some(),
            Tab::Me => self.me.editing,
            Tab::Calls => false,
        }
    }

    fn ui_nav(&mut self, ui: &mut Ui) {
        Panel::bottom("nav")
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(4, 6)))
            .show(ui, |ui| {
                let top = ui.max_rect().top() - 6.0;
                ui.painter().hline(
                    ui.max_rect().x_range().expand(4.0),
                    top,
                    egui::Stroke::new(1.0, theme::BORDER.gamma_multiply(0.6)),
                );
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let tabs = [
                    (Tab::Chats, Icon::Chat, "Conversas"),
                    (Tab::Media, Icon::Gallery, "Mídias"),
                    (Tab::Notes, Icon::Note, "Anotações"),
                    (Tab::Calls, Icon::Phone, "Ligações"),
                    (Tab::Me, Icon::Person, "Você"),
                ];
                let current = tabs.iter().position(|t| t.0 == self.tab).unwrap_or(0) as f32;
                let t = anim::progress(ui.ctx(), self.nav_since, 0.5);
                let mut pos = self.nav_from + (self.nav_to - self.nav_from) * anim::spring(t);
                if current != self.nav_to {
                    self.nav_from = pos;
                    self.nav_to = current;
                    self.nav_since = anim::now(ui.ctx());
                    ui.ctx().request_repaint();
                }
                if t >= 1.0 {
                    pos = self.nav_to;
                }

                let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
                let w = bar.width() / tabs.len() as f32;
                // Pílula que desliza e estica de uma aba para a outra.
                let stretch = if t < 1.0 {
                    (self.nav_to - self.nav_from).abs() * 14.0 * (t * std::f32::consts::PI).sin()
                } else {
                    0.0
                };
                let pill = egui::Rect::from_center_size(
                    egui::pos2(bar.left() + w * (pos + 0.5), bar.top() + 19.0),
                    vec2((w - 8.0).min(58.0) + stretch, 32.0),
                );
                ui.painter().rect_filled(pill, egui::CornerRadius::same(16), Color32::WHITE);

                for (i, (tab, icon, label)) in tabs.into_iter().enumerate() {
                    let rect = egui::Rect::from_min_size(
                        bar.min + vec2(w * i as f32, 0.0),
                        vec2(w, 58.0),
                    );
                    let resp = ui.interact(rect, egui::Id::NULL.with(("nav_tab", i)), Sense::click());
                    let active = self.tab == tab;
                    let under_pill = (pos - i as f32).abs() < 0.5;
                    let color = if under_pill { Color32::BLACK } else { theme::MUTED };
                    let bounce = if active && t < 1.0 {
                        1.0 + 0.3 * (t * std::f32::consts::PI).sin()
                    } else {
                        1.0
                    };
                    let k = anim::press(ui.ctx(), resp.id, resp.is_pointer_button_down_on());
                    theme::paint_icon(
                        ui,
                        icon,
                        rect.center_top() + vec2(0.0, 19.0),
                        22.0 * bounce * k * k,
                        color,
                    );
                    theme::paint_text_fit(
                        ui,
                        rect.center_top() + vec2(0.0, 45.0),
                        label,
                        12.0,
                        if active { Color32::WHITE } else { theme::MUTED },
                        w - 2.0,
                    );
                    if resp.clicked() {
                        self.tab = tab;
                        self.last_poll.clear();
                    }
                }
            });
    }

    fn screen(&self) -> Screen {
        let level = if self.store.session.is_none() {
            0
        } else if self.in_detail_view() {
            2
        } else {
            1
        };
        Screen { level, tab: self.tab }
    }

    fn ui_home(&mut self, ui: &mut Ui) {
        if !self.in_detail_view() {
            self.ui_nav(ui);
        }
        // Ao trocar de aba, só o conteúdo aparece em zoom; a barra fica parada.
        let fade = self.tab_fade.map(|s| anim::ease(anim::progress(ui.ctx(), s, 0.32)));
        let center = ui.available_rect_before_wrap().center();
        let start = anim::mark(ui);
        if let Some(e) = fade {
            ui.set_opacity(e);
        }
        match self.tab {
            Tab::Chats => self.ui_chats(ui),
            Tab::Media => self.ui_media(ui),
            Tab::Notes => self.ui_notes(ui),
            Tab::Calls => self.ui_calls(ui),
            Tab::Me => self.ui_me(ui),
        }
        ui.set_opacity(1.0);
        if let Some(e) = fade {
            if e < 1.0 {
                let end = anim::mark(ui);
                anim::transform(ui, start, end, anim::scale_about(center, 0.96 + 0.04 * e));
            } else {
                self.tab_fade = None;
            }
        }
    }

    /// Desenha a tela atual e, se preciso, a transição entre ela e a anterior.
    fn ui_screens(&mut self, ui: &mut Ui) {
        let area = ui.max_rect();
        let width = area.width();
        let running = self.transition.take().and_then(|t| {
            let p = anim::progress(ui.ctx(), t.start, anim::TRANSITION);
            (p < 1.0).then(|| (anim::ease(p), t))
        });

        // Entrando: a tela antiga vai para a esquerda, por baixo da nova.
        if let Some((e, t)) = running.as_ref().filter(|(_, t)| t.push) {
            anim::paint_snapshot(ui, &t.old, -0.3 * width * e);
            anim::dim(ui, area, -0.3 * width * e, *e);
        }

        let before = self.screen();
        let start = anim::mark(ui);
        ui.painter().rect_filled(area, 0.0, theme::BG);
        if self.store.session.is_none() {
            self.ui_login(ui);
        } else {
            self.ui_home(ui);
        }
        let end = anim::mark(ui);

        if let Some((e, t)) = &running {
            if t.push {
                anim::transform(ui, start, end, anim::slide(width * (1.0 - e), 0.0));
            } else {
                // Voltando: a tela antiga sai pela direita, por cima da nova.
                let x = -0.3 * width * (1.0 - e);
                anim::transform(ui, start, end, anim::slide(x, 0.0));
                anim::dim(ui, area, x, 1.0 - e);
                anim::paint_snapshot(ui, &t.old, width * e);
            }
        }
        self.transition = running.map(|(_, t)| t);

        if std::mem::take(&mut self.back_requested) {
            self.go_back();
        }

        let after = self.screen();
        if after != before {
            let time = anim::now(ui.ctx());
            self.entered = time;
            if before.level == 0 {
                self.welcome = Some(time);
            } else if before.level != after.level {
                // A tela desenhada neste quadro é a que está saindo.
                self.transition = Some(Transition {
                    push: after.level > before.level,
                    start: time,
                    old: anim::snapshot(ui, start, end),
                });
            } else {
                self.tab_fade = Some(time);
            }
            ui.ctx().request_repaint();
        }
    }

    /// Indica se uma transição de tela está em andamento.
    pub fn in_transition(&self) -> bool {
        self.transition.is_some()
    }

    /// Saudação em tela cheia, no estilo da configuração inicial do iPhone.
    fn ui_welcome(&mut self, ui: &mut Ui) {
        const TOTAL: f32 = 2.6;
        let Some(start) = self.welcome else { return };
        let ctx = ui.ctx().clone();
        let t = anim::progress(&ctx, start, TOTAL) * TOTAL;
        if t >= TOTAL {
            self.welcome = None;
            self.entered = anim::now(&ctx);
            return;
        }
        let out = ((t - (TOTAL - 0.5)) / 0.5).clamp(0.0, 1.0);
        let name = self.store.me().name;
        let mut skip = false;
        egui::Area::new(egui::Id::NULL.with("welcome"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::Pos2::ZERO)
            .show(&ctx, |ui| {
                let screen = ctx.content_rect();
                let resp = ui.allocate_rect(screen, Sense::click());
                skip = resp.clicked() && out == 0.0;
                ui.set_opacity(1.0 - out);
                ui.painter().rect_filled(screen, 0.0, theme::BG);
                let words = [("Olá,", 56.0, theme::TEXT, 0.15), (name.as_str(), 40.0, theme::MUTED, 0.6)];
                for (i, (word, size, color, delay)) in words.into_iter().enumerate() {
                    let e = anim::ease(((t - delay) / 0.8).clamp(0.0, 1.0));
                    let pos = screen.center() + vec2(0.0, -30.0 + 66.0 * i as f32 + (1.0 - e) * 30.0 - out * 40.0);
                    theme::paint_text_fit(ui, pos, word, size * (0.9 + 0.1 * e), color.gamma_multiply(e), screen.width() - 40.0);
                }
            });
        if skip {
            self.welcome = Some(anim::now(&ctx) - (TOTAL - 0.5) as f64);
        }
    }

    /// Cabeçalho padrão das abas.
    pub fn header(&self, ui: &mut Ui, title: &str) {
        Panel::top("header")
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(18, 14)))
            .show(ui, |ui| {
                anim::reveal(ui, self.entered, 0, |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(title).size(28.0).strong().color(theme::TEXT))
                            .truncate(),
                    );
                });
                let r = ui.max_rect();
                ui.painter().hline(
                    r.x_range().expand(18.0),
                    r.bottom() + 14.0,
                    egui::Stroke::new(1.0, theme::DIVIDER),
                );
            });
    }

    /// Botão voltar: fecha diálogo ou tela de detalhe; na raiz, sai para o celular.
    pub fn go_back(&mut self) {
        if self.chat.new_dialog {
            self.chat.new_dialog = false;
            return;
        }
        if self.me.confirm_logout || self.me.confirm_delete {
            self.me.confirm_logout = false;
            self.me.confirm_delete = false;
            return;
        }
        if self.in_detail_view() {
            match self.tab {
                Tab::Chats => self.chat.open = None,
                Tab::Notes => self.close_note(),
                Tab::Me => self.close_profile_editor(),
                Tab::Media => self.close_compose(),
                Tab::Calls => {}
            }
        } else if self.store.session.is_some() && self.tab != Tab::Chats {
            self.tab = Tab::Chats;
        } else {
            platform::minimize();
        }
    }
}

impl eframe::App for CallMeApp {
    /// Entrega ao egui o que foi digitado no teclado virtual do Android.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        for ev in platform::poll_ime() {
            match ev {
                platform::ImeEvent::Text(t) => raw_input.events.push(egui::Event::Text(t)),
                platform::ImeEvent::Backspace => push_key(raw_input, egui::Key::Backspace),
                platform::ImeEvent::Enter => push_key(raw_input, egui::Key::Enter),
            }
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(p) = platform::take_picked() {
            self.on_picked(p);
        }
        self.receive();
        self.poll();
        // Botão "voltar" do Android: fecha a tela de detalhe aberta.
        let back = ctx.input(|i| {
            i.key_pressed(egui::Key::BrowserBack) || i.key_pressed(egui::Key::Escape)
        });
        if back {
            // Tratado depois de desenhar, para a transição guardar a tela que sai.
            self.back_requested = true;
            ctx.request_repaint();
        }
        let scale = self.store.scale();
        if (scale - self.applied_scale).abs() > 0.001 {
            ctx.set_zoom_factor(scale);
            self.applied_scale = scale;
        }
        if self.dirty {
            self.save_now();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.ui_screens(ui);
        self.ui_welcome(ui);

        // Mostra/esconde o teclado do Android conforme há um campo de texto em foco.
        let ctx = ui.ctx().clone();
        let focus = ctx.memory(|m| m.focused());
        let wants = ctx.egui_wants_keyboard_input();
        let tapped = ctx.input(|i| i.pointer.primary_clicked());
        platform::sync_keyboard(wants, focus, tapped);
        if wants {
            // O texto do teclado virtual não acorda o app; é preciso consultar.
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        if self.dirty {
            ctx.request_repaint_after(Duration::from_millis(600));
        }
        // Mantém os "há 5 min" atualizados.
        ctx.request_repaint_after(Duration::from_secs(30));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.dirty {
            self.save_now();
        }
    }
}

fn push_key(raw_input: &mut egui::RawInput, key: egui::Key) {
    for pressed in [true, false] {
        raw_input.events.push(egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
    }
}
