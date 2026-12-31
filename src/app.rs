use crate::model::*;
use crate::theme::*;
use crate::{demo, hat, ops, scan, splash};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Frame, Layout, Margin, RichText, Sense, Stroke,
    StrokeKind, Ui,
};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

mod views;

#[derive(PartialEq, Eq, Clone, Copy)]
enum View {
    Dashboard,
    Backups,
    Drives,
    Duplicates,
    Missing,
    Activity,
    Settings,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum After {
    Nothing,
    Sync,
    Consolidate,
}

struct LogLine {
    time: String,
    level: Level,
    text: String,
}

pub struct App {
    cfg: Config,
    view: View,
    rows: Vec<Row>,
    audit: Vec<AuditEntry>,
    audit_saved: usize,
    logs: Vec<LogLine>,
    banners: Vec<(Level, String)>,
    filter_text: String,
    filter_service: Option<Service>,
    filter_status: Option<Status>,
    busy: Option<String>,
    progress: f32,
    progress_text: String,
    rx: Receiver<Msg>,
    tx: Tx,
    backups: Vec<BackupRecord>,
    scan_done_at: Option<chrono::DateTime<chrono::Local>>,
    scan_for: [bool; 4],
    after: After,
    sync_completed_at: Option<chrono::DateTime<chrono::Local>>,
    sync_requested: bool,
    drives_info: Vec<DriveInfo>,
    counts: LibCounts,
    /// Single source of truth for preview vs live mode.
    dry_run: bool,
    /// The automatic backup started when Dry-Run was switched off is still running.
    backup_in_flight: bool,
    /// Arming generation; bumped whenever Dry-Run is switched on or off so a late
    /// backup completion can be recognised and ignored.
    arm_generation: u64,
    /// Last automatic-backup error, shown in the mode banner until dismissed.
    backup_error: Option<String>,
    /// When the backup that armed live mode finished.
    armed_backup_at: Option<chrono::DateTime<chrono::Local>>,
    safety_lock: SafetyLock,
    /// At least one approved change is selected (refreshed every frame from the rows).
    has_pending_changes: bool,
    /// Test hook (`--fail-backup`, sample data only): the automatic backup reports a failure.
    demo_fail_backup: bool,
    /// The drive search for TV / Movies folders is running.
    folders_searching: bool,
    /// Sample data's media folders (kept apart so they are never saved to settings).
    demo_folders: Vec<MediaFolder>,
    confirm_open: bool,
    confirm_text: String,
    confirm_delete_ok: bool,
    confirm_perm_open: bool,
    confirm_perm_text: String,
    confirm_perm_ok: bool,
    last_reclaimed: u64,
    last_delete_summary: Option<String>,
    settings_open: bool,
    show_keys: bool,
    conn: [Option<Result<String, String>>; 4],
    demo: bool,
    new_drive: String,
    shot: Option<PathBuf>,
    frame: u32,
    shot_sent: bool,
    splash_on: bool,
    /// Apply only relinks (the "Relink libraries" option) instead of every selected change.
    relink_only: bool,
    drive_space: Vec<crate::storage::DriveSpace>,
    splash_t0: Option<f64>,
}

/// The Safety Lock checklist shown in the sidebar; every live action reads these flags.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct SafetyLock {
    pub backups_verified: bool,
    pub dry_run_scan_completed: bool,
    pub dry_run_switched_off: bool,
}

/// Banner text for the Dry-Run / live state.
pub(crate) fn mode_banner_text(
    dry_run: bool,
    backup_in_flight: bool,
    backups_verified: bool,
    error: Option<&str>,
) -> (Level, String) {
    if dry_run {
        match error {
            Some(e) => (Level::Error, format!("Dry-Run — Backup failed, live mode not armed: {e}")),
            None => (Level::Info, "Dry-Run — Preview only (no changes)".into()),
        }
    } else if backup_in_flight {
        (Level::Warn, "Live Mode — Creating database backup before arming...".into())
    } else if backups_verified {
        (Level::Ok, "Live Mode — Armed (fresh DB backup verified)".into())
    } else {
        (Level::Warn, "Live Mode — Not armed: the database backup is no longer fresh. Switch Dry-Run on and off to make a new one.".into())
    }
}

#[cfg(test)]
mod mode_tests {
    use super::*;
    #[test]
    fn banner_text_follows_the_state_flags() {
        assert_eq!(mode_banner_text(true, false, false, None).1, "Dry-Run — Preview only (no changes)");
        assert_eq!(mode_banner_text(true, true, false, None).1, "Dry-Run — Preview only (no changes)");
        assert_eq!(mode_banner_text(false, true, false, None).1, "Live Mode — Creating database backup before arming...");
        assert_eq!(mode_banner_text(false, false, true, None).1, "Live Mode — Armed (fresh DB backup verified)");
        let (l, t) = mode_banner_text(true, false, false, Some("locked"));
        assert_eq!(l, Level::Error);
        assert!(t.contains("locked"));
    }
}

const NAV: [(View, &str, &str); 7] = [
    (View::Dashboard, "🏠", "Dashboard"),
    (View::Backups, "🛡", "Backups & Safety"),
    (View::Drives, "🖴", "Drives & Sync"),
    (View::Duplicates, "📑", "Duplicates"),
    (View::Missing, "❓", "Missing Files"),
    (View::Activity, "📜", "Activity Log"),
    (View::Settings, "⚙", "Settings"),
];

fn status_color(s: Status) -> Color32 {
    match s {
        Status::Ok => OK,
        Status::Relink => RELINK,
        Status::Duplicate => DUP,
        Status::Missing => MISSING,
    }
}
fn service_color(s: Service) -> Color32 {
    match s {
        Service::Sonarr => SONARR,
        Service::Radarr => RADARR,
        Service::Plex => PLEX,
        Service::Jellyfin => JELLYFIN,
    }
}
/// Service badges with a light fill use dark text.
fn svc_dark(s: Service) -> bool {
    matches!(s, Service::Radarr | Service::Plex)
}
fn action_color(a: Action) -> Color32 {
    match a {
        Action::NoChange => TEXT_DIM,
        Action::Relink => RELINK,
        Action::KeepQuarantine => DUP,
        Action::KeepDelete => MISSING,
        Action::ManualReview => MANUAL,
    }
}

fn badge(ui: &mut Ui, text: &str, fill: Color32, dark_text: bool) -> egui::Response {
    let color = if dark_text {
        Color32::from_rgb(0x1a, 0x1a, 0x1a)
    } else {
        Color32::WHITE
    };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(12.0), color);
    let size = galley.size() + egui::vec2(14.0, 6.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 3.0, fill);
    ui.painter()
        .galley(rect.min + egui::vec2(7.0, 3.0), galley, color);
    resp
}

fn section_title(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).size(17.0).strong().color(WHITE));
}

fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, CARD_BORDER))
        .corner_radius(4)
        .inner_margin(Margin::same(14))
        .show(ui, add)
        .inner
}

fn toggle_switch(ui: &mut Ui, on: &mut bool, color: Color32) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(38.0, 20.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let bg = if *on {
        color
    } else {
        Color32::from_rgb(0x4a, 0x4a, 0x4a)
    };
    ui.painter().rect_filled(rect, 10.0, bg);
    let x = egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), t);
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), 7.5, Color32::WHITE);
    resp
}

/// Pill toggle for choosing target services in the top bar.
fn service_toggle(ui: &mut Ui, label: &str, color: Color32, on: &mut bool) -> egui::Response {
    let w = (ui.fonts(|f| f.layout_no_wrap(label.into(), FontId::proportional(14.5), TEXT).size().x) + 44.0).max(84.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 32.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    let p = ui.painter();
    let fill = if *on {
        color.gamma_multiply(0.16)
    } else {
        Color32::from_rgb(0x33, 0x33, 0x33)
    };
    p.rect(
        rect,
        16.0,
        fill,
        Stroke::new(1.0_f32, if *on { color } else { CARD_BORDER }),
        StrokeKind::Inside,
    );
    let bx = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        egui::vec2(16.0, 16.0),
    );
    if *on {
        p.rect_filled(bx, 3.0, color);
        p.text(
            bx.center(),
            Align2::CENTER_CENTER,
            "✔",
            FontId::proportional(12.0),
            Color32::from_rgb(0x18, 0x18, 0x18),
        );
    } else {
        p.rect_stroke(bx, 3.0, Stroke::new(1.5_f32, TEXT_DIM), StrokeKind::Inside);
    }
    p.text(
        egui::pos2(bx.right() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.5),
        if *on { WHITE } else { TEXT_DIM },
    );
    resp.on_hover_text(format!("Include {label} in scans and changes"))
}

