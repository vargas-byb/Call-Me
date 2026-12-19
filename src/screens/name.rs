//! Primeira tela: fundo preto, "Qual o seu nome?", barra arredondada e botão "Enviar".

use eframe::egui::{self, Frame, Key, RichText, Ui};

use crate::{
    app::CallMeApp,
    data::Profile,
    theme,
};

impl CallMeApp {
    pub fn ui_name(&mut self, ui: &mut Ui) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG))
            .show(ui, |ui| {
                let bar_w = (ui.available_width() - 48.0).clamp(220.0, 420.0);
                let bar_h = 56.0;
                let btn_w = bar_w * 0.7; // um pouco menor que a barra, mas largo
                let btn_h = 50.0;

                let content_h = 36.0 + 18.0 + bar_h + 22.0 + btn_h + 40.0;
                ui.add_space(((ui.available_height() - content_h) / 2.0).max(16.0));

                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("Qual o seu nome?")
                            .size(30.0)
                            .strong()
                            .color(theme::TEXT),
                    );
                    ui.add_space(18.0);

                    let input = theme::pill_input(
                        ui,
                        "name_input",
                        &mut self.name_input,
                        "Digite seu nome",
                        bar_w,
                        bar_h,
                        30,
                    );
                    if input.changed() {
                        self.name_error = false;
                    }
                    let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));

                    ui.add_space(22.0);
                    let clicked = theme::pill_button(ui, "Enviar", btn_w, btn_h, true).clicked();

                    if self.name_error {
                        ui.add_space(12.0);
                        ui.label(RichText::new("Digite seu nome para continuar.").color(theme::DANGER));
                    }

                    if clicked || enter {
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
    }
}
