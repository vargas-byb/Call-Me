//! Barra de digitação do chat: texto, emojis, gravação de áudio e edição.

use std::time::Duration;

use eframe::egui::{
    self, vec2, CornerRadius, FontId, Frame, Key, Margin, Modal, Panel, RichText, ScrollArea,
    Sense, Ui,
};

use super::chats::clock;
use crate::{
    anim,
    app::{CallMeApp, PickFor, Recording},
    data::{self, Audio, Message},
    net::Command,
    platform::{self, PickMode},
    theme::{self, Icon},
};

use unicode_segmentation::UnicodeSegmentation;

/// Categorias na mesma ordem e divisão do WhatsApp (a 0 são os recentes).
const CATEGORIES: [&str; 9] = [
    "Recentes",
    "Smileys e pessoas",
    "Animais e natureza",
    "Comidas e bebidas",
    "Atividades",
    "Viagens e lugares",
    "Objetos",
    "Símbolos",
    "Bandeiras",
];

fn category(i: usize) -> &'static [emojis::Group] {
    use emojis::Group::*;
    match i {
        1 => &[SmileysAndEmotion, PeopleAndBody],
        2 => &[AnimalsAndNature],
        3 => &[FoodAndDrink],
        4 => &[Activities],
        5 => &[TravelAndPlaces],
        6 => &[Objects],
        7 => &[Symbols],
        8 => &[Flags],
        _ => &[],
    }
}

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
            let typing_now = !self.chat.draft.trim().is_empty() || self.chat.editing.is_some();
            let attach = if typing_now { 0.0 } else { 40.0 + 6.0 };
            let w = ui.available_width() - 48.0 - 6.0 - attach;
            let r = theme::pill_input(ui, "chat_draft", &mut self.chat.draft, "Mensagem", w, 48.0, 2000);
            if r.gained_focus() {
                self.chat.emoji_open = false;
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let typing = !self.chat.draft.trim().is_empty() || self.chat.editing.is_some();
            if !typing && theme::icon_button(ui, Icon::Plus, 40.0, None, theme::MUTED).clicked() {
                self.pick_for = Some(PickFor::ChatPhoto);
                if platform::request_pick(PickMode::Image, false).is_err() {
                    self.pick_for = None;
                }
            }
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
        if let Some(local) = self.chat.editing.take() {
            let found = self.store.chats[idx].messages.iter_mut().find(|m| m.id == local);
            if let Some(m) = found.filter(|m| m.text != text && m.sid != 0) {
                m.edited = true;
                m.text = text.clone();
                let id = m.sid;
                self.command(Command::Edit { id, text });
            }
        } else {
            self.push_message(ctx, idx, text, None, None);
        }
        self.mark_dirty();
        ctx.request_repaint();
    }

    pub fn send_photo(&mut self, ctx: &egui::Context, path: String) {
        let open = self.chat.open;
        match open.and_then(|id| self.store.chats.iter().position(|c| c.id == id)) {
            Some(idx) => {
                self.push_message(ctx, idx, String::new(), None, Some(path));
            }
            None => data::remove_media_file(&path),
        }
    }

    fn push_message(&mut self, ctx: &egui::Context, idx: usize, text: String, audio: Option<Audio>, photo: Option<String>) {
        let local = format!("l{}", data::now_nanos());
        let to = self.store.chats[idx].peer.clone();
        let command = match &audio {
            Some(a) => Command::SendAudio { local: local.clone(), to, path: a.path.clone() },
            None => match &photo {
                Some(p) => Command::SendPhoto { local: local.clone(), to, path: p.clone() },
                None => Command::Send { local: local.clone(), to, text: text.clone() },
            },
        };
        self.store.chats[idx].messages.push(Message {
            sid: 0,
            id: local,
            from_me: true,
            text,
            ts: data::now(),
            edited: false,
            audio,
            photo,
            author: String::new(),
            system: false,
            pending: true,
            failed: false,
        });
        // Grava antes de enviar: se o app fechar, a mensagem é reenviada.
        self.save_now();
        self.command(command);
        self.chat.sent = self.chat.open.map(|id| (id, anim::now(ctx)));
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
                    media: String::new(),
                };
                let ctx = ui.ctx().clone();
                self.push_message(&ctx, idx, String::new(), Some(audio), None);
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
        let Some(local) = self.chat.menu.clone() else { return };
        let messages = &self.store.chats[idx].messages;
        let Some((i, m)) = messages.iter().enumerate().find(|(_, m)| m.id == local) else {
            self.chat.menu = None;
            return;
        };
        let is_text = m.audio.is_none() && m.photo.is_none() && m.sid != 0;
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
            self.chat.editing = Some(local.clone());
            self.chat.draft = self.store.chats[idx].messages[i].text.clone();
        }
        if delete {
            let m = self.store.chats[idx].messages.remove(i);
            self.command(if m.sid != 0 { Command::Delete(m.sid) } else { Command::Cancel(local) });
            if let Some(p) = &m.photo {
                data::remove_media_file(p);
            }
            if let Some(a) = m.audio {
                if self.chat.playing.as_ref() == Some(&a.path) {
                    self.chat.playing = None;
                    platform::play_stop();
                }
                data::remove_media_file(&a.path);
            }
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
        let height = (ui.ctx().content_rect().height() * 0.45).max(220.0);
        Panel::bottom("emoji_panel")
            .show_separator_line(false)
            .exact_size(height)
            .frame(Frame::new().fill(theme::SURFACE).inner_margin(Margin::symmetric(6, 8)))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                self.ui_panel_kinds(ui);
                match self.chat.panel_kind {
                    0 => self.ui_emoji_grid(ui),
                    kind => {
                        let what = if kind == 1 { "GIFs" } else { "Figurinhas" };
                        ui.add_space(40.0);
                        ui.vertical_centered(|ui| ui.label(theme::muted(format!("{what}: em breve"))));
                    }
                }
            });
    }

    /// Topo: Emoji | GIF | Figurinhas, e o botão de apagar.
    fn ui_panel_kinds(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let side = 44.0;
            let w = ((ui.available_width() - side * 2.0) / 3.0).min(80.0);
            ui.add_space((ui.available_width() - w * 3.0) / 2.0);
            for kind in 0..3 {
                let resp = cell(ui, "", w, 34.0, 1.0, self.chat.panel_kind == kind);
                let c = resp.rect.center();
                let color = if self.chat.panel_kind == kind { theme::TEXT } else { theme::MUTED };
                match kind {
                    0 => theme::paint_icon(ui, Icon::Smile, c, 18.0, color),
                    1 => theme::paint_text_fit(ui, c, "GIF", 15.0, color, w),
                    _ => theme::paint_icon(ui, Icon::Note, c, 18.0, color),
                }
                if resp.clicked() {
                    self.chat.panel_kind = kind;
                }
            }
            ui.add_space((ui.available_width() - side).max(0.0));
            let resp = cell(ui, "", side, 34.0, 1.0, false);
            // Desenhado à mão: a fonte não tem o símbolo de apagar.
            let c = resp.rect.center();
            let st = egui::Stroke::new(1.6, theme::MUTED);
            let shape = [(-11.0, 0.0), (-5.0, -7.0), (10.0, -7.0), (10.0, 7.0), (-5.0, 7.0), (-11.0, 0.0)];
            ui.painter().add(egui::Shape::line(shape.map(|(x, y)| c + vec2(x, y)).to_vec(), st));
            ui.painter().line_segment([c + vec2(-2.0, -3.0), c + vec2(4.0, 3.0)], st);
            ui.painter().line_segment([c + vec2(-2.0, 3.0), c + vec2(4.0, -3.0)], st);
            if resp.clicked() {
                // Apaga um emoji inteiro, mesmo os formados por vários códigos.
                if let Some((i, _)) = self.chat.draft.grapheme_indices(true).next_back() {
                    self.chat.draft.truncate(i);
                }
            }
        });
        ui.add_space(4.0);
    }

    fn ui_emoji_grid(&mut self, ui: &mut Ui) {
        let tab = self.chat.emoji_tab;
        let list: Vec<String> = if tab == 0 {
            self.store.recent_emojis.clone()
        } else {
            category(tab).iter().flat_map(|g| g.emojis()).map(|e| e.as_str().to_owned()).collect()
        };
        ui.add_space(4.0);
        ui.label(RichText::new(CATEGORIES[tab]).size(14.0).color(theme::MUTED));
        ui.add_space(4.0);

        let bar = 40.0;
        let cols = ((ui.available_width() / 44.0) as usize).max(1);
        let size = ui.available_width() / cols as f32;
        let rows = list.len().div_ceil(cols);
        // Só as linhas visíveis são desenhadas, para não pesar.
        ScrollArea::vertical()
            .id_salt(("emoji", tab))
            .auto_shrink([false, false])
            .max_height(ui.available_height() - bar)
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

        // Barra de categorias embaixo.
        let w = ui.available_width() / CATEGORIES.len() as f32;
        ui.horizontal(|ui| {
            for i in 0..CATEGORIES.len() {
                let resp = cell(ui, "", w, bar, 1.0, i == tab);
                let color = if i == tab { theme::TEXT } else { theme::MUTED };
                category_icon(ui, i, resp.rect.center(), color);
                if resp.clicked() {
                    self.chat.emoji_tab = i;
                }
            }
        });
    }

    fn insert_emoji(&mut self, ctx: &egui::Context, emoji: &str) {
        if self.chat.draft.chars().count() + emoji.chars().count() > 2000 {
            return;
        }
        self.chat.draft.push_str(emoji);
        let recent = &mut self.store.recent_emojis;
        recent.retain(|e| e != emoji);
        recent.insert(0, emoji.to_owned());
        recent.truncate(32);
        self.mark_dirty();
        // Leva o cursor para o fim, senão o teclado apagaria no lugar errado.
        let id = egui::Id::NULL.with("chat_draft");
        if let Some(mut st) = egui::TextEdit::load_state(ctx, id) {
            let end = egui::text::CCursor::new(self.chat.draft.chars().count());
            st.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
            st.store(ctx, id);
        }
    }
}

