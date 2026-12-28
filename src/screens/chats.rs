//! Aba "Conversas", no estilo do WhatsApp: lista de conversas e tela de chat.

use eframe::egui::{
    self, vec2, CornerRadius, FontId, Frame, Key, Margin, Modal, Panel,
    RichText, ScrollArea, Sense, Ui,
};

use crate::{
    anim,
    app::CallMeApp,
    data::{self, Chat, Message, Profile},
    net,
    platform,
    screens::groups::group_id,
    theme::{self, Icon},
};

impl CallMeApp {
    pub fn ui_chats(&mut self, ui: &mut Ui) {
        if let Some(id) = self.chat.open {
            if self.store.chats.iter().any(|c| c.id == id) {
                self.ui_chat_view(ui, id);
                return;
            }
            self.chat.open = None;
        }

        let name = self.store.profile.as_ref().map(|p| p.name.clone()).unwrap_or_default();
        let title = format!("Olá, {name}");
        self.header(ui, &title);
        if let Some(status) = &self.net_status {
            Panel::top("net_status")
                .show_separator_line(false)
                .frame(Frame::new().fill(theme::SURFACE).inner_margin(Margin::symmetric(18, 8)))
                .show(ui, |ui| {
                    ui.add(egui::Label::new(theme::muted(status.clone())).wrap());
                });
        }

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
                        ui.add_space(8.0);
                        let w = ui.available_width() - 28.0;
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            theme::pill_input(ui, "chat_filter", &mut self.chat.filter, "Pesquisar", w, 46.0, 30);
                        });
                        ui.add_space(6.0);
                        let filter = self.chat.filter.trim().trim_start_matches('@').to_lowercase();
                        order.retain(|&i| {
                            let c = &self.store.chats[i];
                            c.name.to_lowercase().contains(&filter) || c.peer.to_lowercase().contains(&filter)
                        });
                        for (pos, i) in order.into_iter().enumerate() {
                            let chat = &self.store.chats[i];
                            let photo = chat.photo.as_deref().map(|p| self.media_path(p, "jpg"));
                            if anim::reveal(ui, self.entered, pos + 1, |ui| chat_row(ui, chat, photo.as_deref())).clicked() {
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
            self.chat.searching = false;
            self.chat.find_error = None;
        }
        if let Some(id) = open {
            self.leave_chat();
            self.chat.open = Some(id);
        }
        self.new_chat_dialog(ui);
        self.ui_group_dialog(ui);
    }

    fn new_chat_dialog(&mut self, ui: &mut Ui) {
        if !self.chat.new_dialog {
            return;
        }
        let mut create = false;
        let mut cancel = false;
        let mut group = false;
        let width = (ui.ctx().content_rect().width() - 64.0).min(300.0);
        let modal = Modal::new(egui::Id::NULL.with("new_chat")).show(ui.ctx(), |ui| {
            ui.set_width(width);
            ui.label(RichText::new("Nova conversa").size(22.0).strong());
            ui.add_space(6.0);
            ui.label(theme::muted("Digite o @usuário da pessoa (o mesmo da web)."));
            ui.add_space(8.0);
            let r = theme::pill_input(ui, "new_chat_name", &mut self.chat.new_name, "@usuário", width, 50.0, 30);
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                create = true;
            } else if anim::progress(ui.ctx(), self.chat.dialog_since, 0.3) < 1.0 {
                r.request_focus();
            }
            if r.changed() {
                self.chat.find_error = None;
            }
            if self.chat.searching {
                ui.label(theme::muted("Procurando…"));
            } else if let Some(e) = &self.chat.find_error {
                ui.label(theme::muted(e));
            }
            ui.add_space(8.0);
            if theme::pill_button_colored(ui, "Novo grupo", width, 46.0, true, theme::SURFACE_HI, theme::TEXT).clicked() {
                group = true;
            }
            ui.add_space(6.0);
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
        if group {
            self.chat.new_dialog = false;
            self.open_group_dialog(None);
        }
        let name = self.chat.new_name.trim().to_string();
        if create && !name.is_empty() && !self.chat.searching {
            self.chat.searching = true;
            self.chat.find_error = None;
            self.command(net::Command::Find(name));
        }
    }

    /// Abre a conversa com a pessoa encontrada, criando-a se preciso.
    pub fn open_contact(&mut self, user: Profile) {
        let i = self.chat_with(&user.username, Some(&user));
        let id = self.store.chats[i].id;
        if let Some(p) = &user.photo {
            self.fetch(p, "jpg");
        }
        self.chat.new_dialog = false;
        self.leave_chat();
        self.chat.open = Some(id);
        self.mark_dirty();
    }

    fn ui_chat_view(&mut self, ui: &mut Ui, id: u64) {
        let Some(idx) = self.store.chats.iter().position(|c| c.id == id) else {
            self.chat.open = None;
            return;
        };
        let name = self.store.chats[idx].name.clone();
        let gid = group_id(&self.store.chats[idx].peer);
        let subtitle = match gid.and_then(|g| self.group(g)) {
            Some(g) if g.out => "Você saiu deste grupo".to_string(),
            Some(g) => format!("{} participantes · toque para ver", g.members.len()),
            None => format!("@{}", self.store.chats[idx].peer),
        };
        let photo = self.store.chats[idx].photo.as_deref().map(|p| self.media_path(p, "jpg"));
        let mut back = false;
        let mut info = false;
        let peer = self.store.chats[idx].peer.clone();
        Panel::top("chat_header")
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(10, 8)))
            .show(ui, |ui| {
                let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 98.0), Sense::hover());
                let button = |x: f32| egui::Rect::from_center_size(egui::pos2(x, area.top() + 24.0), vec2(48.0, 48.0));
                let left = button(area.left() + 24.0);
                let right = button(area.right() - 24.0);
                back = ui.put(left, |ui: &mut Ui| theme::icon_button(ui, Icon::Back, 48.0, Some(theme::SURFACE_HI), theme::TEXT)).clicked();
                let more = ui.interact(right, ui.id().with("more"), Sense::click());
                ui.painter().circle_filled(right.center(), 24.0, theme::SURFACE_HI);
                for dx in [-7.0, 0.0, 7.0] {
                    ui.painter().circle_filled(right.center() + vec2(dx, 0.0), 2.2, theme::TEXT);
                }
                let max_w = (area.width() - 120.0).min(240.0);
                let pill = egui::Rect::from_center_size(egui::pos2(area.center().x, area.top() + 70.0), vec2(max_w, 54.0));
                ui.painter().rect_filled(pill, CornerRadius::same(24), theme::SURFACE_HI);
                theme::paint_name(ui, egui::pos2(pill.center().x, pill.top() + 19.0), &name, &peer, 18.0, max_w - 20.0);
                theme::paint_text_fit(ui, egui::pos2(pill.center().x, pill.top() + 40.0), &subtitle, 12.0, theme::MUTED, max_w - 16.0);
                let av = egui::Rect::from_center_size(egui::pos2(area.center().x, area.top() + 24.0), vec2(48.0, 48.0));
                theme::paint_avatar(ui, av, &name, photo.as_deref());
                let tap = ui.interact(pill.union(av), ui.id().with("peer"), Sense::click());
                info = more.clicked() || tap.clicked();
            });

        let blocked = gid.and_then(|g| self.group(g)).and_then(|g| match (g.out, g.send_admins && !g.admin) {
            (true, _) => Some("Você não participa mais deste grupo."),
            (_, true) => Some("Só admins podem enviar mensagens."),
            _ => None,
        });
        match blocked {
            Some(text) => {
                Panel::bottom("chat_blocked")
                    .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(12, 14)))
                    .show(ui, |ui| ui.vertical_centered(|ui| ui.label(theme::muted(text))));
            }
            None => self.ui_composer(ui, idx),
        }

        let mut menu = None;
        let mut play = None;
        let mut open: Option<String> = None;
        let mut sheet = None;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(10, 0)))
            .show(ui, |ui| {
                let chat = &self.store.chats[idx];
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.add_space(8.0);
                        if gid.is_none() {
                            if let Some(tips) = contact_intro(ui, &name, &chat.peer, photo.as_deref()) {
                                sheet = Some(tips);
                            }
                        }
                        if chat.messages.is_empty() {
                            ui.vertical_centered(|ui| {
                                ui.label(theme::muted("Escreva a primeira mensagem."));
                                ui.label(RichText::new("Somem deste aparelho após 7 dias.").size(13.0).color(theme::MUTED));
                            });
                        }
                        let count = chat.messages.len();
                        let sent = self.chat.sent.filter(|s| s.0 == id).map(|s| s.1);
                        for (i, m) in chat.messages.iter().enumerate() {
                            // A mensagem recém-enviada "salta" para o lugar.
                            let pop = sent.filter(|_| i + 1 == count);
                            // Ao abrir a conversa, as últimas entram em cascata.
                            let order = (i + 8).saturating_sub(count);
                            let playing = m
                                .audio
                                .as_ref()
                                .filter(|a| self.chat.playing.as_ref() == Some(&a.path))
                                .map(|a| platform::play_pos() as f32 / (if a.secs == 0 { 60 } else { a.secs } * 1000) as f32);
                            if m.system {
                                let text = self.system_text(&m.author, &m.text);
                                ui.vertical_centered(|ui| ui.label(RichText::new(text).size(12.5).color(theme::MUTED)));
                                ui.add_space(4.0);
                                continue;
                            }
                            if gid.is_some() && !m.from_me {
                                ui.label(RichText::new(self.name_of(&m.author)).size(12.5).strong().color(theme::MUTED));
                            }
                            let tap = if order > 0 && pop.is_none() {
                                anim::reveal(ui, self.entered, order, |ui| bubble(ui, m, None, playing))
                            } else {
                                bubble(ui, m, pop, playing)
                            };
                            match tap {
                                Some(Tap::Menu) if m.from_me => menu = Some(m.id.clone()),
                                Some(Tap::Play) => play = m.audio.as_ref().map(|a| a.path.clone()),
                                Some(Tap::Open) => open = m.photo.clone(),
                                _ => {}
                            }
                        }
                        ui.add_space(6.0);
                    });
            });

        if menu.is_some() && self.chat.rec.is_none() {
            self.chat.menu = menu;
            self.chat.emoji_open = false;
        }
        if let Some(path) = open {
            let _ = platform::open_media(&path, false);
        }
        if let Some(path) = play {
            self.toggle_audio(path);
        }
        if self.chat.playing.is_some() {
            if platform::play_pos() < 0 {
                self.chat.playing = None;
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
        }
        self.message_menu(ui, idx);
        if sheet.is_some() {
            self.chat.sheet = sheet;
        }
        if info {
            match gid {
                Some(_) => self.open_group_dialog(gid),
                None => self.chat.sheet = Some(false),
            }
        }
        if let Some(tips) = self.chat.sheet {
            let modal = Modal::new(egui::Id::new("contact_sheet")).show(ui.ctx(), |ui| {
                ui.set_width(260.0);
                ui.vertical_centered(|ui| {
                    if tips {
                        ui.label(RichText::new("Dicas de segurança").size(20.0).strong());
                        ui.add_space(8.0);
                        ui.label("Nunca envie sua senha ou códigos. Desconfie de pedidos de dinheiro e de links de quem você não conhece.");
                    } else {
                        theme::avatar(ui, &name, photo.as_deref(), 200.0);
                        ui.label(RichText::new(&name).size(20.0).strong());
                        ui.label(theme::muted(format!("@{peer}")));
                    }
                    ui.add_space(8.0);
                    ui.button("Fechar").clicked()
                })
                .inner
            });
            if modal.inner || modal.should_close() {
                self.chat.sheet = None;
            }
        }
        self.ui_group_dialog(ui);
        if back {
            self.leave_chat();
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
    theme::paint_avatar(ui, av, &chat.name, photo);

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
    let badge = if chat.peer == theme::OWNER { 23.0 } else { 0.0 };
    let max_name = right - x - tw - 10.0 - badge;
    theme::paint_text_clipped(
        ui,
        egui::pos2(x, rect.top() + 13.0),
        &chat.name,
        FontId::proportional(18.0),
        theme::TEXT,
        max_name,
    );
    if badge > 0.0 {
        let w = ui.painter().layout_no_wrap(chat.name.clone(), FontId::proportional(18.0), theme::TEXT).size().x;
        theme::paint_verified(ui, egui::pos2(x + w.min(max_name) + 14.0, rect.top() + 24.0), 17.0);
    }
    let preview = match last {
        Some(m) if m.system => "Atualização do grupo".to_string(),
        Some(m) => {
            let body = if m.audio.is_some() { "🎤 Áudio" } else if m.photo.is_some() { "📷 Foto" } else { m.text.as_str() };
            if m.from_me {
                format!("Você: {body}")
            } else {
                body.to_string()
            }
        }
        None => "Toque para escrever".to_string(),
    }
    // Mensagens com várias linhas aparecem numa só.
    .replace('\n', " ");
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

/// Cartão do contato no topo da conversa. Devolve a folha que foi pedida.
fn contact_intro(ui: &mut Ui, name: &str, peer: &str, photo: Option<&str>) -> Option<bool> {
    let mut open = None;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 292.0), Sense::hover());
    let mid = rect.center().x;
    let av = egui::Rect::from_center_size(egui::pos2(mid, rect.top() + 80.0), vec2(148.0, 148.0));
    theme::paint_avatar(ui, av, name, photo);
    theme::paint_name(ui, egui::pos2(mid, rect.top() + 178.0), name, peer, 24.0, rect.width() - 30.0);
    theme::paint_text_fit(ui, egui::pos2(mid, rect.top() + 206.0), &format!("@{peer}"), 15.0, theme::MUTED, rect.width() - 30.0);
    let items = [(Icon::Person, "Perfil", false), (Icon::Info, "Dicas de segurança", true)];
    for (i, (icon, label, tips)) in items.into_iter().enumerate() {
        let c = egui::pos2(mid + if i == 0 { -80.0 } else { 80.0 }, rect.top() + 246.0);
        let hit = egui::Rect::from_center_size(c + vec2(0.0, 8.0), vec2(150.0, 60.0));
        if ui.interact(hit, ui.id().with(("intro", i)), Sense::click()).clicked() {
            open = Some(tips);
        }
        theme::paint_icon(ui, icon, c, 26.0, theme::TEXT);
        theme::paint_text_fit(ui, c + vec2(0.0, 28.0), label, 13.0, theme::TEXT, 150.0);
    }
    open
}

