//! Aba "Mídias": feed no estilo Twitter, com foto/vídeo, título e legenda.

use eframe::egui::{
    self, vec2, Align, Align2, CornerRadius, FontId, Frame, Image, Layout, Margin, Panel, RichText,
    ScrollArea, Sense, Stroke, Ui,
};

use crate::{
    anim,
    app::{CallMeApp, PickFor},
    data::{self, Post},
    net::{Job, Reply},
    platform::{self, PickMode},
    theme::{self, Icon},
};

enum PostAction {
    Like(usize),
    Delete(usize),
    Open(String),
    Comments(i64),
}

impl CallMeApp {
    pub fn ui_media(&mut self, ui: &mut Ui) {
        if self.media.composing {
            self.ui_compose(ui);
            return;
        }
        if let Some(id) = self.media.thread {
            self.ui_comments(ui, id);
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
                        if let Some(e) = &self.media.status {
                            ui.label(RichText::new(e).color(theme::DANGER));
                        }
                        let me = self.store.me().username;
                        for i in 0..self.store.posts.len() {
                            let post = self.store.posts[i].clone();
                            let avatar = post.author_photo.as_deref().and_then(|id| self.media_file(id, false));
                            // Fotos baixam sozinhas; vídeos, só quando tocados.
                            let image = match &post.media {
                                Some(id) if !post.video => self.media_file(id, false),
                                _ => None,
                            };
                            let loading = post.media.as_deref().is_some_and(|id| self.is_downloading(id));
                            let liked = self.media.liked_at.filter(|l| l.0 == post.id).map(|l| l.1);
                            let a = anim::reveal(ui, self.entered, i + 1, |ui| {
                                post_card(ui, i, &post, &me, avatar.as_deref(), image.as_deref(), loading, liked)
                            });
                            if let Some(a) = a {
                                action = Some(a);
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
                if !self.is_busy(Job::Publish) {
                    let p = &mut self.store.posts[i];
                    p.liked = !p.liked;
                    p.likes = if p.liked { p.likes + 1 } else { p.likes.saturating_sub(1) };
                    let (id, liked) = (p.id, p.liked);
                    self.media.liked_at = liked.then(|| (id, anim::now(ui.ctx())));
                    ui.ctx().request_repaint();
                    self.request(Job::Publish, move |api| {
                        api.post::<serde_json::Value>(&format!("/posts/{id}/like"), serde_json::json!({ "liked": liked }))
                            .map(|_| Reply::Changed)
                    });
                }
            }
            Some(PostAction::Delete(i)) => {
                let id = self.store.posts[i].id;
                self.request(Job::Publish, move |api| {
                    api.delete::<serde_json::Value>(&format!("/posts/{id}"), serde_json::json!({}))
                        .map(|_| Reply::Changed)
                });
            }
            Some(PostAction::Open(id)) => {
                if let Some(path) = self.media_file(&id, true) {
                    if let Err(e) = platform::open_media(&path, true) {
                        self.media.status = Some(e);
                    }
                } else {
                    self.open_when_ready = Some(id);
                }
            }
            Some(PostAction::Comments(id)) => {
                self.media.thread = Some(id);
                self.media.comments.clear();
                self.media.comment_draft.clear();
                self.media.status = None;
                self.load_comments(id);
            }
            None => {}
        }
    }

    fn load_comments(&mut self, post: i64) {
        self.request(Job::Comment, move |api| {
            api.get(&format!("/posts/{post}/comments")).map(|c| Reply::Comments(post, c))
        });
    }

    fn ui_comments(&mut self, ui: &mut Ui, post: i64) {
        let me = self.store.me().username;
        let owner = self.store.posts.iter().any(|p| p.id == post && p.author == me);
        let busy = self.is_busy(Job::Comment);
        let mut back = false;
        let mut send = false;
        let mut delete = None;
        Panel::top("comments_header")
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(8, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    back = theme::icon_button(ui, Icon::Back, 44.0, None, theme::TEXT).clicked();
                    ui.label(RichText::new("Comentários").size(19.0).strong());
                });
            });
        Panel::bottom("comment_input")
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(10, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let w = ui.available_width() - 48.0 - ui.spacing().item_spacing.x;
                    let r = theme::pill_input(ui, "comment", &mut self.media.comment_draft, "Comentar", w, 48.0, 500);
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let clicked = theme::icon_button(ui, Icon::Send, 48.0, Some(theme::ACCENT), theme::ON_ACCENT).clicked();
                    send = !busy && (clicked || enter) && !self.media.comment_draft.trim().is_empty();
                });
            });
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(16, 8)))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if let Some(e) = &self.media.status {
                        ui.label(RichText::new(e).color(theme::DANGER));
                    }
                    if self.media.comments.is_empty() {
                        ui.label(theme::muted(if busy { "Carregando…" } else { "Ninguém comentou ainda." }));
                    }
                    for c in &self.media.comments {
                        ui.horizontal_top(|ui| {
                            theme::avatar(ui, &c.author_name, None, 34.0);
                            ui.vertical(|ui| {
                                ui.label(theme::muted(format!("{} · {}", c.author_name, data::time_ago(c.ts))).size(13.0));
                                ui.add(egui::Label::new(&c.text).wrap());
                                if (owner || c.author == me) && ui.small_button("Apagar").clicked() {
                                    delete = Some(c.id);
                                }
                            });
                        });
                        ui.add_space(6.0);
                    }
                });
            });
        if send {
            let text = std::mem::take(&mut self.media.comment_draft);
            self.request(Job::Comment, move |api| {
                let path = format!("/posts/{post}/comments");
                api.post::<serde_json::Value>(&path, serde_json::json!({ "text": text.trim() }))?;
                api.get(&path).map(|c| Reply::Comments(post, c))
            });
        }
        if let Some(id) = delete {
            self.request(Job::Comment, move |api| {
                api.delete::<serde_json::Value>(&format!("/comments/{id}"), serde_json::json!({}))?;
                api.get(&format!("/posts/{post}/comments")).map(|c| Reply::Comments(post, c))
            });
        }
        if back {
            self.media.thread = None;
        }
    }

    fn ui_compose(&mut self, ui: &mut Ui) {
        let busy = self.is_busy(Job::Publish);
        let can_publish = !busy
            && (!self.media.title.trim().is_empty()
                || !self.media.caption.trim().is_empty()
                || self.media.attached.is_some());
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
                        if theme::pill_button(ui, if busy { "Enviando" } else { "Publicar" }, 104.0, 40.0, can_publish).clicked() {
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

                    if let Some((path, video)) = &self.media.attached {
                        ui.add_space(10.0);
                        media_view(ui, Some(path), *video, false, w, false);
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
        if remove && !busy {
            if let Some((old, _)) = self.media.attached.take() {
                data::remove_media_file(&old);
            }
        }
        if cancel {
            self.close_compose();
        }
        if publish && can_publish {
            let title = self.media.title.trim().to_string();
            let caption = self.media.caption.trim().to_string();
            let attached = self.media.attached.clone();
            self.media.status = None;
            self.request(Job::Publish, move |api| {
                let media = match attached {
                    Some((path, video)) => Some(api.upload(&path, video)?),
                    None => None,
                };
                api.post::<serde_json::Value>(
                    "/posts",
                    serde_json::json!({ "title": title, "caption": caption, "media": media }),
                )
                .map(|_| Reply::Published)
            });
        }
    }
}

/// Mostra a foto ou o cartão de vídeo. Devolve `true` se foi tocado.
fn media_view(ui: &mut Ui, path: Option<&str>, video: bool, loading: bool, width: f32, tappable: bool) -> bool {
    let sense = if tappable { Sense::click() } else { Sense::hover() };
    match video {
        false => {
            let Some(path) = path else {
                ui.label(theme::muted("Carregando foto…"));
                return false;
            };
            let r = ui.add(
                Image::new(theme::photo_uri(path))
                    .corner_radius(CornerRadius::same(16))
                    .max_width(width)
                    .max_height(380.0)
                    .sense(sense),
            );
            r.clicked()
        }
        true => {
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
                if loading { "Baixando…" } else if tappable { "Toque para assistir" } else { "Vídeo anexado" },
                FontId::proportional(14.0),
                theme::MUTED,
            );
            resp.clicked()
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn post_card(
    ui: &mut Ui,
    index: usize,
    post: &Post,
    me: &str,
    avatar: Option<&str>,
    image: Option<&str>,
    loading: bool,
    liked_at: Option<f64>,
) -> Option<PostAction> {
    let mut action = None;
    let mine = post.author == me;
    Frame::new().inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            theme::avatar(ui, &post.author_name, avatar, 44.0);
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
                if let Some(id) = &post.media {
                    ui.add_space(4.0);
                    if media_view(ui, image, post.video, loading, col_w, true) && post.video {
                        action = Some(PostAction::Open(id.clone()));
                    }
                }
                ui.add_space(2.0);
                let (icon, color) = if post.liked {
                    (Icon::HeartFilled, theme::DANGER)
                } else {
                    (Icon::Heart, theme::MUTED)
                };
                let (rect, resp) = ui.allocate_exact_size(vec2(84.0, 36.0), Sense::click());
                let t = liked_at.map_or(1.0, |s| anim::progress(ui.ctx(), s, 0.7));
                let heart = rect.left_center() + vec2(14.0, 0.0);
                if t < 1.0 {
                    // Explosão de pontinhos ao curtir.
                    for n in 0..8 {
                        let a = n as f32 / 8.0 * std::f32::consts::TAU;
                        let d = 10.0 + 16.0 * anim::ease(t);
                        ui.painter().circle_filled(
                            heart + vec2(a.cos(), a.sin()) * d,
                            2.2 * (1.0 - t),
                            theme::ACCENT,
                        );
                    }
                }
                let size = 22.0 * if t < 1.0 { 0.4 + 0.6 * anim::spring(t) } else { 1.0 };
                theme::paint_icon(ui, icon, heart, size, color);
                ui.painter().text(
                    rect.left_center() + vec2(34.0, 0.0),
                    Align2::LEFT_CENTER,
                    post.likes.to_string(),
                    FontId::proportional(16.0),
                    color,
                );
                if resp.clicked() {
                    action = Some(PostAction::Like(index));
                }
                if ui.button(format!("Comentários ({})", post.comments)).clicked() {
                    action = Some(PostAction::Comments(post.id));
                }
            });
        });
    });
    let r = ui.max_rect();
    let y = ui.cursor().top();
    ui.painter()
        .hline(r.x_range(), y, Stroke::new(1.0, theme::SURFACE_HI));
    action
}