/// Ícones simples, de uma cor só, para a barra de categorias.
fn category_icon(ui: &Ui, i: usize, c: egui::Pos2, color: egui::Color32) {
    let p = ui.painter();
    let st = egui::Stroke::new(1.6, color);
    let at = |x: f32, y: f32| c + vec2(x, y);
    let line = |pts: &[(f32, f32)]| {
        p.add(egui::Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), st));
    };
    match i {
        0 => {
            p.circle_stroke(c, 9.0, st);
            line(&[(0.0, -5.0), (0.0, 0.0), (4.0, 2.0)]);
        }
        1 => theme::paint_icon(ui, Icon::Smile, c, 17.0, color),
        2 => {
            // Pata.
            p.circle_filled(at(0.0, 4.0), 5.0, color);
            for (x, y) in [(-7.0, -1.0), (-3.0, -6.0), (3.0, -6.0), (7.0, -1.0)] {
                p.circle_filled(at(x, y), 2.4, color);
            }
        }
        3 => {
            // Xícara.
            line(&[(-7.0, -5.0), (-6.0, 7.0), (4.0, 7.0), (5.0, -5.0), (-7.0, -5.0)]);
            line(&[(5.0, -2.0), (9.0, -1.0), (8.0, 3.0), (4.5, 3.0)]);
        }
        4 => {
            p.circle_stroke(c, 9.0, st);
            p.circle_filled(c, 3.0, color);
            for (x, y) in [(0.0, -9.0), (8.5, -3.0), (5.0, 7.5), (-5.0, 7.5), (-8.5, -3.0)] {
                p.line_segment([c, at(x, y)], st);
            }
        }
        5 => {
            // Carro.
            line(&[(-9.0, 5.0), (-9.0, 0.0), (-6.0, -6.0), (6.0, -6.0), (9.0, 0.0), (9.0, 5.0), (-9.0, 5.0)]);
            line(&[(-9.0, 0.0), (9.0, 0.0)]);
            for x in [-5.0, 5.0] {
                p.circle_filled(at(x, 6.0), 2.5, color);
            }
        }
        6 => {
            // Lâmpada.
            p.circle_stroke(at(0.0, -3.0), 6.0, st);
            line(&[(-3.0, 5.0), (3.0, 5.0)]);
            line(&[(-2.0, 8.5), (2.0, 8.5)]);
        }
        7 => theme::paint_text_fit(ui, c, "&%", 14.0, color, 24.0),
        _ => {
            line(&[(-7.0, 9.0), (-7.0, -8.0), (7.0, -8.0), (4.0, -3.0), (7.0, 2.0), (-7.0, 2.0)]);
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