enum Tap {
    Menu,
    Play,
    Open,
}

/// `playing` é o avanço (0 a 1) quando o áudio desta mensagem está tocando.
fn bubble(ui: &mut Ui, m: &Message, pop: Option<f64>, playing: Option<f32>) -> Option<Tap> {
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
    let mut stamp = data::time_ago(m.ts);
    if m.pending {
        stamp = "enviando…".to_string();
    }
    if m.failed {
        stamp = "não enviada".to_string();
    }
    if m.edited {
        stamp = format!("editada · {stamp}");
    }
    if let Some(a) = m.audio.as_ref().filter(|a| a.secs > 0) {
        stamp = format!("{} · {stamp}", clock(a.secs));
    }
    let time = ui
        .painter()
        .layout_no_wrap(stamp, FontId::proportional(11.0), time_color);
    // Só carrega a foto depois que o arquivo chegou (o egui guarda a falha em cache).
    let photo = m.photo.as_ref().filter(|p| std::path::Path::new(p).exists()).map(|p| egui::Image::new(theme::photo_uri(p)));
    let max_photo = vec2(max_text_w.min(240.0), 320.0);
    let body = match m.audio {
        Some(_) => vec2(max_text_w.min(220.0), 36.0),
        None if m.photo.is_some() => photo
            .as_ref()
            .and_then(|i| i.load_and_calc_size(ui, max_photo))
            .unwrap_or(vec2(max_photo.x, 200.0)),
        None => text.size(),
    };
    let w = body.x.max(time.size().x) + 26.0;
    let h = body.y + time.size().y + 8.0 + 14.0;

    let (row, _) = ui.allocate_exact_size(vec2(avail, h), Sense::hover());
    let rect = if m.from_me {
        egui::Rect::from_min_size(egui::pos2(row.right() - w, row.top()), vec2(w, h))
    } else {
        egui::Rect::from_min_size(row.min, vec2(w, h))
    };
    let resp = ui.interact(rect, ui.next_auto_id(), Sense::click());
    ui.skip_ahead_auto_ids(1);
    let radius = if m.from_me {
        CornerRadius { nw: 18, ne: 18, sw: 18, se: 4 }
    } else {
        CornerRadius { nw: 18, ne: 18, sw: 4, se: 18 }
    };
    let fill = if m.from_me { theme::BUBBLE_ME } else { theme::BUBBLE_THEM };
    let grow = pop.map(|s| anim::spring(anim::progress(ui.ctx(), s, 0.6)));
    let start = anim::mark(ui);
    ui.painter().rect_filled(rect, radius, fill);
    if let Some(a) = &m.audio {
        let c = rect.min + vec2(27.0, 25.0);
        let icon = if playing.is_some() { Icon::Pause } else { Icon::Play };
        theme::paint_icon(ui, icon, c, 18.0, text_color);
        let waves = egui::Rect::from_min_max(
            rect.min + vec2(48.0, 9.0),
            egui::pos2(rect.right() - 13.0, rect.top() + 41.0),
        );
        theme::paint_waves(ui, waves, &a.levels, playing.unwrap_or(1.0), text_color);
    } else if m.photo.is_some() {
        if let Some(img) = &photo {
            img.clone().corner_radius(CornerRadius::same(12)).paint_at(ui, egui::Rect::from_min_size(rect.min + vec2(13.0, 7.0), body));
        }
    } else {
        ui.painter()
            .galley(rect.min + vec2(13.0, 7.0), text.clone(), text_color);
    }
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
    if resp.long_touched() || resp.secondary_clicked() {
        Some(Tap::Menu)
    } else if resp.clicked() && m.audio.is_some() {
        Some(Tap::Play)
    } else if resp.clicked() && m.photo.is_some() {
        Some(Tap::Open)
    } else {
        None
    }
}

pub fn clock(secs: u32) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}
