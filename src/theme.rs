//! Cores, estilo e componentes visuais reutilizáveis.

use eframe::egui::{
    self, text::LayoutJob, Align2, Color32, CornerRadius, FontId, Id, Image, Margin, Pos2,
    Rect, Response, RichText, Sense, Stroke, StrokeKind, TextFormat, TextStyle, Ui, pos2, vec2,
};

use crate::anim;

// Paleta escura no estilo iOS, só em preto, branco e cinza.
pub const BG: Color32 = Color32::BLACK;
pub const SURFACE: Color32 = Color32::from_gray(24);
pub const SURFACE_HI: Color32 = Color32::from_gray(40);
pub const BORDER: Color32 = Color32::from_gray(64);
pub const DIVIDER: Color32 = Color32::from_gray(32);
pub const ACCENT: Color32 = Color32::WHITE;
pub const ACCENT_DIM: Color32 = Color32::from_gray(160);
pub const ON_ACCENT: Color32 = Color32::BLACK;
pub const TEXT: Color32 = Color32::from_gray(244);
pub const MUTED: Color32 = Color32::from_gray(145);
pub const DANGER: Color32 = Color32::from_gray(235);
pub const BUBBLE_ME: Color32 = Color32::WHITE;
pub const BUBBLE_ME_TEXT: Color32 = Color32::BLACK;
pub const BUBBLE_THEM: Color32 = Color32::from_gray(34);

/// Fontes de emoji colorido do próprio aparelho, na ordem de preferência
/// (a da Samsung primeiro; nos demais Android, a do Google).
const EMOJI_FONTS: [&str; 2] = [
    "/system/fonts/SamsungColorEmoji.ttf",
    "/system/fonts/NotoColorEmoji.ttf",
];

/// Inter na frente, depois os emojis coloridos do aparelho (se houver) e, como
/// reserva, as fontes padrão do egui.
fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "inter".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!("../assets/Inter.ttf"))),
    );
    fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "inter".into());
    if let Some(bytes) = EMOJI_FONTS.iter().find_map(|path| std::fs::read(path).ok()) {
        fonts.font_data.insert(
            "emoji-sistema".into(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        for names in fonts.families.values_mut() {
            // Depois da fonte de texto e antes dos emojis embutidos.
            names.insert(1.min(names.len()), "emoji-sistema".into());
        }
    }
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context) {
    setup_fonts(ctx);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = SURFACE;
    v.extreme_bg_color = SURFACE_HI;
    v.faint_bg_color = SURFACE;
    v.window_corner_radius = CornerRadius::same(22);
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.selection.bg_fill = Color32::from_gray(90);
    v.selection.stroke = Stroke::new(1.0, TEXT);
    v.widgets.noninteractive.fg_stroke.color = TEXT;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, SURFACE_HI);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(14);
    }
    v.widgets.inactive.fg_stroke.color = TEXT;
    v.widgets.inactive.weak_bg_fill = SURFACE_HI;
    v.widgets.inactive.bg_fill = SURFACE_HI;
    ctx.set_visuals(v);

    ctx.global_style_mut(|s| {
        s.text_styles.insert(TextStyle::Body, FontId::proportional(17.0));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(17.0));
        s.text_styles.insert(TextStyle::Heading, FontId::proportional(26.0));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(13.0));
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(15.0));
        s.spacing.item_spacing = vec2(10.0, 8.0);
        s.spacing.button_padding = vec2(14.0, 10.0);
        s.spacing.interact_size.y = 44.0;
        s.spacing.scroll = egui::style::ScrollStyle::floating();
    });
}

fn radius(h: f32) -> CornerRadius {
    CornerRadius::same((h / 2.0).min(255.0) as u8)
}

/// Barra de texto com pontas totalmente arredondadas.
pub fn pill_input(
    ui: &mut Ui,
    id: &str,
    text: &mut String,
    hint: &str,
    width: f32,
    height: f32,
    limit: usize,
) -> Response {
    pill_field(ui, id, text, hint, width, height, limit, false)
}

