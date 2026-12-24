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
    net::Command,
    theme::{self, Icon},
};

impl CallMeApp {
    pub fn ui_notes(&mut self, ui: &mut Ui) {
        if let Some(id) = self.notes.open {
            if self.store.notes.iter().any(|n| n.id == id) {
                self.ui_note_editor(ui, id);
                return;
            }
            self.notes.open = None;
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
                        let me = self.store.me().to_string();
                        for (pos, n) in self.store.notes.iter().enumerate() {
                            if anim::reveal(ui, self.entered, pos + 1, |ui| note_card(ui, n, &me)).clicked() {
                                open = Some(n.id);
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
            self.command(Command::NewNote);
        }
        if let Some(n) = open.and_then(|id| self.store.notes.iter().find(|n| n.id == id).cloned()) {
            self.notes.open = Some(n.id);
            self.notes.editor_input.clear();
            self.notes.status = None;
            self.load_note(&n);
        }
    }

    fn ui_note_editor(&mut self, ui: &mut Ui, id: u64) {
        let Some(idx) = self.store.notes.iter().position(|n| n.id == id) else {
            self.notes.open = None;
            return;
        };
        let me = self.store.me().to_string();
        let mut note = self.store.notes[idx].clone();
        let can_edit = note.can_edit(&me);
        let is_owner = data::same_name(&note.owner, &me);
        if can_edit {
            note.title = self.notes.title.clone();
            note.body = self.notes.body.clone();
        }

        let mut back = false;
        let mut delete = false;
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
        let mut save = false;
        let mut remove_editor: Option<usize> = None;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(18, 12)))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if let Some(e) = &self.notes.status {
                        ui.label(RichText::new(e).color(theme::DANGER));
                    }
                    if can_edit {
                        if theme::pill_button(ui, "Salvar", 110.0, 40.0, self.notes.dirty).clicked() {
                            save = true;
                        }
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
                                    ui.add(egui::Label::new(RichText::new(e).size(17.0)).truncate());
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
                                "@usuário",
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

        if can_edit && (note.title != self.notes.title || note.body != self.notes.body) {
            self.notes.title = note.title;
            self.notes.body = note.body;
            self.notes.dirty = true;
        }
        if save {
            self.save_note();
        }
        if add_editor {
            let username = self.notes.editor_input.trim().trim_start_matches('@').to_lowercase();
            if !username.is_empty() {
                self.command(Command::AddEditor { id, username });
            }
            self.notes.editor_input.clear();
        }
        if let Some(username) = remove_editor.and_then(|i| note.editors.get(i).cloned()) {
            self.command(Command::RemoveEditor { id, username });
        }

        if delete {
            self.store.notes.remove(idx);
            self.command(Command::DeleteNote(id));
            self.notes.open = None;
            self.notes.dirty = false;
            self.mark_dirty();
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
