//! Modelos 3D desenhados por software e a saudação "Olá" escrita à mão.

use eframe::egui::{epaint::Vertex, pos2, vec2, Color32, Mesh, Pos2, Shape, Stroke, Ui};

use crate::{anim, theme};

type V = [f32; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Gira, ilumina, ordena de trás para frente e pinta os triângulos.
fn render(ui: &Ui, center: Pos2, size: f32, faces: Vec<([V; 3], Color32)>) {
    let t = anim::now(ui.ctx()) as f32;
    let (ay, ax) = ((t * 0.9).sin() * 0.6, -0.25 + (t * 0.6).sin() * 0.1);
    let rot = |p: V| {
        let (x, z) = (p[0] * ay.cos() + p[2] * ay.sin(), -p[0] * ay.sin() + p[2] * ay.cos());
        [x, p[1] * ax.cos() - z * ax.sin(), p[1] * ax.sin() + z * ax.cos()]
    };
    let mut tris: Vec<([V; 3], Color32)> = faces.into_iter().map(|(f, c)| (f.map(rot), c)).collect();
    tris.sort_by(|a, b| {
        // O maior triângulo do balão não pode cobrir os pontos: usa o vértice mais distante.
        let z = |f: &[V; 3]| f[0][2].min(f[1][2]).min(f[2][2]);
        z(&a.0).total_cmp(&z(&b.0))
    });
    let mut mesh = Mesh::default();
    for (f, color) in tris {
        let (u, v) = (sub(f[1], f[0]), sub(f[2], f[0]));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
        let light = 0.45 + 0.55 * ((-0.3 * n[0] - 0.5 * n[1] + 0.8 * n[2]) / len).abs();
        let shade = |c: u8| (c as f32 * light).min(255.0) as u8;
        let color = Color32::from_rgb(shade(color.r()), shade(color.g()), shade(color.b()));
        for p in f {
            let k = 4.0 / (4.0 - p[2]);
            mesh.indices.push(mesh.vertices.len() as u32);
            mesh.vertices.push(Vertex {
                pos: center + vec2(p[0], p[1]) * size * k,
                uv: eframe::egui::epaint::WHITE_UV,
                color,
            });
        }
    }
    ui.painter().add(Shape::mesh(mesh));
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
}

/// Tubo ao longo de um caminho, com raio variável.
fn tube(faces: &mut Vec<([V; 3], Color32)>, path: &[(V, f32)], color: Color32) {
    const SIDES: usize = 14;
    let ring = |i: usize| -> Vec<V> {
        let (p, r) = path[i];
        let a = path[i.saturating_sub(1)].0;
        let b = path[(i + 1).min(path.len() - 1)].0;
        let d = sub(b, a);
        let len = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-6);
        let side = [-d[1] / len, d[0] / len];
        (0..SIDES)
            .map(|s| {
                let q = s as f32 / SIDES as f32 * std::f32::consts::TAU;
                [p[0] + side[0] * q.cos() * r, p[1] + side[1] * q.cos() * r, p[2] + q.sin() * r]
            })
            .collect()
    };
    for i in 0..path.len() - 1 {
        let (a, b) = (ring(i), ring(i + 1));
        for s in 0..SIDES {
            let n = (s + 1) % SIDES;
            faces.push(([a[s], a[n], b[n]], color));
            faces.push(([a[s], b[n], b[s]], color));
        }
    }
}

/// Telefone 3D.
pub fn phone(ui: &Ui, center: Pos2, size: f32) {
    let path: Vec<(V, f32)> = (0..=40)
        .map(|i| {
            let u = i as f32 / 40.0;
            let a = (0.15 + 0.7 * u) * std::f32::consts::PI;
            let end = (u.min(1.0 - u) / 0.04).min(1.0).sqrt();
            let cup = if u.min(1.0 - u) < 0.2 { 0.3 } else { 0.15 };
            ([a.cos(), a.sin() - 0.6, 0.0], cup * end.max(0.05))
        })
        .collect();
    let mut faces = Vec::new();
    tube(&mut faces, &path, theme::ACCENT);
    render(ui, center, size, faces);
}

