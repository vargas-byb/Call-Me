//! Aba "Mídias": feed no estilo Twitter, com foto/vídeo, título e legenda.

use eframe::egui::{
    self, vec2, Align, Align2, CornerRadius, FontId, Frame, Image, Layout, Margin, Panel, RichText,
    ScrollArea, Sense, Stroke, Ui,
};

use crate::{
    anim,
    app::{CallMeApp, PickFor},
    data::{self, MediaKind, MediaRef, Post},
    net::Command,
    platform::{self, PickMode},
    theme::{self, Icon},
};

enum PostAction {
    Like(usize),
    Delete(usize),
    Comments(u64),
    Open(String, bool),
}

impl CallMeApp {
    pub fn ui_media(&mut self, ui: &mut Ui) {
        if self.media.composing {
            self.ui_compose(ui);
            return;
        }
        self.header(ui, "Mídias");

        let mut action = None;
        let area = egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG))
            .show(ui, |ui| {
                if self.store.posts.is_empty() {
                    ui.add_space((ui.available_height() * 0.25).max(20.0));
                    ui.vertical_centered(|ui| {
                        theme::big_icon(ui, Icon::Gallery, 64.0, theme::MUTED);
                        ui.add_space(8.0);
                        ui.label(RichText::new("Nada por aqui ainda").size(20.0).strong());
                        ui.label(theme::muted("Toque no + para publicar uma foto ou vídeo."));
                    });
                } else {
                    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        let me = self.store.me().to_string();
                        if let Some(msg) = &self.media.status {
                            ui.label(RichText::new(msg).color(theme::DANGER));
                        }
                        // O servidor já manda as mais novas primeiro.
                        for (pos, (i, post)) in self.store.posts.iter().enumerate().enumerate() {
                            let liked = self.media.liked_at.filter(|l| l.0 == post.id).map(|l| l.1);
                            let a = anim::reveal(ui, self.entered, pos + 1, |ui| {
                                let photo = post.author_photo.as_deref().map(|id| self.media_path(id, "jpg"));
                                let ext = if post.video { "mp4" } else { "jpg" };
                                let file = post.media.as_deref().map(|id| self.media_path(id, ext));
                                post_card(ui, i, post, &me, photo.as_deref(), file, liked)
                            });
                            if a.is_some() {
                                action = a;
                            }
                        }
                        ui.add_space(90.0);
                    });
                }
                ui.max_rect()
            })
            .inner;

        if !self.in_transition() && theme::fab(ui, "fab_media", area, self.entered) {
            self.media.composing = true;
            self.media.title.clear();
            self.media.caption.clear();
            self.media.attached = None;
            self.media.status = None;
        }

        match action {
            Some(PostAction::Like(i)) => {
                let p = &mut self.store.posts[i];
                p.liked = !p.liked;
                p.likes = if p.liked { p.likes + 1 } else { p.likes.saturating_sub(1) };
                let (id, liked) = (p.id, p.liked);
                self.media.liked_at = liked.then(|| (id, anim::now(ui.ctx())));
                ui.ctx().request_repaint();
                self.command(Command::Like { id, liked });
                self.mark_dirty();
            }
            Some(PostAction::Delete(i)) => {
                let p = self.store.posts.remove(i);
                self.command(Command::DeletePost(p.id));
                self.mark_dirty();
            }
            Some(PostAction::Comments(id)) => {
                self.media.comments_of = Some(id);
                self.media.comments.clear();
                self.media.comment.clear();
                self.command(Command::Comments(id));
            }
            Some(PostAction::Open(media, video)) => {
                let path = self.media_path(&media, if video { "mp4" } else { "jpg" });
                if std::path::Path::new(&path).exists() {
                    if let Err(e) = platform::open_media(&path, video) {
                        self.media.status = Some(e);
                    }
                } else {
                    self.media.status = Some("Baixando… toque de novo em instantes.".into());
                    self.fetch(&media, if video { "mp4" } else { "jpg" });
                }
            }
            None => {}
        }
        self.comments_dialog(ui);
    }

    fn comments_dialog(&mut self, ui: &mut Ui) {
        let Some(post) = self.media.comments_of else { return };
        let me = self.store.me().to_string();
        let owner = self.store.posts.iter().any(|p| p.id == post && p.author == me);
        let screen = ui.ctx().content_rect();
        let width = (screen.width() - 36.0).min(420.0);
        let (mut close, mut send, mut delete) = (false, false, None);
        // Folha grande presa ao topo, para o teclado não cobrir o campo.
        let id = egui::Id::NULL.with("comments");
        let area = egui::Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, 36.0));
        let modal = egui::Modal::new(id).area(area).show(ui.ctx(), |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Comentários · {}", self.media.comments.len())).size(20.0).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = theme::icon_button(ui, Icon::Close, 36.0, Some(theme::SURFACE_HI), theme::TEXT).clicked();
                });
            });
            ui.add_space(6.0);
            let height = screen.height() * 0.42;
            ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink([false, false]).show(ui, |ui| {
                if self.media.comments.is_empty() {
                    ui.add_space(height * 0.3);
                    ui.vertical_centered(|ui| {
                        theme::big_icon(ui, Icon::Chat, 44.0, theme::MUTED);
                        ui.label(theme::muted("Seja o primeiro a comentar."));
                    });
                }
                for c in &self.media.comments {
                    ui.add_space(10.0);
                    ui.horizontal_top(|ui| {
                        theme::avatar(ui, &c.author_name, None, 36.0);
                        ui.vertical(|ui| {
                            Frame::new()
                                .fill(theme::SURFACE_HI)
                                .corner_radius(CornerRadius::same(16))
                                .inner_margin(Margin::symmetric(12, 8))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(&c.author_name).strong().size(14.0));
                                    ui.add(egui::Label::new(RichText::new(&c.text).size(16.0)).wrap());
                                });
                            ui.horizontal(|ui| {
                                ui.label(theme::muted(data::time_ago(c.ts)).size(12.0));
                                if (owner || c.author == me)
                                    && ui.add(egui::Button::new(theme::muted("Apagar").size(12.0)).frame(false)).clicked()
                                {
                                    delete = Some(c.id);
                                }
                            });
                        });
                    });
                }
            });
            ui.add_space(8.0);
            theme::pill_input(ui, "comment", &mut self.media.comment, "Escreva um comentário…", width, 48.0, 500);
            ui.add_space(6.0);
            let can = !self.media.comment.trim().is_empty();
            send = theme::pill_button(ui, "Enviar", width, 44.0, can).clicked();
        });
        if send {
            let text = std::mem::take(&mut self.media.comment).trim().to_string();
            self.command(Command::AddComment { post, text });
        }
        if let Some(id) = delete {
            self.command(Command::DeleteComment { post, id });
        }
        if close || modal.backdrop_response.clicked() {
            self.media.comments_of = None;
        }
    }

    fn ui_compose(&mut self, ui: &mut Ui) {
        let can_publish = !self.media.title.trim().is_empty()
            || !self.media.caption.trim().is_empty()
            || self.media.attached.is_some();
        let mut cancel = false;
        let mut publish = false;

        Panel::top("compose_header")
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(8, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if theme::icon_button(ui, Icon::Close, 44.0, None, theme::TEXT).clicked() {
                        cancel = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(6.0);
                        let label = if self.media.publishing { "Enviando…" } else { "Publicar" };
                        if theme::pill_button(ui, label, 104.0, 40.0, can_publish && !self.media.publishing).clicked() {
                            publish = true;
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new("Nova publicação").size(19.0).strong()).truncate());
                        });
                    });
                });
            });

        let mut pick: Option<PickMode> = None;
        let mut remove = false;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(16, 12)))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let w = ui.available_width();
                    theme::pill_input(ui, "post_title", &mut self.media.title, "Título", w, 52.0, 80);
                    ui.add_space(6.0);
                    theme::area_input(ui, "post_caption", &mut self.media.caption, "Legenda", 5);
                    ui.add_space(10.0);

                    ui.horizontal(|ui| {
                        let bw = (w - ui.spacing().item_spacing.x) / 2.0;
                        if theme::pill_button_colored(ui, "Foto", bw, 46.0, true, theme::SURFACE_HI, theme::TEXT).clicked() {
                            pick = Some(PickMode::Image);
                        }
                        if theme::pill_button_colored(ui, "Vídeo", bw, 46.0, true, theme::SURFACE_HI, theme::TEXT).clicked() {
                            pick = Some(PickMode::Video);
                        }
                    });

                    if let Some(msg) = &self.media.status {
                        ui.add_space(6.0);
                        ui.label(RichText::new(msg).color(theme::DANGER));
                    }

                    if let Some(m) = &self.media.attached {
                        ui.add_space(10.0);
                        media_view(ui, m, w, false);
                        ui.add_space(6.0);
                        if theme::pill_button_colored(ui, "Remover anexo", w, 42.0, true, theme::SURFACE_HI, theme::TEXT).clicked() {
                            remove = true;
                        }
                    }
                    ui.add_space(30.0);
                });
            });

        if let Some(mode) = pick {
            self.pick_for = Some(PickFor::PostMedia);
            if let Err(e) = platform::request_pick(mode, false) {
                self.pick_for = None;
                self.media.status = Some(e);
            }
        }
        if remove {
            if let Some(old) = self.media.attached.take() {
                data::remove_media_file(&old.path);
            }
        }
        if cancel {
            self.close_compose();
        }
        if publish && can_publish {
            self.media.publishing = true;
            self.media.status = None;
            self.command(Command::Publish {
                title: self.media.title.trim().to_string(),
                caption: self.media.caption.trim().to_string(),
                file: self.media.attached.as_ref().map(|m| m.path.clone()),
            });
        }
    }
}

