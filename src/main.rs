#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod arr;
mod demo;
mod folders;
mod hat;
mod media;
mod launch;
mod model;
mod ops;
mod scan;
mod splash;
mod storage;
mod theme;

use eframe::egui;
use std::path::PathBuf;
use std::sync::Arc;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot: Option<PathBuf> = None;
    let mut inner_size = [1440.0_f32, 900.0_f32];
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--screenshot" && i + 1 < args.len() {
            screenshot = Some(PathBuf::from(&args[i + 1]));
            i += 1;
        } else if args[i] == "--size" && i + 1 < args.len() {
            if let Some((w, h)) = args[i + 1].split_once('x') {
                if let (Ok(w), Ok(h)) = (w.parse::<f32>(), h.parse::<f32>()) {
                    inner_size = [w.clamp(900.0, 3840.0), h.clamp(560.0, 2160.0)];
                }
            }
            i += 1;
        }
        i += 1;
    }

    let mut vp = egui::ViewportBuilder::default()
        .with_title("SortCraft — Sonarr & Radarr Library Repair")
        .with_inner_size(inner_size)
        .with_min_inner_size([960.0, 600.0])
        .with_icon(Arc::new(hat::icon_data(64)));
    if screenshot.is_some() {
        vp = vp.with_active(false);
        #[cfg(windows)]
        {
            vp = vp.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport: vp,
        run_and_return: true,
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    if screenshot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }

    eframe::run_native(
        "SortCraft",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, screenshot)))),
    )
}