/// Balão de conversa 3D com três pontinhos.
pub fn bubble(ui: &Ui, center: Pos2, size: f32) {
    const N: usize = 48;
    let outline: Vec<[f32; 2]> = (0..N)
        .map(|i| {
            let a = i as f32 / N as f32 * std::f32::consts::TAU;
            // A "cauda" é um bico no canto inferior esquerdo.
            let d = (a - 2.35).abs();
            let r = 1.0 + 0.38 * (1.0 - d / 0.4).max(0.0);
            [a.cos() * r, a.sin() * r]
        })
        .collect();
    let mut faces = Vec::new();
    for i in 0..N {
        let (a, b) = (outline[i], outline[(i + 1) % N]);
        for z in [-0.22, 0.22] {
            faces.push(([[0.0, 0.0, z], [a[0], a[1], z], [b[0], b[1], z]], theme::ACCENT));
        }
        faces.push(([[a[0], a[1], -0.22], [b[0], b[1], -0.22], [b[0], b[1], 0.22]], theme::ACCENT));
        faces.push(([[a[0], a[1], -0.22], [b[0], b[1], 0.22], [a[0], a[1], 0.22]], theme::ACCENT));
    }
    for x in [-0.45, 0.0, 0.45] {
        // Disco voltado para a frente.
        let p = |i: usize| {
            let q = i as f32 / 16.0 * std::f32::consts::TAU;
            [x + q.cos() * 0.14, q.sin() * 0.14, 0.26]
        };
        for i in 0..16 {
            faces.push(([[x, 0.0, 0.26], p(i), p(i + 1)], Color32::BLACK));
        }
    }
    render(ui, center, size, faces);
}

/// "Olá" em letra cursiva, desenhado aos poucos (`t` de 0 a 1).
pub fn hello(ui: &Ui, center: Pos2, t: f32) {
    // Pontos de controle em uma grade de 240 x 100; cada lista é um traço.
    const STROKES: [&[(f32, f32)]; 4] = [
        &[(58.0, 22.0), (30.0, 28.0), (18.0, 62.0), (34.0, 84.0), (60.0, 74.0), (74.0, 44.0), (64.0, 22.0), (48.0, 30.0), (62.0, 46.0), (84.0, 40.0)],
        &[(84.0, 72.0), (108.0, 48.0), (122.0, 20.0), (116.0, 6.0), (106.0, 26.0), (104.0, 64.0), (114.0, 84.0), (134.0, 70.0)],
        &[(174.0, 48.0), (154.0, 46.0), (140.0, 66.0), (146.0, 84.0), (164.0, 76.0), (176.0, 48.0), (172.0, 72.0), (182.0, 84.0), (200.0, 70.0)],
        &[(166.0, 28.0), (182.0, 10.0)],
    ];
    let mut lines: Vec<Vec<Pos2>> = Vec::new();
    for s in STROKES {
        let at = |i: isize| s[i.clamp(0, s.len() as isize - 1) as usize];
        let mut pts = Vec::new();
        for i in 0..s.len() as isize - 1 {
            for step in 0..10 {
                // Catmull-Rom: curva suave que passa pelos pontos.
                let u = step as f32 / 10.0;
                let f = |a: f32, b: f32, c: f32, d: f32| {
                    0.5 * (2.0 * b + (c - a) * u + (2.0 * a - 5.0 * b + 4.0 * c - d) * u * u + (3.0 * b - a - 3.0 * c + d) * u * u * u)
                };
                let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
                let p = pos2(f(a.0, b.0, c.0, d.0), f(a.1, b.1, c.1, d.1));
                pts.push(center + (p.to_vec2() - vec2(109.0, 46.0)) * 1.4);
            }
        }
        let last = at(s.len() as isize - 1);
        pts.push(center + (vec2(last.0, last.1) - vec2(109.0, 46.0)) * 1.4);
        lines.push(pts);
    }
    let total: usize = lines.iter().map(Vec::len).sum();
    let mut left = (total as f32 * t) as usize;
    for mut pts in lines {
        let n = pts.len().min(left);
        left -= n;
        pts.truncate(n);
        if let (Some(&a), Some(&b)) = (pts.first(), pts.last()) {
            ui.painter().circle_filled(a, 4.0, theme::TEXT);
            ui.painter().circle_filled(b, 4.0, theme::TEXT);
            ui.painter().add(Shape::line(pts, Stroke::new(8.0, theme::TEXT)));
        }
    }
}