/// Mostra a foto ou o cartão de vídeo. Devolve `true` se foi tocado.
fn media_view(ui: &mut Ui, m: &MediaRef, width: f32, tappable: bool) -> bool {
    let sense = if tappable { Sense::click() } else { Sense::hover() };
    match m.kind {
        MediaKind::Image => {
            let r = ui.add(
                Image::new(theme::photo_uri(&m.path))
                    .corner_radius(CornerRadius::same(16))
                    .max_width(width)
                    .max_height(380.0)
                    .sense(sense),
            );
            r.clicked()
        }
        MediaKind::Video => {
            let (rect, resp) = ui.allocate_exact_size(vec2(width, width * 9.0 / 16.0), sense);
            ui.painter().rect(
                rect,
                CornerRadius::same(16),
                theme::SURFACE_HI,
                Stroke::new(1.0, theme::BORDER),
                egui::StrokeKind::Inside,
            );
            let c = rect.center() - vec2(0.0, 8.0);
            ui.painter().circle_filled(c, 28.0, theme::ACCENT);
            ui.painter().add(egui::Shape::convex_polygon(
                vec![c + vec2(-8.0, -12.0), c + vec2(14.0, 0.0), c + vec2(-8.0, 12.0)],
                theme::ON_ACCENT,
                Stroke::NONE,
            ));
            ui.painter().text(
                rect.center() + vec2(0.0, 44.0),
                Align2::CENTER_CENTER,
                if tappable { "Toque para assistir" } else { "Vídeo anexado" },
                FontId::proportional(14.0),
                theme::MUTED,
            );
            resp.clicked()
        }
    }
}

