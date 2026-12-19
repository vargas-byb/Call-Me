//! Estado global do app, navegação e barra inferior.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use eframe::egui::{self, vec2, Align2, Color32, FontId, Frame, Margin, Panel, Sense, Ui};

use crate::{
    data::{self, MediaKind, MediaRef, Store},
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
}

#[derive(Default)]
pub struct MediaUi {
    pub composing: bool,
    pub title: String,
    pub caption: String,
    pub attached: Option<MediaRef>,
    pub status: Option<String>,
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
}

pub struct CallMeApp {
    pub store: Store,
    pub data_dir: PathBuf,
    pub dirty: bool,
    last_change: Instant,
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
}

impl CallMeApp {
    pub fn new(data_dir: PathBuf) -> Self {
        let store = Store::load(&data_dir);
        Self {
            store,
            data_dir,
            dirty: false,
            last_change: Instant::now(),
            name_input: String::new(),
            name_error: false,
            name_focused: false,
            tab: Tab::Chats,
            chat: ChatUi::default(),
            media: MediaUi::default(),
            notes: NotesUi::default(),
            me: MeUi::default(),
            pick_for: None,
            applied_scale: 1.0,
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
        match self.pick_for.take() {
            Some(PickFor::PostMedia) => {
                if let Some(old) = self.media.attached.take() {
                    data::remove_media_file(&old.path);
                }
                self.media.attached = Some(MediaRef { path: p.path, kind });
                self.media.status = None;
            }
            Some(PickFor::Avatar) => {
                if let Some(old) = self.me.photo.take() {
                    let in_use = self
                        .store
                        .profile
                        .as_ref()
                        .and_then(|pr| pr.photo.as_deref())
                        == Some(old.as_str());
                    if !in_use {
                        data::remove_media_file(&old);
                    }
                }
                self.me.photo = Some(p.path);
                self.me.status = None;
            }
            None => data::remove_media_file(&p.path),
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
                ui.horizontal(|ui| {
                    let w = ui.available_width() / tabs.len() as f32;
                    for (tab, icon, label) in tabs {
                        let (rect, resp) = ui.allocate_exact_size(vec2(w, 58.0), Sense::click());
                        let active = self.tab == tab;
                        let color = if active { Color32::BLACK } else { theme::MUTED };
                        let icon_pos = rect.center_top() + vec2(0.0, 19.0);
                        if active {
                            ui.painter().rect_filled(
                                egui::Rect::from_center_size(icon_pos, vec2(58.0, 32.0)),
                                egui::CornerRadius::same(16),
                                Color32::WHITE,
                            );
                        }
                        theme::paint_icon(ui, icon, icon_pos, 22.0, color);
                        ui.painter().text(
                            rect.center_top() + vec2(0.0, 44.0),
                            Align2::CENTER_CENTER,
                            label,
                            FontId::proportional(12.0),
                            if active { Color32::WHITE } else { theme::MUTED },
                        );
                        if resp.clicked() {
                            self.tab = tab;
                        }
                    }
                });
            });
    }

    fn ui_home(&mut self, ui: &mut Ui) {
        if !self.in_detail_view() {
            self.ui_nav(ui);
        }
        match self.tab {
            Tab::Chats => self.ui_chats(ui),
            Tab::Media => self.ui_media(ui),
            Tab::Notes => self.ui_notes(ui),
            Tab::Calls => self.ui_calls(ui),
            Tab::Me => self.ui_me(ui),
        }
    }

    /// Cabeçalho padrão das abas.
    pub fn header(&self, ui: &mut Ui, title: &str) {
        Panel::top("header")
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(18, 14)))
            .show(ui, |ui| {
                ui.label(egui::RichText::new(title).size(26.0).strong().color(theme::TEXT));
                let r = ui.max_rect();
                ui.painter().hline(
                    r.x_range().expand(18.0),
                    r.bottom() + 14.0,
                    egui::Stroke::new(1.0, theme::DIVIDER),
                );
            });
    }

    /// Fecha a tela de detalhe atual (conversa, nota, perfil, nova publicação).
    pub fn go_back(&mut self) {
        match self.tab {
            Tab::Chats => self.chat.open = None,
            Tab::Notes => self.notes.open = None,
            Tab::Me => self.me.editing = false,
            Tab::Media => {
                if self.media.composing {
                    if let Some(old) = self.media.attached.take() {
                        data::remove_media_file(&old.path);
                    }
                    self.media.composing = false;
                }
            }
            Tab::Calls => {}
        }
    }

    /// Apaga tudo e volta para a tela do nome.
    pub fn reset_all(&mut self) {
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
        if let Some(p) = platform::take_picked() {
            self.on_picked(p);
        }
        // Botão "voltar" do Android: fecha a tela de detalhe aberta.
        let back = ctx.input(|i| {
            i.key_pressed(egui::Key::BrowserBack) || i.key_pressed(egui::Key::Escape)
        });
        if back {
            self.go_back();
        }
        let scale = self.store.scale();
        if (scale - self.applied_scale).abs() > 0.001 {
            ctx.set_zoom_factor(scale);
            self.applied_scale = scale;
        }
        if self.dirty {
            if self.last_change.elapsed() >= Duration::from_millis(500) {
                self.save_now();
            } else {
                ctx.request_repaint_after(Duration::from_millis(600));
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if self.store.profile.is_none() {
            self.ui_name(ui);
        } else {
            self.ui_home(ui);
        }
        // Mostra/esconde o teclado do Android conforme há um campo de texto em foco.
        let focus = ui.ctx().memory(|m| m.focused());
        platform::sync_keyboard(ui.ctx().egui_wants_keyboard_input(), focus);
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
