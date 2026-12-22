//! Aba "Anotações": bloco de notas visível para todos; só o dono (e editores
//! adicionados por ele) pode alterar.

use eframe::egui::{
    self, vec2, Align, CornerRadius, FontId, Frame, Layout, Margin, Panel, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, Ui,
};

use crate::{
    anim,
    app::CallMeApp,
    data::{self, Note},
    net::{Job, Reply},
    theme::{self, Icon},
};

impl CallMeApp {
    pub fn ui_notes(&mut self, ui: &mut Ui) {
        if self.notes.draft.is_some() {
            self.ui_note_editor(ui);
            return;
        }

        self.header(ui, "Anotações");
        let mut open = None;
        let area = egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(14, 0)))
            .show(ui, |ui| {
                if self.store.notes.is_empty() {
                    ui.add_space((ui.available_height() * 0.25).max(20.0));
                    ui.vertical_centered(|ui| {
                        theme::big_icon(ui, Icon::Note, 64.0, theme::MUTED);
                        ui.add_space(8.0);
                        ui.label(RichText::new("Nenhuma anotação").size(20.0).strong());
                        ui.label(theme::muted("Toque no + para criar a primeira."));
                    });
                } else {
                    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        if let Some(e) = &self.notes.error {
                            ui.label(RichText::new(e).color(theme::DANGER));
                        }
                        let me = self.store.me().username;
                        for (pos, n) in self.store.notes.iter().enumerate() {
                            if anim::reveal(ui, self.entered, pos + 1, |ui| note_card(ui, n, &me)).clicked() {
                                open = Some(n.clone());
                            }
                            ui.add_space(8.0);
                        }
                        ui.add_space(90.0);
                    });
                }
                ui.max_rect()
            })
            .inner;

        let area = area.expand2(vec2(14.0, 0.0));
        if !self.in_transition() && theme::fab(ui, "fab_notes", area, self.entered) {
            self.request(Job::NoteWrite, |api| api.post("/notes", serde_json::json!({})).map(Reply::NoteCreated));
        }
        if let Some(note) = open {
            self.notes.draft = Some(note);
            self.notes.changed = false;
            self.notes.closing = false;
            self.notes.error = None;
            self.notes.editor_input.clear();
        }
    }

    /// Salva o que mudou e fecha; anotação em branco do próprio dono é apagada.
    pub fn close_note(&mut self) {
        let Some(note) = self.notes.draft.clone() else { return };
        let me = self.store.me().username;
        // Depois de um erro, o segundo "voltar" descarta o que não foi salvo.
        if self.notes.error.is_some() {
            self.notes.draft = None;
            self.notes.error = None;
            self.refresh_notes();
        } else if note.owner == me && note.title.trim().is_empty() && note.body.trim().is_empty() && note.editors.is_empty() {
            self.delete_note(note.id);
            self.notes.draft = None;
        } else if self.notes.changed {
            self.notes.closing = true;
            self.save_note();
        } else {
            self.notes.draft = None;
        }
    }

    fn save_note(&mut self) {
        let Some(n) = self.notes.draft.clone() else { return };
        self.request(Job::NoteWrite, move |api| {
            api.put(
                &format!("/notes/{}", n.id),
                serde_json::json!({ "title": n.title, "body": n.body, "version": n.version }),
            )
            .map(Reply::NoteSaved)
        });
    }

    fn delete_note(&mut self, id: i64) {
        self.request(Job::NoteWrite, move |api| {
            api.delete::<serde_json::Value>(&format!("/notes/{id}"), serde_json::json!({}))
                .map(|_| Reply::NoteDeleted(id))
        });
    }

    fn ui_note_editor(&mut self, ui: &mut Ui) {
        let Some(original) = self.notes.draft.clone() else { return };
        let me = self.store.me().username;
        let mut note = original.clone();
        let can_edit = note.can_edit(&me);
        let is_owner = note.owner == me;
        let busy = self.is_busy(Job::NoteWrite);

        let mut back = false;
        let mut delete = false;
        let mut save = false;
        Panel::top("note_header")
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(8, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if theme::icon_button(ui, Icon::Back, 44.0, None, theme::TEXT).clicked() {
                        back = true;
                    }
                    // O botão de apagar é reservado primeiro para o texto não empurrá-lo.
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if is_owner && theme::icon_button(ui, Icon::Trash, 44.0, None, theme::TEXT).clicked() {
                            delete = true;
                        }
                        if can_edit {
                            let label = if busy { "Salvando" } else { "Salvar" };
                            let ready = self.notes.changed && !busy;
                            if theme::pill_button(ui, label, 96.0, 40.0, ready).clicked() {
                                save = true;
                            }
                        }
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add(egui::Label::new(RichText::new("Anotação").size(18.0).strong()).truncate());
                            let sub = if can_edit {
                                format!("por {} · você pode editar", note.owner)
                            } else {
                                format!("por {} · somente leitura", note.owner)
                            };
                            ui.add(egui::Label::new(RichText::new(sub).size(13.0).color(theme::MUTED)).truncate());
                        });
                    });
                });
            });

        let mut add_editor = false;
        let mut remove_editor: Option<usize> = None;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(18, 12)))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if let Some(e) = &self.notes.error {
                        ui.label(RichText::new(e).color(theme::DANGER));
                        ui.label(theme::muted("Toque em voltar para descartar suas alterações."));
                    }
                    if can_edit {
                        ui.add(
                            egui::TextEdit::singleline(&mut note.title)
                                .hint_text(RichText::new("Título").color(theme::MUTED))
                                .font(FontId::proportional(26.0))
                                .frame(egui::Frame::NONE)
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::multiline(&mut note.body)
                                .hint_text(RichText::new("Escreva sua anotação…").color(theme::MUTED))
                                .frame(egui::Frame::NONE)
                                .desired_rows(12)
                                .desired_width(f32::INFINITY),
                        );
                    } else {
                        let title = if note.title.trim().is_empty() { "Sem título" } else { note.title.as_str() };
                        ui.add(egui::Label::new(RichText::new(title).size(26.0).strong()).wrap());
                        ui.add_space(8.0);
                        ui.add(egui::Label::new(RichText::new(&note.body).size(17.0)).wrap());
                        ui.add_space(12.0);
                        ui.label(theme::muted(
                            "Todos podem ler, mas só quem criou (ou foi adicionado como editor) pode alterar.",
                        ));
                    }

                    ui.add_space(24.0);
                    ui.separator();
                    ui.add_space(8.0);
                    ui.label(RichText::new("Editores").strong().size(18.0));
                    if note.editors.is_empty() {
                        ui.label(theme::muted(format!("Só {} pode editar.", note.owner)));
                    }
                    for (i, e) in note.editors.iter().enumerate() {
                        ui.horizontal(|ui| {
                            theme::avatar(ui, e, None, 32.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if is_owner
                                    && theme::icon_button(ui, Icon::Close, 36.0, None, theme::MUTED).clicked()
                                {
                                    remove_editor = Some(i);
                                }
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    ui.add(egui::Label::new(RichText::new(format!("@{e}")).size(17.0)).truncate());
                                });
                            });
                        });
                    }
                    if is_owner {
                        ui.add_space(6.0);
                        let w = ui.available_width();
                        ui.horizontal(|ui| {
                            let r = theme::pill_input(
                                ui,
                                "editor_name",
                                &mut self.notes.editor_input,
                                "Usuário",
                                w - 100.0 - ui.spacing().item_spacing.x,
                                46.0,
                                30,
                            );
                            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let can = !self.notes.editor_input.trim().is_empty();
                            if theme::pill_button(ui, "Adicionar", 100.0, 46.0, can).clicked() || (enter && can) {
                                add_editor = true;
                            }
                        });
                    }
                    ui.add_space(30.0);
                });
            });

        if can_edit && (note.title != original.title || note.body != original.body) {
            self.notes.changed = true;
            self.notes.error = None;
            self.notes.draft = Some(note.clone());
        }
        let id = note.id;
        if add_editor {
            let user = self.notes.editor_input.trim().trim_start_matches('@').to_lowercase();
            if !user.is_empty() && self.request(Job::NoteWrite, move |api| {
                api.post(&format!("/notes/{id}/editors"), serde_json::json!({ "username": user }))
                    .map(Reply::NoteSaved)
            }) {
                self.notes.editor_input.clear();
            }
        }
        if let Some(user) = remove_editor.and_then(|i| note.editors.get(i).cloned()) {
            self.request(Job::NoteWrite, move |api| {
                api.delete(&format!("/notes/{id}/editors/{user}"), serde_json::json!({}))
                    .map(Reply::NoteSaved)
            });
        }
        if delete {
            self.delete_note(id);
        } else if save {
            self.save_note();
        } else if back {
            self.close_note();
        }
    }
}