fn post_card(
    ui: &mut Ui,
    index: usize,
    post: &Post,
    me: &str,
    photo: Option<&str>,
    file: Option<String>,
    liked_at: Option<f64>,
) -> Option<PostAction> {
    let mut action = None;
    let mine = data::same_name(&post.author, me);
    Frame::new().inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            theme::avatar(ui, &post.author_name, photo, 44.0);
            ui.vertical(|ui| {
                let col_w = ui.available_width();
                ui.set_width(col_w);
                ui.horizontal(|ui| {
                    ui.scope(|ui| {
                        ui.set_max_width((col_w - 130.0).max(60.0));
                        ui.add(egui::Label::new(RichText::new(&post.author_name).strong().size(17.0)).truncate());
                    });
                    ui.label(theme::muted(format!("· {}", data::time_ago(post.ts))).size(14.0));
                    if mine {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::icon_button(ui, Icon::Trash, 34.0, None, theme::MUTED).clicked() {
                                action = Some(PostAction::Delete(index));
                            }
                        });
                    }
                });
                if !post.title.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&post.title).strong().size(19.0)).wrap());
                }
                if !post.caption.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&post.caption).size(16.0)).wrap());
                }
                if let (Some(id), Some(path)) = (&post.media, file) {
                    ui.add_space(4.0);
                    let kind = if post.video { MediaKind::Video } else { MediaKind::Image };
                    if !post.video && !std::path::Path::new(&path).exists() {
                        ui.label(theme::muted("Carregando imagem…"));
                    } else if media_view(ui, &MediaRef { path, kind }, col_w, true) {
                        action = Some(PostAction::Open(id.clone(), post.video));
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    // Curtir: preenche de branco quando curtido.
                    let (rect, resp) = ui.allocate_exact_size(vec2(92.0, 40.0), Sense::click());
                    let k = anim::press(ui.ctx(), resp.id, resp.is_pointer_button_down_on());
                    let (fill, color, icon) = if post.liked {
                        (theme::ACCENT, theme::ON_ACCENT, Icon::HeartFilled)
                    } else {
                        (theme::SURFACE_HI, theme::TEXT, Icon::Heart)
                    };
                    ui.painter().rect_filled(anim::shrink(rect, k), CornerRadius::same(20), fill);
                    let t = liked_at.map_or(1.0, |s| anim::progress(ui.ctx(), s, 0.7));
                    let heart = rect.left_center() + vec2(24.0, 0.0);
                    if t < 1.0 {
                        // Explosão de pontinhos ao curtir.
                        for n in 0..8 {
                            let a = n as f32 / 8.0 * std::f32::consts::TAU;
                            let d = 14.0 + 18.0 * anim::ease(t);
                            ui.painter().circle_filled(heart + vec2(a.cos(), a.sin()) * d, 2.4 * (1.0 - t), theme::TEXT);
                        }
                    }
                    let size = 22.0 * if t < 1.0 { 0.4 + 0.6 * anim::spring(t) } else { 1.0 };
                    theme::paint_icon(ui, icon, heart, size, color);
                    ui.painter().text(rect.left_center() + vec2(46.0, 0.0), Align2::LEFT_CENTER, post.likes.to_string(), FontId::proportional(16.0), color);
                    if resp.clicked() {
                        action = Some(PostAction::Like(index));
                    }

                    let label = match post.comments {
                        0 => "Comentar".to_string(),
                        1 => "1 comentário".to_string(),
                        n => format!("{n} comentários"),
                    };
                    let w = ui.available_width().min(180.0);
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, 40.0), Sense::click());
                    let k = anim::press(ui.ctx(), resp.id, resp.is_pointer_button_down_on());
                    ui.painter().rect_filled(anim::shrink(rect, k), CornerRadius::same(20), theme::SURFACE_HI);
                    theme::paint_icon(ui, Icon::Chat, rect.left_center() + vec2(22.0, 0.0), 20.0, theme::TEXT);
                    theme::paint_text_clipped(ui, rect.left_center() + vec2(40.0, -10.0), &label, FontId::proportional(15.0), theme::TEXT, w - 48.0);
                    if resp.clicked() {
                        action = Some(PostAction::Comments(post.id));
                    }
                });
            });
        });
    });
    let r = ui.max_rect();
    let y = ui.cursor().top();
    ui.painter()
        .hline(r.x_range(), y, Stroke::new(1.0, theme::SURFACE_HI));
    action
}
