//! Aba "Conversas", no estilo do WhatsApp: lista de conversas e tela de chat.

use eframe::egui::{
    self, vec2, CornerRadius, FontId, Frame, Key, Margin, Modal, Panel,
    RichText, ScrollArea, Sense, Ui,
};

use crate::{
    anim,
    app::CallMeApp,
    data::{self, Chat, Message},
    net::{Job, Reply},
    theme::{self, Icon},
};

impl CallMeApp {
    pub fn ui_chats(&mut self, ui: &mut Ui) {
        if let Some(peer) = self.chat.open.clone() {
            if let Some(i) = self.store.chats.iter().position(|c| c.peer.username == peer) {
                self.ui_chat_view(ui, i);
                return;
            }
            self.chat.open = None;
        }

        let title = format!("Olá, {}", self.store.me().name);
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
                            let photo = self.store.chats[i].peer.photo.clone();
                            let photo = photo.and_then(|id| self.media_file(&id, false));
                            let chat = &self.store.chats[i];
                            if anim::reveal(ui, self.entered, pos + 1, |ui| chat_row(ui, chat, photo.as_deref())).clicked() {
                                open = Some(chat.peer.username.clone());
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
            self.chat.error = None;
        }
        if let Some(peer) = open {
            self.chat.open = Some(peer);
            self.chat.draft.clear();
        }
        self.new_chat_dialog(ui);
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
            ui.label(theme::muted("Qual o usuário da pessoa?"));
            ui.add_space(8.0);
            let r = theme::pill_input(ui, "new_chat_name", &mut self.chat.new_name, "Usuário", width, 50.0, 21);
            if ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                create = true;
            } else if anim::progress(ui.ctx(), self.chat.dialog_since, 0.3) < 1.0 {
                r.request_focus();
            }
            if let Some(e) = &self.chat.error {
                ui.label(RichText::new(e).color(theme::DANGER));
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
        if create {
            // Só letras, números, ponto e _ entram no endereço do pedido.
            let user: String = self
                .chat
                .new_name
                .to_lowercase()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '_')
                .collect();
            if !user.is_empty() {
                self.chat.error = None;
                self.request(Job::Contact, move |api| api.get(&format!("/users?q={user}")).map(Reply::Contact));
            }
        }
    }

    fn ui_chat_view(&mut self, ui: &mut Ui, idx: usize) {
        let peer = self.store.chats[idx].peer.clone();
        let photo = peer.photo.as_deref().and_then(|id| self.media_file(id, false));
        let sending = self.is_busy(Job::Send);

        let mut back = false;
        Panel::top("chat_header")
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(8, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if theme::icon_button(ui, Icon::Back, 44.0, None, theme::TEXT).clicked() {
                        back = true;
                    }
                    theme::avatar(ui, &peer.name, photo.as_deref(), 40.0);
                    ui.add(egui::Label::new(RichText::new(&peer.name).size(19.0).strong()).truncate());
                });
                let r = ui.max_rect();
                ui.painter().hline(
                    r.x_range().expand(8.0),
                    r.bottom() + 8.0,
                    egui::Stroke::new(1.0, theme::DIVIDER),
                );
            });

        let mut send = false;
        Panel::bottom("chat_input")
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(10, 8)))
            .show(ui, |ui| {
                if let Some(e) = &self.chat.error {
                    ui.label(RichText::new(e).size(13.0).color(theme::DANGER));
                }
                ui.horizontal(|ui| {
                    let w = ui.available_width() - 48.0 - ui.spacing().item_spacing.x;
                    let r = theme::pill_input(ui, "chat_draft", &mut self.chat.draft, "Mensagem", w, 48.0, 2000);
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    let can = !sending && !self.chat.draft.trim().is_empty();
                    let fill = if can { theme::ACCENT } else { theme::SURFACE_HI };
                    let fg = if can { theme::ON_ACCENT } else { theme::MUTED };
                    let clicked = theme::icon_button(ui, Icon::Send, 48.0, Some(fill), fg).clicked();
                    if can && (clicked || enter) {
                        send = true;
                        r.request_focus();
                    }
                });
            });

        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(10, 0)))
            .show(ui, |ui| {
                let chat = &self.store.chats[idx];
                if chat.messages.is_empty() {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        ui.label(theme::muted("Escreva a primeira mensagem."));
                    });
                }
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.add_space(8.0);
                        let count = chat.messages.len();
                        let sent = self.chat.sent.as_ref().filter(|s| s.0 == peer.username).map(|s| s.1);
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
            // O rascunho só some quando o servidor confirma o envio.
            let text = self.chat.draft.trim().to_string();
            let to = peer.username.clone();
            self.request(Job::Send, move |api| {
                api.post::<serde_json::Value>("/messages", serde_json::json!({ "to": to, "text": text }))
                    .map(|_| Reply::Sent)
            });
        }
        if back {
            self.chat.open = None;
        }
    }
}

fn chat_row(ui: &mut Ui, chat: &Chat, photo: Option<&str>) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::click());
    let glow = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("glow"), resp.is_pointer_button_down_on(), 0.15);
    if glow > 0.0 {
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, theme::SURFACE_HI.gamma_multiply(glow));
    }
    let av = egui::Rect::from_center_size(rect.left_center() + vec2(16.0 + 26.0, 0.0), vec2(52.0, 52.0));
    theme::paint_avatar(ui, av, &chat.peer.name, photo);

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
        &chat.peer.name,
        FontId::proportional(18.0),
        theme::TEXT,
        right - x - tw - 10.0,
    );
    let preview = match last {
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

fn bubble(ui: &mut Ui, m: &Message, pop: Option<f64>) {
    let avail = ui.available_width();
    let max_text_w = (avail * 0.78 - 26.0).max(60.0);
    let (text_color, time_color) = if m.from_me {
        (theme::BUBBLE_ME_TEXT, egui::Color32::from_gray(110))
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
