//! Barra de digitação do chat: texto, emojis, gravação de áudio e edição.

use std::time::Duration;

use eframe::egui::{
    self, vec2, CornerRadius, FontId, Frame, Key, Margin, Modal, Panel, RichText, ScrollArea,
    Sense, Ui,
};

use super::chats::clock;
use crate::{
    anim,
    app::{CallMeApp, Recording},
    data::{self, Audio, Message},
    platform,
    theme::{self, Icon},
};

/// Ícone de cada aba de emojis, na ordem de `emojis::Group`.
const TABS: [&str; 9] = ["😀", "👋", "🐶", "🍔", "🚗", "⚽", "💡", "❤", "🏁"];

impl CallMeApp {
    pub fn ui_composer(&mut self, ui: &mut Ui, idx: usize) {
        if self.chat.emoji_open {
            self.ui_emoji(ui);
        }
        Panel::bottom("chat_input")
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(8, 8)))
            .show(ui, |ui| {
                if self.chat.rec.is_some() {
                    self.ui_recording(ui, idx);
                } else {
                    self.ui_typing(ui, idx);
                }
            });
    }

    fn ui_typing(&mut self, ui: &mut Ui, idx: usize) {
        if self.chat.editing.is_some() {
            ui.horizontal(|ui| {
                if theme::icon_button(ui, Icon::Close, 32.0, None, theme::MUTED).clicked() {
                    self.chat.editing = None;
                    self.chat.draft.clear();
                }
                ui.label(theme::muted("Editando mensagem"));
            });
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let color = if self.chat.emoji_open { theme::TEXT } else { theme::MUTED };
            if theme::icon_button(ui, Icon::Smile, 40.0, None, color).clicked() {
                self.chat.emoji_open = !self.chat.emoji_open;
                if let Some(f) = ui.memory(|m| m.focused()) {
                    ui.memory_mut(|m| m.surrender_focus(f));
                }
            }
            let w = ui.available_width() - 48.0 - 6.0;
            let r = theme::pill_input(ui, "chat_draft", &mut self.chat.draft, "Mensagem", w, 48.0, 2000);
            if r.gained_focus() {
                self.chat.emoji_open = false;
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let typing = !self.chat.draft.trim().is_empty() || self.chat.editing.is_some();
            let icon = if typing { Icon::Send } else { Icon::Mic };
            let clicked =
                theme::icon_button(ui, icon, 48.0, Some(theme::ACCENT), theme::ON_ACCENT).clicked();
            if typing && (clicked || enter) && !self.chat.draft.trim().is_empty() {
                self.send_text(ui.ctx(), idx);
                if !self.chat.emoji_open {
                    r.request_focus();
                }
            } else if !typing && clicked {
                self.start_recording(ui.ctx());
            }
        });
    }

    fn send_text(&mut self, ctx: &egui::Context, idx: usize) {
        let text = std::mem::take(&mut self.chat.draft).trim().to_string();
        let messages = &mut self.store.chats[idx].messages;
        if let Some(i) = self.chat.editing.take() {
            if let Some(m) = messages.get_mut(i) {
                m.edited |= m.text != text;
                m.text = text;
            }
        } else {
            messages.push(Message { from_me: true, text, ts: data::now(), edited: false, audio: None });
            self.chat.sent = self.chat.open.map(|id| (id, anim::now(ctx)));
        }
        self.mark_dirty();
        ctx.request_repaint();
    }

    fn start_recording(&mut self, ctx: &egui::Context) {
        let dir = self.data_dir.join("media");
        let _ = std::fs::create_dir_all(&dir);
        let millis = std::time::UNIX_EPOCH.elapsed().map(|d| d.as_millis()).unwrap_or(0);
        let path = dir.join(format!("a{millis}.m4a")).to_string_lossy().into_owned();
        // Sem permissão, o Android pergunta e a pessoa toca no microfone de novo.
        if platform::rec_start(&path) {
            self.chat.playing = None;
            self.chat.emoji_open = false;
            let now = anim::now(ctx);
            self.chat.rec = Some(Recording {
                path,
                levels: Vec::new(),
                paused: false,
                secs: 0.0,
                last_tick: now,
                last_sample: now,
            });
        }
    }

    fn ui_recording(&mut self, ui: &mut Ui, idx: usize) {
        let now = anim::now(ui.ctx());
        let Some(rec) = self.chat.rec.as_mut() else { return };
        if !rec.paused {
            // Limita o salto quando o app volta do segundo plano.
            rec.secs += (now - rec.last_tick).clamp(0.0, 1.0);
            if now - rec.last_sample >= 0.1 {
                rec.levels.push(platform::rec_level());
                rec.last_sample = now;
            }
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        rec.last_tick = now;

        let (mut delete, mut send) = (false, false);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            delete = theme::icon_button(ui, Icon::Trash, 44.0, None, theme::TEXT).clicked();
            ui.label(RichText::new(clock(rec.secs as u32)).size(16.0));
            let w = (ui.available_width() - 44.0 - 48.0 - 12.0).max(30.0);
            let (area, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
            // Mostra só o trecho mais recente, andando como no WhatsApp.
            let n = ((w / 5.0) as usize).max(1);
            let mut tail = rec.levels[rec.levels.len().saturating_sub(n)..].to_vec();
            tail.resize(n, 0);
            theme::paint_waves(ui, area, &tail, 1.0, theme::TEXT);
            let icon = if rec.paused { Icon::Mic } else { Icon::Pause };
            if theme::icon_button(ui, icon, 44.0, None, theme::TEXT).clicked() {
                rec.paused = !rec.paused;
                platform::rec_pause(rec.paused);
            }
            send = theme::icon_button(ui, Icon::Send, 48.0, Some(theme::ACCENT), theme::ON_ACCENT)
                .clicked();
        });
        if delete {
            self.cancel_recording();
        } else if send {
            let Some(rec) = self.chat.rec.take() else { return };
            if platform::rec_stop() {
                let audio = Audio {
                    secs: (rec.secs.round() as u32).max(1),
                    levels: shrink_levels(&rec.levels),
                    path: rec.path,
                };
                self.store.chats[idx].messages.push(Message {
                    from_me: true,
                    text: String::new(),
                    ts: data::now(),
                    edited: false,
                    audio: Some(audio),
                });
                self.chat.sent = self.chat.open.map(|id| (id, now));
                self.mark_dirty();
            } else {
                data::remove_media_file(&rec.path);
            }
            ui.ctx().request_repaint();
        }
    }

    pub fn cancel_recording(&mut self) {
        if let Some(rec) = self.chat.rec.take() {
            platform::rec_stop();
            data::remove_media_file(&rec.path);
        }
    }

    pub fn toggle_audio(&mut self, path: String) {
        if self.chat.playing.take().as_ref() == Some(&path) {
            platform::play_stop();
        } else if platform::play(&path) {
            self.chat.playing = Some(path);
        }
    }

    /// Limpa o que pertence à conversa aberta (antes de sair ou trocar).
    pub fn leave_chat(&mut self) {
        self.cancel_recording();
        if self.chat.playing.take().is_some() {
            platform::play_stop();
        }
        self.chat.draft.clear();
        self.chat.menu = None;
        self.chat.editing = None;
        self.chat.emoji_open = false;
    }

    pub fn message_menu(&mut self, ui: &mut Ui, idx: usize) {
        let Some(i) = self.chat.menu else { return };
        let Some(m) = self.store.chats[idx].messages.get(i) else {
            self.chat.menu = None;
            return;
        };
        let is_text = m.audio.is_none();
        let (mut edit, mut delete, mut close) = (false, false, false);
        let width = (ui.ctx().content_rect().width() - 64.0).min(260.0);
        let modal = Modal::new(egui::Id::NULL.with("msg_menu")).show(ui.ctx(), |ui| {
            ui.set_width(width);
            ui.label(RichText::new("Mensagem").size(20.0).strong());
            if is_text && theme::pill_button(ui, "Editar", width, 46.0, true).clicked() {
                edit = true;
            }
            if theme::pill_button(ui, "Apagar", width, 46.0, true).clicked() {
                delete = true;
            }
            if theme::pill_button_colored(ui, "Cancelar", width, 46.0, true, theme::SURFACE_HI, theme::TEXT)
                .clicked()
            {
                close = true;
            }
        });
        if edit {
            self.chat.editing = Some(i);
            self.chat.draft = self.store.chats[idx].messages[i].text.clone();
        }
        if delete {
            let m = self.store.chats[idx].messages.remove(i);
            if let Some(a) = m.audio {
                if self.chat.playing.as_ref() == Some(&a.path) {
                    self.chat.playing = None;
                    platform::play_stop();
                }
                data::remove_media_file(&a.path);
            }
            // As posições mudaram.
            if self.chat.editing.take().is_some() {
                self.chat.draft.clear();
            }
            self.chat.sent = None;
            self.mark_dirty();
        }
        if edit || delete || close || modal.backdrop_response.clicked() {
            self.chat.menu = None;
        }
    }

    fn ui_emoji(&mut self, ui: &mut Ui) {
        let height = (ui.ctx().content_rect().height() * 0.38).max(180.0);
        Panel::bottom("emoji_panel")
            .show_separator_line(false)
            .exact_size(height)
            .frame(Frame::new().fill(theme::SURFACE).inner_margin(Margin::symmetric(6, 6)))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let w = ui.available_width() / TABS.len() as f32;
                ui.horizontal(|ui| {
                    for (i, icon) in TABS.iter().enumerate() {
                        if cell(ui, icon, w, 38.0, 20.0, i == self.chat.emoji_tab).clicked() {
                            self.chat.emoji_tab = i;
                        }
                    }
                });
                let Some(group) = emojis::Group::iter().nth(self.chat.emoji_tab) else { return };
                let list: Vec<&str> = group.emojis().map(|e| e.as_str()).collect();
                let cols = ((ui.available_width() / 44.0) as usize).max(1);
                let size = ui.available_width() / cols as f32;
                let rows = list.len().div_ceil(cols);
                // Só as linhas visíveis são desenhadas, para não pesar.
                ScrollArea::vertical()
                    .id_salt(("emoji", self.chat.emoji_tab))
                    .auto_shrink([false, false])
                    .show_rows(ui, size, rows, |ui, range| {
                        for row in range {
                            ui.horizontal(|ui| {
                                for e in list.iter().skip(row * cols).take(cols) {
                                    if cell(ui, e, size, size, 28.0, false).clicked() {
                                        self.insert_emoji(ui.ctx(), e);
                                    }
                                }
                            });
                        }
                    });
            });
    }

    fn insert_emoji(&mut self, ctx: &egui::Context, emoji: &str) {
        if self.chat.draft.chars().count() + emoji.chars().count() > 2000 {
            return;
        }
        self.chat.draft.push_str(emoji);
        // Leva o cursor para o fim, senão o teclado apagaria no lugar errado.
        let id = egui::Id::NULL.with("chat_draft");
        if let Some(mut st) = egui::TextEdit::load_state(ctx, id) {
            let end = egui::text::CCursor::new(self.chat.draft.chars().count());
            st.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
            st.store(ctx, id);
        }
    }
}

fn cell(ui: &mut Ui, text: &str, w: f32, h: f32, font: f32, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    if selected || resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, CornerRadius::same(10), theme::SURFACE_HI);
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        FontId::proportional(font),
        theme::TEXT,
    );
    resp
}

/// Guarda no máximo 48 barras por áudio, pegando o pico de cada trecho.
fn shrink_levels(levels: &[u8]) -> Vec<u8> {
    let step = levels.len().div_ceil(48).max(1);
    levels.chunks(step).map(|c| c.iter().copied().max().unwrap_or(0)).collect()
}
