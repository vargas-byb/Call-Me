//! Aba "Conversas", no estilo do WhatsApp: lista de conversas e tela de chat.

use eframe::egui::{
    self, vec2, CornerRadius, FontId, Frame, Key, Margin, Modal, Panel,
    RichText, ScrollArea, Sense, Ui,
};

use crate::{
    anim,
    app::CallMeApp,
    data::{self, Chat, Message},
    platform,
    theme::{self, Icon},
};

const EMOJIS: &str = "😀😁😂😃😄😅😆😉😊😋😎😍😘😗😙😚😐😑😶😏😣😥😮😯😪😫😴😌😛😜😝😒😓😔😕😲😖😞😟😤😢😭😦😧😨😩😬😰😱😳😵😡😠😷😇😈👍👎👌👊✊✌✋👏🙌🙏💪👀❤💔💕💖💙💚💛💜🔥✨⭐🌟🎉🎊🎁🎂☕🍕🍔🍺⚽🏀🎮🎵🎶📷📱💻🚗✈🏠🌞🌙☔🐶🐱💯✅❌❓❗";

impl CallMeApp {
    pub fn ui_chats(&mut self, ui: &mut Ui) {
        if let Some(id) = self.chat.open {
            if self.store.chats.iter().any(|c| c.id == id) {
                self.ui_chat_view(ui, id);
                return;
            }
            self.chat.open = None;
        }

        let title = format!("Olá, {}", self.store.me());
        self.header(ui, &title);

        let mut open = None;
        let area = egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG))
            .show(ui, |ui| {
                if self.store.chats.is_empty() {
                    ui.add_space((ui.available_height() * 0.25).max(20.0));
                    ui.vertical_centered(|ui| {
                        theme::big_icon(ui, Icon::Chat, 64.0, theme::MUTED);
                        ui.add_space(8.0);
                        ui.label(RichText::new("Nenhuma conversa ainda").size(20.0).strong());
                        ui.label(theme::muted("Toque no + para começar uma nova conversa."));
                    });
                } else {
                    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        // Mais recentes primeiro.
                        let mut order: Vec<usize> = (0..self.store.chats.len()).collect();
                        order.sort_by_key(|&i| {
                            std::cmp::Reverse(
                                self.store.chats[i].messages.last().map(|m| m.ts).unwrap_or(0),
                            )
                        });
                        for (pos, i) in order.into_iter().enumerate() {
                            let chat = &self.store.chats[i];
                            if anim::reveal(ui, self.entered, pos + 1, |ui| chat_row(ui, chat)).clicked() {
                                open = Some(chat.id);
                            }
                        }
                        ui.add_space(90.0);
                    });
                }
                ui.max_rect()
            })
            .inner;

        if !self.in_transition() && theme::fab(ui, "fab_chats", area, self.entered) {
            self.chat.new_dialog = true;
            self.chat.dialog_since = anim::now(ui.ctx());
            self.chat.new_name.clear();
        }
        if let Some(id) = open {
            self.chat.open = Some(id);
            self.chat.draft.clear();
        }
        self.new_chat_dialog(ui);
    }

    fn start_recording(&mut self, now: f64) {
        let dir = self.data_dir.join("media");
        let path = dir.join(format!("a{}-{}.m4a", data::now(), self.store.new_id()));
        let path = path.to_string_lossy().into_owned();
        let result = std::fs::create_dir_all(&dir)
            .map_err(|e| e.to_string())
            .and_then(|_| platform::start_recording(&path));
        match result {
            Ok(()) => {
                self.chat.recording = Some((path, now));
                self.chat.emoji = false;
                self.chat.status = None;
            }
            Err(e) => self.chat.status = Some(e),
        }
    }

    pub fn cancel_recording(&mut self) {
        if let Some((path, _)) = self.chat.recording.take() {
            platform::stop_recording();
            data::remove_media_file(&path);
        }
    }

    pub fn leave_chat(&mut self) {
        self.cancel_recording();
        platform::stop_audio();
        self.chat.emoji = false;
        self.chat.status = None;
        self.chat.open = None;
    }

    fn new_chat_dialog(&mut self, ui: &mut Ui) {
        if !self.chat.new_dialog {
            return;
        }
        let mut create = false;
        let mut cancel = false;
        let width = (ui.ctx().content_rect().width() - 64.0).min(300.0);
        let modal = Modal::new(egui::Id::NULL.with("new_chat")).show(ui.ctx(), |ui| {
            ui.set_width(width);
            ui.label(RichText::new("Nova conversa").size(22.0).strong());
            ui.add_space(6.0);
            ui.label(theme::muted("Com quem você quer conversar?"));
            ui.add_space(8.0);
            let r = theme::pill_input(ui, "new_chat_name", &mut self.chat.new_name, "Nome do contato", width, 50.0, 30);
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                create = true;
            } else if anim::progress(ui.ctx(), self.chat.dialog_since, 0.3) < 1.0 {
                r.request_focus();
            }
            ui.add_space(8.0);
            let bw = (width - ui.spacing().item_spacing.x) / 2.0;
            ui.horizontal(|ui| {
                if theme::pill_button_colored(ui, "Cancelar", bw, 46.0, true, theme::SURFACE_HI, theme::TEXT)
                    .clicked()
                {
                    cancel = true;
                }
                if theme::pill_button(ui, "Criar", bw, 46.0, !self.chat.new_name.trim().is_empty()).clicked() {
                    create = true;
                }
            });
        });
        theme::pop_in(ui.ctx(), modal.response.layer_id, modal.response.rect, self.chat.dialog_since);
        if modal.backdrop_response.clicked() {
            cancel = true;
        }
        if cancel {
            self.chat.new_dialog = false;
        }
        if create && !self.chat.new_name.trim().is_empty() {
            let id = self.store.new_id();
            self.store.chats.push(Chat {
                id,
                name: self.chat.new_name.trim().to_string(),
                messages: Vec::new(),
            });
            self.chat.new_dialog = false;
            self.chat.open = Some(id);
            self.chat.draft.clear();
            self.mark_dirty();
        }
    }

    fn ui_chat_view(&mut self, ui: &mut Ui, id: u64) {
        let Some(idx) = self.store.chats.iter().position(|c| c.id == id) else {
            self.chat.open = None;
            return;
        };
        let name = self.store.chats[idx].name.clone();

        let mut back = false;
        Panel::top("chat_header")
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(8, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if theme::icon_button(ui, Icon::Back, 44.0, None, theme::TEXT).clicked() {
                        back = true;
                    }
                    theme::avatar(ui, &name, None, 40.0);
                    ui.add(egui::Label::new(RichText::new(&name).size(19.0).strong()).truncate());
                });
                let r = ui.max_rect();
                ui.painter().hline(
                    r.x_range().expand(8.0),
                    r.bottom() + 8.0,
                    egui::Stroke::new(1.0, theme::DIVIDER),
                );
            });

        let mut send = false;
        let mut voice = None;
        if self.chat.emoji {
            Panel::bottom("emoji_panel")
                .show_separator_line(false)
                .frame(Frame::new().fill(theme::SURFACE).inner_margin(Margin::same(8)))
                .show(ui, |ui| {
                    ScrollArea::vertical().max_height(210.0).min_scrolled_height(210.0).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                            for c in EMOJIS.chars() {
                                if !ui.fonts_mut(|f| f.has_glyph(&FontId::proportional(28.0), c)) {
                                    continue;
                                }
                                let b = egui::Button::new(RichText::new(c.to_string()).size(28.0)).frame(false);
                                if ui.add_sized(vec2(44.0, 44.0), b).clicked() {
                                    self.chat.draft.push(c);
                                }
                            }
                        });
                    });
                });
        }

        Panel::bottom("chat_input")
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(10, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some((path, since)) = self.chat.recording.clone() {
                        if theme::icon_button(ui, Icon::Trash, 44.0, None, theme::DANGER).clicked() {
                            self.cancel_recording();
                            return;
                        }
                        let secs = (anim::now(ui.ctx()) - since).max(0.0) as u32;
                        let w = ui.available_width() - 48.0 - ui.spacing().item_spacing.x;
                        let (rect, _) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
                        let blink = (anim::now(ui.ctx()) * 4.0).sin() as f32 * 0.35 + 0.65;
                        ui.painter().circle_filled(rect.left_center() + vec2(16.0, 0.0), 6.0, theme::DANGER.gamma_multiply(blink));
                        ui.painter().text(
                            rect.left_center() + vec2(32.0, 0.0),
                            egui::Align2::LEFT_CENTER,
                            format!("Gravando {}:{:02}", secs / 60, secs % 60),
                            FontId::proportional(16.0),
                            theme::TEXT,
                        );
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
                        if theme::icon_button(ui, Icon::Send, 48.0, Some(theme::ACCENT), theme::ON_ACCENT).clicked() {
                            self.chat.recording = None;
                            if platform::stop_recording() {
                                voice = Some((path, secs.max(1)));
                            } else {
                                data::remove_media_file(&path);
                                self.chat.status = Some("Áudio muito curto.".into());
                            }
                        }
                        return;
                    }
                    let face = if self.chat.emoji { theme::ACCENT } else { theme::MUTED };
                    let toggle = theme::icon_button(ui, Icon::Smile, 44.0, None, face).clicked();
                    let w = ui.available_width() - 48.0 - ui.spacing().item_spacing.x;
                    let r = theme::pill_input(ui, "chat_draft", &mut self.chat.draft, "Mensagem", w, 48.0, 2000);
                    if toggle {
                        self.chat.emoji = !self.chat.emoji;
                        r.surrender_focus();
                    } else if r.gained_focus() {
                        self.chat.emoji = false;
                    }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    let can = !self.chat.draft.trim().is_empty();
                    let icon = if can { Icon::Send } else { Icon::Mic };
                    let clicked = theme::icon_button(ui, icon, 48.0, Some(theme::ACCENT), theme::ON_ACCENT).clicked();
                    if can && (clicked || enter) {
                        send = true;
                        r.request_focus();
                    } else if clicked {
                        self.start_recording(anim::now(ui.ctx()));
                    }
                });
                if let Some(msg) = &self.chat.status {
                    ui.label(RichText::new(msg).size(13.0).color(theme::MUTED));
                }
            });

        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(10, 0)))
            .show(ui, |ui| {
                let chat = &self.store.chats[idx];
                if chat.messages.is_empty() {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        ui.label(theme::muted("Escreva a primeira mensagem."));
                        ui.label(
                            RichText::new("As mensagens ficam salvas só neste aparelho por enquanto.")
                                .size(13.0)
                                .color(theme::MUTED),
                        );
                    });
                }
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.add_space(8.0);
                        let count = chat.messages.len();
                        let sent = self.chat.sent.filter(|s| s.0 == id).map(|s| s.1);
                        for (i, m) in chat.messages.iter().enumerate() {
                            // A mensagem recém-enviada "salta" para o lugar.
                            let pop = sent.filter(|_| i + 1 == count);
                            // Ao abrir a conversa, as últimas entram em cascata.
                            let order = (i + 8).saturating_sub(count);
                            if order > 0 && pop.is_none() {
                                anim::reveal(ui, self.entered, order, |ui| bubble(ui, m, None));
                            } else {
                                bubble(ui, m, pop);
                            }
                        }
                        ui.add_space(6.0);
                    });
            });

        if send {
            let text = std::mem::take(&mut self.chat.draft).trim().to_string();
            self.store.chats[idx].messages.push(Message {
                from_me: true,
                text,
                ts: data::now(),
                audio: None,
                secs: 0,
            });
            self.chat.sent = Some((id, anim::now(ui.ctx())));
            self.mark_dirty();
            ui.ctx().request_repaint();
        }
        if let Some((path, secs)) = voice {
            self.store.chats[idx].messages.push(Message {
                from_me: true,
                text: String::new(),
                ts: data::now(),
                audio: Some(path),
                secs,
            });
            self.chat.sent = Some((id, anim::now(ui.ctx())));
            self.mark_dirty();
        }
        if back {
            self.leave_chat();
        }
    }
}

