//! Primeira tela: logo, "Qual o seu nome?", barra arredondada e botão "Continuar".

use eframe::egui::{self, Frame, Key, RichText, Ui};

use crate::{
    anim,
    app::CallMeApp,
    data::Profile,
    theme,
};

impl CallMeApp {
    pub fn ui_name(&mut self, ui: &mut Ui) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG))
            .show(ui, |ui| {
                // Rolável: com o teclado aberto a tela fica bem menor.
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let bar_w = (ui.available_width() - 56.0).clamp(180.0, 420.0);
                let bar_h = 56.0;
                let btn_h = 52.0;
                let since = self.entered;

                let content_h = 84.0 + 28.0 + 38.0 + 10.0 + 22.0 + 24.0 + bar_h + 18.0 + btn_h + 40.0;
                ui.add_space(((ui.available_height() - content_h) / 2.0 - 30.0).max(24.0));

                ui.vertical_centered(|ui| {
                    // Logo: círculo branco com balão de conversa.
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(84.0, 84.0), egui::Sense::hover());
                    let grow = anim::spring(anim::progress(ui.ctx(), since + 0.1, 0.9));
                    anim::rings(ui, rect.center(), 42.0 * grow);
                    ui.painter().circle_filled(rect.center(), 42.0 * grow, theme::ACCENT);
                    theme::paint_icon(ui, theme::Icon::Chat, rect.center(), 44.0 * grow, theme::ON_ACCENT);
                    ui.add_space(28.0);

                    anim::reveal(ui, since, 4, |ui| {
                        ui.label(
                            RichText::new("Bem-vindo ao Call-Me")
                                .size(28.0)
                                .strong()
                                .color(theme::TEXT),
                        );
                    });
                    ui.add_space(10.0);
                    anim::reveal(ui, since, 7, |ui| {
                        ui.label(RichText::new("Qual o seu nome?").size(18.0).color(theme::MUTED));
                    });
                    ui.add_space(24.0);

                    let input = theme::pill_input(
                        ui,
                        "name_input",
                        &mut self.name_input,
                        "Digite seu nome",
                        bar_w,
                        bar_h,
                        30,
                    );
                    if !self.name_focused && anim::progress(ui.ctx(), self.entered, 0.8) >= 1.0 {
                        input.request_focus();
                        self.name_focused = true;
                    }
                    if input.changed() {
                        self.name_error = false;
                    }
                    let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));

                    ui.add_space(18.0);
                    let has_text = !self.name_input.trim().is_empty();
                    let clicked = theme::pill_button(ui, "Continuar", bar_w, btn_h, has_text).clicked();

                    if self.name_error {
                        ui.add_space(12.0);
                        ui.label(RichText::new("Digite seu nome para continuar.").color(theme::MUTED));
                    }

                    if clicked || (enter && has_text) {
                        let name = self.name_input.trim().to_string();
                        if name.is_empty() {
                            self.name_error = true;
                        } else {
                            self.store.profile = Some(Profile {
                                name,
                                ..Default::default()
                            });
                            self.name_input.clear();
                            self.mark_dirty();
                            self.save_now();
                        }
                    }
                });
                });
            });
    }
}
