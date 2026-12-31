//! Workspace views, the settings form and the confirmation dialog.

use super::*;
use egui_extras::{Column, TableBuilder};

fn draw_rows_table(ui: &mut Ui, id: &str, rows: &mut [Row], vis: &[usize], locked: bool) {
    let gap = 8.0_f32 * 7.0;
    let min_inner = 850.0_f32;
    let min_outer = min_inner + gap + 30.0;
    let avail = ui.available_width();
    let mut draw = |ui: &mut Ui| {
        let total = (ui.available_width() - 30.0 - gap).max(min_inner);
        let chk_w = 26.0;
        let svc_w = 64.0;
        let status_w = 76.0;
        let size_w = 94.0;
        let action_w = 156.0;
        let flex = (total - chk_w - svc_w - status_w - size_w - action_w).max(320.0);
        let title_w = flex * 0.25;
        let path_w = (flex - title_w) * 0.5;
        Frame::new()
            .fill(Color32::from_rgb(0x24, 0x24, 0x24))
            .stroke(Stroke::new(1.0_f32, CARD_BORDER))
            .corner_radius(4)
            .inner_margin(Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.push_id(id, |ui| {
                    TableBuilder::new(ui)
                        .striped(true)
                        .auto_shrink(false)
                        .cell_layout(Layout::left_to_right(Align::Center))
                        .column(Column::exact(chk_w))
                        .column(Column::exact(title_w).clip(true))
                        .column(Column::exact(svc_w))
                        .column(Column::exact(path_w).clip(true))
                        .column(Column::exact(path_w).clip(true))
                        .column(Column::exact(status_w))
                        .column(Column::exact(size_w).clip(true))
                        .column(Column::exact(action_w).clip(true))
                        .header(30.0, |mut h| {
                            for t in [
                                "",
                                "Title",
                                "Service",
                                "Current DB Path",
                                "Found HDD Path",
                                "Status",
                                "Size / Quality",
                                "Proposed Action",
                            ] {
                                h.col(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(t)
                                                .strong()
                                                .size(12.5)
                                                .color(Color32::from_rgb(0xb8, 0xb8, 0xb8)),
                                        )
                                        .truncate(),
                                    );
                                });
                            }
                        })
                        .body(|body| {
                            body.rows(32.0, vis.len(), |mut row| {
                                let i = vis[row.index()];
                                let r = &mut rows[i];
                                row.col(|ui| {
                                    ui.add_enabled(
                                        !locked && !r.applied && r.action.is_change(),
                                        egui::Checkbox::without_text(&mut r.selected),
                                    );
                                });
                                row.col(|ui| {
                                    let t = RichText::new(&r.title).color(if r.applied {
                                        TEXT_DIM
                                    } else {
                                        WHITE
                                    });
                                    let resp = ui.add(egui::Label::new(t).truncate());
                                    resp.on_hover_text(format!(
                                        "{} {}\n{}",
                                        r.title, r.detail, r.note
                                    ));
                                    if !r.detail.is_empty() {
                                        ui.label(
                                            RichText::new(&r.detail).size(11.0).color(TEXT_DIM),
                                        );
                                    }
                                });
                                row.col(|ui| {
                                    badge(
                                        ui,
                                        r.service.name(),
                                        service_color(r.service),
                                        svc_dark(r.service),
                                    );
                                });
                                row.col(|ui| {
                                    let col = if r.status == Status::Ok {
                                        TEXT
                                    } else {
                                        Color32::from_rgb(0xa0, 0xa0, 0xa0)
                                    };
                                    path_label(ui, &r.current_path, col);
                                });
                                row.col(|ui| match &r.found_path {
                                    Some(p) if pkey(p) != pkey(&r.current_path) => {
                                        path_label(ui, p, RELINK)
                                    }
                                    Some(_) => {
                                        ui.label(
                                            RichText::new("= library path")
                                                .size(11.5)
                                                .color(TEXT_DIM),
                                        );
                                    }
                                    None if r.status == Status::Ok => {
                                        ui.label(
                                            RichText::new("✔ present")
                                                .size(11.5)
                                                .color(OK.gamma_multiply(0.8)),
                                        );
                                    }
                                    None => {
                                        ui.label(
                                            RichText::new("— not found")
                                                .size(11.5)
                                                .color(MISSING.gamma_multiply(0.85)),
                                        );
                                    }
                                });
                                row.col(|ui| {
                                    if let Some(e) = &r.error {
                                        badge(ui, "⚠ Error", ERROR, false).on_hover_text(e);
                                    } else if r.applied {
                                        badge(
                                            ui,
                                            "✔ Done",
                                            Color32::from_rgb(0x2f, 0x6b, 0x3d),
                                            false,
                                        );
                                    } else {
                                        badge(
                                            ui,
                                            r.status.label(),
                                            status_color(r.status),
                                            r.status != Status::Missing,
                                        )
                                        .on_hover_text(&r.note);
                                    }
                                });
                                row.col(|ui| {
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        ui.label(RichText::new(human_size(r.size)).size(12.0));
                                        if !r.quality.is_empty() {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&r.quality)
                                                        .size(10.5)
                                                        .color(TEXT_DIM),
                                                )
                                                .truncate(),
                                            );
                                        }
                                    });
                                });
                                row.col(|ui| {
                                    ui.add_enabled_ui(!locked && !r.applied, |ui| {
                                        let before = r.action;
                                        egui::ComboBox::from_id_salt(("act", i))
                                            .width((action_w - 30.0).max(110.0))
                                            .selected_text(
                                                RichText::new(r.action.label())
                                                    .color(action_color(r.action)),
                                            )
                                            .show_ui(ui, |ui| {
                                                for a in Action::ALL {
                                                    ui.selectable_value(
                                                        &mut r.action,
                                                        a,
                                                        RichText::new(a.label())
                                                            .color(action_color(a)),
                                                    );
                                                }
                                            });
                                        if before != r.action {
                                            r.selected = r.action.is_change();
                                            if r.action == Action::Relink && r.found_path.is_none()
                                            {
                                                r.action = Action::ManualReview;
                                                r.selected = false;
                                            }
                                        }
                                    });
                                    if !r.note.is_empty() {
                                        ui.label(RichText::new("ℹ").color(TEXT_DIM))
                                            .on_hover_text(&r.note);
                                    }
                                });
                            });
                        });
                });
            });
    };
    if avail < min_outer - 1.0 {
        egui::ScrollArea::horizontal()
            .id_salt(("hscroll", id))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(min_outer);
                draw(ui);
            });
    } else {
        draw(ui);
    }
}

fn draw_duplicates_table(
    ui: &mut Ui,
    rows: &mut [Row],
    vis: &[usize],
    locked: bool,
    mode: DeleteMode,
) -> Option<usize> {
    let gap = 8.0_f32 * 6.0;
    let min_inner = 890.0_f32;
    let min_outer = min_inner + gap + 30.0;
    let avail = ui.available_width();
    let override_click: std::cell::Cell<Option<usize>> = std::cell::Cell::new(None);
    let mut draw = |ui: &mut Ui| {
        let total = (ui.available_width() - 30.0 - gap).max(min_inner);
        let keep_w = 88.0;
        let svc_w = 64.0;
        let qual_w = 128.0;
        let size_w = 86.0;
        let dec_w = 160.0;
        let flex = (total - keep_w - svc_w - qual_w - size_w - dec_w).max(360.0);
        let title_w = flex * 0.34;
        let path_w = flex * 0.66;
        Frame::new()
            .fill(Color32::from_rgb(0x24, 0x24, 0x24))
            .stroke(Stroke::new(1.0_f32, CARD_BORDER))
            .corner_radius(4)
            .inner_margin(Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.push_id("duplicates_table", |ui| {
                    TableBuilder::new(ui)
                        .striped(true)
                        .auto_shrink(false)
                        .cell_layout(Layout::left_to_right(Align::Center))
                        .column(Column::exact(keep_w))
                        .column(Column::exact(title_w).clip(true))
                        .column(Column::exact(svc_w))
                        .column(Column::exact(path_w).clip(true))
                        .column(Column::exact(qual_w).clip(true))
                        .column(Column::exact(size_w).clip(true))
                        .column(Column::exact(dec_w).clip(true))
                        .header(30.0, |mut h| {
                            for t in ["Keep", "Title", "Service", "File on Disk", "Quality / Resolution", "Size", "Decision / Include"] {
                                h.col(|ui| {
                                    ui.add(egui::Label::new(RichText::new(t).strong().size(12.5).color(Color32::from_rgb(0xb8, 0xb8, 0xb8))).truncate());
                                });
                            }
                        })
                        .body(|body| {
                            body.rows(38.0, vis.len(), |mut row| {
                                let i = vis[row.index()];
                                let r = &mut rows[i];
                                row.col(|ui| {
                                    let can_keep = !locked && !r.applied && r.on_disk && r.error.is_none() && r.group.is_some();
                                    let resp = ui
                                        .add_enabled(can_keep, egui::RadioButton::new(r.keep, "Keep"))
                                        .on_hover_text(if r.keep {
                                            "This copy is selected to be kept"
                                        } else {
                                            "Keep This Copy — override the automatic best-quality choice"
                                        });
                                    if resp.clicked() && !r.keep {
                                        override_click.set(Some(i));
                                    }
                                });
                                row.col(|ui| {
                                    let resp = ui.add(egui::Label::new(RichText::new(&r.title).color(if r.applied { TEXT_DIM } else { WHITE })).truncate());
                                    resp.on_hover_text(format!("{} {}\n{}", r.title, r.detail, r.note));
                                    let sub = if r.group.is_none() {
                                        "Library entry duplicate — manual review".to_string()
                                    } else {
                                        r.detail.clone()
                                    };
                                    if !sub.is_empty() {
                                        ui.add(egui::Label::new(RichText::new(sub).size(11.0).color(TEXT_DIM)).truncate());
                                    }
                                });
                                row.col(|ui| {
                                    badge(ui, r.service.name(), service_color(r.service), svc_dark(r.service));
                                });
                                row.col(|ui| {
                                    let p = r.target_file().to_string();
                                    let col = if r.keep { TEXT } else if r.on_disk { Color32::from_rgb(0xc4, 0xc4, 0xc4) } else { MISSING };
                                    path_label(ui, &p, col);
                                });
                                row.col(|ui| {
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        ui.add(egui::Label::new(RichText::new(if r.quality.is_empty() { "Unknown" } else { &r.quality }).size(12.0).color(WHITE)).truncate());
                                        let res_txt = if r.res > 0 { format!("{}p", r.res) } else { "SD/unknown".into() };
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!("{res_txt} • rank {}", r.quality_rank)).size(10.5).color(TEXT_DIM),
                                            )
                                            .truncate(),
                                        );
                                    });
                                });
                                row.col(|ui| {
                                    ui.label(RichText::new(human_size(r.size)).size(12.0));
                                });
                                row.col(|ui| {
                                    if let Some(e) = &r.error {
                                        badge(ui, "⚠ Error", ERROR, false).on_hover_text(e);
                                    } else if r.group.is_none() {
                                        badge(ui, "Manual Review", MANUAL, false).on_hover_text(&r.note);
                                    } else if r.keep {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            badge(ui, "✔ Kept", OK, true);
                                            if r.keep_overridden {
                                                badge(ui, "OVERRIDE", MANUAL, false).on_hover_text("Kept by manual choice instead of the automatic ranking");
                                            } else {
                                                ui.label(RichText::new("auto").size(10.5).color(TEXT_DIM));
                                            }
                                        });
                                    } else if r.applied {
                                        badge(ui, "✔ Deleted", Color32::from_rgb(0x2f, 0x6b, 0x3d), false);
                                    } else if !r.on_disk {
                                        badge(ui, "Missing path", MISSING, false).on_hover_text(&r.note);
                                    } else {
                                        let resp = ui
                                            .horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 5.0;
                                                ui.add_enabled(!locked, egui::Checkbox::without_text(&mut r.selected));
                                                ui.label(RichText::new(if r.selected { "Delete" } else { "Skipped" }).size(12.0).color(if r.selected { MISSING } else { TEXT_DIM }));
                                                if r.selected {
                                                    ui.label(
                                                        RichText::new(if mode == DeleteMode::RecycleBin { "> Recycle Bin" } else { "> permanent" })
                                                            .size(10.5)
                                                            .color(TEXT_DIM),
                                                    );
                                                }
                                            })
                                            .response;
                                        resp.on_hover_text(format!(
                                            "{}\n{}",
                                            if r.selected { "Included in the deletion plan" } else { "Excluded — this copy will be left alone" },
                                            r.note
                                        ));
                                    }
                                });
                            });
                        });
                });
            });
    };
    if avail < min_outer - 1.0 {
        egui::ScrollArea::horizontal()
            .id_salt("dups_hscroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(min_outer);
                draw(ui);
            });
    } else {
        draw(ui);
    }
    override_click.get()
}

