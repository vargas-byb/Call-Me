//! Grupos: criar, ver os dados, admins e permissões. A conversa de um grupo tem `peer` "#id".

use eframe::egui::{self, Modal, RichText, ScrollArea, Ui};
use serde_json::{json, Value};

use crate::{
    app::{CallMeApp, PickFor},
    data::{self, Group, Profile},
    net::Command,
    platform::{self, PickMode},
    theme,
};

/// Diálogo aberto: criação (`id` = None) ou dados de um grupo.
#[derive(Default)]
pub struct GroupDialog {
    pub id: Option<u64>,
    pub name: String,
    pub about: String,
    /// Foto escolhida no aparelho, ainda não enviada.
    pub photo: Option<String>,
    /// Campo "@usuário" e quem já foi escolhido.
    pub query: String,
    pub chosen: Vec<Profile>,
    pub searching: bool,
    pub busy: bool,
    pub error: Option<String>,
}

pub fn group_id(peer: &str) -> Option<u64> {
    peer.strip_prefix('#')?.parse().ok()
}

impl CallMeApp {
    pub fn group(&self, id: u64) -> Option<&Group> {
        self.store.groups.iter().find(|g| g.id == id)
    }

    pub fn name_of(&self, user: &str) -> String {
        if user == self.store.me() {
            return "Você".into();
        }
        let member = self.store.groups.iter().flat_map(|g| &g.members).find(|m| m.username == user);
        match member {
            Some(m) => m.name.clone(),
            None => self.store.chats.iter().find(|c| c.peer == user).map_or(format!("@{user}"), |c| c.name.clone()),
        }
    }

    /// "adicionou @bia" vira "Ana adicionou Bia".
    pub fn system_text(&self, author: &str, text: &str) -> String {
        let words: Vec<String> = text
            .split(' ')
            .map(|w| match w.strip_prefix('@') {
                Some(u) if u == self.store.me() => "você".into(),
                Some(u) => self.name_of(u),
                None => w.into(),
            })
            .collect();
        format!("{} {}", self.name_of(author), words.join(" "))
    }

    pub fn open_group_dialog(&mut self, id: Option<u64>) {
        let mut d = GroupDialog { id, ..GroupDialog::default() };
        if let Some(g) = id.and_then(|i| self.group(i)) {
            (d.name, d.about) = (g.name.clone(), g.about.clone());
        }
        self.chat.group = Some(d);
    }

    pub fn close_group_dialog(&mut self) {
        if let Some(p) = self.chat.group.take().and_then(|d| d.photo) {
            data::remove_media_file(&p);
        }
    }

    /// Pessoa achada pelo @: entra na lista a adicionar.
    pub fn group_found(&mut self, result: Result<Profile, String>) {
        let me = self.store.me().to_string();
        let members: Vec<String> = self
            .chat
            .group
            .as_ref()
            .and_then(|d| d.id)
            .and_then(|i| self.group(i))
            .map(|g| g.members.iter().map(|m| m.username.clone()).collect())
            .unwrap_or_default();
        let Some(d) = self.chat.group.as_mut() else { return };
        d.searching = false;
        match result {
            Ok(u) if u.username == me || members.contains(&u.username) => d.error = Some("Essa pessoa já está no grupo.".into()),
            Ok(u) => {
                if !d.chosen.iter().any(|c| c.username == u.username) {
                    d.chosen.push(u);
                }
                d.query.clear();
                d.error = None;
            }
            Err(e) => d.error = Some(e),
        }
    }

    /// Resposta do servidor a uma criação ou alteração.
    pub fn group_saved(&mut self, result: Result<Option<Group>, String>) {
        match result {
            Err(e) => {
                if let Some(d) = self.chat.group.as_mut() {
                    (d.busy, d.error) = (false, Some(e));
                }
            }
            Ok(group) => {
                let creating = self.chat.group.as_ref().is_some_and(|d| d.id.is_none() && d.busy);
                if let Some(d) = self.chat.group.as_mut() {
                    d.busy = false;
                    d.chosen.clear();
                    d.error = None;
                    if let Some(p) = d.photo.take() {
                        data::remove_media_file(&p);
                    }
                }
                let Some(g) = group else { return };
                self.upsert_group(g.clone());
                if creating {
                    self.chat.group = None;
                    let i = self.chat_with(&format!("#{}", g.id), None);
                    self.leave_chat();
                    self.chat.open = Some(self.store.chats[i].id);
                }
                self.save_now();
            }
        }
    }

    pub fn upsert_group(&mut self, g: Group) {
        let i = self.chat_with(&format!("#{}", g.id), None);
        self.store.chats[i].name = g.name.clone();
        self.store.chats[i].photo = g.photo.clone();
        if let Some(p) = &g.photo {
            self.fetch(p, "jpg");
        }
        match self.store.groups.iter_mut().find(|x| x.id == g.id) {
            Some(slot) => *slot = g,
            None => self.store.groups.push(g),
        }
    }