/// Icon-over-label toolbar button in the page toolbar.
fn tool_button(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    enabled: bool,
    accent: Color32,
    tip: &str,
) -> bool {
    let w = (ui.fonts(|f| {
        f.layout_no_wrap(label.into(), FontId::proportional(12.0), TEXT)
            .size()
            .x
    }) + 18.0)
        .max(60.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 58.0), Sense::click());
    let p = ui.painter();
    if enabled && resp.hovered() {
        p.rect_filled(rect.shrink(2.0), 4.0, Color32::from_rgb(0x33, 0x33, 0x33));
    }
    let col = if !enabled {
        Color32::from_rgb(0x5c, 0x5c, 0x5c)
    } else if resp.hovered() {
        accent
    } else {
        Color32::from_rgb(0xcf, 0xcf, 0xcf)
    };
    p.text(
        egui::pos2(rect.center().x, rect.top() + 21.0),
        Align2::CENTER_CENTER,
        icon,
        FontId::proportional(23.0),
        col,
    );
    p.text(
        egui::pos2(rect.center().x, rect.top() + 46.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.0),
        col,
    );
    let resp = if tip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tip)
    };
    resp.clicked() && enabled
}

fn path_label(ui: &mut Ui, p: &str, color: Color32) {
    ui.add(egui::Label::new(RichText::new(p).monospace().size(11.5).color(color)).truncate())
        .on_hover_text(p);
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, shot: Option<PathBuf>) -> App {
        setup(&cc.egui_ctx);
        let (tx, rx) = channel();
        // Screenshot runs must be deterministic: never let a saved user config
        // change the content of the captured window.
        let mut cfg = if shot.is_some() {
            Config::default()
        } else {
            Config::load()
        };
        let args: Vec<String> = std::env::args().collect();
        if let Some(pos) = args.iter().position(|a| a == "--zoom") {
            if let Some(z) = args.get(pos + 1).and_then(|s| s.parse::<f32>().ok()) {
                cfg.ui_scale = z.clamp(0.75, 1.5);
            }
        }
        let initial_view = args
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .windows(2)
            .find(|w| w[0] == "--view")
            .map(|w| match w[1].to_lowercase().as_str() {
                "backups" => View::Backups,
                "drives" => View::Drives,
                "duplicates" => View::Duplicates,
                "missing" => View::Missing,
                "activity" => View::Activity,
                "settings" => View::Settings,
                _ => View::Dashboard,
            })
            .unwrap_or(View::Dashboard);
        cc.egui_ctx.set_zoom_factor(cfg.ui_scale.clamp(0.75, 1.5));
        if shot.is_some() {
            // Deterministic capture: never let the real mouse position open hover tooltips.
            cc.egui_ctx
                .all_styles_mut(|s| s.interaction.tooltip_delay = 86_400.0);
        }
        let mut app = App {
            cfg,
            view: initial_view,
            rows: vec![],
            audit: vec![],
            audit_saved: 0,
            logs: vec![],
            banners: vec![],
            filter_text: String::new(),
            filter_service: None,
            filter_status: None,
            busy: None,
            progress: 0.0,
            progress_text: String::new(),
            rx,
            tx: Tx {
                tx,
                ctx: cc.egui_ctx.clone(),
            },
            backups: vec![],
            scan_done_at: None,
            scan_for: [false; 4],
            after: After::Nothing,
            sync_completed_at: None,
            sync_requested: false,
            drives_info: vec![],
            counts: LibCounts::default(),
            dry_run: true,
            backup_in_flight: false,
            arm_generation: 0,
            backup_error: None,
            armed_backup_at: None,
            safety_lock: SafetyLock::default(),
            has_pending_changes: false,
            demo_fail_backup: false,
            folders_searching: false,
            demo_folders: vec![],
            confirm_open: false,
            confirm_text: String::new(),
            confirm_delete_ok: false,
            confirm_perm_open: false,
            confirm_perm_text: String::new(),
            confirm_perm_ok: false,
            last_reclaimed: 0,
            last_delete_summary: None,
            settings_open: false,
            show_keys: false,
            conn: [None, None, None, None],
            demo: false,
            new_drive: String::new(),
            shot: shot.clone(),
            frame: 0,
            shot_sent: false,
            splash_on: shot.is_none() || std::env::args().any(|a| a == "--splash"),
            splash_t0: None,
            drive_space: crate::storage::fixed_drives(),
            relink_only: false,
        };
        if shot.is_none() {
            app.audit = ops::load_audit(&app.cfg);
            app.audit_saved = app.audit.len();
            if app.cfg.auto_find_folders {
                app.start_folder_search();
            }
        }
        app.log(
            Level::Info,
            "SortCraft ready. Safety first: back up databases, then run a Dry-Run Scan.",
        );
        app.log(
            Level::Info,
            format!("Settings file: {}", Config::path().display()),
        );
        app.log(
            Level::Info,
            format!(
                "Data folder (backups, quarantine, logs, exports): {}{}",
                app.cfg.data_dir,
                if app.cfg.storage_auto { "  — auto: drive with the most free space" } else { "" }
            ),
        );
        if !app.audit.is_empty() {
            app.log(
                Level::Info,
                format!(
                    "Loaded {} audit entries from {}",
                    app.audit.len(),
                    ops::audit_log_path(&app.cfg).display()
                ),
            );
        }
        if !app.cfg.configured(Service::Sonarr) && !app.cfg.configured(Service::Radarr) {
            app.log(Level::Warn, "No Sonarr/Radarr API keys yet — open Settings, or load the sample data to try the workflow.");
        }
        if shot.is_some() {
            app.load_demo();
            if let Some(m) = args.iter().position(|a| a == "--dup-mode").and_then(|p| args.get(p + 1)) {
                let mode = match m.as_str() {
                    "delete" => LoserAction::Delete,
                    "both" => LoserAction::Both,
                    _ => LoserAction::Quarantine,
                };
                app.choose_dup_mode(mode, false);
            }
            if args.iter().any(|a| a == "--armed") {
                // Sample data already has fresh verified backups: show the armed state directly.
                app.dry_run = false;
                app.safety_lock.dry_run_switched_off = true;
                app.safety_lock.backups_verified = true;
                app.armed_backup_at = Some(chrono::Local::now());
            }
            app.demo_fail_backup = args.iter().any(|a| a == "--fail-backup");
            if args.iter().any(|a| a == "--go-live") {
                app.set_dry_run(false);
            }
            app.sync_state();
            if args.iter().any(|a| a == "--confirm-delete") {
                app.confirm_perm_open = true;
                app.confirm_perm_text.clear();
                app.confirm_perm_ok = false;
            }
            if args.iter().any(|a| a == "--confirm-apply") {
                app.confirm_open = true;
                app.confirm_text.clear();
                app.confirm_delete_ok = false;
            }
        }
        app
    }

    fn log(&mut self, level: Level, text: impl Into<String>) {
        self.logs.push(LogLine {
            time: chrono::Local::now().format("%H:%M:%S").to_string(),
            level,
            text: text.into(),
        });
        if self.logs.len() > 5000 {
            self.logs.drain(0..1000);
        }
    }

    fn load_demo(&mut self) {
        self.demo = true;
        self.cfg.use_plex = true;
        self.cfg.use_jellyfin = true;
        self.rows = demo::rows();
        consolidate(&mut self.rows, &self.cfg.rules);
        self.drives_info = demo::drives();
        self.demo_folders = demo::folders();
        self.counts = demo::counts();
        self.scan_done_at = Some(chrono::Local::now());
        self.scan_for = [true; 4];
        self.sync_completed_at = Some(chrono::Local::now());
        self.sync_requested = false;
        self.last_reclaimed = 0;
        self.last_delete_summary = None;
        let now = chrono::Local::now();
        self.backups = vec![
            BackupRecord {
                service: Service::Sonarr,
                time: now,
                path: format!(
                    "{}\\sonarr_{}.db",
                    self.cfg.backup_dir,
                    now.format("%Y%m%d_%H%M%S")
                ),
                size: 48_234_496,
                sha256: "3f9a1c0e7b52d4a8".into(),
                verified: true,
                method: "File copy (sample data)".into(),
                error: None,
            },
            BackupRecord {
                service: Service::Radarr,
                time: now,
                path: format!(
                    "{}\\radarr_{}.db",
                    self.cfg.backup_dir,
                    now.format("%Y%m%d_%H%M%S")
                ),
                size: 31_457_280,
                sha256: "9b71e442c0a8d1f3".into(),
                verified: true,
                method: "File copy (sample data)".into(),
                error: None,
            },
        ];
        for (s, size, sha) in [
            (Service::Plex, 212_860_928u64, "c41d8e02a97b3f15"),
            (Service::Jellyfin, 96_468_992, "7e20b9d1f4c6a083"),
        ] {
            self.backups.push(BackupRecord {
                service: s,
                time: now,
                path: format!(
                    "{}\\{}_{}.db",
                    self.cfg.backup_dir,
                    s.name().to_lowercase(),
                    now.format("%Y%m%d_%H%M%S")
                ),
                size,
                sha256: sha.into(),
                verified: true,
                method: "File copy (sample data)".into(),
                error: None,
            });
        }
        let lines: [(Level, &str); 18] = [
            (Level::Info, "Sample data loaded — nothing on disk or in Sonarr, Radarr, Plex or Jellyfin will be touched."),
            (Level::Ok, "Sonarr backup verified: sonarr_backup.db (48.2 MB, sha256 3f9a1c0e…)"),
            (Level::Ok, "Radarr backup verified: radarr_backup.db (31.5 MB, sha256 9b71e442…)"),
            (Level::Api, "Sonarr GET /api/v3/series -> 200 (214 items)"),
            (Level::Api, "Sonarr GET /api/v3/rootfolder -> 200 (2 items)"),
            (Level::Api, "Radarr GET /api/v3/movie -> 200 (1286 items)"),
            (Level::Api, "Plex GET /library/sections -> OK (2 video libraries, 10498 files)"),
            (Level::Api, "Jellyfin GET /Library/VirtualFolders -> OK (2 libraries, 10377 files)"),
            (Level::Scan, "Scanning D:\\ for video files… 1284 found"),
            (Level::Scan, "Scanning E:\\ for video files… 2310 found"),
            (Level::Warn, "Read error on F:\\$Extend: access denied (3 folders skipped)"),
            (Level::Error, "Drive G:\\ is offline — skipped"),
            (Level::Scan, "Matching files to library… 6 relinks, 2 duplicate groups, 3 missing"),
            (Level::Ok, "Library sync verified — relinks applied and active HDD paths verified."),
            (Level::Info, "Post-sync duplicate ranking: keep best quality, prefer existing file, larger size breaks ties."),
            (Level::Scan, "Duplicate preview: 2 groups, 3 files queued for Recycle Bin, 53.28 GB reclaimable."),
            (Level::Ok, "Dry-Run complete. Review the Duplicates view, then switch Dry-Run off to unlock Delete Duplicates."),
            (Level::Info, "Waiting for: Dry-Run mode switched off and your confirmation."),
        ];
        for (l, t) in lines {
            self.log(l, t);
        }
        self.banners.push((Level::Warn, "TV and Movies folders on drive G:\\ are offline. 3 library entries on it were not found in any other TV or Movies folder.".into()));
        self.plan_audit();
    }

    fn plan_audit(&mut self) {
        let entries: Vec<AuditEntry> = self
            .rows
            .iter()
            .filter(|r| r.action != Action::NoChange)
            .map(|r| {
                AuditEntry::new(
                    &format!("PLAN {}", r.action.label()),
                    r.service.name(),
                    &format!("{} {}", r.title, r.detail),
                    &r.current_path,
                    r.found_path.as_deref().unwrap_or(""),
                    "dry-run — not applied",
                    true,
                )
                .with_details("plan", r.size, 0, r.keep_overridden)
            })
            .collect();
        self.audit.extend(entries);
    }

    fn services(&self) -> Vec<Service> {
        Service::ALL.into_iter().filter(|s| self.cfg.uses(*s)).collect()
    }

    // ---------- safety gates
    fn fresh_backup(&self, s: Service) -> Option<&BackupRecord> {
        let limit =
            chrono::Local::now() - chrono::Duration::minutes(self.cfg.backup_fresh_minutes.max(1));
        self.backups
            .iter()
            .rev()
            .find(|b| b.service == s && b.verified && b.time > limit)
    }
    fn gate_backup(&self) -> bool {
        let s = self.services();
        !s.is_empty() && s.iter().all(|x| self.fresh_backup(*x).is_some())
    }
    fn gate_scan(&self) -> bool {
        self.scan_done_at.is_some()
            && Service::ALL
                .iter()
                .all(|s| !self.cfg.uses(*s) || self.scan_for[s.idx()])
    }
    fn in_services(&self, r: &Row) -> bool {
        self.cfg.uses(r.service)
    }
    fn plan(&self) -> Vec<(usize, Row)> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                r.selected
                    && r.action.is_change()
                    && (!self.relink_only || r.action == Action::Relink)
                    && (r.action == Action::Relink || self.file_action_allowed(r))
                    && !r.applied
                    && r.error.is_none()
                    && self.in_services(r)
            })
            .map(|(i, r)| (i, r.clone()))
            .collect()
    }
    /// Add a drive or folder to the scan list (merging overlaps) and report the result.
    /// Search every drive for TV / Movies folders in the background.
    pub(crate) fn start_folder_search(&mut self) {
        if self.folders_searching {
            return;
        }
        self.folders_searching = true;
        self.log(Level::Scan, "Searching all drives for TV and Movies folders…");
        let skip = vec![self.cfg.data_dir.clone(), self.cfg.quarantine_dir.clone(), self.cfg.backup_dir.clone()];
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let (found, roots) = crate::folders::discover(&skip);
            tx.send(Msg::FoldersFound(found, roots));
        });
    }

    fn on_folders_found(&mut self, found: Vec<(String, MediaKind)>, roots: Vec<String>) {
        self.folders_searching = false;
        let ignored: Vec<String> = self.cfg.ignored_folders.iter().map(|p| pkey(p)).collect();
        let mut added = vec![];
        for (p, kind) in &found {
            if ignored.contains(&pkey(p)) {
                continue;
            }
            if add_media_folder(&mut self.cfg.media_folders, p, *kind, true).is_ok() {
                added.push(format!("{p} ({})", kind.label()));
            }
        }
        let tv = found.iter().filter(|f| f.1 == MediaKind::Tv).count();
        let mv = found.len() - tv;
        self.log(
            Level::Ok,
            format!(
                "Drive search finished ({}): {tv} TV and {mv} Movies folders found{}.",
                if roots.is_empty() { "no drives".to_string() } else { roots.join(" ") },
                if added.is_empty() { String::new() } else { format!(", {} new", added.len()) }
            ),
        );
        for a in &added {
            self.log(Level::Info, format!("Added media folder {a}"));
        }
        if !added.is_empty() {
            self.banners.push((
                Level::Info,
                format!(
                    "Found {} new media {} on your drives — TV folders are used for Sonarr, Movies folders for Radarr, Plex and Jellyfin look at both. Review them in Settings > Media folders.",
                    added.len(),
                    if added.len() == 1 { "folder" } else { "folders" }
                ),
            ));
            let _ = self.cfg.save();
        }
    }

    /// The media folders in use (sample data has its own list).
    pub(crate) fn media_folders(&self) -> &Vec<MediaFolder> {
        if self.demo {
            &self.demo_folders
        } else {
            &self.cfg.media_folders
        }
    }
    pub(crate) fn media_folders_mut(&mut self) -> &mut Vec<MediaFolder> {
        if self.demo {
            &mut self.demo_folders
        } else {
            &mut self.cfg.media_folders
        }
    }

    /// Add a TV / Movies folder picked by hand (role guessed from its name).
    pub(crate) fn add_folder(&mut self, p: &str) {
        let kind = MediaKind::guess_loose(p);
        let demo = self.demo;
        let res = add_media_folder(self.media_folders_mut(), p, kind, false);
        match res {
            Ok(m) => {
                self.cfg.ignored_folders.retain(|i| pkey(i) != pkey(p));
                self.log(Level::Ok, format!("{m}. Change TV / Movies in Settings if needed, then Scan folders."));
                if self.shot.is_none() && !demo {
                    let _ = self.cfg.save();
                }
            }
            Err(e) => self.banners.push((Level::Warn, format!("Not added: {e}."))),
        }
    }

    /// Remove a media folder; an auto-found one is remembered so the search won't re-add it.
    pub(crate) fn remove_folder(&mut self, i: usize) {
        let demo = self.demo;
        let list = self.media_folders_mut();
        if i >= list.len() {
            return;
        }
        let f = list.remove(i);
        if f.auto && !demo {
            self.cfg.ignored_folders.push(f.path.clone());
        }
        self.log(Level::Info, format!("Removed media folder {} ({}).", f.path, f.kind.label()));
        if self.shot.is_none() && !demo {
            let _ = self.cfg.save();
        }
    }

    /// Enabled media folders being scanned.
    fn scan_folders(&self) -> Vec<String> {
        self.media_folders().iter().filter(|f| f.enabled).map(|f| f.path.clone()).collect()
    }
    /// With "only inside folders" on, a copy outside the scan folders is never moved or deleted.
    fn file_action_allowed(&self, r: &Row) -> bool {
        if !self.cfg.only_inside_folders {
            return true;
        }
        let f = self.scan_folders();
        f.is_empty() || in_folders(r.target_file(), &f)
    }
    /// Extra duplicate copies left alone because they are outside the scan folders.
    fn outside_copies(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| {
                self.in_services(r)
                    && r.group.is_some()
                    && r.on_disk
                    && !r.keep
                    && !r.applied
                    && r.selected
                    && r.error.is_none()
                    && !self.file_action_allowed(r)
            })
            .count()
    }
    /// Lower-ranked duplicate copies queued for post-sync cleanup.
    fn delete_plan(&self) -> Vec<(usize, Row)> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                self.file_action_allowed(r)
                    && self.in_services(r)
                    && r.group.is_some()
                    && r.on_disk
                    && r.error.is_none()
                    && !r.applied
                    && !r.keep
                    && r.selected
            })
            .map(|(i, r)| (i, r.clone()))
            .collect()
    }
    /// The copy kept in each duplicate group (including manual overrides).
    fn kept_rows(&self) -> Vec<Row> {
        self.rows
            .iter()
            .filter(|r| {
                self.in_services(r) && r.group.is_some() && r.on_disk && r.error.is_none() && r.keep
            })
            .cloned()
            .collect()
    }
    fn duplicate_group_count(&self) -> usize {
        use std::collections::BTreeSet;
        self.rows
            .iter()
            .filter(|r| self.in_services(r) && r.group.is_some() && r.on_disk && r.error.is_none())
            .filter_map(|r| r.group.clone())
            .collect::<BTreeSet<_>>()
            .len()
    }
    /// Every duplicate path on an active HDD must still be verified before cleanup unlocks.
    fn dup_paths_verified(&self) -> bool {
        let mut any = false;
        for r in self
            .rows
            .iter()
            .filter(|r| self.in_services(r) && r.group.is_some() && r.on_disk && !r.applied)
        {
            any = true;
            if r.error.is_some() {
                return false;
            }
            let p = r.target_file();
            if let Some(d) = self.drives_info.iter().find(|d| path_under(p, &d.path)) {
                if !d.online {
                    return false;
                }
            }
            if !self.demo && !std::path::Path::new(p).is_file() {
                return false;
            }
        }
        if !any {
            return true;
        }
        true
    }
    /// Post-sync duplicate cleanup is available only after a completed library sync
    /// has verified every active-HDD path in the duplicate groups.
    fn post_sync_ready(&self) -> bool {
        self.sync_completed_at.is_some() && self.dup_paths_verified()
    }
    /// Live actions are armed: Dry-Run off, its backup finished and verified.
    fn live_armed(&self) -> bool {
        !self.dry_run
            && !self.backup_in_flight
            && self.safety_lock.backups_verified
            && self.safety_lock.dry_run_switched_off
    }
    fn can_delete_duplicates(&self) -> bool {
        self.busy.is_none()
            && self.live_armed()
            && self.safety_lock.dry_run_scan_completed
            && self.post_sync_ready()
            && !self.delete_plan().is_empty()
    }
    fn delete_block_reason(&self) -> String {
        if self.busy.is_some() {
            return "A task is already running.".into();
        }
        let mut missing = vec![];
        if self.backup_in_flight {
            missing.push("the automatic database backup to finish");
        } else if !self.safety_lock.backups_verified {
            missing.push("a fresh verified database backup (made when Dry-Run is switched off)");
        }
        if !self.gate_scan() {
            missing.push("a completed Dry-Run scan");
        }
        if !self.post_sync_ready() {
            missing.push("a completed Sync Libraries to Disk with verified active-HDD paths");
        }
        if self.dry_run {
            missing.push("Dry-Run mode switched off");
        }
        if self.delete_plan().is_empty() {
            missing.push("at least one lower-ranked copy selected for deletion");
        }
        if missing.is_empty() {
            "Ready to delete duplicates.".into()
        } else {
            format!("Locked until: {}.", missing.join(", "))
        }
    }
    /// Computed strictly from state (plus "no other task running", so a second
    /// click can never start a duplicate apply).
    fn can_apply(&self) -> bool {
        !self.dry_run
            && !self.backup_in_flight
            && self.safety_lock.backups_verified
            && self.safety_lock.dry_run_scan_completed
            && self.safety_lock.dry_run_switched_off
            && self.has_pending_changes
            && self.busy.is_none()
    }

    /// Refresh derived flags once per frame, before anything is drawn, so the toggle,
    /// banner, Safety Lock sidebar and Apply button all read the same values.
    fn sync_state(&mut self) {
        self.safety_lock.dry_run_scan_completed = self.gate_scan();
        self.has_pending_changes = !self.plan().is_empty();
        self.safety_lock.dry_run_switched_off = !self.dry_run;
        // Backups go stale after the freshness window, or when another service is selected.
        if self.safety_lock.backups_verified && !self.backup_in_flight && !self.gate_backup() {
            self.safety_lock.backups_verified = false;
        }
    }

    /// The one place Dry-Run is switched. Switching it off starts the automatic
    /// database backup; switching it on disarms immediately.
    fn set_dry_run(&mut self, on: bool) {
        if on == self.dry_run {
            return;
        }
        self.arm_generation += 1;
        if on {
            self.dry_run = true;
            self.safety_lock.dry_run_switched_off = false;
            self.armed_backup_at = None;
            if self.backup_in_flight {
                self.log(Level::Info, "Dry-Run ON — the backup still running will not arm live mode.");
            } else {
                self.log(Level::Info, "Dry-Run ON — changes locked.");
            }
        } else {
            self.dry_run = false;
            self.safety_lock.dry_run_switched_off = true;
            self.safety_lock.backups_verified = false;
            self.backup_error = None;
            self.log(Level::Warn, "Dry-Run OFF — creating a database backup before live actions are armed…");
            if !self.backup_in_flight {
                self.start_auto_backup();
            }
        }
        self.tx.ctx.request_repaint();
    }

    fn start_auto_backup(&mut self) {
        let services = self.services();
        if services.is_empty() {
            self.fail_arming("no service is selected to back up".into());
            return;
        }
        self.backup_in_flight = true;
        self.log(
            Level::Info,
            format!(
                "Automatic backup of {} database(s) -> {}",
                services.iter().map(|s| s.name()).collect::<Vec<_>>().join(", "),
                self.cfg.backup_dir
            ),
        );
        let (cfg, tx, demo, generation) = (self.cfg.clone(), self.tx.clone(), self.demo, self.arm_generation);
        if demo && self.demo_fail_backup {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(300));
                let rec = BackupRecord {
                    service: services[0],
                    time: chrono::Local::now(),
                    path: String::new(),
                    size: 0,
                    sha256: String::new(),
                    verified: false,
                    method: "File copy (sample data)".into(),
                    error: Some("sample failure: database file is locked".into()),
                };
                tx.send(Msg::AutoBackupDone(generation, vec![rec]));
            });
            return;
        }
        std::thread::spawn(move || ops::auto_backup(cfg, services, demo, generation, tx));
    }

    /// The automatic backup failed: stay safe, go back to Dry-Run.
    fn fail_arming(&mut self, why: String) {
        self.safety_lock.backups_verified = false;
        self.dry_run = true;
        self.safety_lock.dry_run_switched_off = false;
        self.armed_backup_at = None;
        self.arm_generation += 1;
        self.log(Level::Error, format!("Automatic backup failed — Dry-Run switched back on: {why}"));
        self.backup_error = Some(why);
    }

    fn on_auto_backup_done(&mut self, generation: u64, recs: Vec<BackupRecord>) {
        self.backup_in_flight = false;
        let failed: Vec<String> = recs
            .iter()
            .filter(|r| !r.verified)
            .map(|r| format!("{}: {}", r.service.name(), r.error.clone().unwrap_or_else(|| "not verified".into())))
            .collect();
        let ok = !recs.is_empty() && failed.is_empty();
        self.backups.extend(recs);
        if generation != self.arm_generation || self.dry_run {
            self.log(
                Level::Info,
                "Backup finished after Dry-Run was switched back on — kept in the history, live mode not armed.",
            );
            return;
        }
        if ok {
            self.safety_lock.backups_verified = true;
            let now = chrono::Local::now();
            self.armed_backup_at = Some(now);
            self.log(
                Level::Ok,
                format!("Database backup verified at {} — live mode armed.", now.format("%H:%M:%S")),
            );
        } else {
            let why = if failed.is_empty() { "no backup was created".to_string() } else { failed.join("; ") };
            self.fail_arming(why);
        }
    }

    /// Mode banner text and colour, computed from state only.
    pub(crate) fn mode_banner(&self) -> (Level, String) {
        mode_banner_text(
            self.dry_run,
            self.backup_in_flight,
            self.safety_lock.backups_verified,
            self.backup_error.as_deref(),
        )
    }
    fn counts_for(&self, f: impl Fn(&Row) -> bool) -> usize {
        self.rows
            .iter()
            .filter(|r| self.in_services(r) && f(r))
            .count()
    }

    // ---------- background jobs
    fn start_scan(&mut self, after: After) {
        if self.busy.is_some() {
            return;
        }
        if self.services().is_empty() {
            self.banners.push((
                Level::Warn,
                "Select at least one of Sonarr, Radarr, Plex or Jellyfin at the top first.".into(),
            ));
            return;
        }
        self.after = after;
        self.sync_requested = after == After::Sync;
        self.sync_completed_at = None;
        self.last_delete_summary = None;
        self.last_reclaimed = 0;
        if self.demo {
            self.log(Level::Info, "Re-running Dry-Run on sample data.");
            self.rows = demo::rows();
            consolidate(&mut self.rows, &self.cfg.rules);
            self.scan_done_at = Some(chrono::Local::now());
            self.scan_for = Service::ALL.map(|s| self.cfg.uses(s));
            if after == After::Sync {
                // Sample data already has a verified sync state; a fresh sync request
                // still walks the plan when relinks remain.
                self.sync_completed_at = None;
            }
            self.plan_audit();
            self.finish_after();
            return;
        }
        self.busy = Some("Dry-Run Scan".into());
        self.progress = 0.0;
        self.scan_for = Service::ALL.map(|s| self.cfg.uses(s));
        let names = self
            .services()
            .iter()
            .map(|s| s.name())
            .collect::<Vec<_>>()
            .join(" + ");
        self.log(
            Level::Info,
            format!("Dry-Run Scan started ({names}) — nothing will be changed."),
        );
        let cfg = self.cfg.clone();
        let tx = self.tx.clone();
        let sel = self.scan_for;
        std::thread::spawn(move || {
            let r = scan::run(cfg, sel, tx.clone());
            tx.send(Msg::ScanDone(r));
        });
    }

    fn finish_after(&mut self) {
        match self.after {
            After::Sync => {
                self.view = View::Drives;
                let n = self
                    .rows
                    .iter()
                    .filter(|r| {
                        self.in_services(r)
                            && r.action == Action::Relink
                            && !r.applied
                            && r.error.is_none()
                    })
                    .count();
                if n == 0 {
                    self.sync_requested = false;
                    if self.dup_paths_verified() {
                        self.sync_completed_at = Some(chrono::Local::now());
                        self.log(Level::Ok, "Library is in sync — active HDD paths verified. Post-sync duplicate cleanup is ready.");
                        self.banners.push((Level::Ok, "Sync verified: every duplicate path on active HDDs exists. Duplicate cleanup is ready once Dry-Run is off.".into()));
                        self.view = View::Duplicates;
                    } else {
                        self.log(Level::Warn, "Sync could not verify every duplicate path on active HDDs — reconnect the drive and re-scan.");
                    }
                } else {
                    self.log(
                        Level::Info,
                        format!("Sync proposal: {n} library entries can be relinked. Switch Dry-Run off and Apply Changes to complete the sync; duplicate deletion unlocks afterwards."),
                    );
                }
            }
            After::Consolidate => {
                consolidate(&mut self.rows, &self.cfg.rules);
                self.view = View::Duplicates;
                let n = self.rows.iter().filter(|r| r.group.is_some()).count();
                self.log(
                    Level::Info,
                    format!("Duplicates ranked: {n} candidate files."),
                );
            }
            After::Nothing => {}
        }
        self.after = After::Nothing;
    }

    fn start_backup(&mut self) {
        if self.busy.is_some() || self.backup_in_flight {
            return;
        }
        let s = self.services();
        if s.is_empty() {
            self.banners.push((
                Level::Warn,
                "Select at least one of Sonarr, Radarr, Plex or Jellyfin at the top first.".into(),
            ));
            return;
        }
        self.busy = Some("Backing up databases".into());
        self.log(
            Level::Info,
            format!("Creating timestamped backups in {}", self.cfg.backup_dir),
        );
        let (cfg, tx, demo) = (self.cfg.clone(), self.tx.clone(), self.demo);
        std::thread::spawn(move || ops::backup(cfg, s, demo, tx));
    }

    fn start_apply(&mut self) {
        let plan = self.plan();
        if plan.is_empty() || !self.can_apply() {
            return;
        }
        self.busy = Some("Applying changes".into());
        self.log(
            Level::Warn,
            format!("Applying {} approved changes…", plan.len()),
        );
        let (cfg, tx, demo) = (self.cfg.clone(), self.tx.clone(), self.demo);
        std::thread::spawn(move || ops::apply(cfg, plan, demo, tx));
    }

    /// "Relink libraries": scan if needed, then show the relinks and ask before applying.
    fn relink_action(&mut self) {
        self.sync_requested = true;
        if !self.gate_scan() {
            self.start_scan(After::Sync);
            return;
        }
        let pending = self.pending_relinks();
        if pending > 0 && self.busy.is_none() && self.live_armed() {
            self.relink_only = true;
            self.confirm_open = true;
            self.confirm_text.clear();
            self.confirm_delete_ok = false;
            return;
        }
        self.after = After::Sync;
        self.finish_after();
        if pending > 0 {
            let mut need = vec![];
            if self.dry_run {
                need.push("switch Dry-Run off (a database backup is made automatically)");
            } else if self.backup_in_flight {
                need.push("wait for the automatic database backup");
            } else if !self.safety_lock.backups_verified {
                need.push("make a fresh database backup");
            }
            self.banners.push((
                Level::Info,
                format!("{pending} relinks are ready. To apply them: {}, then press Relink Libraries again.", need.join(", ")),
            ));
        }
    }

    fn pending_relinks(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| {
                self.in_services(r)
                    && r.action == Action::Relink
                    && r.group.is_none()
                    && r.selected
                    && !r.applied
                    && r.error.is_none()
            })
            .count()
    }

    /// Choose Consolidate / Delete / Both for extra duplicate copies.
    fn choose_dup_mode(&mut self, mode: LoserAction, go: bool) {
        let changed = self.cfg.rules.loser_action != mode;
        self.cfg.rules.loser_action = mode;
        apply_loser_mode(&mut self.rows, mode);
        if changed {
            self.log(Level::Info, format!("Duplicate choice: {} — {}", mode.label(), mode.describe()));
        }
        if !go {
            return;
        }
        self.view = View::Duplicates;
        if !self.gate_scan() {
            self.start_scan(After::Consolidate);
        } else if self.can_delete_duplicates() {
            self.confirm_perm_open = true;
            self.confirm_perm_text.clear();
            self.confirm_perm_ok = false;
        }
    }

    fn start_delete_duplicates(&mut self) {
        if !self.can_delete_duplicates() {
            self.log(
                Level::Warn,
                format!(
                    "Delete Duplicates is locked. {}",
                    self.delete_block_reason()
                ),
            );
            return;
        }
        let delete_plan = self.delete_plan();
        let kept = self.kept_rows();
        self.busy = Some("Deleting duplicates".into());
        self.progress = 0.0;
        self.log(
            Level::Warn,
            format!(
                "Duplicate clean-up started ({}): {} to Quarantine, {} to delete via {}, keeping {} files…",
                self.cfg.rules.loser_action.label(),
                delete_plan.iter().filter(|(_, r)| r.action == Action::KeepQuarantine).count(),
                delete_plan.iter().filter(|(_, r)| r.action != Action::KeepQuarantine).count(),
                self.cfg.delete_mode.label(),
                kept.len()
            ),
        );
        let (cfg, tx, demo) = (self.cfg.clone(), self.tx.clone(), self.demo);
        std::thread::spawn(move || ops::delete_duplicates(cfg, delete_plan, kept, demo, tx));
    }

    fn test_connection(&mut self, s: Service) {
        let (cfg, tx) = (self.cfg.clone(), self.tx.clone());
        self.conn[s as usize] = None;
        self.log(
            Level::Info,
            format!("Testing {} connection at {}", s.name(), cfg.url(s)),
        );
        std::thread::spawn(move || {
            let r = if s.is_arr() {
                crate::arr::Client::new(s, cfg.url(s), cfg.key(s)).status(&tx)
            } else {
                crate::media::MediaClient::new(s, cfg.url(s), cfg.key(s)).status(&tx)
            };
            tx.send(Msg::Conn(s, r));
        });
    }

    fn export_audit(&mut self) {
        if self.audit.is_empty() {
            self.banners.push((
                Level::Warn,
                "The audit log is empty — run a scan or backup first.".into(),
            ));
            return;
        }
        let name = format!(
            "sortcraft-audit-{}.json",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        let dir = self.cfg.exports_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Export audit log")
            .set_directory(&dir)
            .set_file_name(&name)
            .add_filter("JSON", &["json"])
            .add_filter("CSV", &["csv"])
            .save_file()
        {
            match ops::export_audit(&p, &self.audit) {
                Ok(_) => self.log(
                    Level::Ok,
                    format!(
                        "Audit log exported ({} entries) -> {}",
                        self.audit.len(),
                        p.display()
                    ),
                ),
                Err(e) => self
                    .banners
                    .push((Level::Error, format!("Export failed: {e}"))),
            }
        }
    }

    fn pump(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Log(l, s) => self.log(l, s),
                Msg::Progress(p, s) => {
                    self.progress = p;
                    self.progress_text = s;
                }
                Msg::Banner(l, s) => self.banners.push((l, s)),
                Msg::Audit(e) => self.audit.push(e),
                Msg::Conn(s, r) => {
                    match &r {
                        Ok(v) => self.log(Level::Ok, format!("{} connected: {v}", s.name())),
                        Err(e) => {
                            self.log(Level::Error, format!("{} connection failed: {e}", s.name()))
                        }
                    }
                    self.conn[s as usize] = Some(r);
                }
                Msg::ScanDone(Ok(out)) => {
                    self.busy = None;
                    self.rows = out.rows;
                    self.drives_info = out.drives;
                    self.counts = out.counts;
                    self.banners.extend(out.banners);
                    self.scan_done_at = Some(chrono::Local::now());
                    let c = |s: Status| self.rows.iter().filter(|r| r.status == s).count();
                    let msg = format!(
                        "Dry-Run complete: {} OK, {} to relink, {} duplicates, {} missing. Nothing was changed.",
                        c(Status::Ok),
                        c(Status::Relink),
                        c(Status::Duplicate),
                        c(Status::Missing)
                    );
                    self.log(Level::Ok, msg);
                    self.plan_audit();
                    self.finish_after();
                }
                Msg::ScanDone(Err(e)) => {
                    self.busy = None;
                    self.after = After::Nothing;
                    self.sync_requested = false;
                    self.log(Level::Error, format!("Scan failed: {e}"));
                    self.banners
                        .push((Level::Error, format!("Scan failed: {e}")));
                }
                Msg::BackupDone(recs) => {
                    self.busy = None;
                    self.backups.extend(recs);
                    // A manual backup in live mode also (re)verifies the safety lock.
                    if !self.dry_run && !self.backup_in_flight && self.gate_backup() {
                        self.safety_lock.backups_verified = true;
                        self.armed_backup_at = Some(chrono::Local::now());
                    }
                }
                Msg::AutoBackupDone(generation, recs) => self.on_auto_backup_done(generation, recs),
                Msg::FoldersFound(found, roots) => self.on_folders_found(found, roots),
                Msg::ApplyRow(i, r) => {
                    if let Some(row) = self.rows.get_mut(i) {
                        match r {
                            Ok(_) => {
                                row.applied = true;
                                row.selected = false;
                            }
                            Err(e) => row.error = Some(e),
                        }
                    }
                }
                Msg::DeleteDone {
                    deleted,
                    quarantined,
                    kept,
                    errors,
                    reclaimed,
                } => {
                    self.busy = None;
                    self.set_dry_run(true);
                    self.last_reclaimed = reclaimed;
                    self.confirm_perm_ok = false;
                    let mode = self.cfg.delete_mode.label();
                    let summary = format!(
                        "{}{deleted} files deleted via {mode}, {kept} kept, {} reclaimed{}",
                        if quarantined > 0 {
                            format!("{quarantined} moved to Quarantine, ")
                        } else {
                            String::new()
                        },
                        human_size(reclaimed),
                        if errors > 0 {
                            format!(", {errors} could not be processed")
                        } else {
                            String::new()
                        }
                    );
                    self.last_delete_summary = Some(summary.clone());
                    for r in &mut self.rows {
                        if r.group.is_some() && r.applied && !r.keep {
                            r.on_disk = false;
                        }
                        if r.group.is_some() && r.keep && r.on_disk {
                            r.note = format!(
                                "Kept — {} copy{}{}",
                                if r.keep_overridden {
                                    "manual override"
                                } else {
                                    "best quality"
                                },
                                if r.quality.is_empty() {
                                    String::new()
                                } else {
                                    format!(" ({})", r.quality)
                                },
                                if errors == 0 {
                                    "; other copies removed"
                                } else {
                                    ""
                                }
                            );
                        }
                    }
                    self.log(
                        if errors > 0 { Level::Warn } else { Level::Ok },
                        format!("Post-sync duplicate cleanup finished: {summary}. Sonarr/Radarr refresh commands were queued. Dry-Run mode re-enabled."),
                    );
                    self.banners.push((
                        if errors > 0 { Level::Warn } else { Level::Ok },
                        format!("Duplicate cleanup: {summary}. Affected items were refreshed; full details are in the audit log."),
                    ));
                }
                Msg::ApplyDone => {
                    self.busy = None;
                    self.relink_only = false;
                    self.set_dry_run(true);
                    let ok = self.rows.iter().filter(|r| r.applied).count();
                    let err = self.rows.iter().filter(|r| r.error.is_some()).count();
                    self.log(
                        Level::Ok,
                        format!(
                            "Apply finished: {ok} done, {err} errors. Dry-Run mode re-enabled."
                        ),
                    );
                    self.banners.push((
                        if err > 0 { Level::Warn } else { Level::Ok },
                        format!("Changes applied: {ok} succeeded, {err} failed. Sonarr/Radarr rescans were requested. Export the audit log to keep a record."),
                    ));
                    if self.sync_requested {
                        let relink_err = self
                            .rows
                            .iter()
                            .filter(|r| {
                                self.in_services(r)
                                    && r.action == Action::Relink
                                    && r.error.is_some()
                            })
                            .count();
                        let relink_pending = self
                            .rows
                            .iter()
                            .filter(|r| {
                                self.in_services(r)
                                    && r.action == Action::Relink
                                    && !r.applied
                                    && r.error.is_none()
                            })
                            .count();
                        if relink_err == 0 && relink_pending == 0 && self.dup_paths_verified() {
                            self.sync_requested = false;
                            self.sync_completed_at = Some(chrono::Local::now());
                            self.view = View::Duplicates;
                            self.log(Level::Ok, "Library sync complete — active HDD paths verified. Post-sync duplicate cleanup is unlocked once Dry-Run is switched off.");
                            self.banners.push((Level::Ok, "Sync verified. Review the Duplicates view, switch Dry-Run off and use Delete Duplicates.".into()));
                        } else {
                            self.log(Level::Warn, "Library sync is incomplete — resolve relink errors or pending items before deleting duplicates.");
                        }
                    }
                }
            }
        }
    }

    fn screenshot_tick(&mut self, ctx: &egui::Context) {
        let Some(path) = self.shot.clone() else {
            return;
        };
        self.frame += 1;
        ctx.request_repaint();
        if self.frame >= 120 && !self.shot_sent {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            self.shot_sent = true;
        }
        let img = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = img {
            let [w, h] = img.size;
            let mut bytes = Vec::with_capacity(w * h * 4);
            for c in &img.pixels {
                bytes.extend_from_slice(&[c.r(), c.g(), c.b(), 255]);
            }
            if let Some(d) = path.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                let _ = buf.save(&path);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.frame > 900 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    // ---------- frame chrome
    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top")
            .frame(
                Frame::new()
                    .fill(HEADER)
                    .inner_margin(Margin::symmetric(14, 7)),
            )
            .show_separator_line(false)
            .show(ctx, |ui| {
                if ui.available_width() >= 1300.0 {
                    self.top_bar_wide(ui);
                } else {
                    self.top_bar_compact(ui);
                }
            });
    }

    fn zoom_by(&mut self, ctx: &egui::Context, delta: f32) {
        self.cfg.ui_scale = (self.cfg.ui_scale + delta).clamp(0.75, 1.5);
        ctx.set_zoom_factor(self.cfg.ui_scale);
    }

    fn zoom_controls(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let spacing = ui.spacing().item_spacing.x;
        ui.spacing_mut().item_spacing.x = 2.0;
        if ui
            .add(egui::Button::new(RichText::new("+").size(14.0)).frame(false))
            .on_hover_text("Zoom in (Ctrl + / Ctrl + mouse wheel)")
            .clicked()
        {
            self.zoom_by(&ctx, 0.05);
        }
        ui.label(
            RichText::new(format!("{:.0}%", self.cfg.ui_scale * 100.0))
                .size(11.5)
                .color(TEXT_DIM),
        );
        if ui
            .add(egui::Button::new(RichText::new("−").size(14.0)).frame(false))
            .on_hover_text("Zoom out (Ctrl −)")
            .clicked()
        {
            self.zoom_by(&ctx, -0.05);
        }
        ui.spacing_mut().item_spacing.x = spacing;
    }

    fn search_box(&mut self, ui: &mut Ui, width: f32) {
        ui.label(RichText::new("🔍").size(15.0).color(WHITE));
        let te = ui.add(
            egui::TextEdit::singleline(&mut self.filter_text)
                .hint_text("Search titles and paths")
                .desired_width(width)
                .frame(false)
                .font(FontId::proportional(15.0)),
        );
        let y = te.rect.bottom() + 2.0;
        let lc = if te.has_focus() {
            NAV_ACTIVE
        } else {
            Color32::from_rgb(0x6a, 0x6a, 0x6a)
        };
        ui.painter().hline(
            te.rect.left()..=te.rect.right(),
            y,
            Stroke::new(1.0_f32, lc),
        );
    }

    fn service_statuses(&self, ui: &mut Ui) {
        for s in Service::ALL.into_iter().rev() {
            if !self.cfg.uses(s) && !s.is_arr() {
                continue;
            }
            let (col, tip) = match &self.conn[s as usize] {
                Some(Ok(v)) => (OK, format!("{} connected — {v}", s.name())),
                Some(Err(e)) => (MISSING, format!("{} unreachable — {e}", s.name())),
                None if self.demo => (OK, format!("{} — sample data", s.name())),
                None if self.cfg.configured(s) => {
                    (TEXT_DIM, format!("{} configured, not tested yet", s.name()))
                }
                None => (
                    Color32::from_rgb(0x55, 0x55, 0x55),
                    format!("{} not configured", s.name()),
                ),
            };
            let resp = ui.horizontal(|ui| {
                ui.label(RichText::new(s.name()).size(12.0).color(service_color(s)));
                let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, col);
            });
            resp.response.on_hover_text(tip);
            ui.add_space(4.0);
        }
        if self.demo {
            badge(ui, "SAMPLE DATA", Color32::from_rgb(0x55, 0x45, 0x8a), false)
                .on_hover_text("Showing sample data. Use Settings > Clear sample data to work with your real library.");
        }
    }

    fn top_bar_wide(&mut self, ui: &mut Ui) {
        let show_sub = ui.available_width() >= 1560.0;
        let show_targets_label = ui.available_width() >= 1700.0;
        let w = ui.available_width();
        ui.allocate_ui_with_layout(
            egui::vec2(w, 44.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(42.0, 42.0), Sense::hover());
                hat::paint(ui.painter(), r);
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    if !show_sub {
                        ui.add_space(9.0);
                    } else {
                        ui.add_space(3.0);
                    }
                    ui.label(RichText::new("SortCraft").size(17.0).strong().color(WHITE));
                    if show_sub {
                        ui.label(
                            RichText::new("Sonarr • Radarr • Plex • Jellyfin repair")
                                .size(11.0)
                                .color(TEXT_DIM),
                        );
                    }
                });
                ui.add_space(16.0);
                self.search_box(ui, 190.0);
                ui.add_space(12.0);
                if show_targets_label {
                    ui.label(RichText::new("Target services").size(12.0).color(TEXT_DIM));
                }
                for s in Service::ALL {
                    service_toggle(ui, s.name(), service_color(s), self.cfg.use_mut(s));
                }
                let rem = ui.available_width();
                ui.allocate_ui_with_layout(
                    egui::vec2(rem.max(0.0), 42.0),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        if ui
                            .add(egui::Button::new(RichText::new("⚙").size(18.0)).frame(false))
                            .on_hover_text("Settings")
                            .clicked()
                        {
                            self.settings_open = true;
                        }
                        ui.add_space(4.0);
                        self.zoom_controls(ui);
                        ui.add_space(8.0);
                        self.service_statuses(ui);
                    },
                );
            },
        );
    }

    fn top_bar_compact(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        ui.allocate_ui_with_layout(egui::vec2(w, 72.0), Layout::top_down(Align::LEFT), |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(w, 36.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), Sense::hover());
                    hat::paint(ui.painter(), r);
                    ui.add_space(2.0);
                    ui.label(RichText::new("SortCraft").size(16.0).strong().color(WHITE));
                    ui.add_space(8.0);
                    let sw = (ui.available_width() - 120.0).clamp(120.0, 420.0);
                    self.search_box(ui, sw);
                    let rem = ui.available_width();
                    ui.allocate_ui_with_layout(
                        egui::vec2(rem.max(0.0), 32.0),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            if ui
                                .add(egui::Button::new(RichText::new("⚙").size(17.0)).frame(false))
                                .on_hover_text("Settings")
                                .clicked()
                            {
                                self.settings_open = true;
                            }
                            self.zoom_controls(ui);
                        },
                    );
                },
            );
            ui.allocate_ui_with_layout(
                egui::vec2(w, 32.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(RichText::new("Targets").size(12.0).color(TEXT_DIM));
                    for s in Service::ALL {
                        service_toggle(ui, s.name(), service_color(s), self.cfg.use_mut(s));
                    }
                    ui.add_space(6.0);
                    let rem = ui.available_width();
                    ui.allocate_ui_with_layout(
                        egui::vec2(rem.max(0.0), 32.0),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            self.service_statuses(ui);
                        },
                    );
                },
            );
        });
    }

    fn rail(&mut self, ctx: &egui::Context) {
        let rail_w = (ctx.screen_rect().width() * 0.16).clamp(176.0, 226.0);
        let compact = rail_w < 205.0;
        egui::SidePanel::left("rail")
            .exact_width(rail_w)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(HEADER))
            .show(ctx, |ui| {
                ui.add_space(6.0);
                for (view, icon, label) in NAV {
                    let count = match view {
                        View::Duplicates => self.counts_for(|r| r.status == Status::Duplicate),
                        View::Missing => self.counts_for(|r| r.status == Status::Missing),
                        View::Drives => self.counts_for(|r| r.status == Status::Relink),
                        _ => 0,
                    };
                    let count_col = match view {
                        View::Duplicates => DUP,
                        View::Missing => MISSING,
                        _ => RELINK,
                    };
                    let row_h = if compact { 42.0 } else { 46.0 };
                    let (rect, resp) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), row_h),
                        Sense::click(),
                    );
                    let active = self.view == view;
                    let p = ui.painter();
                    if active {
                        p.rect_filled(rect, 0.0, Color32::from_rgb(0x33, 0x33, 0x33));
                        p.rect_filled(
                            egui::Rect::from_min_size(rect.min, egui::vec2(4.0, rect.height())),
                            0.0,
                            NAV_ACTIVE,
                        );
                    } else if resp.hovered() {
                        p.rect_filled(rect, 0.0, Color32::from_rgb(0x30, 0x30, 0x30));
                    }
                    let col = if active {
                        NAV_ACTIVE
                    } else {
                        Color32::from_rgb(0xe1, 0xe1, 0xe1)
                    };
                    let icon_x = if compact { 24.0 } else { 34.0 };
                    let label_x = if compact { 42.0 } else { 56.0 };
                    let label_sz = if compact { 13.5 } else { 15.5 };
                    p.text(
                        egui::pos2(rect.left() + icon_x, rect.center().y),
                        Align2::CENTER_CENTER,
                        icon,
                        FontId::proportional(if compact { 14.0 } else { 16.0 }),
                        col,
                    );
                    p.text(
                        egui::pos2(rect.left() + label_x, rect.center().y),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(label_sz),
                        col,
                    );
                    if count > 0 {
                        let t = count.to_string();
                        let w = 14.0 + 7.0 * t.len() as f32;
                        let br = egui::Rect::from_center_size(
                            egui::pos2(rect.right() - 14.0 - w / 2.0, rect.center().y),
                            egui::vec2(w, 18.0),
                        );
                        p.rect_filled(br, 3.0, count_col);
                        p.text(
                            br.center(),
                            Align2::CENTER_CENTER,
                            t,
                            FontId::proportional(11.5),
                            Color32::from_rgb(0x15, 0x15, 0x15),
                        );
                    }
                    if resp.clicked() {
                        self.view = view;
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    ui.add_space(12.0);
                    Frame::new()
                        .inner_margin(Margin::symmetric(if compact { 12 } else { 16 }, 0))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("SAFETY LOCK")
                                        .size(11.0)
                                        .strong()
                                        .color(TEXT_DIM),
                                );
                                self.gate_list(ui, true);
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(format!(
                                        "v{}  •  local only",
                                        env!("CARGO_PKG_VERSION")
                                    ))
                                    .size(11.0)
                                    .color(TEXT_DIM),
                                );
                            });
                        });
                });
            });
    }

    /// The conditions that unlock Apply / Delete Duplicates.
    fn gate_list(&self, ui: &mut Ui, compact: bool) {
        let sl = self.safety_lock;
        let gates = [
            (
                sl.backups_verified,
                if self.backup_in_flight { "Creating DB backup…" } else { "Fresh DB backups verified" },
            ),
            (sl.dry_run_scan_completed, "Dry-Run scan completed"),
            (self.post_sync_ready(), "Post-sync paths verified"),
            (sl.dry_run_switched_off, "Dry-Run mode switched off"),
        ];
        let sz = if compact { 11.0 } else { 13.5 };
        for (ok, t) in gates {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new(if ok { "✔" } else { "○" })
                        .color(if ok { OK } else { TEXT_DIM })
                        .size(sz),
                );
                ui.label(
                    RichText::new(t)
                        .size(sz)
                        .color(if ok { TEXT } else { TEXT_DIM }),
                );
            });
        }
    }

    fn console(&mut self, ctx: &egui::Context) {
        let console_h = (ctx.screen_rect().height() * 0.18).clamp(100.0, 180.0);
        egui::TopBottomPanel::bottom("console")
            .resizable(true)
            .default_height(console_h)
            .min_height(78.0)
            .frame(
                Frame::new()
                    .fill(CONSOLE)
                    .inner_margin(Margin::symmetric(14, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("▣  Console").strong().color(WHITE));
                    if ui.available_width() > 760.0 {
                        ui.label(
                            RichText::new("API calls, drive scans and errors")
                                .size(12.0)
                                .color(TEXT_DIM),
                        );
                    }
                    if let Some(b) = &self.busy {
                        ui.add_space(8.0);
                        ui.add(egui::Spinner::new().size(14.0));
                        let pb_w = (ui.available_width() - 210.0).clamp(90.0, 280.0);
                        ui.add(
                            egui::ProgressBar::new(self.progress)
                                .desired_width(pb_w)
                                .desired_height(14.0)
                                .text(
                                    RichText::new(format!("{b}: {}", self.progress_text))
                                        .size(11.0),
                                ),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Clear").clicked() {
                            self.logs.clear();
                        }
                        if ui.small_button("Copy").clicked() {
                            let s: String = self
                                .logs
                                .iter()
                                .map(|l| format!("{} [{}] {}\n", l.time, l.level.tag(), l.text))
                                .collect();
                            ui.ctx().copy_text(s);
                        }
                        let errs = self.logs.iter().filter(|l| l.level == Level::Error).count();
                        if errs > 0 {
                            badge(ui, &format!("{errs} errors"), MISSING, false);
                        }
                    });
                });
                ui.add_space(2.0);
                ui.spacing_mut().interact_size.y = 16.0;
                ui.spacing_mut().item_spacing.y = 2.0;
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .stick_to_bottom(true)
                    .show_rows(ui, 16.0, self.logs.len(), |ui, range| {
                        for l in &self.logs[range] {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                ui.label(
                                    RichText::new(&l.time)
                                        .monospace()
                                        .color(Color32::from_rgb(0x6c, 0x6c, 0x6c)),
                                );
                                let c = match l.level {
                                    Level::Info => Color32::from_rgb(0x9a, 0x9a, 0x9a),
                                    Level::Api => SONARR,
                                    Level::Scan => RADARR,
                                    Level::Ok => OK,
                                    Level::Warn => DUP,
                                    Level::Error => MISSING,
                                };
                                ui.label(
                                    RichText::new(l.level.tag()).monospace().strong().color(c),
                                );
                                let tc = if l.level == Level::Error {
                                    Color32::from_rgb(0xff, 0x9a, 0x9a)
                                } else {
                                    Color32::from_rgb(0xc8, 0xc8, 0xc8)
                                };
                                ui.add(
                                    egui::Label::new(RichText::new(&l.text).monospace().color(tc))
                                        .truncate(),
                                );
                            });
                        }
                    });
            });
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        Frame::new()
            .fill(TOOLBAR)
            .inner_margin(Margin::symmetric(14, 2))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if ui.available_width() >= 1030.0 {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        self.toolbar_tools(ui);
                        self.toolbar_actions(ui);
                    });
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        self.toolbar_tools(ui);
                    });
                    ui.add_space(1.0);
                    self.toolbar_actions(ui);
                }
            });
    }

    fn toolbar_tools(&mut self, ui: &mut Ui) {
        let idle = self.busy.is_none();
        if tool_button(
            ui,
            "💾",
            "Backup DBs",
            idle,
            OK,
            "Verify and create timestamped copies of the selected databases (Sonarr, Radarr, Plex, Jellyfin)",
        ) {
            self.start_backup();
        }
        if tool_button(
            ui,
            "🔍",
            "Scan Folders",
            idle,
            NAV_ACTIVE,
            "Dry-Run: read Sonarr, Radarr, Plex and Jellyfin (whichever are selected) and scan the TV and Movies folders. Nothing is changed.",
        ) {
            self.start_scan(After::Nothing);
        }
        if tool_button(
            ui,
            "🔄",
            "Relink Libraries",
            idle,
            RELINK,
            "Point Sonarr, Radarr, Plex and Jellyfin at the files where they are now. Shows the changes and asks before applying.",
        ) {
            self.relink_action();
        }
        let mode = self.cfg.rules.loser_action;
        for (m, icon, label, col) in [
            (LoserAction::Quarantine, "📦", "Consolidate Duplicates", DUP),
            (LoserAction::Delete, "🗑", "Delete Duplicates", MISSING),
            (LoserAction::Both, "♻", "Consolidate + Delete", MISSING),
        ] {
            let tip = format!(
                "{}{}",
                m.describe(),
                if mode == m { "  (current choice)" } else { "" }
            );
            if tool_button(ui, icon, label, idle, col, &tip) {
                self.choose_dup_mode(m, true);
            }
            if mode == m {
                // underline the current duplicate choice
                let r = ui.min_rect();
                let last = ui.cursor().min.x;
                ui.painter().hline(
                    (last - 2.0 - ui.fonts(|f| f.layout_no_wrap(label.into(), FontId::proportional(12.0), TEXT).size().x) - 14.0)..=(last - 6.0),
                    r.bottom() - 2.0,
                    Stroke::new(2.0_f32, col),
                );
            }
        }
        if tool_button(ui, "📤", "Export Audit Log", true, NAV_ACTIVE, "Export every backup, relink, override, deletion, rescan and reclaimed-space total as JSON or CSV") {
            self.export_audit();
        }
    }

    fn toolbar_actions(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        ui.allocate_ui_with_layout(egui::vec2(w.max(0.0), 54.0), Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let can = self.can_apply();
            let n = self.plan().len();
            let (fill, text, tcol) = if can {
                (OK, format!("✔  Apply Changes ({n})"), Color32::from_rgb(0x10, 0x10, 0x10))
            } else {
                (Color32::from_rgb(0x3c, 0x3c, 0x3c), "🔒  Apply Changes".to_string(), Color32::from_rgb(0xa8, 0xa8, 0xa8))
            };
            let btn = egui::Button::new(RichText::new(text).size(14.5).strong().color(tcol))
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, if can { OK } else { Color32::from_rgb(0x55, 0x55, 0x55) }))
                .corner_radius(4)
                .min_size(egui::vec2(166.0, 36.0));
            let pending = self.has_pending_changes;
            let in_flight = self.backup_in_flight;
            let resp = ui.add_enabled(can, btn).on_disabled_hover_ui(|ui| {
                ui.label(RichText::new("Apply is safety-locked until:").strong());
                self.gate_list(ui, false);
                if in_flight {
                    ui.label(RichText::new("…the automatic database backup has finished.").color(DUP));
                }
                if !pending {
                    ui.label(RichText::new("…and at least one row is selected with a change action.").color(TEXT_DIM));
                }
            });
            if can && resp.clicked() {
                self.relink_only = false;
                self.confirm_open = true;
                self.confirm_text.clear();
                self.confirm_delete_ok = false;
            }
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    // Draw from state; a click only requests a change through set_dry_run.
                    let mut shown = self.dry_run;
                    let clicked = toggle_switch(ui, &mut shown, NAV_ACTIVE)
                        .on_hover_text("While Dry-Run is on, nothing on disk or in Sonarr, Radarr, Plex or Jellyfin can be changed. Switching it off makes a database backup first.")
                        .clicked();
                    ui.label(RichText::new("Dry-Run").strong().color(if self.dry_run { NAV_ACTIVE } else { TEXT_DIM }));
                    if clicked {
                        self.set_dry_run(shown);
                    }
                });
                let (t, c) = if self.dry_run {
                    ("Preview only — nothing changes", TEXT_DIM)
                } else if self.backup_in_flight {
                    ("Backing up databases…", DUP)
                } else if self.safety_lock.backups_verified {
                    ("Armed — fresh backup verified", OK)
                } else {
                    ("Live — not armed", MISSING)
                };
                ui.label(RichText::new(t).size(11.0).color(c));
            });
        });
    }
}

