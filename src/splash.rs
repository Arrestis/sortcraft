//! Startup splash: the hat floats in the middle while video cards tumble out of it.

use crate::hat;
use crate::theme::*;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};

pub const DURATION: f32 = 3.2;

fn rot(c: Pos2, v: Vec2, a: f32) -> Pos2 {
    let (s, co) = a.sin_cos();
    c + egui::vec2(v.x * co - v.y * s, v.x * s + v.y * co)
}

fn fade(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a.clamp(0.0, 1.0))
}

/// One falling "video": a film card with sprocket holes and a play button.
fn video_card(p: &egui::Painter, c: Pos2, size: f32, angle: f32, color: Color32, alpha: f32) {
    let w = size;
    let h = size * 0.72;
    let quad = |hw: f32, hh: f32, off: Vec2| -> Vec<Pos2> {
        [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)]
            .iter()
            .map(|(x, y)| rot(c, egui::vec2(x + off.x, y + off.y), angle))
            .collect()
    };
    // body
    p.add(Shape::convex_polygon(quad(w / 2.0, h / 2.0, Vec2::ZERO), fade(Color32::from_rgb(0x1c, 0x1c, 0x1c), alpha), Stroke::new(1.5_f32, fade(color, alpha))));
    // coloured screen
    p.add(Shape::convex_polygon(quad(w * 0.36, h * 0.30, Vec2::ZERO), fade(color.gamma_multiply(0.85), alpha), Stroke::NONE));
    // sprocket holes top & bottom
    for i in 0..5 {
        let x = -w * 0.4 + i as f32 * w * 0.2;
        for y in [-h * 0.42, h * 0.42] {
            p.add(Shape::convex_polygon(quad(w * 0.035, h * 0.04, egui::vec2(x, y)), fade(Color32::from_rgb(0xdd, 0xdd, 0xdd), alpha * 0.8), Stroke::NONE));
        }
    }
    // play triangle
    let tri: Vec<Pos2> = [(-w * 0.08, -h * 0.15), (w * 0.12, 0.0), (-w * 0.08, h * 0.15)]
        .iter()
        .map(|(x, y)| rot(c, egui::vec2(*x, *y), angle))
        .collect();
    p.add(Shape::convex_polygon(tri, fade(Color32::WHITE, alpha), Stroke::NONE));
}

fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(747796405).wrapping_add(2891336453);
    x = ((x >> ((x >> 28) + 4)) ^ x).wrapping_mul(277803737);
    ((x >> 22) ^ x) as f32 / u32::MAX as f32
}

/// Draws the splash over everything. `t` is seconds since start.
pub fn paint(ctx: &egui::Context, t: f32) {
    let screen = ctx.screen_rect();
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("splash")));
    let alpha = if t > DURATION - 0.5 { ((DURATION - t) / 0.5).clamp(0.0, 1.0) } else { (t / 0.25).clamp(0.0, 1.0).max(0.6) };

    p.rect_filled(screen, 0.0, fade(Color32::from_rgb(0x1b, 0x1b, 0x1b), alpha));
    // soft spotlight behind the hat
    let center = screen.center() - egui::vec2(0.0, screen.height() * 0.02);
    for k in 0..12 {
        let r = 60.0 + k as f32 * 22.0;
        p.circle_filled(center, r, fade(Color32::from_rgb(0x35, 0x2a, 0x1e), alpha * 0.07));
    }

    let hat_size = (screen.height() * 0.30).clamp(140.0, 300.0);
    let bob = (t * 2.4).sin() * 6.0;
    let tilt_c = center + egui::vec2(0.0, bob);
    let mouth = tilt_c + egui::vec2(0.0, hat_size * 0.30);

    // videos fall from the brim (drawn behind the hat so they appear to drop out of it)
    let n = 22;
    for i in 0..n {
        let start = i as f32 * 0.11;
        let life = t - start;
        if life < 0.0 {
            continue;
        }
        let vx = (hash(i * 3 + 1) - 0.5) * 360.0;
        let vy = -120.0 - hash(i * 3 + 2) * 160.0;
        let g = 900.0;
        let pos = mouth + egui::vec2(vx * life, vy * life + 0.5 * g * life * life);
        if pos.y > screen.bottom() + 60.0 {
            continue;
        }
        let spin = (hash(i * 7 + 5) - 0.5) * 6.0;
        let size = 34.0 + hash(i * 11 + 3) * 26.0;
        let grow = (life / 0.25).clamp(0.2, 1.0);
        let color = match i % 3 {
            0 => SONARR,
            1 => RADARR,
            _ => NAV_ACTIVE,
        };
        video_card(&p, pos, size * grow, spin * life, color, alpha);
    }

    let hr = Rect::from_center_size(tilt_c, egui::vec2(hat_size, hat_size));
    // draw the hat on a child painter so it shares the foreground layer
    let hp = p.clone().with_clip_rect(screen);
    hp_with_alpha(&hp, hr, alpha);

    // title block
    let ty = hr.top() - 118.0;
    p.text(egui::pos2(screen.center().x, ty), Align2::CENTER_TOP, "SortCraft", FontId::proportional(46.0), fade(WHITE, alpha));
    p.text(
        egui::pos2(screen.center().x, ty + 58.0),
        Align2::CENTER_TOP,
        "Sorting your Sonarr & Radarr libraries back into place",
        FontId::proportional(15.0),
        fade(TEXT_DIM, alpha),
    );
    // progress bar
    let bw = 260.0;
    let bar = Rect::from_min_size(egui::pos2(screen.center().x - bw / 2.0, screen.bottom() - 70.0), egui::vec2(bw, 4.0));
    p.rect_filled(bar, 2.0, fade(Color32::from_rgb(0x33, 0x33, 0x33), alpha));
    let k = (t / (DURATION - 0.5)).clamp(0.0, 1.0);
    p.rect_filled(Rect::from_min_size(bar.min, egui::vec2(bw * k, 4.0)), 2.0, fade(NAV_ACTIVE, alpha));
    p.text(
        egui::pos2(screen.center().x, bar.bottom() + 14.0),
        Align2::CENTER_TOP,
        "Click to skip",
        FontId::proportional(11.5),
        fade(Color32::from_rgb(0x66, 0x66, 0x66), alpha),
    );
}

fn hp_with_alpha(p: &egui::Painter, r: Rect, alpha: f32) {
    let mut p = p.clone();
    p.set_opacity(alpha);
    hat::paint(&p, r);
}
