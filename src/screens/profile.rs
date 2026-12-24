//! Aba "Você": perfil e configurações, no estilo do WhatsApp.

use eframe::egui::{
    self, vec2, Align, CornerRadius, FontId, Frame, Layout, Margin, Modal, Panel, RichText,
    ScrollArea, Sense, Ui,
};

use crate::{
    anim,
    app::{CallMeApp, PickFor},
    net::Command,
    platform::{self, PickMode},
    theme::{self, Icon},
};

const SCALES: [(&str, f32); 4] = [("Pequeno", 0.9), ("Normal", 1.0), ("Grande", 1.15), ("Enorme", 1.3)];

impl CallMeApp {
    pub fn ui_me(&mut self, ui: &mut Ui) {
        if self.me.editing {
            self.ui_edit_profile(ui);
            return;
        }
        self.header(ui, "Você");
        let mut info = None;

        let mut edit = false;
        let mut new_scale = None;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(16, 0)))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let profile = self.store.profile.clone().unwrap_or_default();

                    // Topo: foto grande, nome e @ no centro.
                    anim::reveal(ui, self.entered, 1, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(14.0);
                            let photo = profile.photo.as_deref().map(|id| self.media_path(id, "jpg"));
                            let av = theme::avatar(ui, &profile.name, photo.as_deref(), 132.0);
                            let plus = av.rect.right_bottom() - vec2(18.0, 18.0);
                            ui.painter().circle_filled(plus, 21.0, theme::BG);
                            ui.painter().circle_filled(plus, 17.0, theme::ACCENT);
                            theme::paint_icon(ui, Icon::Plus, plus, 18.0, theme::ON_ACCENT);
                            let tap = ui.interact(egui::Rect::from_center_size(plus, vec2(40.0, 40.0)), ui.id().with("plus"), Sense::click());
                            edit |= av.clicked() || tap.clicked();
                            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
                            theme::paint_name(ui, r.center(), &profile.name, &profile.username, 28.0, r.width());
                            ui.label(theme::muted(format!("@{}", profile.username)).size(16.0));
                            if !profile.bio.trim().is_empty() {
                                ui.add(egui::Label::new(&profile.bio).wrap());
                            }
                            ui.add_space(20.0);
                        });
                    });

                    let version = option_env!("CALL_ME_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
                    if settings_row(ui, Icon::Person, "Conta", "Foto, nome e bio").clicked() {
                        edit = true;
                    }
                    if settings_row(ui, Icon::Chat, "Conversas", "Histórico neste aparelho").clicked() {
                        info = Some(("Conversas", "As mensagens somem deste aparelho após 7 dias.".to_string()));
                    }
                    if settings_row(ui, Icon::Smile, "Aparência", "Tamanho do texto").clicked() {
                        self.me.appearance = !self.me.appearance;
                    }
                    if self.me.appearance {
                        // Em telas estreitas os botões ficam em duas linhas.
                        let per_row = if ui.available_width() < 300.0 { 2 } else { 4 };
                        let gap = ui.spacing().item_spacing.x;
                        let w = (ui.available_width() - (per_row - 1) as f32 * gap) / per_row as f32;
                        for row in SCALES.chunks(per_row) {
                            ui.horizontal(|ui| {
                                for &(label, value) in row {
                                    let sel = (self.store.scale() - value).abs() < 0.01;
                                    if theme::pill_button_outline(ui, label, w, 40.0, sel).clicked() {
                                        new_scale = Some(value);
                                    }
                                }
                            });
                        }
                    }
                    if settings_row(ui, Icon::Plus, "Convidar amigos", "Compartilhe o Call-Me").clicked() {
                        info = Some(("Convidar amigos", "Mande este endereço para a pessoa:\ncall-me.app.br".to_string()));
                    }
                    if settings_row(ui, Icon::Info, "Atualizações do app", &format!("Versão {version}")).clicked() {
                        info = Some(("Atualizações do app", format!("Você usa a versão {version}.\nA mais nova fica em call-me.app.br")));
                    }
                    if settings_row_color(ui, Icon::Logout, "Sair da conta", "Sua conta continua na web", theme::DANGER).clicked() {
                        self.me.confirm_reset = true;
                        self.me.dialog_since = anim::now(ui.ctx());
                    }
                    ui.add_space(30.0);
                });
            });

        if info.is_some() {
            self.me.info = info;
        }
        if let Some((title, text)) = self.me.info.clone() {
            let modal = Modal::new(egui::Id::NULL.with("me_info")).show(ui.ctx(), |ui| {
                ui.set_width(260.0);
                ui.label(RichText::new(title).size(20.0).strong());
                ui.add_space(6.0);
                ui.label(text);
                ui.add_space(10.0);
                theme::pill_button(ui, "OK", 260.0, 44.0, true).clicked()
            });
            if modal.inner || modal.should_close() {
                self.me.info = None;
            }
        }

        if edit {
            let p = self.store.profile.clone().unwrap_or_default();
            self.me.editing = true;
            self.me.name = p.name;
            self.me.bio = p.bio;
            self.me.photo = None;
            self.me.status = None;
        }
        if let Some(s) = new_scale {
            self.store.text_scale = s;
            self.mark_dirty();
        }
        self.confirm_reset_dialog(ui);
    }

    fn confirm_reset_dialog(&mut self, ui: &mut Ui) {
        if !self.me.confirm_reset {
            return;
        }
        let mut yes = false;
        let mut no = false;
        let width = (ui.ctx().content_rect().width() - 64.0).min(300.0);
        let modal = Modal::new(egui::Id::NULL.with("confirm_reset")).show(ui.ctx(), |ui| {
            ui.set_width(width);
            ui.label(RichText::new("Sair da conta?").size(22.0).strong());
            ui.add_space(6.0);
            ui.add(egui::Label::new(theme::muted(
                "O que está salvo neste aparelho será apagado. Sua conta, mensagens e publicações continuam no Call-Me.",
            )).wrap());
            ui.add_space(10.0);
            let bw = (width - ui.spacing().item_spacing.x) / 2.0;
            ui.horizontal(|ui| {
                if theme::pill_button_colored(ui, "Cancelar", bw, 46.0, true, theme::SURFACE_HI, theme::TEXT).clicked() {
                    no = true;
                }
                if theme::pill_button_colored(ui, "Sair", bw, 46.0, true, egui::Color32::WHITE, egui::Color32::BLACK).clicked() {
                    yes = true;
                }
            });
        });
        theme::pop_in(ui.ctx(), modal.response.layer_id, modal.response.rect, self.me.dialog_since);
        if modal.backdrop_response.clicked() {
            no = true;
        }
        if no {
            self.me.confirm_reset = false;
        }
        if yes {
            self.reset_all();
        }
    }

    fn ui_edit_profile(&mut self, ui: &mut Ui) {
        let name_ok = !self.me.name.trim().is_empty();
        let mut back = false;
        let mut save = false;
        Panel::top("edit_header")
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(8, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if theme::icon_button(ui, Icon::Back, 44.0, None, theme::TEXT).clicked() {
                        back = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(6.0);
                        if theme::pill_button(ui, "Salvar", 96.0, 40.0, name_ok).clicked() {
                            save = true;
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new("Editar perfil").size(19.0).strong()).truncate());
                        });
                    });
                });
            });

        let mut pick = false;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(16, 12)))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let w = ui.available_width();
                    ui.vertical_centered(|ui| {
                        let current = self.store.profile.as_ref().and_then(|p| p.photo.clone()).map(|id| self.media_path(&id, "jpg"));
                        let r = theme::avatar(ui, &self.me.name, self.me.photo.as_deref().or(current.as_deref()), 120.0);
                        ui.add_space(8.0);
                        if r.clicked()
                            || theme::pill_button_colored(ui, "Alterar foto", 160.0, 42.0, true, theme::SURFACE_HI, theme::TEXT).clicked()
                        {
                            pick = true;
                        }
                        if let Some(s) = &self.me.status {
                            ui.add_space(6.0);
                            ui.label(RichText::new(s).color(theme::DANGER));
                        }
                    });
                    ui.add_space(16.0);
                    ui.label(theme::muted("Nome"));
                    theme::pill_input(ui, "edit_name", &mut self.me.name, "Seu nome", w, 52.0, 30);
                    ui.add_space(10.0);
                    ui.label(theme::muted("Bio"));
                    theme::area_input(ui, "edit_bio", &mut self.me.bio, "Conte um pouco sobre você", 3);
                    ui.add_space(30.0);
                });
            });

        if pick {
            self.pick_for = Some(PickFor::Avatar);
            if let Err(e) = platform::request_pick(PickMode::Image, true) {
                self.pick_for = None;
                self.me.status = Some(e);
            }
        }
        if save && name_ok {
            self.me.status = Some("Salvando…".into());
            self.command(Command::SaveProfile {
                name: self.me.name.trim().to_string(),
                bio: self.me.bio.trim().to_string(),
                photo: self.me.photo.clone(),
            });
        } else if back {
            self.close_profile_editor();
        }
    }
}

fn settings_row(ui: &mut Ui, icon: Icon, title: &str, subtitle: &str) -> egui::Response {
    settings_row_color(ui, icon, title, subtitle, theme::TEXT)
}

fn settings_row_color(
    ui: &mut Ui,
    icon: Icon,
    title: &str,
    subtitle: &str,
    color: egui::Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 72.0), Sense::click());
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, CornerRadius::same(14), theme::SURFACE_HI);
    }
    theme::paint_icon(
        ui,
        icon,
        rect.left_center() + vec2(28.0, 0.0),
        24.0,
        if color == theme::TEXT { theme::MUTED } else { color },
    );
    theme::paint_text_clipped(ui, rect.left_top() + vec2(62.0, 15.0), title, FontId::proportional(17.0), color, rect.width() - 70.0);
    theme::paint_text_clipped(ui, rect.left_top() + vec2(62.0, 41.0), subtitle, FontId::proportional(14.0), theme::MUTED, rect.width() - 70.0);
    resp
}