fn note_card(ui: &mut Ui, n: &Note, me: &str) -> egui::Response {
    let w = ui.available_width();
    let h = 112.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let down = resp.is_pointer_button_down_on();
    let fill = if down { theme::SURFACE_HI } else { theme::SURFACE };
    let k = anim::press(ui.ctx(), resp.id, down);
    ui.painter().rect(
        anim::shrink(rect, k),
        CornerRadius::same(18),
        fill,
        Stroke::new(1.0, theme::SURFACE_HI),
        StrokeKind::Inside,
    );
    let x = rect.left() + 16.0;
    let inner_w = w - 32.0;
    let title = if n.title.trim().is_empty() { "Sem título" } else { n.title.trim() };
    theme::paint_text_clipped(ui, egui::pos2(x, rect.top() + 12.0), title, FontId::proportional(19.0), theme::TEXT, inner_w);
    let body = if n.body.trim().is_empty() { "Sem texto" } else { n.body.trim() };
    theme::paint_text_clipped(ui, egui::pos2(x, rect.top() + 43.0), body, FontId::proportional(15.0), theme::MUTED, inner_w);
    let badge = if n.can_edit(me) { "pode editar" } else { "somente leitura" };
    let foot = format!("por {} · {} · {}", n.owner, data::time_ago(n.ts), badge);
    theme::paint_text_clipped(
        ui,
        egui::pos2(x, rect.bottom() - 30.0),
        &foot,
        FontId::proportional(13.0),
        if n.can_edit(me) { theme::ACCENT } else { theme::MUTED },
        inner_w,
    );
    resp
}