#[allow(clippy::too_many_arguments)]
pub fn pill_field(
    ui: &mut Ui,
    id: &str,
    text: &mut String,
    hint: &str,
    width: f32,
    height: f32,
    limit: usize,
    password: bool,
) -> Response {
    let eid = Id::NULL.with(id);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let focused = ui.memory(|m| m.has_focus(eid));
    ui.painter().rect(
        rect,
        radius(height),
        SURFACE_HI,
        Stroke::new(if focused { 2.0 } else { 1.0 }, if focused { ACCENT } else { BORDER }),
        StrokeKind::Inside,
    );
    ui.put(
        rect,
        egui::TextEdit::singleline(text)
            .id(eid)
            .hint_text(RichText::new(hint).color(MUTED))
            .frame(egui::Frame::NONE.inner_margin(Margin::symmetric(22, 0)))
            .align(Align2::LEFT_CENTER)
            .desired_width(width)
            .min_size(vec2(width, height))
            .char_limit(limit)
            .password(password),
    )
}

/// Caixa de texto com várias linhas e cantos arredondados.
pub fn area_input(ui: &mut Ui, id: &str, text: &mut String, hint: &str, rows: usize) -> Response {
    egui::Frame::new()
        .fill(SURFACE_HI)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(text)
                    .id(Id::NULL.with(id))
                    .hint_text(RichText::new(hint).color(MUTED))
                    .frame(egui::Frame::NONE)
                    .desired_rows(rows)
                    .desired_width(f32::INFINITY),
            )
        })
        .inner
}

/// Botão em forma de pílula.
pub fn pill_button(ui: &mut Ui, label: &str, width: f32, height: f32, enabled: bool) -> Response {
    pill_button_colored(ui, label, width, height, enabled, ACCENT, ON_ACCENT)
}

pub fn pill_button_colored(
    ui: &mut Ui,
    label: &str,
    width: f32,
    height: f32,
    enabled: bool,
    fill: Color32,
    fg: Color32,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), sense);
    let down = enabled && resp.is_pointer_button_down_on();
    let k = anim::press(ui.ctx(), resp.id, down);
    // O botão muda de cor suavemente quando é habilitado.
    let on = ui.ctx().animate_bool_with_time(resp.id.with("on"), enabled, 0.2);
    let mut bg = SURFACE_HI.lerp_to_gamma(fill, on);
    if down {
        bg = bg.gamma_multiply(0.8);
    }
    ui.painter().rect_filled(anim::shrink(rect, k), radius(height), bg);
    let fg = MUTED.lerp_to_gamma(fg, on);
    paint_text_fit(ui, rect.center(), label, 17.0 * k, fg, width - 16.0);
    resp
}

pub fn pill_button_outline(ui: &mut Ui, label: &str, width: f32, height: f32, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let (fill, stroke, fg) = if selected {
        (ACCENT, Stroke::new(1.0, ACCENT), ON_ACCENT)
    } else {
        (SURFACE_HI, Stroke::new(1.0, BORDER), TEXT)
    };
    let k = anim::press(ui.ctx(), resp.id, resp.is_pointer_button_down_on());
    ui.painter()
        .rect(anim::shrink(rect, k), radius(height), fill, stroke, StrokeKind::Inside);
    paint_text_fit(ui, rect.center(), label, 15.0 * k, fg, width - 8.0);
    resp
}

// ------------------------------------------------------------------ ícones --

#[derive(Clone, Copy)]
pub enum Icon {
    Back,
    Close,
    Plus,
    Send,
    Trash,
    Chat,
    Gallery,
    Note,
    Phone,
    Person,
    Info,
    Logout,
    Heart,
    HeartFilled,
    Mic,
    Smile,
    Play,
}

