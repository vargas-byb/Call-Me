//! Animações no estilo iOS: molas, entradas em cascata e transições de tela.

use eframe::egui::{
    emath::TSTransform, epaint::ClippedShape, layers::ShapeIdx, pos2, vec2, Color32, Context, Id,
    Rect, Shape, Ui,
};

pub const TRANSITION: f32 = 0.42;

pub fn now(ctx: &Context) -> f64 {
    ctx.input(|i| i.time)
}

/// Avanço de 0 a 1 desde `start`. Pede novos quadros enquanto não termina.
pub fn progress(ctx: &Context, start: f64, duration: f32) -> f32 {
    let t = ((now(ctx) - start) as f32 / duration).clamp(0.0, 1.0);
    if t < 1.0 {
        ctx.request_repaint();
    }
    t
}

/// Curva das transições de navegação: arranca rápido e assenta devagar.
pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(4)
}

/// Mola com um pequeno "quique" antes de parar.
pub fn spring(t: f32) -> f32 {
    if t >= 1.0 {
        1.0
    } else {
        1.0 - (-7.0 * t).exp() * (9.0 * t).cos()
    }
}

/// Fator de tamanho de um botão: encolhe um pouco enquanto está pressionado.
pub fn press(ctx: &Context, id: Id, down: bool) -> f32 {
    1.0 - 0.05 * ctx.animate_bool_with_time(id.with("press"), down, 0.12)
}

pub fn shrink(rect: Rect, k: f32) -> Rect {
    Rect::from_center_size(rect.center(), rect.size() * k)
}

/// Marca a posição atual na lista de desenho.
pub fn mark(ui: &Ui) -> ShapeIdx {
    ui.painter().add(Shape::Noop)
}

/// Move/escala tudo o que foi desenhado entre duas marcas.
pub fn transform(ui: &Ui, start: ShapeIdx, end: ShapeIdx, t: TSTransform) {
    let layer = ui.layer_id();
    ui.ctx()
        .graphics_mut(|g| g.entry(layer).transform_range(start, end, t));
}

/// Escala em torno de um ponto.
pub fn scale_about(center: eframe::egui::Pos2, k: f32) -> TSTransform {
    TSTransform::new(center.to_vec2() * (1.0 - k), k)
}

pub fn slide(x: f32, y: f32) -> TSTransform {
    TSTransform::from_translation(vec2(x, y))
}

/// Entrada em cascata: cada item sobe e aparece um pouco depois do anterior.
pub fn reveal<R>(ui: &mut Ui, since: f64, index: usize, add: impl FnOnce(&mut Ui) -> R) -> R {
    let delay = index.min(10) as f64 * 0.055;
    let e = ease(progress(ui.ctx(), since + delay, 0.55));
    let start = mark(ui);
    let out = ui
        .scope(|ui| {
            ui.multiply_opacity(e);
            add(ui)
        })
        .inner;
    if e < 1.0 {
        let end = mark(ui);
        transform(ui, start, end, slide(0.0, (1.0 - e) * 28.0));
    }
    out
}

/// Cópia do que foi desenhado entre duas marcas (a tela que está saindo).
pub fn snapshot(ui: &Ui, start: ShapeIdx, end: ShapeIdx) -> Vec<ClippedShape> {
    let layer = ui.layer_id();
    ui.ctx().graphics(|g| {
        g.get(layer)
            .map(|list| {
                list.all_entries()
                    .skip(start.0)
                    .take(end.0.saturating_sub(start.0))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// Redesenha uma tela guardada, deslocada na horizontal.
pub fn paint_snapshot(ui: &Ui, shapes: &[ClippedShape], x: f32) {
    let layer = ui.layer_id();
    let start = mark(ui);
    ui.ctx().graphics_mut(|g| {
        let list = g.entry(layer);
        for s in shapes {
            list.add(s.clip_rect, s.shape.clone());
        }
    });
    let end = mark(ui);
    transform(ui, start, end, slide(x, 0.0));
}

/// Escurece a tela que fica por baixo durante a transição.
pub fn dim(ui: &Ui, rect: Rect, x: f32, amount: f32) {
    ui.painter().rect_filled(
        rect.translate(vec2(x, 0.0)),
        0.0,
        Color32::from_black_alpha((amount.clamp(0.0, 1.0) * 140.0) as u8),
    );
}

/// Anéis que se expandem atrás de um logo.
pub fn rings(ui: &Ui, center: eframe::egui::Pos2, radius: f32) {
    let time = now(ui.ctx());
    for i in 0..2 {
        let p = ((time * 0.4 + i as f64 * 0.5) % 1.0) as f32;
        ui.painter().circle_stroke(
            pos2(center.x, center.y),
            radius + p * 30.0,
            eframe::egui::Stroke::new(1.2, Color32::from_white_alpha(((1.0 - p) * 50.0) as u8)),
        );
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(33));
}
