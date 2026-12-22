//! Aba "Você": perfil e configurações, no estilo do WhatsApp.

use eframe::egui::{
    self, vec2, Align, CornerRadius, FontId, Frame, Layout, Margin, Modal, Panel, RichText,
    ScrollArea, Sense, Ui,
};

use crate::{
    anim,
    app::{CallMeApp, PickFor},
    net::{Job, Reply},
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

        let mut edit = false;
        let mut new_scale = None;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(16, 0)))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let profile = self.store.me();
                    let photo = profile.photo.as_deref().and_then(|id| self.media_file(id, false));

                    // Cartão do perfil
                    let r = anim::reveal(ui, self.entered, 1, |ui| Frame::new()
                        .fill(theme::SURFACE)
                        .corner_radius(CornerRadius::same(20))
                        .inner_margin(Margin::symmetric(16, 16))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                theme::avatar(ui, &profile.name, photo.as_deref(), 72.0);
                                ui.vertical(|ui| {
                                    ui.add(egui::Label::new(RichText::new(&profile.name).size(22.0).strong()).truncate());
                                    ui.label(theme::muted(format!("@{}", profile.username)));
                                    let bio = if profile.bio.trim().is_empty() {
                                        "Adicione uma bio".to_string()
                                    } else {
                                        profile.bio.clone()
                                    };
                                    ui.add(egui::Label::new(theme::muted(bio)).wrap());
                                });
                            });
                        })
                        .response
                        .interact(Sense::click()));
                    if r.clicked() {
                        edit = true;
                    }

                    ui.add_space(14.0);
                    if anim::reveal(ui, self.entered, 2, |ui| settings_row(ui, Icon::Person, "Editar perfil", "Foto, nome e bio")).clicked() {
                        edit = true;
                    }

                    ui.add_space(10.0);
                    ui.label(RichText::new("Configurações").size(15.0).color(theme::MUTED));
                    ui.add_space(4.0);
                    Frame::new()
                        .fill(theme::SURFACE)
                        .corner_radius(CornerRadius::same(18))
                        .inner_margin(Margin::symmetric(16, 14))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new("Tamanho do texto").size(17.0).strong());
                            ui.add_space(6.0);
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
                        });

                    ui.add_space(10.0);
                    let version = option_env!("CALL_ME_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
                    anim::reveal(ui, self.entered, 4, |ui| {
                        settings_row(ui, Icon::Info, "Sobre o Call-Me", &format!("Versão {version}"))
                    });
                    ui.add_space(6.0);
                    if settings_row(ui, Icon::Logout, "Sair da conta", "Limpa os dados deste aparelho").clicked() {
                        self.me.confirm_logout = true;
                        self.me.dialog_since = anim::now(ui.ctx());
                    }
                    ui.add_space(6.0);
                    if settings_row_color(ui, Icon::Trash, "Apagar minha conta", "Remove tudo do servidor", theme::DANGER).clicked() {
                        self.me.confirm_delete = true;
                        self.me.dialog_since = anim::now(ui.ctx());
                        self.me.password.clear();
                        self.me.status = None;
                    }
                    ui.add_space(30.0);
                });
            });

        if edit {
            let p = self.store.me();
            self.me.editing = true;
            self.me.name = p.name;
            self.me.bio = p.bio;
            self.me.status = None;
        }
        if let Some(s) = new_scale {
            self.store.text_scale = s;
            self.mark_dirty();
        }
        self.account_dialog(ui);
    }

    fn account_dialog(&mut self, ui: &mut Ui) {
        let deleting = self.me.confirm_delete;
        if !deleting && !self.me.confirm_logout {
            return;
        }
        let busy = self.is_busy(Job::Account);
        let mut yes = false;
        let mut no = false;
        let width = (ui.ctx().content_rect().width() - 64.0).min(300.0);
        let modal = Modal::new(egui::Id::NULL.with("account")).show(ui.ctx(), |ui| {
            ui.set_width(width);
            let title = if deleting { "Apagar a conta?" } else { "Sair da conta?" };
            ui.label(RichText::new(title).size(22.0).strong());
            ui.add_space(6.0);
            if deleting {
                ui.label(theme::muted("Suas mensagens, publicações e anotações serão apagadas para todos. Digite sua senha."));
                theme::pill_field(ui, "delete_password", &mut self.me.password, "Senha", width, 50.0, 100, true);
                if let Some(e) = &self.me.status {
                    ui.label(RichText::new(e).color(theme::DANGER));
                }
            }
            ui.add_space(10.0);
            let bw = (width - ui.spacing().item_spacing.x) / 2.0;
            ui.horizontal(|ui| {
                if theme::pill_button_colored(ui, "Cancelar", bw, 46.0, true, theme::SURFACE_HI, theme::TEXT).clicked() {
                    no = true;
                }
                let ready = !deleting || (!busy && !self.me.password.is_empty());
                let label = if deleting { "Apagar" } else { "Sair" };
                if theme::pill_button(ui, label, bw, 46.0, ready).clicked() {
                    yes = true;
                }
            });
        });
        theme::pop_in(ui.ctx(), modal.response.layer_id, modal.response.rect, self.me.dialog_since);
        if modal.backdrop_response.clicked() {
            no = true;
        }
        if no {
            self.me.confirm_delete = false;
            self.me.confirm_logout = false;
        }
        if yes && deleting {
            let password = self.me.password.clone();
            self.request(Job::Account, move |api| {
                api.delete::<serde_json::Value>("/me", serde_json::json!({ "password": password }))
                    .map(|_| Reply::AccountGone)
            });
        } else if yes {
            self.logout();
        }
    }

    fn ui_edit_profile(&mut self, ui: &mut Ui) {
        let busy = self.is_busy(Job::Profile);
        let name_ok = !busy && !self.me.name.trim().is_empty();
        let current = self.store.me().photo.and_then(|id| self.media_file(&id, false));
        let shown = self.me.new_photo.clone().or(current);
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
                        let r = theme::avatar(ui, &self.me.name, shown.as_deref(), 120.0);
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
            let name = self.me.name.trim().to_string();
            let bio = self.me.bio.trim().to_string();
            let photo = self.me.new_photo.clone();
            self.me.status = None;
            self.request(Job::Profile, move |api| {
                let mut body = serde_json::json!({ "name": name, "bio": bio });
                if let Some(path) = photo {
                    body["photo"] = api.upload(&path, false)?.into();
                }
                api.put("/me", body).map(Reply::Profile)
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
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::click());
    let down = resp.is_pointer_button_down_on();
    let fill = if down { theme::SURFACE_HI } else { theme::SURFACE };
    let k = anim::press(ui.ctx(), resp.id, down);
    ui.painter().rect_filled(anim::shrink(rect, k), CornerRadius::same(18), fill);
    theme::paint_icon(
        ui,
        icon,
        rect.left_center() + vec2(28.0, 0.0),
        24.0,
        if color == theme::TEXT { theme::ACCENT } else { color },
    );
    theme::paint_text_clipped(ui, rect.left_top() + vec2(58.0, 11.0), title, FontId::proportional(17.0), color, rect.width() - 74.0);
    theme::paint_text_clipped(ui, rect.left_top() + vec2(58.0, 36.0), subtitle, FontId::proportional(14.0), theme::MUTED, rect.width() - 74.0);
    resp
}