    fn group_call(&mut self, method: &'static str, path: String, body: Option<Value>, photo: Option<String>) {
        if let Some(d) = self.chat.group.as_mut() {
            (d.busy, d.error) = (true, None);
        }
        self.command(Command::Group { method, path, body, photo });
    }

    pub fn ui_group_dialog(&mut self, ui: &mut Ui) {
        let Some(mut d) = self.chat.group.take() else { return };
        let group = d.id.and_then(|i| self.group(i)).cloned();
        if d.id.is_some() && group.is_none() {
            return; // o grupo saiu da lista
        }
        let me = self.store.me().to_string();
        let content = ui.ctx().content_rect();
        let width = (content.width() - 48.0).min(340.0);
        let mut close = false;
        let mut call: Option<(&'static str, String, Option<Value>, Option<String>)> = None;
        let mut find = None;
        let mut pick = false;
        let mut talk = None;

        let modal = Modal::new(egui::Id::NULL.with("group_dialog")).show(ui.ctx(), |ui| {
            ui.set_width(width);
            ScrollArea::vertical().max_height(content.height() * 0.8).show(ui, |ui| {
                ui.label(RichText::new(if group.is_some() { "Dados do grupo" } else { "Novo grupo" }).size(22.0).strong());
                ui.add_space(8.0);
                let admin = group.as_ref().is_none_or(|g| g.admin);
                let out = group.as_ref().is_some_and(|g| g.out);
                let can_edit = !out && group.as_ref().is_none_or(|g| g.admin || !g.edit_admins);
                let photo = match (&d.photo, group.as_ref().and_then(|g| g.photo.as_deref())) {
                    (Some(p), _) => Some(p.clone()),
                    (None, Some(id)) => Some(self.media_path(id, "jpg")),
                    _ => None,
                };
                let title = if d.name.is_empty() { "Grupo" } else { d.name.as_str() };
                ui.vertical_centered(|ui| {
                    theme::avatar(ui, title, photo.as_deref(), 90.0);
                    if can_edit && ui.button("Escolher foto").clicked() {
                        pick = true;
                    }
                });
                if can_edit {
                    ui.add_space(8.0);
                    theme::pill_input(ui, "group_name", &mut d.name, "Nome do grupo", width, 48.0, 50);
                    if let Some(g) = &group {
                        ui.add_space(6.0);
                        theme::area_input(ui, "group_about", &mut d.about, "Descrição", 2);
                        ui.add_space(6.0);
                        if theme::pill_button(ui, "Salvar", width, 46.0, !d.busy && !d.name.trim().is_empty()).clicked() {
                            let body = json!({ "name": d.name, "about": d.about });
                            call = Some(("PUT", format!("/groups/{}", g.id), Some(body), d.photo.clone()));
                        }
                        if g.photo.is_some() && ui.button("Remover foto").clicked() {
                            call = Some(("PUT", format!("/groups/{}", g.id), Some(json!({ "photo": null })), None));
                        }
                    }
                } else if let Some(g) = &group {
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(&g.name).size(20.0).strong());
                        ui.label(&g.about);
                    });
                }
                if let Some(g) = group.as_ref().filter(|g| g.admin) {
                    ui.add_space(6.0);
                    for (label, key, on) in [
                        ("Só admins editam os dados", "editAdmins", g.edit_admins),
                        ("Só admins enviam mensagens", "sendAdmins", g.send_admins),
                    ] {
                        let mut value = on;
                        if ui.checkbox(&mut value, label).changed() {
                            call = Some(("PUT", format!("/groups/{}", g.id), Some(json!({ key: value })), None));
                        }
                    }
                }

                if admin && !out {
                    ui.add_space(10.0);
                    ui.label(RichText::new("Adicionar participantes").strong());
                    let r = theme::pill_input(ui, "group_query", &mut d.query, "@usuário", width, 48.0, 30);
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let can_find = !d.searching && !d.query.trim().is_empty();
                    if (ui.button("Adicionar @").clicked() || enter) && can_find {
                        find = Some(d.query.trim().to_string());
                    }
                    // Quem você já conversa aparece como sugestão.
                    let term = d.query.trim().trim_start_matches('@').to_lowercase();
                    let known = self.store.chats.iter().filter(|c| group_id(&c.peer).is_none()).filter(|c| {
                        !d.chosen.iter().any(|u| u.username == c.peer)
                            && !group.as_ref().is_some_and(|g| g.members.iter().any(|m| m.username == c.peer))
                            && (c.peer.contains(&term) || c.name.to_lowercase().contains(&term))
                    });
                    let mut add = None;
                    for c in known.take(5) {
                        if ui.button(format!("+ {} (@{})", c.name, c.peer)).clicked() {
                            add = Some(Profile { username: c.peer.clone(), name: c.name.clone(), ..Profile::default() });
                        }
                    }
                    d.chosen.extend(add);
                    let mut remove = None;
                    ui.horizontal_wrapped(|ui| {
                        for (i, u) in d.chosen.iter().enumerate() {
                            if ui.button(format!("@{}  x", u.username)).clicked() {
                                remove = Some(i);
                            }
                        }
                    });
                    if let Some(i) = remove {
                        d.chosen.remove(i);
                    }
                    let names: Vec<&str> = d.chosen.iter().map(|u| u.username.as_str()).collect();
                    let ready = !d.busy && !names.is_empty();
                    match &group {
                        None => {
                            let ok = ready && !d.name.trim().is_empty();
                            if theme::pill_button(ui, "Criar grupo", width, 46.0, ok).clicked() {
                                let body = json!({ "name": d.name, "members": names });
                                call = Some(("POST", "/groups".into(), Some(body), d.photo.clone()));
                            }
                        }
                        Some(g) => {
                            if theme::pill_button(ui, "Adicionar ao grupo", width, 46.0, ready).clicked() {
                                let body = json!({ "members": names });
                                call = Some(("POST", format!("/groups/{}/members", g.id), Some(body), None));
                            }
                        }
                    }
                }

                if d.busy || d.searching {
                    ui.label(theme::muted("Aguarde…"));
                } else if let Some(e) = &d.error {
                    ui.label(theme::muted(e.clone()));
                }

                if let Some(g) = &group {
                    ui.add_space(10.0);
                    if out {
                        ui.label(theme::muted("Você não participa mais deste grupo."));
                        if ui.button("Apagar grupo da lista").clicked() {
                            call = Some(("DELETE", format!("/groups/{}", g.id), None, None));
                        }
                    } else {
                        ui.label(RichText::new(format!("{} participantes", g.members.len())).strong());
                        for m in &g.members {
                            let mine = m.username == me;
                            let tag = if m.admin { " · Admin" } else { "" };
                            let shown = if mine { "Você" } else { m.name.as_str() };
                            let path = format!("/groups/{}/members/{}", g.id, m.username);
                            ui.collapsing(format!("{shown} (@{}){tag}", m.username), |ui| {
                                if !mine && ui.button("Conversar").clicked() {
                                    talk = Some(Profile { username: m.username.clone(), name: m.name.clone(), photo: m.photo.clone(), ..Profile::default() });
                                }
                                if g.admin && !mine && m.username != g.creator {
                                    if ui.button(if m.admin { "Tirar admin" } else { "Tornar admin" }).clicked() {
                                        call = Some(("PUT", path.clone(), Some(json!({ "admin": !m.admin })), None));
                                    }
                                    if ui.button("Remover do grupo").clicked() {
                                        call = Some(("DELETE", path.clone(), None, None));
                                    }
                                }
                            });
                        }
                        ui.add_space(6.0);
                        if ui.button("Sair do grupo").clicked() {
                            call = Some(("DELETE", format!("/groups/{}/members/{me}", g.id), None, None));
                        }
                    }
                }
                ui.add_space(8.0);
                if theme::pill_button_colored(ui, "Fechar", width, 44.0, true, theme::SURFACE_HI, theme::TEXT).clicked() {
                    close = true;
                }
            });
        });

        close |= modal.backdrop_response.clicked();
        let forget = matches!(&call, Some(("DELETE", p, ..)) if !p.contains("/members/"));
        self.chat.group = Some(d);
        if pick {
            self.pick_for = Some(PickFor::GroupPhoto);
            if let Err(e) = platform::request_pick(PickMode::Image, true) {
                if let Some(d) = self.chat.group.as_mut() {
                    d.error = Some(e);
                }
            }
        }
        if let Some(name) = find {
            if let Some(d) = self.chat.group.as_mut() {
                d.searching = true;
            }
            self.command(Command::Find(name));
        }
        if let Some((method, path, body, photo)) = call {
            self.group_call(method, path, body, photo);
        }
        if let Some(u) = talk {
            self.close_group_dialog();
            self.open_contact(u);
        } else if forget {
            if let Some(id) = group.map(|g| g.id) {
                self.store.groups.retain(|g| g.id != id);
                self.store.chats.retain(|c| group_id(&c.peer) != Some(id));
                self.chat.open = None;
                self.mark_dirty();
            }
            self.close_group_dialog();
        } else if close {
            self.close_group_dialog();
        }
    }
}
