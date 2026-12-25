//! A big red "launch" button on a hazard-striped plate, used for deleting duplicates.
//! Locked: a clear safety cover sits over a dull button. Armed: the cover is flipped
//! open and the button glows.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};

const YELLOW: Color32 = Color32::from_rgb(0xf5, 0xc2, 0x18);
const STRIPE_DARK: Color32 = Color32::from_rgb(0x1a, 0x1a, 0x1a);

fn ellipse(c: Pos2, rx: f32, ry: f32, n: usize) -> Vec<Pos2> {
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            Pos2::new(c.x + rx * a.cos(), c.y + ry * a.sin())
        })
        .collect()
}

/// Draws the launch button. `radius` is the red dome's radius; `caption` is printed on
/// the dome and `plate_label` on the plate below it. Returns the click response
/// (clicks only count when `armed`).
pub fn launch_button(
    ui: &mut Ui,
    radius: f32,
    armed: bool,
    caption: &str,
    plate_label: &str,
) -> egui::Response {
    let pad = 14.0;
    let label_h = if plate_label.is_empty() { 0.0 } else { 26.0 };
    let side = radius * 2.0 + 26.0 + pad * 2.0;
    let size = Vec2::new(side.max(radius * 2.0 + 120.0), side + label_h);
    let (rect, resp) = ui.allocate_exact_size(
        size,
        if armed { Sense::click() } else { Sense::hover() },
    );
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let p = ui.painter_at(rect.expand(6.0));
    let t = ui.input(|i| i.time) as f32;

    // ---- hazard plate
    p.rect_filled(rect, 10.0, STRIPE_DARK);
    {
        let clip = ui.painter_at(rect.shrink(1.0));
        let step = 16.0;
        let h = rect.height();
        let mut x = rect.left() - h;
        while x < rect.right() + h {
            let pts = vec![
                Pos2::new(x, rect.bottom()),
                Pos2::new(x + step * 0.5, rect.bottom()),
                Pos2::new(x + step * 0.5 + h, rect.top()),
                Pos2::new(x + h, rect.top()),
            ];
            let col = if armed {
                YELLOW
            } else {
                Color32::from_rgb(0x8a, 0x74, 0x2a)
            };
            clip.add(Shape::convex_polygon(pts, col, Stroke::NONE));
            x += step;
        }
    }
    let inner = rect.shrink(9.0);
    p.rect_filled(inner, 7.0, Color32::from_rgb(0x2a, 0x2b, 0x2e));
    p.rect_stroke(
        inner,
        7.0,
        Stroke::new(1.0_f32, Color32::from_rgb(0x4a, 0x4b, 0x50)),
        egui::StrokeKind::Inside,
    );
    // screws
    for (dx, dy) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
        let c = Pos2::new(
            if dx > 0.0 { inner.left() + 9.0 } else { inner.right() - 9.0 },
            if dy > 0.0 { inner.top() + 9.0 } else { inner.bottom() - 9.0 },
        );
        p.circle_filled(c, 3.2, Color32::from_rgb(0x6b, 0x6d, 0x72));
        p.line_segment(
            [c + Vec2::new(-2.0, -2.0), c + Vec2::new(2.0, 2.0)],
            Stroke::new(1.0_f32, Color32::from_rgb(0x33, 0x33, 0x36)),
        );
    }

    let center = Pos2::new(rect.center().x, inner.top() + pad + 13.0 + radius);
    let pressed = armed && resp.is_pointer_button_down_on();
    let hovered = armed && resp.hovered();

    // ---- glow when armed
    if armed {
        let pulse = 0.5 + 0.5 * (t * 3.2).sin();
        for i in 0..6 {
            let r = radius + 14.0 + i as f32 * 3.0;
            let a = ((60.0 - i as f32 * 9.0) * (0.45 + 0.55 * pulse)).max(0.0) as u8;
            p.circle_stroke(
                center,
                r,
                Stroke::new(3.0_f32, Color32::from_rgba_unmultiplied(0xff, 0x30, 0x30, a)),
            );
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }

    // ---- bezel
    p.circle_filled(center, radius + 13.0, Color32::from_rgb(0x15, 0x15, 0x17));
    p.circle_filled(center, radius + 10.0, Color32::from_rgb(0x55, 0x57, 0x5c));
    p.circle_filled(center, radius + 7.0, Color32::from_rgb(0x22, 0x23, 0x26));

    // ---- dome
    let (base, top, hi) = if armed {
        (
            Color32::from_rgb(0x7a, 0x0c, 0x0c),
            if hovered {
                Color32::from_rgb(0xf0, 0x2a, 0x2a)
            } else {
                Color32::from_rgb(0xd8, 0x1e, 0x1e)
            },
            Color32::from_rgba_unmultiplied(255, 255, 255, 90),
        )
    } else {
        (
            Color32::from_rgb(0x3e, 0x1c, 0x1c),
            Color32::from_rgb(0x6c, 0x30, 0x30),
            Color32::from_rgba_unmultiplied(255, 255, 255, 30),
        )
    };
    let depth = if pressed { 1.5 } else { 6.0 };
    let dome_c = center + Vec2::new(0.0, if pressed { 3.0 } else { -1.5 });
    p.circle_filled(dome_c + Vec2::new(0.0, depth), radius, base);
    p.circle_filled(dome_c, radius, top);
    // inner shading ring
    p.circle_stroke(
        dome_c,
        radius - 2.0,
        Stroke::new(3.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 40)),
    );
    // gloss highlight
    p.add(Shape::convex_polygon(
        ellipse(
            dome_c + Vec2::new(0.0, -radius * 0.42),
            radius * 0.62,
            radius * 0.30,
            40,
        ),
        hi,
        Stroke::NONE,
    ));
    p.text(
        dome_c + Vec2::new(0.0, radius * 0.12),
        Align2::CENTER_CENTER,
        caption,
        FontId::proportional((radius * 0.36).clamp(11.0, 22.0)),
        if armed {
            Color32::WHITE
        } else {
            Color32::from_rgb(0xb8, 0x9a, 0x9a)
        },
    );

    // ---- safety cover when locked
    if !armed {
        let cov = Rect::from_center_size(center, Vec2::splat(radius * 2.0 + 22.0));
        p.rect_filled(
            cov,
            8.0,
            Color32::from_rgba_unmultiplied(0xc8, 0xd8, 0xe8, 34),
        );
        p.rect_stroke(
            cov,
            8.0,
            Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(0xd8, 0xe8, 0xf8, 120)),
            egui::StrokeKind::Inside,
        );
        // reflection streak
        p.line_segment(
            [
                cov.left_top() + Vec2::new(10.0, cov.height() * 0.55),
                cov.left_top() + Vec2::new(cov.width() * 0.55, 10.0),
            ],
            Stroke::new(3.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 40)),
        );
        // hinge + lock tag
        p.rect_filled(
            Rect::from_center_size(
                Pos2::new(cov.center().x, cov.top()),
                Vec2::new(cov.width() * 0.6, 5.0),
            ),
            2.0,
            Color32::from_rgb(0x70, 0x72, 0x78),
        );
        let tag = Rect::from_center_size(
            Pos2::new(cov.center().x, cov.bottom() - 2.0),
            Vec2::new(68.0, 18.0),
        );
        p.rect_filled(tag, 4.0, YELLOW);
        p.text(
            tag.center(),
            Align2::CENTER_CENTER,
            "🔒 LOCKED",
            FontId::proportional(11.0),
            Color32::BLACK,
        );
    } else {
        // flipped-open cover behind the top edge
        let cov_top = center.y - radius - 13.0;
        let w = radius * 2.0 + 22.0;
        let pts = vec![
            Pos2::new(center.x - w * 0.5, cov_top),
            Pos2::new(center.x + w * 0.5, cov_top),
            Pos2::new(center.x + w * 0.42, cov_top - 9.0),
            Pos2::new(center.x - w * 0.42, cov_top - 9.0),
        ];
        p.add(Shape::convex_polygon(
            pts,
            Color32::from_rgba_unmultiplied(0xc8, 0xd8, 0xe8, 50),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0xd8, 0xe8, 0xf8, 140)),
        ));
    }

    if !plate_label.is_empty() {
        p.text(
            Pos2::new(rect.center().x, inner.bottom() - 11.0),
            Align2::CENTER_CENTER,
            plate_label,
            FontId::monospace(11.0),
            if armed {
                YELLOW
            } else {
                Color32::from_rgb(0x8c, 0x8c, 0x8c)
            },
        );
    }
    resp
}