fn chat_row(ui: &mut Ui, chat: &Chat) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::click());
    let glow = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("glow"), resp.is_pointer_button_down_on(), 0.15);
    if glow > 0.0 {
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, theme::SURFACE_HI.gamma_multiply(glow));
    }
    let av = egui::Rect::from_center_size(rect.left_center() + vec2(16.0 + 26.0, 0.0), vec2(52.0, 52.0));
    theme::paint_avatar(ui, av, &chat.name, None);

    let x = av.right() + 14.0;
    let right = rect.right() - 16.0;
    ui.painter().hline(
        egui::Rangef::new(x, rect.right()),
        rect.bottom() - 0.5,
        egui::Stroke::new(1.0, theme::DIVIDER),
    );
    let last = chat.messages.last();
    let time = last.map(|m| data::time_ago(m.ts)).unwrap_or_default();

    let time_galley = ui
        .painter()
        .layout_no_wrap(time, FontId::proportional(12.5), theme::MUTED);
    let tw = time_galley.size().x;
    ui.painter().galley(
        egui::pos2(right - tw, rect.top() + 16.0),
        time_galley,
        theme::MUTED,
    );
    theme::paint_text_clipped(
        ui,
        egui::pos2(x, rect.top() + 13.0),
        &chat.name,
        FontId::proportional(18.0),
        theme::TEXT,
        right - x - tw - 10.0,
    );
    let preview = match last {
        Some(m) if m.audio.is_some() => format!("Áudio {}:{:02}", m.secs / 60, m.secs % 60),
        Some(m) if m.from_me => format!("Você: {}", m.text),
        Some(m) => m.text.clone(),
        None => "Toque para escrever".to_string(),
    };
    theme::paint_text_clipped(
        ui,
        egui::pos2(x, rect.top() + 41.0),
        &preview,
        FontId::proportional(15.0),
        theme::MUTED,
        right - x,
    );
    resp
}

