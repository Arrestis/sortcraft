//! The app's hat icon: a slouched, folded wizard hat drawn from simple convex shapes.
//! The same shapes are rasterised for the window icon and painted live in the top bar.

use eframe::egui::{self, Color32, Painter, Pos2, Rect, Shape, Stroke};

type P = [f32; 2];

const BROWN: [u8; 4] = [124, 86, 52, 255];
const BROWN_D: [u8; 4] = [90, 60, 34, 255];
const BROWN_L: [u8; 4] = [152, 108, 68, 255];
const BROWN_DD: [u8; 4] = [70, 46, 26, 255];
const OUTLINE: [u8; 4] = [46, 30, 16, 255];

fn ellipse(c: P, rx: f32, ry: f32, n: usize) -> Vec<P> {
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            [c[0] + rx * a.cos(), c[1] + ry * a.sin()]
        })
        .collect()
}

fn spine() -> Vec<(f32, f32, f32)> {
    vec![
        (0.50, 0.72, 0.42),
        (0.48, 0.56, 0.34),
        (0.47, 0.42, 0.27),
        (0.48, 0.30, 0.20),
        (0.54, 0.19, 0.13),
        (0.66, 0.12, 0.075),
        (0.80, 0.12, 0.035),
        (0.90, 0.17, 0.006),
    ]
}

fn nrm(v: P) -> P {
    let l = (v[0] * v[0] + v[1] * v[1]).sqrt().max(1e-6);
    [v[0] / l, v[1] / l]
}

fn cone_edges() -> (Vec<P>, Vec<P>) {
    let s = spine();
    let n = s.len();
    let (mut l, mut r) = (vec![], vec![]);
    for i in 0..n {
        let d = if i == 0 {
            [s[1].0 - s[0].0, s[1].1 - s[0].1]
        } else if i == n - 1 {
            [s[n - 1].0 - s[n - 2].0, s[n - 1].1 - s[n - 2].1]
        } else {
            let a = nrm([s[i].0 - s[i - 1].0, s[i].1 - s[i - 1].1]);
            let b = nrm([s[i + 1].0 - s[i].0, s[i + 1].1 - s[i].1]);
            [a[0] + b[0], a[1] + b[1]]
        };
        let d = nrm(d);
        let p = [-d[1], d[0]];
        let w = s[i].2 / 2.0;
        l.push([s[i].0 - p[0] * w, s[i].1 - p[1] * w]);
        r.push([s[i].0 + p[0] * w, s[i].1 + p[1] * w]);
    }
    (l, r)
}

/// Convex pieces, back to front.
pub fn pieces() -> Vec<(Vec<P>, [u8; 4])> {
    let mut v = vec![];
    v.push((ellipse([0.5, 0.78], 0.49, 0.15, 48), BROWN_DD));
    v.push((ellipse([0.5, 0.765], 0.45, 0.12, 48), BROWN));
    v.push((ellipse([0.53, 0.745], 0.30, 0.07, 40), BROWN_D));
    let (l, r) = cone_edges();
    let shades = [BROWN, BROWN_L, BROWN, BROWN_D, BROWN_L, BROWN, BROWN_D];
    for i in 0..l.len() - 1 {
        v.push((vec![l[i], r[i], r[i + 1], l[i + 1]], shades[i % shades.len()]));
    }
    // band around the base of the cone
    let t = 0.28;
    let bl = [l[0][0] + (l[1][0] - l[0][0]) * t, l[0][1] + (l[1][1] - l[0][1]) * t];
    let br = [r[0][0] + (r[1][0] - r[0][0]) * t, r[0][1] + (r[1][1] - r[0][1]) * t];
    v.push((vec![l[0], r[0], br, bl], BROWN_DD));
    v
}

fn inside(poly: &[P], q: P) -> bool {
    let mut pos = false;
    let mut neg = false;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let c = (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
        if c > 0.0 {
            pos = true
        } else if c < 0.0 {
            neg = true
        }
        if pos && neg {
            return false;
        }
    }
    true
}

pub fn icon_data(size: u32) -> egui::IconData {
    let pcs = pieces();
    let ss = 4;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (mut r, mut g, mut b, mut cov) = (0u32, 0u32, 0u32, 0u32);
            for sy in 0..ss {
                for sx in 0..ss {
                    let q = [
                        (x as f32 + (sx as f32 + 0.5) / ss as f32) / size as f32,
                        (y as f32 + (sy as f32 + 0.5) / ss as f32) / size as f32,
                    ];
                    if let Some((_, c)) = pcs.iter().rev().find(|(p, _)| inside(p, q)) {
                        r += c[0] as u32;
                        g += c[1] as u32;
                        b += c[2] as u32;
                        cov += 1;
                    }
                }
            }
            if cov == 0 {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                rgba.extend_from_slice(&[
                    (r / cov) as u8,
                    (g / cov) as u8,
                    (b / cov) as u8,
                    (cov * 255 / (ss * ss) as u32) as u8,
                ]);
            }
        }
    }
    egui::IconData { rgba, width: size, height: size }
}

fn c32(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

pub fn paint(painter: &Painter, rect: Rect) {
    let side = rect.width().min(rect.height());
    let origin = rect.center() - egui::vec2(side / 2.0, side / 2.0);
    let map = |p: P| Pos2::new(origin.x + p[0] * side, origin.y + p[1] * side);
    for (poly, col) in pieces() {
        painter.add(Shape::convex_polygon(
            poly.iter().map(|p| map(*p)).collect(),
            c32(col),
            Stroke::NONE,
        ));
    }
    let stroke = Stroke::new((side / 40.0).max(1.0), c32(OUTLINE));
    let mut brim: Vec<Pos2> = ellipse([0.5, 0.78], 0.49, 0.15, 48).into_iter().map(map).collect();
    brim.push(brim[0]);
    painter.add(Shape::line(brim, stroke));
    let (l, r) = cone_edges();
    painter.add(Shape::line(l.iter().map(|p| map(*p)).collect(), stroke));
    painter.add(Shape::line(r.iter().map(|p| map(*p)).collect(), stroke));
    // folds / creases
    let crease = Stroke::new((side / 55.0).max(0.8), c32(BROWN_DD));
    for (i, k) in [(2usize, 0.25f32), (3, 0.6), (4, 0.3)] {
        let a = l[i];
        let b = r[i];
        let m = [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k + 0.03];
        painter.add(Shape::line(vec![map(a), map(m), map([b[0] - 0.02, b[1]])], crease));
    }
}
