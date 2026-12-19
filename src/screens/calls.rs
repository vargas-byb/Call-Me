//! Aba "Ligações": tela de "em breve".

use eframe::egui::{self, Frame, RichText, Ui};

use crate::{app::CallMeApp, theme::{self, Icon}};

impl CallMeApp {
    pub fn ui_calls(&mut self, ui: &mut Ui) {
        self.header(ui, "Ligações");
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG).inner_margin(egui::Margin::symmetric(32, 0)))
            .show(ui, |ui| {
                ui.add_space((ui.available_height() * 0.28).max(20.0));
                ui.vertical_centered(|ui| {
                    theme::big_icon(ui, Icon::Phone, 76.0, theme::ACCENT);
                    ui.add_space(14.0);
                    ui.label(RichText::new("Em breve").size(28.0).strong().color(theme::TEXT));
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(
                            "Estamos trabalhando para que as ligações fiquem disponíveis o quanto antes. Fique de olho nas próximas atualizações!",
                        )
                        .size(16.0)
                        .color(theme::MUTED),
                    );
                });
            });
    }
}
