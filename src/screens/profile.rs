//! Aba "Você": perfil e configurações, no estilo do WhatsApp.

use eframe::egui::{
    self, vec2, Align, CornerRadius, FontId, Frame, Layout, Margin, Modal, Panel, RichText,
    ScrollArea, Sense, Ui,
};

use crate::{
    app::{CallMeApp, PickFor},
    data,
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
                    let profile = self.store.profile.clone().unwrap_or_default();

                    // Cartão do perfil
                    let r = Frame::new()
                        .fill(theme::SURFACE)
                        .corner_radius(CornerRadius::same(20))
                        .inner_margin(Margin::symmetric(16, 16))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                theme::avatar(ui, &profile.name, profile.photo.as_deref(), 72.0);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&profile.name).size(22.0).strong());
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
                        .interact(Sense::click());
                    if r.clicked() {
                        edit = true;
                    }

                    ui.add_space(14.0);
                    if settings_row(ui, Icon::Person, "Editar perfil", "Foto, nome e bio").clicked() {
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
                            ui.horizontal(|ui| {
                                let w = (ui.available_width() - 3.0 * ui.spacing().item_spacing.x) / 4.0;
                                for (label, value) in SCALES {
                                    let sel = (self.store.scale() - value).abs() < 0.01;
                                    if theme::pill_button_outline(ui, label, w, 40.0, sel).clicked() {
                                        new_scale = Some(value);
                                    }
                                }
                            });
                        });

                    ui.add_space(10.0);
                    if settings_row(ui, Icon::Info, "Sobre o Call-Me", &format!("Versão {}", env!("CARGO_PKG_VERSION"))).clicked() {
                        // apenas informativo
                    }
                    ui.add_space(6.0);
                    if settings_row_color(
                        ui,
                        Icon::Logout,
                        "Sair e apagar meus dados",
                        "Remove tudo que está salvo neste aparelho",
                        theme::DANGER,
                    )
                    .clicked()
                    {
                        self.me.confirm_reset = true;
                    }
                    ui.add_space(30.0);
                });
            });

        if edit {
            let p = self.store.profile.clone().unwrap_or_default();
            self.me.editing = true;
            self.me.name = p.name;
            self.me.bio = p.bio;
            self.me.photo = p.photo;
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
        Modal::new(egui::Id::NULL.with("confirm_reset")).show(ui.ctx(), |ui| {
            ui.set_width(300.0);
            ui.label(RichText::new("Apagar tudo?").size(22.0).strong());
            ui.add_space(6.0);
            ui.add(egui::Label::new(theme::muted(
                "Seu perfil, conversas, publicações e anotações salvos neste aparelho serão apagados.",
            )).wrap());
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if theme::pill_button_colored(ui, "Cancelar", 142.0, 46.0, true, theme::SURFACE_HI, theme::TEXT).clicked() {
                    no = true;
                }
                if theme::pill_button_colored(ui, "Apagar", 142.0, 46.0, true, egui::Color32::WHITE, egui::Color32::BLACK).clicked() {
                    yes = true;
                }
            });
        });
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
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(8, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if theme::icon_button(ui, Icon::Back, 44.0, None, theme::TEXT).clicked() {
                        back = true;
                    }
                    ui.label(RichText::new("Editar perfil").size(19.0).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(6.0);
                        if theme::pill_button(ui, "Salvar", 96.0, 40.0, name_ok).clicked() {
                            save = true;
                        }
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
                        let r = theme::avatar(ui, &self.me.name, self.me.photo.as_deref(), 120.0);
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
            let old = self.store.profile.clone().unwrap_or_default();
            let new_name = self.me.name.trim().to_string();
            if old.photo != self.me.photo {
                if let Some(p) = &old.photo {
                    data::remove_media_file(p);
                }
            }
            if !data::same_name(&old.name, &new_name) || old.name != new_name {
                self.rename_everywhere(&old.name, &new_name);
            }
            self.store.profile = Some(data::Profile {
                name: new_name,
                bio: self.me.bio.trim().to_string(),
                photo: self.me.photo.clone(),
            });
            self.me.editing = false;
            self.mark_dirty();
            self.save_now();
        } else if back {
            // Descarta foto nova que não foi salva.
            let saved = self.store.profile.as_ref().and_then(|p| p.photo.clone());
            if self.me.photo != saved {
                if let Some(p) = &self.me.photo {
                    data::remove_media_file(p);
                }
            }
            self.me.editing = false;
        }
    }

    /// Mantém publicações e anotações ligadas à pessoa quando ela troca de nome.
    fn rename_everywhere(&mut self, old: &str, new: &str) {
        for p in &mut self.store.posts {
            if data::same_name(&p.author, old) {
                p.author = new.to_string();
            }
        }
        for n in &mut self.store.notes {
            if data::same_name(&n.owner, old) {
                n.owner = new.to_string();
            }
            for e in &mut n.editors {
                if data::same_name(e, old) {
                    *e = new.to_string();
                }
            }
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
    let fill = if resp.is_pointer_button_down_on() { theme::SURFACE_HI } else { theme::SURFACE };
    ui.painter().rect_filled(rect, CornerRadius::same(18), fill);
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
