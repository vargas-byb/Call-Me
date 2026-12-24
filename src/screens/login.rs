//! Entrada: a mesma conta (usuário e senha) do Call-Me Web.

use eframe::egui::{self, Frame, Margin, RichText, TextEdit, Ui};

use crate::{anim, app::CallMeApp, net::Command, theme};

fn field(ui: &mut Ui, text: &mut String, hint: &str, width: f32, password: bool, limit: usize) -> egui::Response {
    ui.add_space(10.0);
    ui.add(
        TextEdit::singleline(text)
            .id(egui::Id::NULL.with(hint))
            .hint_text(RichText::new(hint).color(theme::MUTED))
            .password(password)
            .char_limit(limit)
            .margin(Margin::symmetric(18, 14))
            .desired_width(width),
    )
}

impl CallMeApp {
    pub fn ui_login(&mut self, ui: &mut Ui) {
        egui::CentralPanel::default().frame(Frame::new().fill(theme::BG)).show(ui, |ui| {
            // Rolável: com o teclado aberto a tela fica bem menor.
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let width = (ui.available_width() - 56.0).clamp(180.0, 420.0);
                ui.add_space((ui.available_height() * 0.08).max(20.0));
                ui.vertical_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(84.0, 84.0), egui::Sense::hover());
                    let grow = anim::spring(anim::progress(ui.ctx(), self.entered + 0.1, 0.9));
                    ui.painter().circle_filled(rect.center(), 42.0 * grow, theme::ACCENT);
                    theme::paint_icon(ui, theme::Icon::Chat, rect.center(), 44.0 * grow, theme::ON_ACCENT);
                    ui.add_space(20.0);
                    let l = &mut self.login;
                    let title = if l.creating { "Criar conta" } else { "Entrar no Call-Me" };
                    ui.label(RichText::new(title).size(26.0).strong());
                    ui.label(theme::muted("A mesma conta da web."));
                    ui.add_space(8.0);
                    field(ui, &mut l.username, "Usuário", width, false, 21);
                    if l.creating {
                        field(ui, &mut l.name, "Seu nome", width, false, 30);
                    }
                    let pass = field(ui, &mut l.password, "Senha", width, true, 100);
                    if l.creating {
                        field(ui, &mut l.invite, "Código de convite (se tiver)", width, false, 100);
                    }
                    let enter = pass.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if let Some(e) = &l.error {
                        ui.add_space(10.0);
                        ui.label(RichText::new(e).color(theme::DANGER));
                    }
                    ui.add_space(18.0);
                    let ready = !l.busy && !l.username.trim().is_empty() && !l.password.is_empty();
                    let label = match (l.busy, l.creating) {
                        (true, _) => "Aguarde…",
                        (_, true) => "Criar conta",
                        _ => "Entrar",
                    };
                    let clicked = theme::pill_button(ui, label, width, 52.0, ready).clicked();
                    ui.add_space(10.0);
                    let other = if l.creating { "Já tenho conta" } else { "Criar uma conta" };
                    let switch =
                        theme::pill_button_colored(ui, other, width, 46.0, !l.busy, theme::SURFACE_HI, theme::TEXT);
                    if switch.clicked() {
                        l.creating = !l.creating;
                        l.error = None;
                    }
                    if ready && (clicked || enter) {
                        l.busy = true;
                        l.error = None;
                        let command = Command::Auth {
                            register: l.creating,
                            username: l.username.trim().to_string(),
                            password: l.password.clone(),
                            name: l.name.trim().to_string(),
                            invite: l.invite.trim().to_string(),
                        };
                        self.command(command);
                    }
                    ui.add_space(30.0);
                });
            });
        });
    }
}