pub fn paint_icon(ui: &Ui, icon: Icon, center: Pos2, size: f32, color: Color32) {
    let p = ui.painter();
    let s = size / 2.0;
    let line = (size * 0.09).max(1.4);
    let stroke = Stroke::new(line, color);
    match icon {
        Icon::Mic => {
            let r = Rect::from_center_size(center - vec2(0.0, s * 0.3), vec2(s * 0.8, s * 1.3));
            p.rect_filled(r, radius(r.width()), color);
            let arc = (0..=12).map(|i| {
                let a = (i as f32 / 12.0) * std::f32::consts::PI;
                center + vec2(a.cos() * s * 0.7, a.sin() * s * 0.6 - s * 0.05)
            });
            p.add(egui::Shape::line(arc.collect(), stroke));
            p.line_segment([center + vec2(0.0, s * 0.55), center + vec2(0.0, s)], stroke);
        }
        Icon::Smile => {
            p.circle_stroke(center, s, stroke);
            for dx in [-0.35, 0.35] {
                p.circle_filled(center + vec2(s * dx, -s * 0.25), line * 0.8, color);
            }
            let arc = (2..=10).map(|i| {
                let a = (i as f32 / 12.0) * std::f32::consts::PI;
                center + vec2(a.cos() * s * 0.55, a.sin() * s * 0.5 + s * 0.05)
            });
            p.add(egui::Shape::line(arc.collect(), stroke));
        }
        Icon::Play => {
            p.add(egui::Shape::convex_polygon(
                vec![center + vec2(-s * 0.6, -s * 0.8), center + vec2(s * 0.8, 0.0), center + vec2(-s * 0.6, s * 0.8)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Back => {
            p.line_segment([center + vec2(s * 0.3, -s), center + vec2(-s * 0.6, 0.0)], stroke);
            p.line_segment([center + vec2(-s * 0.6, 0.0), center + vec2(s * 0.3, s)], stroke);
            p.line_segment([center + vec2(-s * 0.6, 0.0), center + vec2(s, 0.0)], stroke);
        }
        Icon::Close => {
            let k = s * 0.8;
            p.line_segment([center + vec2(-k, -k), center + vec2(k, k)], stroke);
            p.line_segment([center + vec2(-k, k), center + vec2(k, -k)], stroke);
        }
        Icon::Plus => {
            p.line_segment([center + vec2(-s, 0.0), center + vec2(s, 0.0)], stroke);
            p.line_segment([center + vec2(0.0, -s), center + vec2(0.0, s)], stroke);
        }
        Icon::Send => {
            let pts = vec![
                center + vec2(-s, -s * 0.9),
                center + vec2(s * 1.05, 0.0),
                center + vec2(-s, s * 0.9),
                center + vec2(-s * 0.45, 0.0),
            ];
            p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Chat => {
            let r = Rect::from_center_size(center + vec2(0.0, -s * 0.12), vec2(s * 2.0, s * 1.55));
            p.rect_stroke(r, CornerRadius::same((s * 0.55) as u8), stroke, StrokeKind::Middle);
            let b = r.bottom();
            let x = r.left() + s * 0.45;
            p.add(egui::Shape::line(
                vec![pos2(x, b), pos2(x - s * 0.2, b + s * 0.5), pos2(x + s * 0.55, b)],
                stroke,
            ));
            for dx in [-0.5, 0.0, 0.5] {
                p.circle_filled(r.center() + vec2(s * dx, 0.0), s * 0.12, color);
            }
        }
        Icon::Gallery => {
            let r = Rect::from_center_size(center, vec2(s * 2.0, s * 1.65));
            p.rect_stroke(r, CornerRadius::same(4), stroke, StrokeKind::Middle);
            p.circle_filled(center + vec2(-s * 0.4, -s * 0.28), s * 0.2, color);
            p.add(egui::Shape::line(
                vec![
                    center + vec2(-s * 0.85, s * 0.55),
                    center + vec2(-s * 0.2, -s * 0.1),
                    center + vec2(s * 0.25, s * 0.38),
                    center + vec2(s * 0.5, s * 0.12),
                    center + vec2(s * 0.85, s * 0.55),
                ],
                stroke,
            ));
        }
        Icon::Note => {
            let r = Rect::from_center_size(center, vec2(s * 1.65, s * 2.0));
            p.rect_stroke(r, CornerRadius::same(4), stroke, StrokeKind::Middle);
            for dy in [-0.45, 0.0, 0.45] {
                p.line_segment(
                    [center + vec2(-s * 0.45, s * dy), center + vec2(s * 0.45, s * dy)],
                    stroke,
                );
            }
        }
        Icon::Phone => {
            let c = center + vec2(s * 0.55, -s * 0.55);
            let r = s * 1.3;
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = (180.0 - 90.0 * i as f32 / 16.0).to_radians();
                    c + vec2(a.cos(), a.sin()) * r
                })
                .collect();
            p.add(egui::Shape::line(pts.clone(), Stroke::new(s * 0.5, color)));
            p.circle_filled(pts[0], s * 0.36, color);
            p.circle_filled(pts[16], s * 0.36, color);
        }
        Icon::Person => {
            p.circle_stroke(center + vec2(0.0, -s * 0.45), s * 0.5, stroke);
            let c = center + vec2(0.0, s * 1.0);
            let r = s * 0.9;
            let mut pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = (180.0 + 180.0 * i as f32 / 16.0).to_radians();
                    c + vec2(a.cos(), a.sin()) * r
                })
                .collect();
            pts.push(pts[0]);
            p.add(egui::Shape::line(pts, stroke));
        }
        Icon::Info => {
            p.circle_stroke(center, s * 0.95, stroke);
            p.text(center, Align2::CENTER_CENTER, "i", FontId::proportional(size * 0.62), color);
        }
        Icon::Logout => {
            let st = stroke;
            p.add(egui::Shape::line(
                vec![
                    center + vec2(s * 0.1, -s * 0.9),
                    center + vec2(-s * 0.8, -s * 0.9),
                    center + vec2(-s * 0.8, s * 0.9),
                    center + vec2(s * 0.1, s * 0.9),
                ],
                st,
            ));
            p.line_segment([center + vec2(-s * 0.2, 0.0), center + vec2(s * 0.9, 0.0)], st);
            p.line_segment([center + vec2(s * 0.45, -s * 0.45), center + vec2(s * 0.9, 0.0)], st);
            p.line_segment([center + vec2(s * 0.45, s * 0.45), center + vec2(s * 0.9, 0.0)], st);
        }
        Icon::Heart => {
            let k = s * 1.05 / 16.0;
            let mut pts: Vec<Pos2> = (0..=40)
                .map(|i| {
                    let t = i as f32 / 40.0 * std::f32::consts::TAU;
                    let x = 16.0 * t.sin().powi(3);
                    let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
                    center + vec2(x * k, -y * k + s * 0.1)
                })
                .collect();
            pts.push(pts[0]);
            p.add(egui::Shape::line(pts, stroke));
        }
        Icon::HeartFilled => {
            let c = center + vec2(0.0, -s * 0.05);
            p.circle_filled(c + vec2(-s * 0.48, -s * 0.3), s * 0.55, color);
            p.circle_filled(c + vec2(s * 0.48, -s * 0.3), s * 0.55, color);
            p.add(egui::Shape::convex_polygon(
                vec![
                    c + vec2(-s * 0.98, -s * 0.12),
                    c + vec2(s * 0.98, -s * 0.12),
                    c + vec2(0.0, s * 0.95),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Trash => {
            let k = s * 0.8;
            p.line_segment([center + vec2(-k, -k * 0.6), center + vec2(k, -k * 0.6)], stroke);
            p.line_segment([center + vec2(-k * 0.35, -k * 0.9), center + vec2(k * 0.35, -k * 0.9)], stroke);
            p.rect_stroke(
                Rect::from_min_max(center + vec2(-k * 0.7, -k * 0.6), center + vec2(k * 0.7, k)),
                CornerRadius::same(2),
                stroke,
                StrokeKind::Middle,
            );
        }
    }
}

/// Botão redondo com ícone (voltar, fechar, enviar…).
pub fn icon_button(ui: &mut Ui, icon: Icon, diameter: f32, fill: Option<Color32>, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(diameter, diameter), Sense::click());
    let k = anim::press(ui.ctx(), resp.id, resp.is_pointer_button_down_on());
    let k = k * k * k; // botões pequenos precisam encolher mais para se notar
    if let Some(mut f) = fill {
        if resp.is_pointer_button_down_on() {
            f = f.gamma_multiply(0.75);
        }
        ui.painter().circle_filled(rect.center(), diameter / 2.0 * k, f);
    } else if resp.is_pointer_button_down_on() {
        ui.painter()
            .circle_filled(rect.center(), diameter / 2.0, SURFACE_HI);
    }
    paint_icon(ui, icon, rect.center(), diameter * 0.38 * k, color);
    resp
}

/// Botão flutuante "+" no canto inferior direito da área de conteúdo.
pub fn fab(ui: &mut Ui, id: &str, area: Rect, since: f64) -> bool {
    let d = 60.0;
    let pos = area.right_bottom() - vec2(d + 18.0, d + 18.0);
    let mut clicked = false;
    egui::Area::new(Id::NULL.with(id))
        .fixed_pos(pos)
        .order(egui::Order::Middle)
        .fade_in(false)
        .show(ui.ctx(), |ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(d, d), Sense::click());
            let down = resp.is_pointer_button_down_on();
            // Surge com efeito de mola logo depois de a tela aparecer.
            let grow = anim::spring(anim::progress(ui.ctx(), since + 0.12, 0.6));
            let k = grow * anim::press(ui.ctx(), resp.id, down);
            let fill = if down { ACCENT_DIM } else { ACCENT };
            let r = anim::shrink(rect, k);
            ui.painter().rect_filled(r, radius(r.height()), fill);
            paint_icon(ui, Icon::Plus, r.center(), d * 0.38 * k, Color32::BLACK);
            clicked = resp.clicked();
        });
    clicked
}

/// Entrada de diálogo: cresce com efeito de mola.
pub fn pop_in(ctx: &egui::Context, layer: egui::LayerId, rect: Rect, since: f64) {
    let k = 0.8 + 0.2 * anim::spring(anim::progress(ctx, since, 0.5));
    ctx.set_transform_layer(layer, anim::scale_about(rect.center(), k));
}

// ------------------------------------------------------------------ avatar --

fn avatar_color(name: &str) -> Color32 {
    const PALETTE: [Color32; 8] = [
        Color32::from_gray(58),
        Color32::from_gray(72),
        Color32::from_gray(86),
        Color32::from_gray(100),
        Color32::from_gray(64),
        Color32::from_gray(78),
        Color32::from_gray(92),
        Color32::from_gray(52),
    ];
    let h = name
        .bytes()
        .fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    PALETTE[(h % 8) as usize]
}

pub fn photo_uri(path: &str) -> String {
    format!("file://{path}")
}

pub fn paint_avatar(ui: &Ui, rect: Rect, name: &str, photo: Option<&str>) {
    let size = rect.width();
    if let Some(p) = photo.filter(|p| std::path::Path::new(p).exists()) {
        Image::new(photo_uri(p))
            .fit_to_exact_size(vec2(size, size))
            .corner_radius(CornerRadius::same((size / 2.0) as u8))
            .paint_at(ui, rect);
        return;
    }
    ui.painter()
        .circle_filled(rect.center(), size / 2.0, avatar_color(name));
    let initial = name
        .trim()
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".into());
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial,
        FontId::proportional(size * 0.45),
        Color32::WHITE,
    );
}

pub fn avatar(ui: &mut Ui, name: &str, photo: Option<&str>, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    paint_avatar(ui, rect, name, photo);
    resp
}

// ------------------------------------------------------------------- texto --

/// Pinta texto em uma linha só, cortando com "…" se passar da largura.
pub fn paint_text_clipped(ui: &Ui, pos: Pos2, text: &str, font: FontId, color: Color32, max_w: f32) {
    let mut job = LayoutJob::single_section(
        text.replace('\n', " "),
        TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job.wrap.max_width = max_w.max(10.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(pos, galley, color);
}

/// Texto centralizado que diminui a fonte até caber em `max_w`.
pub fn paint_text_fit(ui: &Ui, center: Pos2, text: &str, size: f32, color: Color32, max_w: f32) {
    let mut font = size;
    let mut galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(font), color);
    if galley.size().x > max_w && max_w > 0.0 {
        font = (font * max_w / galley.size().x).max(8.0).floor();
        galley = ui
            .painter()
            .layout_no_wrap(text.to_string(), FontId::proportional(font), color);
    }
    ui.painter().galley(center - galley.size() / 2.0, galley, color);
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(MUTED)
}


/// Ícone grande e centralizado (telas vazias).
pub fn big_icon(ui: &mut Ui, icon: Icon, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_icon(ui, icon, rect.center(), size * 0.8, color);
}
