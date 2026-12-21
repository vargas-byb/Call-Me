//! Aba "Mídias": feed no estilo Twitter, com foto/vídeo, título e legenda.

use eframe::egui::{
    self, vec2, Align, Align2, CornerRadius, FontId, Frame, Image, Layout, Margin, Panel, RichText,
    ScrollArea, Sense, Stroke, Ui,
};

use crate::{
    anim,
    app::{CallMeApp, PickFor},
    data::{self, MediaKind, MediaRef, Post},
    platform::{self, PickMode},
    theme::{self, Icon},
};

enum PostAction {
    Like(usize),
    Delete(usize),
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
                        let my_photo = self.store.profile.as_ref().and_then(|p| p.photo.clone());
                        for (pos, (i, post)) in self.store.posts.iter().enumerate().rev().enumerate() {
                            let liked = self.media.liked_at.filter(|l| l.0 == post.id).map(|l| l.1);
                            let a = anim::reveal(ui, self.entered, pos + 1, |ui| {
                                post_card(ui, i, post, &me, my_photo.as_deref(), liked)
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
                self.media.liked_at = p.liked.then(|| (p.id, anim::now(ui.ctx())));
                ui.ctx().request_repaint();
                p.likes = if p.liked { p.likes + 1 } else { p.likes.saturating_sub(1) };
                self.mark_dirty();
            }
            Some(PostAction::Delete(i)) => {
                let p = self.store.posts.remove(i);
                if let Some(m) = p.media {
                    data::remove_media_file(&m.path);
                }
                self.mark_dirty();
            }
            Some(PostAction::Open(path, video)) => {
                if let Err(e) = platform::open_media(&path, video) {
                    self.media.status = Some(e);
                }
            }
            None => {}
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
                        if theme::pill_button(ui, "Publicar", 104.0, 40.0, can_publish).clicked() {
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
            let id = self.store.new_id();
            let post = Post {
                id,
                author: self.store.me().to_string(),
                title: self.media.title.trim().to_string(),
                caption: self.media.caption.trim().to_string(),
                media: self.media.attached.take(),
                likes: 0,
                liked: false,
                ts: data::now(),
            };
            self.store.posts.push(post);
            self.media.composing = false;
            self.mark_dirty();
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
    my_photo: Option<&str>,
    liked_at: Option<f64>,
) -> Option<PostAction> {
    let mut action = None;
    let mine = data::same_name(&post.author, me);
    Frame::new().inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            theme::avatar(ui, &post.author, if mine { my_photo } else { None }, 44.0);
            ui.vertical(|ui| {
                let col_w = ui.available_width();
                ui.set_width(col_w);
                ui.horizontal(|ui| {
                    ui.scope(|ui| {
                        ui.set_max_width((col_w - 130.0).max(60.0));
                        ui.add(egui::Label::new(RichText::new(&post.author).strong().size(17.0)).truncate());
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
                if let Some(m) = &post.media {
                    ui.add_space(4.0);
                    if media_view(ui, m, col_w, true) {
                        action = Some(PostAction::Open(m.path.clone(), m.kind == MediaKind::Video));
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
            });
        });
    });
    let r = ui.max_rect();
    let y = ui.cursor().top();
    ui.painter()
        .hline(r.x_range(), y, Stroke::new(1.0, theme::SURFACE_HI));
    action
}
