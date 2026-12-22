//! Primeira tela: criar conta ou entrar.

use eframe::egui::{self, Frame, Key, RichText, ScrollArea, Ui};

use crate::{app::CallMeApp, net::Job, theme};

impl CallMeApp {
    pub fn ui_login(&mut self, ui: &mut Ui) {
        let busy = self.is_busy(Job::Auth);
        let mut submit = false;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let w = (ui.available_width() - 56.0).clamp(220.0, 420.0);
                    let register = self.auth.register;
                    ui.add_space(32.0);
                    ui.vertical_centered(|ui| {
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(84.0, 84.0), egui::Sense::hover());
                        ui.painter().circle_filled(rect.center(), 42.0, theme::ACCENT);
                        theme::paint_icon(ui, theme::Icon::Chat, rect.center(), 44.0, theme::ON_ACCENT);
                        ui.add_space(20.0);
                        ui.label(RichText::new("Bem-vindo ao Call-Me").size(26.0).strong());
                        ui.add_space(18.0);

                        if option_env!("CALLME_SERVER").unwrap_or("").is_empty() {
                            theme::pill_input(ui, "server", &mut self.auth.server, "Endereço do servidor", w, 52.0, 200);
                        }
                        if register {
                            theme::pill_input(ui, "name", &mut self.auth.name, "Seu nome", w, 52.0, 30);
                        }
                        theme::pill_input(ui, "username", &mut self.auth.username, "Usuário", w, 52.0, 21);
                        let p = theme::pill_field(ui, "password", &mut self.auth.password, "Senha (8 ou mais)", w, 52.0, 100, true);
                        let enter = p.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        if register {
                            theme::pill_input(ui, "invite", &mut self.auth.invite, "Código de convite", w, 52.0, 64);
                        }

                        ui.add_space(10.0);
                        let ready = !busy && !self.auth.username.trim().is_empty() && self.auth.password.chars().count() >= 8;
                        let label = match (busy, register) {
                            (true, _) => "Aguarde…",
                            (false, true) => "Criar conta",
                            (false, false) => "Entrar",
                        };
                        if theme::pill_button(ui, label, w, 52.0, ready).clicked() || (enter && ready) {
                            submit = true;
                        }
                        if let Some(e) = &self.auth.error {
                            ui.add_space(8.0);
                            ui.label(RichText::new(e).color(theme::DANGER));
                        }
                        ui.add_space(8.0);
                        let other = if register { "Já tenho conta" } else { "Criar uma conta nova" };
                        if theme::pill_button_colored(ui, other, w, 46.0, !busy, theme::SURFACE_HI, theme::TEXT).clicked() {
                            self.auth.register = !register;
                            self.auth.error = None;
                        }
                    });
                });
            });
        if submit {
            self.login();
        }
    }
}