fn summary_chip(ui: &mut Ui, label: &str, value: String, color: Color32) {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, CARD_BORDER))
        .corner_radius(4)
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new(label).size(10.5).strong().color(TEXT_DIM));
                ui.label(RichText::new(value).size(17.0).strong().color(color));
            });
        });
}

impl App {
    /// Mode banner: always drawn from the Dry-Run / backup / Safety Lock state.
    fn mode_banner_ui(&mut self, ui: &mut Ui) {
        let (l, t) = self.mode_banner();
        let (col, icon) = match l {
            Level::Error => (MISSING, "⛔"),
            Level::Warn => (DUP, "⏳"),
            Level::Ok => (OK, "🔓"),
            _ => (NAV_ACTIVE, "🔒"),
        };
        let mut dismiss = false;
        Frame::new()
            .fill(col.gamma_multiply(0.12))
            .stroke(Stroke::new(1.0_f32, col.gamma_multiply(0.7)))
            .corner_radius(4)
            .inner_margin(Margin::symmetric(12, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icon).color(col).size(14.0));
                    ui.label(RichText::new(t).color(WHITE).strong());
                    if let Some(at) = self.armed_backup_at.filter(|_| self.live_armed()) {
                        ui.label(RichText::new(format!("backup {}", at.format("%H:%M:%S"))).size(12.0).color(TEXT_DIM));
                    }
                    if self.backup_in_flight {
                        ui.add(egui::Spinner::new().size(14.0).color(col));
                    }
                    if self.backup_error.is_some() {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(egui::Button::new(RichText::new("✖").color(TEXT_DIM)).frame(false))
                                .on_hover_text("Dismiss")
                                .clicked()
                            {
                                dismiss = true;
                            }
                        });
                    }
                });
            });
        if dismiss {
            self.backup_error = None;
        }
        ui.add_space(4.0);
    }

    fn banners_ui(&mut self, ui: &mut Ui) {
        self.mode_banner_ui(ui);
        let mut remove = None;
        let n = self.banners.len();
        for i in (n.saturating_sub(3)..n).rev() {
            let (l, t) = &self.banners[i];
            let (col, icon) = match l {
                Level::Error => (MISSING, "⛔"),
                Level::Warn => (DUP, "⚠"),
                Level::Ok => (OK, "✔"),
                _ => (NAV_ACTIVE, "ℹ"),
            };
            Frame::new()
                .fill(col.gamma_multiply(0.14))
                .stroke(Stroke::new(1.0_f32, col.gamma_multiply(0.7)))
                .corner_radius(4)
                .inner_margin(Margin::symmetric(12, 7))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(icon).color(col).size(15.0));
                        ui.label(RichText::new(t).color(WHITE));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("✖").color(TEXT_DIM))
                                        .frame(false),
                                )
                                .on_hover_text("Dismiss")
                                .clicked()
                            {
                                remove = Some(i);
                            }
                        });
                    });
                });
            ui.add_space(4.0);
        }
        if let Some(i) = remove {
            self.banners.remove(i);
        }
    }

    pub(super) fn central(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(CONTENT))
            .show(ctx, |ui| {
                self.toolbar(ui);
                Frame::new()
                    .inner_margin(Margin {
                        left: 20,
                        right: 20,
                        top: 12,
                        bottom: 6,
                    })
                    .show(ui, |ui| {
                        self.banners_ui(ui);
                        match self.view {
                            View::Dashboard => self.dashboard(ui),
                            View::Backups => self.backups_view(ui),
                            View::Drives => self.drives_view(ui),
                            View::Duplicates => self.duplicates_view(ui),
                            View::Missing => self.missing_view(ui),
                            View::Activity => self.activity_view(ui),
                            View::Settings => {
                                egui::ScrollArea::vertical()
                                    .auto_shrink(false)
                                    .show(ui, |ui| self.settings_form(ui));
                            }
                        }
                    });
            });
    }

    fn empty_state(&mut self, ui: &mut Ui) {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(96.0, 96.0), Sense::hover());
            hat::paint(ui.painter(), r);
            ui.add_space(8.0);
            ui.label(RichText::new("No scan yet").size(22.0).strong().color(WHITE));
            ui.label(
                RichText::new("1. Settings: add Sonarr/Radarr URLs + API keys and pick your HDD drives.   2. Backup DBs.   3. Dry-Run Scan.")
                    .color(TEXT_DIM),
            );
            ui.add_space(14.0);
        });
        ui.horizontal(|ui| {
            let w = 3.0 * 170.0 + 16.0;
            ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
            if ui
                .add(egui::Button::new("⚙  Open Settings").min_size(egui::vec2(170.0, 34.0)))
                .clicked()
            {
                self.view = View::Settings;
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("🔍  Run Dry-Run Scan").color(Color32::BLACK))
                        .fill(NAV_ACTIVE)
                        .min_size(egui::vec2(170.0, 34.0)),
                )
                .clicked()
            {
                self.start_scan(After::Nothing);
            }
            if ui
                .add(egui::Button::new("Load sample data").min_size(egui::vec2(170.0, 34.0)))
                .on_hover_text("Explore the workflow with made-up titles. Nothing is touched.")
                .clicked()
            {
                self.load_demo();
            }
        });
    }

    fn stat_card(ui: &mut Ui, w: f32, value: String, label: &str, sub: &str, color: Color32) {
        let resp = Frame::new()
            .fill(CARD)
            .stroke(Stroke::new(1.0_f32, CARD_BORDER))
            .corner_radius(4)
            .inner_margin(Margin {
                left: 16,
                right: 10,
                top: 10,
                bottom: 10,
            })
            .show(ui, |ui| {
                ui.set_width(w - 28.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(label).size(12.5).color(TEXT_DIM));
                    ui.label(RichText::new(value).size(26.0).strong().color(color));
                    ui.add(
                        egui::Label::new(RichText::new(sub).size(11.0).color(TEXT_DIM)).truncate(),
                    );
                });
            })
            .response;
        let r = resp.rect;
        ui.painter().rect_filled(
            egui::Rect::from_min_size(r.min, egui::vec2(4.0, r.height())),
            egui::CornerRadius {
                nw: 4,
                sw: 4,
                ne: 0,
                se: 0,
            },
            color,
        );
    }

    /// Three tiles: Consolidate / Delete / Both. Returns the tile clicked.
    fn dup_mode_tiles(&self, ui: &mut Ui, tile_w: f32) -> Option<LoserAction> {
        let mut out = None;
        let cur = self.cfg.rules.loser_action;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (m, icon, title, sub, col) in [
                (LoserAction::Quarantine, "📦", "Consolidate", "move extra copies to Quarantine", DUP),
                (LoserAction::Delete, "🗑", "Delete", "delete extra copies", MISSING),
                (LoserAction::Both, "♻", "Both", "delete exact copies, quarantine the rest", Color32::from_rgb(0xff, 0x6a, 0x4a)),
            ] {
                let on = cur == m;
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(tile_w, 54.0), Sense::click());
                let p = ui.painter();
                p.rect(
                    rect,
                    5.0,
                    if on { col.gamma_multiply(0.18) } else if resp.hovered() { Color32::from_rgb(0x33, 0x33, 0x33) } else { Color32::from_rgb(0x26, 0x26, 0x26) },
                    Stroke::new(if on { 2.0_f32 } else { 1.0_f32 }, if on { col } else { CARD_BORDER }),
                    StrokeKind::Inside,
                );
                // radio dot
                let c = egui::pos2(rect.left() + 16.0, rect.center().y);
                p.circle_stroke(c, 7.0, Stroke::new(1.5_f32, if on { col } else { TEXT_DIM }));
                if on {
                    p.circle_filled(c, 4.0, col);
                }
                p.text(
                    egui::pos2(rect.left() + 32.0, rect.top() + 16.0),
                    Align2::LEFT_CENTER,
                    format!("{icon}  {title}"),
                    FontId::proportional(14.0),
                    if on { WHITE } else { TEXT },
                );
                let sub_g = ui.painter().layout(
                    sub.to_string(),
                    FontId::proportional(11.0),
                    TEXT_DIM,
                    tile_w - 40.0,
                );
                ui.painter().galley(egui::pos2(rect.left() + 32.0, rect.top() + 26.0), sub_g, TEXT_DIM);
                if resp.on_hover_text(m.describe()).clicked() {
                    out = Some(m);
                }
            }
        });
        out
    }

    /// "What do you want to do?" — the two main jobs side by side.
    fn workflow_panel(&mut self, ui: &mut Ui) {
        let gap = 10.0;
        let full = ui.available_width();
        let stacked = full < 980.0;
        let w = if stacked { full } else { ((full - gap) / 2.0).floor() };
        let relinks = self.pending_relinks();
        let missing = self.counts_for(|r| r.status == Status::Missing);
        let groups = self.duplicate_group_count();
        let plan = self.delete_plan();
        let extra = plan.len();
        let reclaim: u64 = plan
            .iter()
            .filter(|(_, r)| r.action != Action::KeepQuarantine)
            .map(|(_, r)| r.size)
            .sum();
        let idle = self.busy.is_none();
        let mut do_scan = false;
        let mut do_relink = false;
        let mut pick: Option<LoserAction> = None;
        let mut open_dups = false;
        let mut add_folder: Option<String> = None;
        let mut card1 = |ui: &mut Ui, this: &mut App| {
            card(ui, |ui| {
                ui.set_width(w - 30.0);
                ui.set_min_height(118.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("1").size(13.0).strong().color(Color32::BLACK).background_color(RELINK));
                    ui.label(RichText::new("Scan media folders & relink libraries").size(15.0).strong().color(WHITE));
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.label(RichText::new("Libraries:").size(12.5).color(TEXT_DIM));
                    for s in Service::ALL {
                        let col = service_color(s);
                        let on = this.cfg.uses(s);
                        let txt = RichText::new(s.name()).size(13.0).color(if on { col } else { TEXT_DIM });
                        ui.checkbox(this.cfg.use_mut(s), txt)
                            .on_hover_text(format!("Include {} in the scan and relink", s.name()));
                    }
                });
                let folders = this.media_folders().clone();
                let searching = this.folders_searching;
                for (kind, label, col) in [
                    (MediaKind::Tv, "TV = Sonarr:", SONARR),
                    (MediaKind::Movies, "Movies = Radarr:", RADARR),
                ] {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([112.0, 18.0], egui::Label::new(RichText::new(label).size(12.5).color(col)));
                        let mut any = false;
                        for f in folders.iter().filter(|f| f.kind == kind) {
                            any = true;
                            let info = this.drives_info.iter().find(|d| pkey(&d.path) == pkey(&f.path));
                            let (fill, tip) = match info {
                                _ if !f.enabled => (Color32::from_rgb(0x2a, 0x2a, 0x2a), "switched off".to_string()),
                                Some(d) if !d.online => (MISSING, "not found — drive offline or folder moved".to_string()),
                                Some(d) => (Color32::from_rgb(0x3a, 0x3a, 0x3a), format!("{} video files", d.files)),
                                None => (Color32::from_rgb(0x2e, 0x3a, 0x4a), "not scanned yet — press Scan folders".to_string()),
                            };
                            badge(ui, &format!("🗁 {}", f.path), fill, false)
                                .on_hover_text(format!("{} — {tip}{}", kind.label(), if f.auto { " (auto-found)" } else { " (added by you)" }));
                        }
                        if !any {
                            ui.label(RichText::new(if searching { "searching…" } else { "none found" }).size(12.0).color(DUP));
                        }
                        if kind == MediaKind::Movies {
                            if searching {
                                ui.add(egui::Spinner::new().size(12.0));
                            }
                            if ui
                                .small_button("+ Add folder…")
                                .on_hover_text("Add another TV or Movies folder by hand")
                                .clicked()
                            {
                                let mut p = String::new();
                                Self::browse_folder(&mut p, "Choose a TV or Movies folder");
                                if !p.is_empty() {
                                    add_folder = Some(p);
                                }
                            }
                        }
                    });
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let b = egui::Button::new(RichText::new("🔍  Scan folders").color(Color32::BLACK).strong())
                        .fill(NAV_ACTIVE)
                        .min_size(egui::vec2(130.0, 30.0));
                    if ui.add_enabled(idle, b).on_hover_text("Dry-Run: nothing is changed").clicked() {
                        do_scan = true;
                    }
                    let b = egui::Button::new(
                        RichText::new(if relinks > 0 { format!("🔄  Relink libraries ({relinks})") } else { "🔄  Relink libraries".into() })
                            .color(Color32::BLACK)
                            .strong(),
                    )
                    .fill(RELINK)
                    .min_size(egui::vec2(150.0, 30.0));
                    if ui.add_enabled(idle, b).on_hover_text("Shows every relink and asks before changing Sonarr, Radarr, Plex or Jellyfin").clicked() {
                        do_relink = true;
                    }
                    ui.label(
                        RichText::new(if this.scan_done_at.is_some() {
                            format!("{relinks} to relink • {missing} missing")
                        } else {
                            "not scanned yet".into()
                        })
                        .size(12.0)
                        .color(if relinks > 0 { RELINK } else { TEXT_DIM }),
                    );
                });
            });
        };
        let mut card2 = |ui: &mut Ui, this: &mut App| {
            card(ui, |ui| {
                ui.set_width(w - 30.0);
                ui.set_min_height(118.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("2").size(13.0).strong().color(Color32::BLACK).background_color(DUP));
                    ui.label(RichText::new("Duplicates — what should happen to the extra copies?").size(15.0).strong().color(WHITE));
                });
                ui.add_space(4.0);
                let tile_w = ((w - 30.0 - 16.0) / 3.0).floor();
                pick = this.dup_mode_tiles(ui, tile_w);
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let b = egui::Button::new(RichText::new("🚀  Review & launch").color(Color32::WHITE).strong())
                        .fill(Color32::from_rgb(0xc8, 0x22, 0x22))
                        .min_size(egui::vec2(150.0, 30.0));
                    if ui.add(b).clicked() {
                        open_dups = true;
                    }
                    ui.label(
                        RichText::new(format!(
                            "{groups} groups • {extra} extra copies • {}",
                            if reclaim > 0 { format!("{} freed", human_size(reclaim)) } else { "nothing deleted".into() }
                        ))
                        .size(12.0)
                        .color(if extra > 0 { DUP } else { TEXT_DIM }),
                    );
                });
            });
        };
        if stacked {
            card1(ui, self);
            ui.add_space(gap);
            card2(ui, self);
        } else {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.vertical(|ui| card1(ui, self));
                ui.vertical(|ui| card2(ui, self));
            });
        }
        if let Some(p) = add_folder {
            self.add_folder(&p);
        }
        if do_scan {
            self.start_scan(After::Nothing);
        }
        if do_relink {
            self.relink_action();
        }
        if let Some(m) = pick {
            self.choose_dup_mode(m, false);
        }
        if open_dups {
            self.view = View::Duplicates;
        }
    }

    fn dashboard(&mut self, ui: &mut Ui) {
        if self.rows.is_empty() && self.busy.is_none() {
            self.workflow_panel(ui);
            self.empty_state(ui);
            return;
        }
        if ui.available_height() < 700.0 {
            egui::ScrollArea::vertical()
                .id_salt("dash_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.workflow_panel(ui);
                    ui.add_space(8.0);
                    self.dashboard_stats(ui);
                    ui.add_space(8.0);
                    let w = ui.available_width();
                    ui.allocate_ui_with_layout(
                        egui::vec2(w, 300.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            self.rows_table(ui, "dash", |_| true);
                        },
                    );
                });
        } else {
            self.workflow_panel(ui);
            ui.add_space(8.0);
            self.dashboard_stats(ui);
            ui.add_space(8.0);
            self.rows_table(ui, "dash", |_| true);
        }
    }

    fn dashboard_stats(&mut self, ui: &mut Ui) {
        let c = |s: Status| self.counts_for(|r| r.status == s);
        let gap = 10.0;
        let s_sub = format!("{} episode files", self.counts.episode_files);
        let r_sub = format!("{} movie files", self.counts.movie_files);
        let vals = [
            c(Status::Ok),
            c(Status::Relink),
            c(Status::Duplicate),
            c(Status::Missing),
        ];
        let plex_sub = format!("{} library folders", self.counts.plex_libs.len());
        let jf_sub = format!("{} library folders", self.counts.jellyfin_libs.len());
        let mut cards: Vec<(String, &str, String, Color32)> = vec![];
        let base: [(String, &str, String, Color32); 6] = [
            (
                self.counts.series.to_string(),
                "Sonarr series",
                s_sub,
                if self.cfg.use_sonarr {
                    SONARR
                } else {
                    TEXT_DIM
                },
            ),
            (
                self.counts.movies.to_string(),
                "Radarr movies",
                r_sub,
                if self.cfg.use_radarr {
                    RADARR
                } else {
                    TEXT_DIM
                },
            ),
            (vals[0].to_string(), "OK", "file at library path".into(), OK),
            (
                vals[1].to_string(),
                "Relink",
                "found on another drive".into(),
                RELINK,
            ),
            (
                vals[2].to_string(),
                "Duplicate",
                "copies to consolidate".into(),
                DUP,
            ),
            (
                vals[3].to_string(),
                "Missing",
                "not found anywhere".into(),
                MISSING,
            ),
        ];
        let [b0, b1, b2, b3, b4, b5] = base;
        cards.push(b0);
        cards.push(b1);
        if self.cfg.use_plex {
            cards.push((self.counts.plex_items.to_string(), "Plex files", plex_sub, PLEX));
        }
        if self.cfg.use_jellyfin {
            cards.push((self.counts.jellyfin_items.to_string(), "Jellyfin files", jf_sub, JELLYFIN));
        }
        cards.extend([b2, b3, b4, b5]);
        let n = cards.len();
        let cols = if ui.available_width() >= 110.0 * n as f32 {
            n
        } else if ui.available_width() >= 480.0 {
            3
        } else {
            2
        };
        for chunk in cards.chunks(cols) {
            let w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).floor();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (value, label, sub, color) in chunk {
                    Self::stat_card(ui, w, value.clone(), label, sub, *color);
                }
            });
            ui.add_space(6.0);
        }
    }

    #[allow(dead_code)]
    fn post_sync_strip(&mut self, ui: &mut Ui) {
        let sync_ok = self.post_sync_ready();
        let backup_ok = self.safety_lock.backups_verified;
        let scan_ok = self.gate_scan();
        let groups = self.duplicate_group_count();
        let kept = self.kept_rows().len();
        let plan = self.delete_plan();
        let del_n = plan.len();
        let reclaim: u64 = plan.iter().map(|(_, r)| r.size).sum();
        let mode = self.cfg.delete_mode;
        let mut open_dups = false;
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                badge(ui, "POST-SYNC CLEANUP", Color32::from_rgb(0x3a, 0x32, 0x66), false)
                    .on_hover_text("Duplicate deletion unlocks only after a library sync completes and active HDD paths are verified.");
                if sync_ok {
                    badge(ui, "✔ Sync verified", OK, true);
                } else {
                    badge(ui, "○ Sync pending — apply Sync Libraries to Disk", Color32::from_rgb(0x4a, 0x4a, 0x4a), false);
                }
                if backup_ok {
                    badge(ui, "✔ Backups", OK, true);
                } else {
                    badge(ui, "○ Backups", Color32::from_rgb(0x4a, 0x4a, 0x4a), false);
                }
                if scan_ok {
                    badge(ui, "✔ Dry-Run scan", OK, true);
                } else {
                    badge(ui, "○ Dry-Run scan", Color32::from_rgb(0x4a, 0x4a, 0x4a), false);
                }
                ui.label(
                    RichText::new(format!(
                        "{groups} groups • {kept} kept • {del_n} to delete ({}) • {} reclaimable",
                        mode.label(),
                        human_size(reclaim)
                    ))
                    .size(12.5)
                    .color(if del_n > 0 { DUP } else { TEXT_DIM }),
                );
                if ui.small_button("Review Duplicates >").clicked() {
                    open_dups = true;
                }
            });
        });
        if open_dups {
            self.view = View::Duplicates;
        }
    }

    fn visible(&self, extra: &dyn Fn(&Row) -> bool) -> Vec<usize> {
        let q = self.filter_text.to_lowercase();
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                self.in_services(r)
                    && extra(r)
                    && self.filter_service.map(|s| s == r.service).unwrap_or(true)
                    && self.filter_status.map(|s| s == r.status).unwrap_or(true)
                    && (q.is_empty()
                        || r.title.to_lowercase().contains(&q)
                        || r.current_path.to_lowercase().contains(&q)
                        || r.found_path
                            .as_deref()
                            .unwrap_or("")
                            .to_lowercase()
                            .contains(&q))
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn filter_bar(&mut self, ui: &mut Ui, extra: &dyn Fn(&Row) -> bool) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Show").color(TEXT_DIM));
            egui::ComboBox::from_id_salt("svcfilter")
                .width(110.0)
                .selected_text(
                    self.filter_service
                        .map(|s| s.name())
                        .unwrap_or("All services"),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.filter_service, None, "All services");
                    ui.selectable_value(&mut self.filter_service, Some(Service::Sonarr), "Sonarr");
                    ui.selectable_value(&mut self.filter_service, Some(Service::Radarr), "Radarr");
                    ui.selectable_value(&mut self.filter_service, Some(Service::Plex), "Plex");
                    ui.selectable_value(&mut self.filter_service, Some(Service::Jellyfin), "Jellyfin");
                });
            ui.add_space(6.0);
            let total = self.counts_for(|r| extra(r));
            let sel = self.filter_status.is_none();
            let b = egui::Button::new(RichText::new(format!("All  {total}")).color(if sel {
                Color32::BLACK
            } else {
                TEXT
            }))
            .fill(if sel {
                NAV_ACTIVE
            } else {
                Color32::from_rgb(0x30, 0x30, 0x30)
            });
            if ui.add(b).clicked() {
                self.filter_status = None;
            }
            for s in Status::ALL {
                let n = self.counts_for(|r| r.status == s && extra(r));
                if n == 0 && self.filter_status != Some(s) {
                    continue;
                }
                let on = self.filter_status == Some(s);
                let col = status_color(s);
                let b =
                    egui::Button::new(RichText::new(format!("{}  {n}", s.label())).color(if on {
                        Color32::BLACK
                    } else {
                        col
                    }))
                    .fill(if on {
                        col
                    } else {
                        Color32::from_rgb(0x30, 0x30, 0x30)
                    })
                    .stroke(Stroke::new(1.0_f32, col.gamma_multiply(0.6)));
                if ui.add(b).clicked() {
                    self.filter_status = if on { None } else { Some(s) };
                }
            }
            let vis = self.visible(extra);
            if ui.small_button("Select all changes").clicked() {
                for &i in &vis {
                    let r = &mut self.rows[i];
                    r.selected = r.action.is_change() && !r.applied && r.error.is_none();
                }
            }
            if ui.small_button("Select none").clicked() {
                for &i in &vis {
                    self.rows[i].selected = false;
                }
            }
            let selected = vis.iter().filter(|&&i| self.rows[i].selected).count();
            ui.label(
                RichText::new(format!("{} shown • {} selected", vis.len(), selected))
                    .size(12.0)
                    .color(TEXT_DIM),
            );
        });
    }

    fn rows_table(&mut self, ui: &mut Ui, id: &str, extra: impl Fn(&Row) -> bool) {
        self.filter_bar(ui, &extra);
        ui.add_space(4.0);
        let vis = self.visible(&extra);
        let locked = self.busy.is_some();
        draw_rows_table(ui, id, &mut self.rows, &vis, locked);
    }

    fn backups_view(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            section_title(ui, "Backups & Safety");
            ui.label(
                RichText::new("Media is never moved or deleted until fresh, verified copies of the selected service databases exist, a Dry-Run has completed, and you confirm.")
                    .color(TEXT_DIM),
            );
            ui.add_space(10.0);
            let w = ((ui.available_width() - 24.0) / 3.0).max(260.0);
            ui.horizontal_wrapped(|ui| {
                for s in Service::ALL {
                    let selected = self.cfg.uses(s);
                    if !s.is_arr() && !selected {
                        continue;
                    }
                    card(ui, |ui| {
                        ui.set_width(w - 30.0);
                        ui.set_min_height(150.0);
                        ui.horizontal(|ui| {
                            badge(ui, s.name(), service_color(s), svc_dark(s));
                            let file = std::path::Path::new(self.cfg.db(s))
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default();
                            ui.add(egui::Label::new(RichText::new(file).strong().color(WHITE)).truncate());
                            if !selected {
                                ui.label(RichText::new("(not selected)").color(TEXT_DIM));
                            }
                        });
                        ui.add_space(4.0);
                        path_label(ui, self.cfg.db(s), TEXT);
                        ui.add_space(6.0);
                        match self.fresh_backup(s) {
                            Some(b) => {
                                badge(ui, "✔ Verified backup", OK, true);
                                ui.label(RichText::new(format!("{} • {} • {}", b.time.format("%Y-%m-%d %H:%M:%S"), human_size(b.size), b.method)).size(12.0));
                                path_label(ui, &b.path, TEXT_DIM);
                                if !b.sha256.is_empty() {
                                    ui.label(RichText::new(format!("sha256 {}…", &b.sha256[..b.sha256.len().min(16)])).monospace().size(11.0).color(TEXT_DIM));
                                }
                            }
                            None => {
                                badge(ui, "No fresh backup", if selected { MISSING } else { Color32::from_rgb(0x55, 0x55, 0x55) }, false);
                                ui.label(RichText::new(format!("Backups count as fresh for {} minutes.", self.cfg.backup_fresh_minutes)).size(12.0).color(TEXT_DIM));
                            }
                        }
                    });
                }
                card(ui, |ui| {
                    ui.set_width(w - 30.0);
                    ui.set_min_height(150.0);
                    ui.label(RichText::new("Apply Changes unlocks when").strong().color(WHITE));
                    ui.add_space(4.0);
                    self.gate_list(ui, false);
                    ui.label(RichText::new("…and you confirm in the final dialog.").size(12.0).color(TEXT_DIM));
                    ui.add_space(6.0);
                    if ui.add_enabled(self.busy.is_none(), egui::Button::new(RichText::new("💾  Backup DBs now").color(Color32::BLACK)).fill(OK)).clicked() {
                        self.start_backup();
                    }
                });
            });
            ui.add_space(14.0);
            section_title(ui, "Backup history");
            ui.add_space(4.0);
            if self.backups.is_empty() {
                ui.label(RichText::new("No backups made in this session yet.").color(TEXT_DIM));
            } else {
                egui::Grid::new("bk").striped(true).spacing([18.0, 6.0]).show(ui, |ui| {
                    for h in ["Time", "Service", "Result", "Size", "Method", "Backup file"] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for b in self.backups.iter().rev() {
                        ui.label(b.time.format("%Y-%m-%d %H:%M:%S").to_string());
                        badge(ui, b.service.name(), service_color(b.service), svc_dark(b.service));
                        if b.verified {
                            badge(ui, "Verified", OK, true);
                        } else {
                            badge(ui, "Failed", MISSING, false).on_hover_text(b.error.clone().unwrap_or_default());
                        }
                        ui.label(human_size(b.size));
                        ui.label(&b.method);
                        let t = if b.path.is_empty() { b.error.clone().unwrap_or_default() } else { b.path.clone() };
                        ui.label(RichText::new(t).monospace().size(11.5));
                        ui.end_row();
                    }
                });
            }
            ui.add_space(10.0);
            ui.label(RichText::new(format!("Backup folder: {}", self.cfg.backup_dir)).size(12.0).color(TEXT_DIM));
        });
    }

    fn drives_view(&mut self, ui: &mut Ui) {
        section_title(ui, "Media folders & sync");
        ui.label(
            RichText::new("Library entries are matched to video files on these drives by title, season/episode or year, file name and size. Sonarr/Radarr relinks update the series/movie folder and root folder; Plex/Jellyfin relinks repoint the library folder. Every changed library is rescanned afterwards.")
                .color(TEXT_DIM),
        );
        ui.add_space(4.0);
        let mut libs: Vec<(Service, String)> = vec![];
        if self.cfg.use_plex {
            libs.extend(self.counts.plex_libs.iter().map(|l| (Service::Plex, l.clone())));
        }
        if self.cfg.use_jellyfin {
            libs.extend(self.counts.jellyfin_libs.iter().map(|l| (Service::Jellyfin, l.clone())));
        }
        if !libs.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Media server library folders:").size(12.5).color(TEXT_DIM));
                for (s, l) in &libs {
                    let folder = l.rsplit(" — ").next().unwrap_or(l);
                    let online = std::path::Path::new(folder).exists() || self.demo && !folder.starts_with("G:");
                    badge(ui, s.name(), service_color(*s), svc_dark(*s));
                    ui.label(RichText::new(l).size(12.5).color(if online { TEXT } else { MISSING }))
                        .on_hover_text(if online { "Folder found" } else { "Folder offline or moved — Relink Libraries will repoint it" });
                    ui.add_space(8.0);
                }
            });
        }
        ui.add_space(6.0);
        let drives: Vec<DriveInfo> = if self.drives_info.is_empty() {
            self.media_folders()
                .iter()
                .filter(|f| f.enabled)
                .map(|f| DriveInfo {
                    path: f.path.clone(),
                    kind: Some(f.kind),
                    online: std::path::Path::new(&f.path).exists(),
                    ..Default::default()
                })
                .collect()
        } else {
            self.drives_info.clone()
        };
        if drives.is_empty() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("No TV or Movies folders yet.").color(DUP));
                if ui.button("Set up TV & Movies folders in Settings").clicked() {
                    self.view = View::Settings;
                }
            });
        }
        // Fixed-width cards laid out in rows so the page never grows sideways.
        let card_inner = 190.0_f32;
        let card_w = card_inner + 24.0 + 2.0 + 8.0;
        let cols = ((ui.available_width() + 8.0) / card_w).floor().max(1.0) as usize;
        for chunk in drives.chunks(cols) {
            ui.horizontal_top(|ui| {
                for d in chunk {
                Frame::new()
                    .fill(CARD)
                    .stroke(Stroke::new(
                        1.0_f32,
                        if d.online {
                            CARD_BORDER
                        } else {
                            MISSING.gamma_multiply(0.6)
                        },
                    ))
                    .corner_radius(4)
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(card_inner);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("🗁").size(22.0).color(if d.online {
                                OK
                            } else {
                                MISSING
                            }));
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&d.path).strong().color(WHITE));
                                    if let Some(k) = d.kind {
                                        badge(ui, k.short(), if k == MediaKind::Tv { SONARR } else { RADARR }, k == MediaKind::Movies);
                                    }
                                });
                                if d.online {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} videos • {}",
                                            d.files,
                                            human_size(d.bytes)
                                        ))
                                        .size(12.0)
                                        .color(TEXT_DIM),
                                    );
                                } else {
                                    ui.label(RichText::new("Offline").size(12.0).color(MISSING));
                                }
                                if let (true, Some(e)) = (d.online, &d.error) {
                                    ui.label(RichText::new(format!("⚠ {e}")).size(11.0).color(DUP));
                                }
                            });
                        });
                    });
                }
            });
            ui.add_space(4.0);
        }
        ui.add_space(8.0);
        self.rows_table(ui, "drives", |r| {
            r.status == Status::Relink
                || (r.status == Status::Ok && r.action == Action::ManualReview)
        });
    }

    fn rules_editor(&mut self, ui: &mut Ui) {
        let r = &mut self.cfg.rules;
        let _ = &r.prefer_existing;
        ui.horizontal_wrapped(|ui| {
            badge(ui, "1", NAV_ACTIVE, true);
            ui.label(
                RichText::new("Verified file on disk — missing or offline copies are never kept")
                    .size(12.5),
            );
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut r.prefer_quality,
                RichText::new("2  Higher resolution, then higher quality-profile rank").size(12.5),
            );
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut r.prefer_root,
                RichText::new("Then preferred root folder").size(12.5),
            );
            if r.prefer_root {
                ui.add(
                    egui::TextEdit::singleline(&mut r.preferred_root)
                        .hint_text(r"e.g. E:\TV")
                        .desired_width(150.0),
                );
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut r.prefer_valid_size,
                RichText::new("3  Larger valid size breaks ties, at least").size(12.5),
            );
            ui.add(
                egui::DragValue::new(&mut r.min_size_mb)
                    .range(1..=100000)
                    .suffix(" MB"),
            );
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Lower-ranked copies (Consolidate Duplicates):")
                    .size(12.5)
                    .color(TEXT_DIM),
            );
            ui.radio_value(
                &mut r.loser_action,
                LoserAction::Quarantine,
                "Keep & Quarantine",
            );
            ui.radio_value(
                &mut r.loser_action,
                LoserAction::Delete,
                RichText::new("Keep & Delete").color(MISSING),
            );
        });
    }

    fn duplicates_view(&mut self, ui: &mut Ui) {
        if ui.available_height() < 600.0 {
            egui::ScrollArea::vertical()
                .id_salt("dups_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.duplicates_body(ui, true);
                });
        } else {
            self.duplicates_body(ui, false);
        }
    }

    fn duplicates_body(&mut self, ui: &mut Ui, compact: bool) {
        let groups = self.duplicate_group_count();
        let kept = self.kept_rows().len();
        let plan = self.delete_plan();
        let del_n = plan.len();
        let reclaim: u64 = plan.iter().map(|(_, r)| r.size).sum();
        let sync_ok = self.post_sync_ready();
        let backup_ok = self.safety_lock.backups_verified;
        let scan_ok = self.gate_scan();
        let armed = self.live_armed();
        let can_del = self.can_delete_duplicates();
        let block_reason = self.delete_block_reason();
        let mode = self.cfg.delete_mode;
        let last_summary = self.last_delete_summary.clone();
        let mut open_confirm = false;
        let mut pick_mode: Option<LoserAction> = None;
        let mut rerank = false;
        let mut open_drives = false;
        ui.horizontal_wrapped(|ui| {
            section_title(ui, "Duplicates");
            badge(ui, "POST-SYNC DELETE WORKFLOW", NAV_ACTIVE, true);
            let b = egui::Button::new(
                RichText::new("📑  Auto re-rank (clears overrides)").color(Color32::BLACK),
            )
            .fill(DUP);
            if ui.add_enabled(self.busy.is_none(), b).clicked() {
                rerank = true;
            }
        });
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                Self::stage_badge(ui, sync_ok, "1  Sync verified");
                Self::stage_badge(ui, backup_ok, "2  Fresh DB backups");
                Self::stage_badge(ui, scan_ok, "3  Dry-Run scan complete");
                Self::stage_badge(ui, armed, "4  Dry-Run off / armed");
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Post-sync duplicate cleanup")
                        .strong()
                        .color(WHITE),
                );
                badge(ui, &format!("{groups} groups"), NAV_ACTIVE, true);
                badge(ui, &format!("{kept} kept"), OK, true);
                badge(ui, &format!("{del_n} extra copies"), MISSING, false);
                badge(
                    ui,
                    &format!("{} reclaimable", human_size(reclaim)),
                    DUP,
                    true,
                )
                .on_hover_text("Space freed if every extra copy is deleted. Copies moved to Quarantine still use space until you empty the Quarantine folder.");
                badge(
                    ui,
                    &format!("Mode: {}", mode.label()),
                    if mode == DeleteMode::RecycleBin {
                        NAV_ACTIVE
                    } else {
                        MISSING
                    },
                    mode == DeleteMode::RecycleBin,
                )
                .on_hover_text(
                    "Change Recycle Bin / permanent deletion in Settings > Deletion safety.",
                );
            });
            ui.add_space(6.0);
            ui.label(RichText::new("What should happen to the extra copies?").size(13.0).strong().color(WHITE));
            let tile_w = ((ui.available_width() - 16.0) / 3.0).clamp(150.0, 300.0).floor();
            if let Some(m) = self.dup_mode_tiles(ui, tile_w) {
                pick_mode = Some(m);
            }
            ui.add_space(3.0);
            ui.label(
                RichText::new("Default retention: verified file on disk > higher resolution & quality-profile rank > larger valid file size. Pick any radio under Keep to override.")
                    .size(12.0)
                    .color(TEXT_DIM),
            );
            if let Some(s) = &last_summary {
                ui.label(
                    RichText::new(format!("✔ Last cleanup: {s}"))
                        .size(12.0)
                        .color(OK),
                );
            }
            ui.add_space(6.0);
            let only_dry_run_blocks = !can_del
                && self.dry_run
                && scan_ok
                && sync_ok
                && del_n > 0
                && self.busy.is_none();
            let mut arm_now = false;
            ui.horizontal(|ui| {
                let radius = if compact { 42.0 } else { 56.0 };
                let resp = crate::launch::launch_button(
                    ui,
                    radius,
                    can_del,
                    "LAUNCH",
                    if can_del { "ARMED • PRESS TO LAUNCH" } else { "SAFETY LOCKED" },
                )
                .on_hover_text(if can_del {
                    "Open the confirmation dialog listing every kept and deleted file and the total space reclaimed."
                } else {
                    block_reason.as_str()
                });
                if can_del && resp.clicked() {
                    open_confirm = true;
                }
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    let lm = self.cfg.rules.loser_action;
                    ui.label(
                        RichText::new(match lm {
                            LoserAction::Quarantine => "CONSOLIDATE DUPLICATES",
                            LoserAction::Delete => "DELETE DUPLICATES",
                            LoserAction::Both => "CONSOLIDATE + DELETE",
                        })
                        .size(22.0)
                        .strong()
                        .color(if can_del { MISSING } else { WHITE }),
                    );
                    let q_n = plan.iter().filter(|(_, r)| r.action == Action::KeepQuarantine).count();
                    let d_n = del_n - q_n;
                    let freed: u64 = plan.iter().filter(|(_, r)| r.action != Action::KeepQuarantine).map(|(_, r)| r.size).sum();
                    ui.label(
                        RichText::new(format!(
                            "{q_n} to Quarantine • {d_n} to delete • {}",
                            if freed > 0 { format!("{} freed", human_size(freed)) } else { "nothing deleted".into() }
                        ))
                        .size(14.0)
                        .color(TEXT),
                    );
                    let outside = self.outside_copies();
                    if outside > 0 {
                        ui.label(
                            RichText::new(format!(
                                "🛡 {outside} extra {} outside your TV / Movies folders — left alone (Settings > Media folders).",
                                if outside == 1 { "copy is" } else { "copies are" }
                            ))
                            .size(12.0)
                            .color(NAV_ACTIVE),
                        );
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Delete method:").size(12.5).color(TEXT_DIM));
                        ui.radio_value(&mut self.cfg.delete_mode, DeleteMode::RecycleBin, "Recycle Bin (recoverable)");
                        ui.radio_value(
                            &mut self.cfg.delete_mode,
                            DeleteMode::Permanent,
                            RichText::new("Permanent delete").color(MISSING),
                        );
                    });
                    ui.add_space(4.0);
                    let hint = if can_del {
                        "Ready — press the red button. You will see every file and confirm before anything is moved or deleted."
                    } else {
                        block_reason.as_str()
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(hint).size(12.0).color(if can_del { OK } else { TEXT_DIM }),
                        )
                        .wrap(),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if only_dry_run_blocks
                            && ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("🔓  Arm — switch Dry-Run off (backs up first)")
                                            .strong()
                                            .color(Color32::BLACK),
                                    )
                                    .fill(DUP),
                                )
                                .clicked()
                        {
                            arm_now = true;
                        }
                        if ui.button("Drives & Sync >").clicked() {
                            open_drives = true;
                        }
                    });
                });
            });
            if arm_now {
                self.set_dry_run(false);
            }
        });
        if let Some(m) = pick_mode {
            self.choose_dup_mode(m, false);
        }
        if open_confirm {
            self.confirm_perm_open = true;
            self.confirm_perm_text.clear();
            self.confirm_perm_ok = false;
        }
        if rerank {
            consolidate(&mut self.rows, &self.cfg.rules);
            self.log(
                Level::Info,
                "Duplicates re-ranked with the current rules; manual overrides cleared.",
            );
        }
        if open_drives {
            self.view = View::Drives;
        }
        ui.add_space(4.0);
        egui::CollapsingHeader::new(
            RichText::new("Retention ranking rules (configurable)").size(13.0),
        )
        .id_salt("dup_rules")
        .default_open(false)
        .show(ui, |ui| {
            self.rules_editor(ui);
        });
        ui.add_space(4.0);
        if compact {
            let w = ui.available_width();
            ui.allocate_ui_with_layout(egui::vec2(w, 300.0), Layout::top_down(Align::LEFT), |ui| {
                self.duplicates_table(ui);
            });
        } else {
            self.duplicates_table(ui);
        }
    }

    fn stage_badge(ui: &mut Ui, ok: bool, text: &str) {
        let fill = if ok {
            OK.gamma_multiply(0.22)
        } else {
            Color32::from_rgb(0x38, 0x38, 0x38)
        };
        let stroke = if ok {
            OK.gamma_multiply(0.8)
        } else {
            CARD_BORDER
        };
        Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, stroke))
            .corner_radius(4)
            .inner_margin(Margin::symmetric(9, 4))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("{}  {text}", if ok { "✔" } else { "○" }))
                        .size(12.0)
                        .color(if ok { WHITE } else { TEXT_DIM }),
                );
            });
    }

    fn duplicates_table(&mut self, ui: &mut Ui) {
        let extra = |r: &Row| r.status == Status::Duplicate;
        self.filter_bar(ui, &extra);
        ui.add_space(4.0);
        let vis = self.visible(&extra);
        let locked = self.busy.is_some();
        let click = draw_duplicates_table(ui, &mut self.rows, &vis, locked, self.cfg.delete_mode);
        if let Some(i) = click {
            self.apply_manual_override(i);
        }
    }

    fn apply_manual_override(&mut self, chosen: usize) {
        let Some(group) = self.rows.get(chosen).and_then(|r| r.group.clone()) else {
            return;
        };
        let old_keep = self
            .rows
            .iter()
            .find(|r| r.group.as_deref() == Some(group.as_str()) && r.keep)
            .map(|r| r.target_file().to_string())
            .unwrap_or_default();
        let rules = self.cfg.rules.clone();
        if override_keep(&mut self.rows, chosen, &rules) {
            let r = &self.rows[chosen];
            let new_keep = r.target_file().to_string();
            let title = r.title.clone();
            let detail = r.detail.clone();
            let service = r.service;
            let quality = r.quality.clone();
            let res = r.res;
            let size = r.size;
            let dry = self.dry_run;
            let msg = format!(
                "Manual override: keeping {title} {detail} — {new_keep} ({quality}, {res}p, {})",
                human_size(size)
            );
            self.log(Level::Info, msg.clone());
            self.audit.push(
                AuditEntry::new(
                    "Override keep",
                    service.name(),
                    &format!("{title} {detail}"),
                    &old_keep,
                    &new_keep,
                    &format!("manual override — {msg}; other copies queued for duplicate cleanup"),
                    dry,
                )
                .with_details("override", size, 0, true),
            );
        }
    }

    fn missing_view(&mut self, ui: &mut Ui) {
        section_title(ui, "Missing Files");
        ui.label(
            RichText::new("Library entries whose file is not at the recorded path and was not found on any selected drive. Reconnect the drive and re-scan, or handle them in Sonarr, Radarr, Plex or Jellyfin.")
                .color(TEXT_DIM),
        );
        ui.add_space(8.0);
        self.rows_table(ui, "missing", |r| {
            r.status == Status::Missing || r.error.is_some()
        });
    }

    fn activity_view(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            section_title(ui, "Activity Log");
            ui.label(RichText::new(format!("{} audit entries", self.audit.len())).color(TEXT_DIM));
            if ui.button("📤  Export JSON / CSV").clicked() {
                self.export_audit();
            }
        });
        ui.label(
            RichText::new(format!(
                "Every backup, relink, move, quarantine, kept file, manual override, duplicate deletion, reclaimed-space total and API rescan — plus the dry-run plan — is recorded here and saved automatically to {}.",
                ops::audit_log_path(&self.cfg).display()
            ))
            .size(12.0)
            .color(TEXT_DIM),
        );
        ui.label(
            RichText::new("Export includes category, size_bytes, reclaimed_bytes and override_decision columns in CSV/JSON.")
                .size(11.5)
                .color(TEXT_DIM),
        );
        ui.add_space(6.0);
        let q = self.filter_text.to_lowercase();
        let idx: Vec<usize> = self
            .audit
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, e)| {
                q.is_empty()
                    || e.title.to_lowercase().contains(&q)
                    || e.from.to_lowercase().contains(&q)
                    || e.operation.to_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect();
        let audit = &self.audit;
        egui::ScrollArea::horizontal()
            .id_salt("audit_h")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(1180.0);
                Frame::new()
                    .fill(Color32::from_rgb(0x24, 0x24, 0x24))
                    .stroke(Stroke::new(1.0_f32, CARD_BORDER))
                    .corner_radius(4)
                    .inner_margin(Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        TableBuilder::new(ui)
                            .striped(true)
                            .resizable(true)
                            .auto_shrink(false)
                            .cell_layout(Layout::left_to_right(Align::Center))
                            .column(Column::initial(140.0))
                            .column(Column::initial(150.0).clip(true))
                            .column(Column::initial(76.0))
                            .column(Column::initial(190.0).clip(true))
                            .column(Column::initial(260.0).clip(true))
                            .column(Column::initial(240.0).clip(true))
                            .column(Column::remainder().clip(true))
                            .header(28.0, |mut h| {
                                for t in [
                                    "Time",
                                    "Operation",
                                    "Service",
                                    "Title",
                                    "From",
                                    "To",
                                    "Result",
                                ] {
                                    h.col(|ui| {
                                        ui.label(RichText::new(t).strong());
                                    });
                                }
                            })
                            .body(|body| {
                                body.rows(26.0, idx.len(), |mut row| {
                                    let e = &audit[idx[row.index()]];
                                    row.col(|ui| {
                                        ui.label(RichText::new(&e.time).monospace().size(11.5));
                                    });
                                    row.col(|ui| {
                                        let c = if e.operation == "Keep"
                                            || e.operation == "Reclaim summary"
                                        {
                                            OK
                                        } else if e.operation.contains("Override") {
                                            MANUAL
                                        } else if e.dry_run {
                                            TEXT_DIM
                                        } else if e.operation.contains("Delete") {
                                            MISSING
                                        } else if e.operation.contains("Quarantine") {
                                            DUP
                                        } else {
                                            NAV_ACTIVE
                                        };
                                        ui.label(RichText::new(&e.operation).color(c));
                                    });
                                    row.col(|ui| {
                                        if e.service == "Sonarr" {
                                            badge(ui, "Sonarr", SONARR, false);
                                        } else if e.service == "Radarr" {
                                            badge(ui, "Radarr", RADARR, true);
                                        }
                                    });
                                    row.col(|ui| {
                                        ui.add(egui::Label::new(&e.title).truncate());
                                    });
                                    row.col(|ui| path_label(ui, &e.from, TEXT));
                                    row.col(|ui| path_label(ui, &e.to, RELINK));
                                    row.col(|ui| {
                                        let c = if e.result.starts_with("error")
                                            || e.result.starts_with("failed")
                                        {
                                            MISSING
                                        } else if e.dry_run {
                                            TEXT_DIM
                                        } else {
                                            OK
                                        };
                                        ui.add(
                                            egui::Label::new(RichText::new(&e.result).color(c))
                                                .truncate(),
                                        )
                                        .on_hover_text(&e.result);
                                    });
                                });
                            });
                    });
            });
    }

    fn browse_file(target: &mut String, title: &str) {
        if let Some(p) = rfd::FileDialog::new()
            .set_title(title)
            .add_filter("SQLite database", &["db"])
            .pick_file()
        {
            *target = p.to_string_lossy().into();
        }
    }
    /// "Save location": SortCraft's own data goes to the drive with the most free
    /// space, inside a SortCraft folder — never the root of C:.
    fn storage_card(&mut self, ui: &mut Ui) {
        use crate::storage::{drive_of, free_for};
        let mut repick = false;
        let mut use_root: Option<String> = None;
        let mut browse = false;
        card(ui, |ui| {
            ui.set_width(ui.available_width().min(820.0));
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Save location").strong().color(WHITE));
                if self.cfg.storage_auto {
                    badge(ui, "AUTO • MOST FREE SPACE", OK, true);
                } else {
                    badge(ui, "CUSTOM", DUP, true);
                }
            });
            ui.label(
                RichText::new("Backups, quarantined files, the audit log and exports are kept in one SortCraft folder. By default it goes on the drive with the most free space, never the root of C:.")
                    .size(12.0)
                    .color(TEXT_DIM),
            );
            ui.add_space(4.0);
            let before = self.cfg.storage_auto;
            ui.checkbox(
                &mut self.cfg.storage_auto,
                "Automatically use the drive with the most free space",
            );
            if self.cfg.storage_auto && !before {
                repick = true;
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Data folder:").color(TEXT_DIM));
                ui.label(RichText::new(&self.cfg.data_dir).monospace().size(12.5).color(WHITE));
                if let Some(f) = free_for(&self.cfg.data_dir, &self.drive_space) {
                    ui.label(RichText::new(format!("({} free)", human_size(f))).size(12.0).color(OK));
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button("⟳  Pick the drive with the most space now")
                    .on_hover_text("Check free space on every local drive again and move the data folder to the roomiest one (existing files are not moved).")
                    .clicked()
                {
                    repick = true;
                }
                if ui.button("Choose folder…").clicked() {
                    browse = true;
                }
            });
            if !self.drive_space.is_empty() {
                ui.add_space(4.0);
                let best = self
                    .drive_space
                    .iter()
                    .max_by_key(|d| d.free)
                    .map(|d| d.root.clone())
                    .unwrap_or_default();
                let cur = drive_of(&self.cfg.data_dir).unwrap_or_default();
                egui::Grid::new("drive_space")
                    .num_columns(4)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for d in &self.drive_space {
                            let is_cur = d.root.eq_ignore_ascii_case(&cur);
                            ui.label(
                                RichText::new(&d.root)
                                    .monospace()
                                    .strong()
                                    .color(if is_cur { WHITE } else { TEXT_DIM }),
                            );
                            let frac = 1.0 - d.free as f32 / d.total.max(1) as f32;
                            ui.add(
                                egui::ProgressBar::new(frac)
                                    .desired_width(220.0)
                                    .desired_height(10.0)
                                    .fill(if d.root == best { OK } else { NAV_ACTIVE }),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} free of {}",
                                    human_size(d.free),
                                    human_size(d.total)
                                ))
                                .size(12.0)
                                .color(TEXT),
                            );
                            ui.horizontal(|ui| {
                                if d.root == best {
                                    badge(ui, "MOST SPACE", OK, true);
                                }
                                if is_cur {
                                    badge(ui, "IN USE", NAV_ACTIVE, true);
                                } else if ui.small_button("Use this drive").clicked() {
                                    use_root = Some(d.root.clone());
                                }
                            });
                            ui.end_row();
                        }
                    });
            }
        });
        if repick {
            self.drive_space = crate::storage::fixed_drives();
            self.cfg.storage_auto = true;
            self.cfg.fix_storage(true);
            self.log(
                Level::Ok,
                format!("Data folder set to {} (drive with the most free space).", self.cfg.data_dir),
            );
        }
        if let Some(r) = use_root {
            self.cfg.storage_auto = false;
            self.cfg
                .set_data_dir(std::path::PathBuf::from(r).join("SortCraft"));
            self.log(Level::Info, format!("Data folder set to {}.", self.cfg.data_dir));
        }
        if browse {
            let mut p = String::new();
            Self::browse_folder(&mut p, "SortCraft data folder");
            if !p.is_empty() {
                self.cfg.storage_auto = false;
                self.cfg.set_data_dir(std::path::PathBuf::from(p));
                self.cfg.fix_storage(false);
                self.log(Level::Info, format!("Data folder set to {}.", self.cfg.data_dir));
            }
        }
    }

    /// "Media folders": TV folders (Sonarr) and Movies folders (Radarr), found on every
    /// drive at startup or added by hand. Plex and Jellyfin look at both.
    fn folders_card(&mut self, ui: &mut Ui) {
        let mut remove: Option<usize> = None;
        let mut add: Option<String> = None;
        let mut search = false;
        let mut unhide = false;
        let searching = self.folders_searching;
        let hidden = self.cfg.ignored_folders.len();
        let demo = self.demo;
        card(ui, |ui| {
            ui.set_width(ui.available_width().min(860.0));
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Media folders").strong().color(WHITE));
                badge(ui, "TV = Sonarr", SONARR, false);
                badge(ui, "Movies = Radarr", RADARR, true);
                badge(ui, "Plex & Jellyfin: both", Color32::from_rgb(0x4a, 0x3a, 0x5a), false);
            });
            ui.label(
                RichText::new("SortCraft searches every drive for folders named TV and Movies when it starts. Only these folders are scanned, linked and sorted — never a whole drive. Switch any folder off, change what it holds, or remove it.")
                    .size(12.0)
                    .color(TEXT_DIM),
            );
            ui.add_space(4.0);
            let list = self.media_folders_mut();
            if list.is_empty() {
                ui.label(RichText::new(if searching { "Searching the drives…" } else { "No TV or Movies folders yet — search the drives or add one." }).color(DUP));
            }
            egui::Grid::new("media_folders").num_columns(5).spacing([10.0, 5.0]).striped(true).show(ui, |ui| {
                for (i, f) in list.iter_mut().enumerate() {
                    let online = demo && !f.path.starts_with("G:") || std::path::Path::new(&f.path).exists();
                    ui.checkbox(&mut f.enabled, "").on_hover_text("Scan this folder");
                    let col = if f.kind == MediaKind::Tv { SONARR } else { RADARR };
                    egui::ComboBox::from_id_salt(("mf_kind", i))
                        .width(150.0)
                        .selected_text(RichText::new(f.kind.label()).color(if f.enabled { col } else { TEXT_DIM }))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut f.kind, MediaKind::Tv, RichText::new(MediaKind::Tv.label()).color(SONARR));
                            ui.selectable_value(&mut f.kind, MediaKind::Movies, RichText::new(MediaKind::Movies.label()).color(RADARR));
                        });
                    ui.label(RichText::new(&f.path).monospace().color(if f.enabled { WHITE } else { TEXT_DIM }));
                    ui.horizontal(|ui| {
                        if f.auto {
                            badge(ui, "Auto-found", Color32::from_rgb(0x2e, 0x4a, 0x3a), false);
                        } else {
                            badge(ui, "Added by you", Color32::from_rgb(0x2e, 0x3a, 0x4a), false);
                        }
                        if !online {
                            badge(ui, "not found", MISSING, false);
                        }
                    });
                    if ui.small_button("Remove").clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                let label = if searching { "Searching drives…" } else { "🔍  Search all drives for TV & Movies" };
                if ui
                    .add_enabled(!searching, egui::Button::new(RichText::new(label).color(Color32::BLACK)).fill(NAV_ACTIVE))
                    .on_hover_text("Look for folders named TV, TV Shows or Movies on every local, USB and network drive")
                    .clicked()
                {
                    search = true;
                }
                if searching {
                    ui.add(egui::Spinner::new().size(14.0));
                }
                if ui.button("🗁  Add a folder…").on_hover_text("Pick any folder; TV or Movies is guessed from its name and can be changed").clicked() {
                    let mut p = String::new();
                    Self::browse_folder(&mut p, "Choose a TV or Movies folder");
                    if !p.is_empty() {
                        add = Some(p);
                    }
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_drive)
                        .hint_text(r"or type E:\Media\TV")
                        .desired_width(200.0),
                );
                if ui.button("Add").clicked() && !self.new_drive.trim().is_empty() {
                    add = Some(self.new_drive.trim().to_string());
                    self.new_drive.clear();
                }
                if hidden > 0 && ui.small_button(format!("Show {hidden} removed folder(s) again")).clicked() {
                    unhide = true;
                }
            });
            ui.add_space(2.0);
            ui.checkbox(&mut self.cfg.auto_find_folders, "Search all drives for TV & Movies folders when SortCraft starts");
            ui.checkbox(
                &mut self.cfg.only_inside_folders,
                "Only move or delete files inside these folders (recommended)",
            )
            .on_hover_text("Duplicate copies found outside the list (for example in a Downloads folder) are shown but never quarantined or deleted.");
        });
        if let Some(i) = remove {
            self.remove_folder(i);
        }
        if let Some(p) = add {
            self.add_folder(&p);
        }
        if unhide {
            self.cfg.ignored_folders.clear();
            self.start_folder_search();
        } else if search {
            self.start_folder_search();
        }
    }

    fn browse_folder(target: &mut String, title: &str) {
        if let Some(p) = rfd::FileDialog::new().set_title(title).pick_folder() {
            *target = p.to_string_lossy().into();
        }
    }

    fn settings_form(&mut self, ui: &mut Ui) {
        section_title(ui, "Settings");
        ui.label(
            RichText::new(format!(
                "Stored locally in {} — API keys and tokens are only ever sent to your own Sonarr, Radarr, Plex and Jellyfin servers.",
                Config::path().display()
            ))
            .size(12.0)
            .color(TEXT_DIM),
        );
        ui.add_space(8.0);
        self.folders_card(ui);
        ui.add_space(8.0);
        for s in Service::ALL {
            let mut test = false;
            card(ui, |ui| {
                ui.set_width(ui.available_width().min(820.0));
                let field_w = (ui.available_width() - 120.0).clamp(150.0, 380.0);
                ui.horizontal(|ui| {
                    badge(ui, s.name(), service_color(s), svc_dark(s));
                    match &self.conn[s as usize] {
                        Some(Ok(v)) => {
                            ui.label(RichText::new(format!("✔ {v}")).color(OK));
                        }
                        Some(Err(e)) => {
                            ui.label(RichText::new(format!("⛔ {e}")).color(MISSING));
                        }
                        None => {}
                    }
                });
                let show = self.show_keys;
                let (url, key, db) = self.cfg.fields_mut(s);
                egui::Grid::new(("svc", s as u8))
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Base URL");
                        let hint = match s {
                            Service::Sonarr => "http://localhost:8989",
                            Service::Radarr => "http://localhost:7878",
                            Service::Plex => "http://localhost:32400",
                            Service::Jellyfin => "http://localhost:8096",
                        };
                        ui.add(
                            egui::TextEdit::singleline(url)
                                .desired_width(field_w)
                                .hint_text(hint),
                        );
                        ui.end_row();
                        ui.label(s.key_label());
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(key)
                                    .password(!show)
                                    .desired_width(field_w)
                                    .hint_text(match s {
                                        Service::Plex => "X-Plex-Token (Plex Web > Get Info > View XML)",
                                        Service::Jellyfin => "Dashboard > API Keys > +",
                                        _ => "Settings > General > Security > API Key",
                                    }),
                            );
                            test = ui.button("Test connection").clicked();
                        });
                        ui.end_row();
                        ui.label("Database file");
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(db)
                                    .desired_width((field_w - 86.0).max(120.0)),
                            );
                            if ui.button("Browse…").clicked() {
                                Self::browse_file(
                                    db,
                                    &format!("Locate the {} database", s.name()),
                                );
                            }
                        });
                        ui.end_row();
                    });
            });
            if test {
                self.test_connection(s);
            }
            ui.add_space(8.0);
        }
        ui.checkbox(&mut self.show_keys, "Show API keys");
        ui.add_space(8.0);
        ui.add_space(8.0);
        self.storage_card(ui);
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width().min(820.0));
            let path_w = (ui.available_width() - 210.0).clamp(160.0, 430.0);
            egui::Grid::new("paths")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Quarantine folder");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.cfg.quarantine_dir)
                                .desired_width(path_w),
                        );
                        if ui.button("Browse…").clicked() {
                            let before = self.cfg.quarantine_dir.clone();
                            Self::browse_folder(&mut self.cfg.quarantine_dir, "Quarantine folder");
                            if before != self.cfg.quarantine_dir {
                                self.cfg.storage_auto = false;
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("Backup folder");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.cfg.backup_dir)
                                .desired_width(path_w),
                        );
                        if ui.button("Browse…").clicked() {
                            let before = self.cfg.backup_dir.clone();
                            Self::browse_folder(&mut self.cfg.backup_dir, "Backup folder");
                            if before != self.cfg.backup_dir {
                                self.cfg.storage_auto = false;
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("Backups stay fresh for");
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.backup_fresh_minutes)
                            .range(5..=1440)
                            .suffix(" minutes"),
                    );
                    ui.end_row();
                });
        });
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width().min(820.0));
            ui.label(RichText::new("Deletion safety").strong().color(WHITE));
            ui.label(
                RichText::new("Used by Delete Duplicates and by Keep & Delete actions. Recycle Bin is the default so deleted media can be restored.")
                    .size(12.0)
                    .color(TEXT_DIM),
            );
            ui.add_space(2.0);
            ui.radio_value(
                &mut self.cfg.delete_mode,
                DeleteMode::RecycleBin,
                "Send deleted files to the Windows Recycle Bin (default, recoverable)",
            );
            ui.radio_value(
                &mut self.cfg.delete_mode,
                DeleteMode::Permanent,
                RichText::new(
                    "Permanently delete files (cannot be undone — extra confirmation required)",
                )
                .color(MISSING),
            );
        });
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width().min(820.0));
            ui.label(RichText::new("Display & scaling").strong().color(WHITE));
            ui.horizontal_wrapped(|ui| {
                ui.label("Interface scale");
                let mut pct = (self.cfg.ui_scale * 100.0).round() as i32;
                if ui
                    .add(
                        egui::Slider::new(&mut pct, 75..=150)
                            .step_by(5.0)
                            .suffix("%"),
                    )
                    .changed()
                {
                    self.cfg.ui_scale = pct as f32 / 100.0;
                    ui.ctx().set_zoom_factor(self.cfg.ui_scale);
                }
                if ui.small_button("Reset 100%").clicked() {
                    self.cfg.ui_scale = 1.0;
                    ui.ctx().set_zoom_factor(1.0);
                }
            });
            ui.label(
                RichText::new("Ctrl + / Ctrl − / Ctrl 0 or Ctrl + mouse wheel also zoom. Panels reflow, tables scroll horizontally when narrow, and text stays inside the window.")
                    .size(12.0)
                    .color(TEXT_DIM),
            );
        });
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width().min(820.0));
            ui.label(
                RichText::new("Duplicate ranking rules")
                    .strong()
                    .color(WHITE),
            );
            self.rules_editor(ui);
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let b = egui::Button::new(RichText::new("💾  Save settings").color(Color32::BLACK))
                .fill(NAV_ACTIVE)
                .min_size(egui::vec2(150.0, 32.0));
            if ui.add(b).clicked() {
                match self.cfg.save() {
                    Ok(p) => self.log(Level::Ok, format!("Settings saved to {}", p.display())),
                    Err(e) => self
                        .banners
                        .push((Level::Error, format!("Could not save settings: {e}"))),
                }
            }
            if self.demo {
                if ui.button("Clear sample data").clicked() {
                    self.demo = false;
                    self.rows.clear();
                    self.audit.clear();
                    self.backups.clear();
                    self.drives_info.clear();
                    self.counts = LibCounts::default();
                    self.scan_done_at = None;
                    self.sync_completed_at = None;
                    self.sync_requested = false;
                    self.last_delete_summary = None;
                    self.last_reclaimed = 0;
                    self.banners.clear();
                    self.log(Level::Info, "Sample data cleared.");
                }
            } else if ui.button("Load sample data").clicked() {
                self.load_demo();
            }
        });
        ui.add_space(10.0);
    }

    pub(super) fn modals(&mut self, ctx: &egui::Context) {
        if self.settings_open {
            let mut open = true;
            let screen = ctx.screen_rect();
            let w = (screen.width() * 0.72).clamp(360.0, 860.0);
            let h = (screen.height() * 0.82).clamp(320.0, 760.0);
            egui::Window::new("Settings")
                .open(&mut open)
                .default_size([w, h])
                .collapsible(false)
                .resizable(true)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| self.settings_form(ui));
                });
            self.settings_open = open;
        }
        self.apply_confirm_modal(ctx);
        self.delete_confirm_modal(ctx);
    }

    fn apply_confirm_modal(&mut self, ctx: &egui::Context) {
        if !self.confirm_open {
            return;
        }
        let plan = self.plan();
        let n = |a: Action| plan.iter().filter(|(_, r)| r.action == a).count();
        let (rel, qua, del) = (
            n(Action::Relink),
            n(Action::KeepQuarantine),
            n(Action::KeepDelete),
        );
        let mode = self.cfg.delete_mode;
        let mut close = false;
        let mut go = false;
        let mw = (ctx.screen_rect().width() * 0.55).clamp(380.0, 600.0);
        let m = egui::Modal::new(egui::Id::new("confirm")).show(ctx, |ui| {
            ui.set_width(mw);
            ui.label(
                RichText::new(if self.relink_only { "Relink libraries?" } else { "Apply changes?" })
                    .size(20.0)
                    .strong()
                    .color(WHITE),
            );
            ui.add_space(6.0);
            ui.label("These approved actions from the Dry-Run will now be carried out:");
            ui.add_space(4.0);
            egui::Grid::new("sum").spacing([16.0, 4.0]).show(ui, |ui| {
                badge(ui, "Relink", RELINK, true);
                ui.label(format!("{rel} library entries -> new folder, then rescan"));
                ui.end_row();
                badge(ui, "Quarantine", DUP, true);
                ui.label(format!("{qua} files moved to {}", self.cfg.quarantine_dir));
                ui.end_row();
                badge(ui, "Delete", MISSING, false);
                let del_txt = if mode == DeleteMode::RecycleBin {
                    format!("{del} files sent to the Recycle Bin (recoverable if needed)")
                } else {
                    format!("{del} files permanently deleted")
                };
                ui.label(RichText::new(del_txt).color(if del > 0 { MISSING } else { TEXT }));
                ui.end_row();
            });
            ui.add_space(6.0);
            for s in self.services() {
                if let Some(b) = self.fresh_backup(s) {
                    ui.label(
                        RichText::new(format!(
                            "✔ {} backup {} — {}",
                            s.name(),
                            b.time.format("%H:%M:%S"),
                            b.path
                        ))
                        .size(12.0)
                        .color(OK),
                    );
                }
            }
            if self.demo {
                ui.label(
                    RichText::new("Sample data: changes are simulated only.").color(NAV_ACTIVE),
                );
            }
            ui.add_space(8.0);
            if del > 0 {
                let label = if mode == DeleteMode::RecycleBin {
                    "I understand these files will be moved to the Recycle Bin"
                } else {
                    "I understand permanently deleted files cannot be recovered"
                };
                ui.checkbox(
                    &mut self.confirm_delete_ok,
                    RichText::new(label).color(MISSING),
                );
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Type APPLY to confirm:");
                ui.add(egui::TextEdit::singleline(&mut self.confirm_text).desired_width(120.0));
            });
            ui.add_space(8.0);
            let ready = self.confirm_text.trim().eq_ignore_ascii_case("APPLY")
                && (del == 0 || self.confirm_delete_ok);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    close = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let b = egui::Button::new(
                        RichText::new(format!("Apply {} changes", plan.len()))
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(0xc0, 0x3a, 0x3a));
                    if ui.add_enabled(ready, b).clicked() {
                        go = true;
                    }
                });
            });
        });
        if go {
            self.confirm_open = false;
            self.start_apply();
        } else if m.should_close() || close {
            self.confirm_open = false;
            self.log(Level::Info, "Apply cancelled.");
        }
    }

    fn delete_confirm_modal(&mut self, ctx: &egui::Context) {
        if !self.confirm_perm_open {
            return;
        }
        let plan = self.delete_plan();
        let kept = self.kept_rows();
        let q_n = plan.iter().filter(|(_, r)| r.action == Action::KeepQuarantine).count();
        let d_n = plan.len() - q_n;
        let total: u64 = plan.iter().filter(|(_, r)| r.action != Action::KeepQuarantine).map(|(_, r)| r.size).sum();
        let word = if d_n > 0 { "DELETE" } else { "MOVE" };
        let lmode = self.cfg.rules.loser_action;
        let mode = self.cfg.delete_mode;
        let mut close = false;
        let mut go = false;
        let mw = (ctx.screen_rect().width() * 0.72).clamp(430.0, 780.0);
        let list_h = (ctx.screen_rect().height() * 0.34).clamp(130.0, 260.0);
        let m = egui::Modal::new(egui::Id::new("confirm_delete")).show(ctx, |ui| {
            ui.set_width(mw);
            ui.label(RichText::new(format!("{} — clean up duplicate files?", lmode.label())).size(20.0).strong().color(WHITE));
            ui.add_space(2.0);
            ui.label(
                RichText::new(format!("{} Review every kept, moved and deleted file; nothing changes until you confirm below.", lmode.describe()))
                    .size(12.5)
                    .color(TEXT_DIM),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                summary_chip(ui, "TO QUARANTINE", q_n.to_string(), DUP);
                summary_chip(ui, "TO DELETE", d_n.to_string(), MISSING);
                summary_chip(ui, "FILES KEPT", kept.len().to_string(), OK);
                summary_chip(ui, "SPACE FREED", human_size(total), DUP);
                summary_chip(
                    ui,
                    "METHOD",
                    mode.label().to_string(),
                    if mode == DeleteMode::RecycleBin { NAV_ACTIVE } else { MISSING },
                );
            });
            ui.add_space(8.0);
            Frame::new()
                .fill(Color32::from_rgb(0x24, 0x24, 0x24))
                .stroke(Stroke::new(1.0_f32, CARD_BORDER))
                .corner_radius(4)
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::vertical().id_salt("del_list").max_height(list_h).auto_shrink([false, true]).show(ui, |ui| {
                        ui.label(RichText::new(format!("FILES BEING KEPT ({})", kept.len())).size(11.5).strong().color(OK));
                        if kept.is_empty() {
                            ui.label(RichText::new("No kept copy in the current selection.").size(12.0).color(TEXT_DIM));
                        }
                        for r in &kept {
                            let tag = if r.keep_overridden { "  •  MANUAL OVERRIDE" } else { "  •  best quality" };
                            ui.label(
                                RichText::new(format!(
                                    "✔ {} {}  •  {}  •  {}{}",
                                    r.title,
                                    r.detail,
                                    if r.quality.is_empty() { "Unknown" } else { &r.quality },
                                    human_size(r.size),
                                    tag
                                ))
                                .size(12.0)
                                .color(WHITE),
                            );
                            ui.add(egui::Label::new(RichText::new(r.target_file()).monospace().size(11.0).color(TEXT_DIM)).wrap());
                            ui.add_space(3.0);
                        }
                        ui.separator();
                        ui.label(RichText::new(format!("EXTRA COPIES ({} to Quarantine, {} to delete)", q_n, d_n)).size(11.5).strong().color(MISSING));
                        if plan.is_empty() {
                            ui.label(RichText::new("No duplicate files are currently queued.").size(12.0).color(TEXT_DIM));
                        }
                        for (_, r) in &plan {
                            let q = r.action == Action::KeepQuarantine;
                            ui.label(
                                RichText::new(format!(
                                    "{} {} {}  •  {}  •  {}{}",
                                    if q { "📦 Quarantine:" } else { "✖ Delete:" },
                                    r.title,
                                    r.detail,
                                    if r.quality.is_empty() { "Unknown" } else { &r.quality },
                                    human_size(r.size),
                                    if r.hash.is_some() && kept.iter().any(|k| k.group == r.group && k.hash == r.hash && k.size == r.size) { "  •  identical copy" } else { "" }
                                ))
                                .size(12.0)
                                .color(WHITE),
                            );
                            ui.add(egui::Label::new(RichText::new(r.target_file()).monospace().size(11.0).color(Color32::from_rgb(0xff, 0xb0, 0xb0))).wrap());
                            ui.add_space(3.0);
                        }
                    });
                });
            if self.demo {
                ui.label(RichText::new("Sample data: deletion is simulated only; nothing on disk is touched.").color(NAV_ACTIVE));
            }
            ui.add_space(6.0);
            if mode == DeleteMode::Permanent {
                ui.checkbox(
                    &mut self.confirm_perm_ok,
                    RichText::new("I understand permanently deleted files cannot be recovered").color(MISSING),
                );
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Type {word} to confirm:"));
                ui.add(egui::TextEdit::singleline(&mut self.confirm_perm_text).desired_width(130.0));
                if mode == DeleteMode::RecycleBin {
                    ui.label(RichText::new("Files will go to the Recycle Bin.").size(11.5).color(TEXT_DIM));
                } else {
                    ui.label(RichText::new("Permanent deletion — no Recycle Bin copy.").size(11.5).color(MISSING));
                }
            });
            ui.add_space(8.0);
            let typed = self.confirm_perm_text.trim().eq_ignore_ascii_case(word);
            let ready = typed && !plan.is_empty() && (mode == DeleteMode::RecycleBin || d_n == 0 || self.confirm_perm_ok);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new("Cancel").min_size(egui::vec2(90.0, 30.0))).clicked() {
                    close = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let resp = crate::launch::launch_button(
                        ui,
                        34.0,
                        ready,
                        "LAUNCH",
                        if ready { "PRESS TO LAUNCH" } else if d_n > 0 { "TYPE DELETE" } else { "TYPE MOVE" },
                    )
                    .on_hover_text(if ready {
                        "Delete the listed files now."
                    } else {
                        "Type DELETE (and tick the box for permanent deletion) to arm."
                    });
                    if ready && resp.clicked() {
                        go = true;
                    }
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format!("{q_n} to Quarantine, {d_n} to delete\nfrees {}", human_size(total)))
                            .size(14.0)
                            .strong()
                            .color(if ready { MISSING } else { TEXT_DIM }),
                    );
                });
            });
        });
        if go {
            self.confirm_perm_open = false;
            self.start_delete_duplicates();
        } else if m.should_close() || close {
            self.confirm_perm_open = false;
            self.log(Level::Info, "Duplicate cleanup cancelled.");
        }
    }
}