impl App {
    fn splash(&mut self, ctx: &egui::Context) {
        if !self.splash_on {
            return;
        }
        let now = ctx.input(|i| i.time);
        let t = (now - *self.splash_t0.get_or_insert(now)) as f32;
        let screen = ctx.screen_rect();
        let mut skip = false;
        egui::Area::new(egui::Id::new("splash_block"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let r = ui.allocate_rect(screen, Sense::click());
                skip = r.clicked() && t > 0.2;
            });
        if skip || t >= splash::DURATION {
            self.splash_on = false;
            return;
        }
        splash::paint(ctx, t);
        ctx.request_repaint();
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Keep the persisted UI scale in sync with egui's built-in Ctrl +/-/0 zoom.
        if self.shot.is_some() {
            ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 86_400.0);
        }
        let built_in = ctx.zoom_factor();
        if (built_in - self.cfg.ui_scale).abs() > 0.002 {
            let z = built_in.clamp(0.75, 1.5);
            self.cfg.ui_scale = z;
            if (z - built_in).abs() > 0.002 {
                ctx.set_zoom_factor(z);
            }
        }
        self.pump();
        self.sync_state();
        if self.backup_in_flight {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
        if self.shot.is_none() && self.audit.len() != self.audit_saved {
            match ops::save_audit(&self.cfg, &self.audit) {
                Ok(_) => self.audit_saved = self.audit.len(),
                Err(e) => {
                    self.audit_saved = self.audit.len();
                    self.log(
                        Level::Warn,
                        format!("Could not save the automatic audit log: {e}"),
                    );
                }
            }
        }
        if self.busy.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
        self.screenshot_tick(ctx);
        self.top_bar(ctx);
        self.rail(ctx);
        self.console(ctx);
        self.central(ctx);
        self.modals(ctx);
        self.splash(ctx);
    }

    /// Screenshot runs ignore the real mouse so hovers and tooltips never end up in the picture.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if self.shot.is_some() {
            raw.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::PointerMoved(_)
                        | egui::Event::PointerButton { .. }
                        | egui::Event::MouseWheel { .. }
                )
            });
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.shot.is_none() {
            let _ = self.cfg.save();
            let _ = ops::save_audit(&self.cfg, &self.audit);
        }
    }
}