fn voice_bubble(ui: &mut Ui, m: &Message, path: &str) {
    let w = (ui.available_width() * 0.72).min(280.0);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::hover());
    let x = if m.from_me { row.right() - w } else { row.left() };
    let rect = egui::Rect::from_min_size(egui::pos2(x, row.top()), vec2(w, 62.0));
    ui.painter().rect_filled(rect, CornerRadius::same(18), if m.from_me { theme::BUBBLE_ME } else { theme::BUBBLE_THEM });
    let c = rect.left_center() + vec2(28.0, 0.0);
    theme::paint_icon(ui, Icon::Play, c, 20.0, theme::TEXT);
    let start = rect.left() + 54.0;
    let bars = ((w - 70.0) / 6.0) as usize;
    let seed = m.ts as usize;
    for i in 0..bars {
        let h = 5.0 + ((i * 7 + seed) * 13 % 19) as f32;
        let bar = egui::Rect::from_center_size(egui::pos2(start + i as f32 * 6.0, rect.center().y - 5.0), vec2(3.0, h));
        ui.painter().rect_filled(bar, CornerRadius::same(2), theme::TEXT.gamma_multiply(0.6));
    }
    ui.painter().text(
        egui::pos2(start, rect.bottom() - 6.0),
        egui::Align2::LEFT_BOTTOM,
        format!("{}:{:02} · {}", m.secs / 60, m.secs % 60, data::time_ago(m.ts)),
        FontId::proportional(11.0),
        theme::TEXT.gamma_multiply(0.7),
    );
    if ui.interact(rect, ui.scope_id().with(("voice", path)), Sense::click()).clicked() {
        platform::play_audio(path);
    }
    ui.add_space(4.0);
}

