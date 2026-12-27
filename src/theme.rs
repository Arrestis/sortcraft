use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, TextStyle};

pub const HEADER: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);
pub const TOOLBAR: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
pub const CONTENT: Color32 = Color32::from_rgb(0x20, 0x20, 0x20);
pub const CARD: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b);
pub const CARD_BORDER: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
pub const CONSOLE: Color32 = Color32::from_rgb(0x17, 0x17, 0x17);
pub const TEXT: Color32 = Color32::from_rgb(0xd6, 0xd6, 0xd6);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x8c, 0x8c, 0x8c);
pub const WHITE: Color32 = Color32::from_rgb(0xf2, 0xf2, 0xf2);

pub const SONARR: Color32 = Color32::from_rgb(0x63, 0x76, 0xff);
pub const RADARR: Color32 = Color32::from_rgb(0xff, 0xc2, 0x30);
pub const PLEX: Color32 = Color32::from_rgb(0xf0, 0x7b, 0x2c);
pub const JELLYFIN: Color32 = Color32::from_rgb(0xb0, 0x6a, 0xe0);
pub const NAV_ACTIVE: Color32 = Color32::from_rgb(0x3e, 0x9b, 0xef);

pub const OK: Color32 = Color32::from_rgb(0x27, 0xc2, 0x4c);
pub const RELINK: Color32 = Color32::from_rgb(0x4c, 0xa8, 0xff);
pub const DUP: Color32 = Color32::from_rgb(0xff, 0x90, 0x2b);
pub const MISSING: Color32 = Color32::from_rgb(0xf0, 0x50, 0x50);
pub const ERROR: Color32 = Color32::from_rgb(0xc2, 0x2e, 0x5a);
pub const MANUAL: Color32 = Color32::from_rgb(0x9b, 0x7d, 0xd4);

pub fn setup(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.text_styles = [
        (TextStyle::Heading, FontId::new(21.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 26.0;

    let mut v = egui::Visuals::dark();
    v.panel_fill = CONTENT;
    v.window_fill = Color32::from_rgb(0x2c, 0x2c, 0x2c);
    v.window_stroke = Stroke::new(1.0_f32, CARD_BORDER);
    v.extreme_bg_color = Color32::from_rgb(0x1a, 0x1a, 0x1a);
    v.faint_bg_color = Color32::from_rgb(0x26, 0x26, 0x26);
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = SONARR.gamma_multiply(0.6);
    v.selection.stroke = Stroke::new(1.0_f32, WHITE);
    v.hyperlink_color = NAV_ACTIVE;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, CARD_BORDER);
    v.widgets.inactive.bg_fill = Color32::from_rgb(0x36, 0x36, 0x36);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x36, 0x36, 0x36);
    v.widgets.hovered.bg_fill = Color32::from_rgb(0x42, 0x42, 0x42);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x42, 0x42, 0x42);
    v.widgets.active.bg_fill = Color32::from_rgb(0x4a, 0x4a, 0x4a);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(0x4a, 0x4a, 0x4a);
    v.widgets.open.weak_bg_fill = Color32::from_rgb(0x42, 0x42, 0x42);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = egui::CornerRadius::same(3);
    }
    v.window_corner_radius = egui::CornerRadius::same(6);
    v.striped = true;
    style.visuals = v;
    ctx.set_style(style);
}
