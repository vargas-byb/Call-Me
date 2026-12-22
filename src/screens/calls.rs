//! Aba "Ligações": tela de "em breve".

use eframe::egui::{self, Frame, RichText, Ui};

use crate::{anim, app::CallMeApp, theme::{self, Icon}};

impl CallMeApp {
    pub fn ui_calls(&mut self, ui: &mut Ui) {
        self.header(ui, "Ligações");
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG).inner_margin(egui::Margin::symmetric(32, 0)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.add_space((ui.available_height() * 0.28).max(20.0));
                    ui.vertical_centered(|ui| {
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(96.0, 96.0), egui::Sense::hover());
                        anim::rings(ui, rect.center(), 46.0);
                        // O telefone "toca" de tempos em tempos.
                        let time = anim::now(ui.ctx()) % 2.5;
                        let shake = if time < 0.6 { (time * 50.0).sin() as f32 * 4.0 } else { 0.0 };
                        theme::paint_icon(ui, Icon::Phone, rect.center() + egui::vec2(shake, 0.0), 60.0, theme::ACCENT);
                        ui.add_space(24.0);
                        anim::reveal(ui, self.entered, 2, |ui| {
                            ui.label(RichText::new("Em breve").size(32.0).strong().color(theme::TEXT));
                        });
                        ui.add_space(10.0);
                        anim::reveal(ui, self.entered, 5, |ui| {
                            ui.label(
                                RichText::new(
                                    "Estamos trabalhando para que as ligações fiquem disponíveis o quanto antes. Fique de olho nas próximas atualizações!",
                                )
                                .size(16.0)
                                .color(theme::MUTED),
                            );
                        });
                    });
                });
            });
    }
}