fn bubble(ui: &mut Ui, m: &Message, pop: Option<f64>) {
    if let Some(path) = &m.audio {
        voice_bubble(ui, m, path);
        return;
    }
    let avail = ui.available_width();
    let max_text_w = (avail * 0.78 - 26.0).max(60.0);
    let (text_color, time_color) = if m.from_me {
        (theme::BUBBLE_ME_TEXT, egui::Color32::from_gray(180))
    } else {
        (theme::TEXT, theme::MUTED)
    };
    let text = ui
        .painter()
        .layout(m.text.clone(), FontId::proportional(17.0), text_color, max_text_w);
    let time = ui.painter().layout_no_wrap(
        data::time_ago(m.ts),
        FontId::proportional(11.0),
        time_color,
    );
    let inner_w = text.size().x.max(time.size().x);
    let w = inner_w + 26.0;
    let h = text.size().y + time.size().y + 8.0 + 14.0;

    let (row, _) = ui.allocate_exact_size(vec2(avail, h), Sense::hover());
    let rect = if m.from_me {
        egui::Rect::from_min_size(egui::pos2(row.right() - w, row.top()), vec2(w, h))
    } else {
        egui::Rect::from_min_size(row.min, vec2(w, h))
    };
    let radius = if m.from_me {
        CornerRadius { nw: 18, ne: 18, sw: 18, se: 4 }
    } else {
        CornerRadius { nw: 18, ne: 18, sw: 4, se: 18 }
    };
    let fill = if m.from_me { theme::BUBBLE_ME } else { theme::BUBBLE_THEM };
    let grow = pop.map(|s| anim::spring(anim::progress(ui.ctx(), s, 0.6)));
    let start = anim::mark(ui);
    ui.painter().rect_filled(rect, radius, fill);
    ui.painter()
        .galley(rect.min + vec2(13.0, 7.0), text.clone(), text_color);
    ui.painter().galley(
        egui::pos2(rect.right() - 13.0 - time.size().x, rect.bottom() - 7.0 - time.size().y),
        time,
        time_color,
    );
    if let Some(g) = grow.filter(|g| *g != 1.0) {
        let end = anim::mark(ui);
        anim::transform(ui, start, end, anim::scale_about(rect.right_bottom(), 0.3 + 0.7 * g));
    }
    ui.add_space(4.0);
}
