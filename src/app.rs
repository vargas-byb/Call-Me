//! Estado global do app, navegação e barra inferior.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use eframe::egui::{
    self, epaint::ClippedShape, vec2, Color32, Frame, Margin, Panel, Sense, Ui,
};

use crate::{
    anim,
    data::{self, Chat, MediaKind, MediaRef, Message, Store},
    net::{self, Net},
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
pub struct ChatUi {
    pub open: Option<u64>,
    pub draft: String,
    pub new_dialog: bool,
    pub new_name: String,
    pub searching: bool,
    pub find_error: Option<String>,
    pub dialog_since: f64,
    /// Conversa e instante da última mensagem enviada (para animar o balão).
    pub sent: Option<(u64, f64)>,
    /// Gravação de áudio em andamento.
    pub rec: Option<Recording>,
    /// Caminho do áudio que está tocando.
    pub playing: Option<String>,
    /// Posição da mensagem com o menu aberto / em edição.
    pub menu: Option<usize>,
    pub editing: Option<usize>,
    pub emoji_open: bool,
    pub emoji_tab: usize,
    /// 0 = emojis, 1 = GIF, 2 = figurinhas.
    pub panel_kind: usize,
}

pub struct Recording {
    pub path: String,
    pub levels: Vec<u8>,
    pub paused: bool,
    pub secs: f64,
    pub last_tick: f64,
    pub last_sample: f64,
}

#[derive(Default)]
pub struct MediaUi {
    pub composing: bool,
    pub title: String,
    pub caption: String,
    pub attached: Option<MediaRef>,
    pub status: Option<String>,
    /// Publicação e instante da última curtida.
    pub liked_at: Option<(u64, f64)>,
}

#[derive(Default)]
pub struct NotesUi {
    pub open: Option<u64>,
    pub editor_input: String,
}

#[derive(Default)]
pub struct MeUi {
    pub editing: bool,
    pub name: String,
    pub bio: String,
    pub photo: Option<String>,
    pub status: Option<String>,
    pub confirm_reset: bool,
    pub dialog_since: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Screen {
    /// 0 = nome, 1 = aba, 2 = tela de detalhe.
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
    last_change: Instant,
    last_expire: Instant,
    pub name_input: String,
    pub name_error: bool,
    pub name_focused: bool,
    pub tab: Tab,
    pub chat: ChatUi,
    pub media: MediaUi,
    pub notes: NotesUi,
    pub me: MeUi,
    pub pick_for: Option<PickFor>,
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
    pub net: Option<Net>,
    pub my_code: Option<String>,
    sent_name: String,
    pub net_status: Option<String>,
    window_focused: bool,
}

impl CallMeApp {
    pub fn new(data_dir: PathBuf) -> Self {
        let mut store = Store::load(&data_dir);
        let expired = store.expire();
        // Quem já tem conta é saudado ao abrir o app (-1 = começa no primeiro quadro).
        let welcome = store.profile.is_some().then_some(-1.0);
        let mut app = Self {
            store,
            data_dir,
            dirty: false,
            last_change: Instant::now(),
            name_input: String::new(),
            name_error: false,
            name_focused: false,
            tab: Tab::Chats,
            chat: ChatUi {
                // Abre em "Smileys e pessoas", não nos recentes.
                emoji_tab: 1,
                ..ChatUi::default()
            },
            media: MediaUi::default(),
            notes: NotesUi::default(),
            me: MeUi::default(),
            pick_for: None,
            applied_scale: 1.0,
            entered: 0.0,
            transition: None,
            tab_fade: None,
            nav_from: 0.0,
            nav_to: 0.0,
            nav_since: -10.0,
            welcome,
            back_requested: false,
            last_expire: Instant::now(),
            net: None,
            my_code: None,
            sent_name: String::new(),
            net_status: None,
            window_focused: true,
        };
        if expired {
            app.save_now();
        }
        app
    }

    /// Liga a rede depois que a pessoa escolhe o nome e trata o que chegou.
    fn poll_net(&mut self, ctx: &egui::Context) {
        if self.net.is_none() {
            if self.store.profile.is_none() {
                return;
            }
            self.net = Net::start(&self.data_dir, ctx.clone());
            self.window_focused = true;
        }
        let Some(net) = &self.net else { return };
        if self.sent_name != self.store.me() {
            self.sent_name = self.store.me().to_string();
            net.send(net::Command::Name(self.sent_name.clone()));
        }
        let focused = ctx.input(|i| i.focused);
        if focused != self.window_focused {
            self.window_focused = focused;
            net.send(net::Command::Active(focused));
        }
        let events: Vec<net::Event> = net.events.try_iter().collect();
        for event in events {
            match event {
                net::Event::Ready { code } => {
                    self.my_code = Some(code);
                    self.resend_pending();
                }
                net::Event::Status(s) => self.net_status = s,
                net::Event::Found(result) => self.on_found(ctx, result),
                net::Event::Received(list) => self.on_received(list),
                net::Event::Delivered(ids) => {
                    for m in self.store.chats.iter_mut().flat_map(|c| &mut c.messages) {
                        if m.from_me && ids.contains(&m.id) {
                            m.pending = false;
                        }
                    }
                    self.save_now();
                    self.confirm(Vec::new(), ids);
                }
            }
        }
    }

    fn on_found(&mut self, ctx: &egui::Context, result: Result<Option<String>, String>) {
        if !self.chat.new_dialog || !std::mem::take(&mut self.chat.searching) {
            return;
        }
        match result {
            Ok(Some(code)) if Some(&code) != self.my_code.as_ref() => self.open_contact(Some(code)),
            Ok(Some(_)) => self.chat.find_error = Some("Esse é o seu nome.".into()),
            Ok(None) => self.chat.find_error = Some("Ninguém com esse nome.".into()),
            Err(e) => self.chat.find_error = Some(e),
        }
        ctx.request_repaint();
    }

    fn confirm(&self, incoming: Vec<String>, delivered: Vec<String>) {
        if let Some(net) = &self.net {
            net.send(net::Command::Confirm { incoming, delivered });
        }
    }

    fn on_received(&mut self, list: Vec<net::Incoming>) {
        let mut ids = Vec::new();
        for m in list {
            ids.push(m.id.clone());
            let found = self.store.chats.iter().position(|c| c.peer.as_deref() == Some(m.from.as_str()));
            let i = match found {
                Some(i) => i,
                None => {
                    let id = self.store.new_id();
                    let name = if m.name.trim().is_empty() { "Sem nome".into() } else { m.name };
                    self.store.chats.push(Chat { id, name, messages: Vec::new(), peer: Some(m.from) });
                    self.store.chats.len() - 1
                }
            };
            let messages = &mut self.store.chats[i].messages;
            if !messages.iter().any(|x| !x.from_me && x.id == m.id) {
                messages.push(Message { from_me: false, text: m.text, ts: m.ts, edited: false, audio: None, id: m.id, pending: false });
            }
        }
        // Grava antes de confirmar, para nada se perder se o app fechar.
        self.save_now();
        self.confirm(ids, Vec::new());
    }

    pub fn send_to_peer(&self, peer: &str, m: &Message) {
        if let Some(net) = &self.net {
            net.send(net::Command::Send {
                id: m.id.clone(),
                to: peer.to_string(),
                name: self.store.me().to_string(),
                text: m.text.clone(),
                ts: m.ts,
            });
        }
    }

    /// A fila ignora ids repetidos, então reenviar ao abrir o app é seguro.
    fn resend_pending(&self) {
        for c in &self.store.chats {
            let Some(peer) = &c.peer else { continue };
            for m in c.messages.iter().filter(|m| m.pending) {
                self.send_to_peer(peer, m);
            }
        }
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.last_change = Instant::now();
    }

    pub fn save_now(&mut self) {
        self.store.save(&self.data_dir);
        self.dirty = false;
    }

    fn on_picked(&mut self, p: Picked) {
        let kind = if p.is_video { MediaKind::Video } else { MediaKind::Image };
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
                if let Some(old) = self.media.attached.take() {
                    data::remove_media_file(&old.path);
                }
                self.media.attached = Some(MediaRef { path: p.path, kind });
                self.media.status = None;
            }
            Some(PickFor::Avatar) if self.me.editing => {
                self.discard_new_photo();
                self.me.photo = Some(p.path);
                self.me.status = None;
            }
            // A tela que pediu o arquivo já foi fechada.
            _ => data::remove_media_file(&p.path),
        }
    }

    /// Apaga a foto escolhida na edição que ainda não foi salva no perfil.
    fn discard_new_photo(&mut self) {
        let saved = self.store.profile.as_ref().and_then(|p| p.photo.clone());
        if let Some(p) = self.me.photo.take() {
            if saved.as_ref() != Some(&p) {
                data::remove_media_file(&p);
            }
        }
    }

    pub fn close_profile_editor(&mut self) {
        self.discard_new_photo();
        self.me.editing = false;
    }

    pub fn close_compose(&mut self) {
        if let Some(old) = self.media.attached.take() {
            data::remove_media_file(&old.path);
        }
        self.media.composing = false;
    }

    /// Fecha a anotação aberta; se ficou em branco, não é guardada.
    pub fn close_note(&mut self) {
        if let Some(id) = self.notes.open.take() {
            let me = self.store.me().to_string();
            let before = self.store.notes.len();
            self.store.notes.retain(|n| {
                !(n.id == id
                    && data::same_name(&n.owner, &me)
                    && n.title.trim().is_empty()
                    && n.body.trim().is_empty()
                    && n.editors.is_empty())
            });
            if self.store.notes.len() != before {
                self.mark_dirty();
            }
        }
    }

    fn in_detail_view(&self) -> bool {
        match self.tab {
            Tab::Chats => self.chat.open.is_some(),
            Tab::Media => self.media.composing,
            Tab::Notes => self.notes.open.is_some(),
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
                    }
                }
            });
    }

    fn screen(&self) -> Screen {
        let level = if self.store.profile.is_none() {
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
        if self.store.profile.is_none() {
            self.ui_name(ui);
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
        let Some(mut start) = self.welcome else { return };
        let ctx = ui.ctx().clone();
        if start < 0.0 {
            start = anim::now(&ctx);
            self.welcome = Some(start);
        }
        let t = anim::progress(&ctx, start, TOTAL) * TOTAL;
        if t >= TOTAL {
            self.welcome = None;
            self.entered = anim::now(&ctx);
            return;
        }
        let out = ((t - (TOTAL - 0.5)) / 0.5).clamp(0.0, 1.0);
        let name = self.store.me().to_string();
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
            self.welcome = Some((anim::now(&ctx) - (TOTAL - 0.5) as f64).max(0.0));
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
        if self.chat.menu.take().is_some() {
            return;
        }
        if std::mem::take(&mut self.chat.emoji_open) {
            return;
        }
        if self.chat.rec.is_some() {
            self.cancel_recording();
            return;
        }
        if self.chat.editing.take().is_some() {
            self.chat.draft.clear();
            return;
        }
        if self.me.confirm_reset {
            self.me.confirm_reset = false;
            return;
        }
        if self.in_detail_view() {
            match self.tab {
                Tab::Chats => {
                    self.leave_chat();
                    self.chat.open = None;
                }
                Tab::Notes => self.close_note(),
                Tab::Me => self.close_profile_editor(),
                Tab::Media => self.close_compose(),
                Tab::Calls => {}
            }
        } else if self.store.profile.is_some() && self.tab != Tab::Chats {
            self.tab = Tab::Chats;
        } else {
            platform::minimize();
        }
    }

    /// Apaga tudo e volta para a tela do nome.
    pub fn reset_all(&mut self) {
        self.leave_chat();
        if let Some(net) = self.net.take() {
            net.wipe();
        }
        for f in ["secure.json", "secure.tmp"] {
            let _ = std::fs::remove_file(self.data_dir.join(f));
        }
        self.my_code = None;
        self.sent_name.clear();
        self.net_status = None;
        let _ = std::fs::remove_dir_all(self.data_dir.join("media"));
        self.store = Store::default();
        self.chat = ChatUi::default();
        self.media = MediaUi::default();
        self.notes = NotesUi::default();
        self.me = MeUi::default();
        self.name_input.clear();
        self.name_error = false;
        self.name_focused = false;
        self.tab = Tab::Chats;
        self.save_now();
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
        if self.last_expire.elapsed() >= Duration::from_secs(60) {
            self.last_expire = Instant::now();
            if self.store.expire() {
                // As posições mudaram.
                self.chat.menu = None;
                self.chat.editing = None;
                self.mark_dirty();
            }
        }
        if let Some(p) = platform::take_picked() {
            self.on_picked(p);
        }
        // Botão "voltar" do Android: fecha a tela de detalhe aberta.
        let back = ctx.input(|i| {
            i.key_pressed(egui::Key::BrowserBack) || i.key_pressed(egui::Key::Escape)
        });
        if back {
            // Tratado depois de desenhar, para a transição guardar a tela que sai.
            self.back_requested = true;
            ctx.request_repaint();
        }
        self.poll_net(ctx);
        let scale = self.store.scale();
        if (scale - self.applied_scale).abs() > 0.001 {
            ctx.set_zoom_factor(scale);
            self.applied_scale = scale;
        }
        // Ao ir para segundo plano o Android pode encerrar o app sem aviso.
        let hidden = ctx.input(|i| !i.focused);
        if self.dirty && (hidden || self.last_change.elapsed() >= Duration::from_millis(500)) {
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
            ctx.request_repaint_after(Duration::from_millis(60));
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
