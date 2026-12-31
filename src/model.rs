use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Hash)]
pub enum Service {
    Sonarr,
    Radarr,
    Plex,
    Jellyfin,
}
impl Service {
    pub const ALL: [Service; 4] = [
        Service::Sonarr,
        Service::Radarr,
        Service::Plex,
        Service::Jellyfin,
    ];
    pub fn name(&self) -> &'static str {
        match self {
            Service::Sonarr => "Sonarr",
            Service::Radarr => "Radarr",
            Service::Plex => "Plex",
            Service::Jellyfin => "Jellyfin",
        }
    }
    pub fn idx(&self) -> usize {
        *self as usize
    }
    pub fn from_idx(i: usize) -> Service {
        Service::ALL[i.min(3)]
    }
    /// Sonarr / Radarr (v3 API) as opposed to the Plex / Jellyfin media servers.
    pub fn is_arr(&self) -> bool {
        matches!(self, Service::Sonarr | Service::Radarr)
    }
    /// What the API key is called in each app.
    pub fn key_label(&self) -> &'static str {
        match self {
            Service::Plex => "Plex token",
            _ => "API key",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Status {
    Ok,
    Relink,
    Duplicate,
    Missing,
}
impl Status {
    pub fn label(&self) -> &'static str {
        match self {
            Status::Ok => "OK",
            Status::Relink => "Relink",
            Status::Duplicate => "Duplicate",
            Status::Missing => "Missing",
        }
    }
    pub const ALL: [Status; 4] = [
        Status::Ok,
        Status::Relink,
        Status::Duplicate,
        Status::Missing,
    ];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Action {
    NoChange,
    Relink,
    KeepQuarantine,
    KeepDelete,
    ManualReview,
}
impl Action {
    pub fn label(&self) -> &'static str {
        match self {
            Action::NoChange => "No change",
            Action::Relink => "Relink",
            Action::KeepQuarantine => "Keep & Quarantine",
            Action::KeepDelete => "Keep & Delete",
            Action::ManualReview => "Manual Review",
        }
    }
    pub fn is_change(&self) -> bool {
        matches!(
            self,
            Action::Relink | Action::KeepQuarantine | Action::KeepDelete
        )
    }
    pub const ALL: [Action; 5] = [
        Action::NoChange,
        Action::Relink,
        Action::KeepQuarantine,
        Action::KeepDelete,
        Action::ManualReview,
    ];
}

/// One line of the reconciliation table.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Row {
    pub title: String,
    pub detail: String,
    pub service: Service,
    pub current_path: String,
    pub found_path: Option<String>,
    pub status: Status,
    pub size: u64,
    pub quality: String,
    pub res: i32,
    pub action: Action,
    pub selected: bool,
    pub note: String,
    pub error: Option<String>,
    pub applied: bool,
    pub on_disk: bool,
    pub item_id: i64,
    pub file_id: Option<i64>,
    pub item_path: String,
    pub new_item_path: Option<String>,
    pub group: Option<String>,
    pub score: i32,
    pub hash: Option<String>,
    /// Quality-profile rank reported by Sonarr/Radarr (higher is better).
    #[serde(default)]
    pub quality_rank: i32,
    /// True for the copy selected to be kept in a duplicate group.
    #[serde(default)]
    pub keep: bool,
    /// True when the kept copy was chosen manually instead of by the ranking rules.
    #[serde(default)]
    pub keep_overridden: bool,
    /// Plex / Jellyfin library this row belongs to.
    #[serde(default)]
    pub library: String,
    #[serde(default)]
    pub library_id: String,
}

impl Row {
    pub fn new(service: Service, title: &str, detail: &str) -> Row {
        Row {
            title: title.to_string(),
            detail: detail.to_string(),
            service,
            current_path: String::new(),
            found_path: None,
            status: Status::Ok,
            size: 0,
            quality: String::new(),
            res: 0,
            action: Action::NoChange,
            selected: false,
            note: String::new(),
            error: None,
            applied: false,
            on_disk: false,
            item_id: 0,
            file_id: None,
            item_path: String::new(),
            new_item_path: None,
            group: None,
            score: 0,
            hash: None,
            quality_rank: 0,
            keep: false,
            keep_overridden: false,
            library: String::new(),
            library_id: String::new(),
        }
    }
    /// The file on disk this row's file action applies to.
    pub fn target_file(&self) -> &str {
        self.found_path.as_deref().unwrap_or(&self.current_path)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuditEntry {
    pub time: String,
    pub operation: String,
    pub service: String,
    pub title: String,
    pub from: String,
    pub to: String,
    pub result: String,
    pub dry_run: bool,
    /// keep / delete / override / relink / backup / api / plan / summary
    #[serde(default)]
    pub category: String,
    /// Size of the file or database this entry refers to.
    #[serde(default)]
    pub size_bytes: u64,
    /// Disk space reclaimed by this entry (duplicate deletion).
    #[serde(default)]
    pub reclaimed_bytes: u64,
    /// True when this entry records a manual "Keep This Copy" override.
    #[serde(default)]
    pub override_decision: bool,
}

impl AuditEntry {
    pub fn new(
        op: &str,
        service: &str,
        title: &str,
        from: &str,
        to: &str,
        result: &str,
        dry_run: bool,
    ) -> Self {
        AuditEntry {
            time: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            operation: op.into(),
            service: service.into(),
            title: title.into(),
            from: from.into(),
            to: to.into(),
            result: result.into(),
            dry_run,
            category: String::new(),
            size_bytes: 0,
            reclaimed_bytes: 0,
            override_decision: false,
        }
    }
    pub fn with_details(
        mut self,
        category: &str,
        size_bytes: u64,
        reclaimed_bytes: u64,
        override_decision: bool,
    ) -> Self {
        self.category = category.into();
        self.size_bytes = size_bytes;
        self.reclaimed_bytes = reclaimed_bytes;
        self.override_decision = override_decision;
        self
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum LoserAction {
    /// Consolidate: extra copies are moved to the Quarantine folder.
    Quarantine,
    /// Extra copies are deleted.
    Delete,
    /// Identical copies are deleted, other lower-ranked versions are quarantined.
    Both,
}
impl LoserAction {
    pub fn label(&self) -> &'static str {
        match self {
            LoserAction::Quarantine => "Consolidate",
            LoserAction::Delete => "Delete",
            LoserAction::Both => "Consolidate + Delete",
        }
    }
    pub fn describe(&self) -> &'static str {
        match self {
            LoserAction::Quarantine => "Keep the best copy, point every library at it and move the extra copies to the Quarantine folder. Nothing is deleted.",
            LoserAction::Delete => "Keep the best copy, point every library at it and delete the extra copies (Recycle Bin by default).",
            LoserAction::Both => "Keep the best copy. Delete exact copies (same size and fingerprint) and move other lower-quality versions to Quarantine.",
        }
    }
    /// The action for one lower-ranked copy.
    pub fn action_for(&self, identical: bool) -> Action {
        match self {
            LoserAction::Quarantine => Action::KeepQuarantine,
            LoserAction::Delete => Action::KeepDelete,
            LoserAction::Both => {
                if identical {
                    Action::KeepDelete
                } else {
                    Action::KeepQuarantine
                }
            }
        }
    }
}

/// Switch the clean-up choice for lower-ranked duplicate copies without touching the
/// kept copy or manual overrides.
pub fn apply_loser_mode(rows: &mut [Row], mode: LoserAction) {
    use std::collections::HashMap;
    let mut kept: HashMap<String, (Option<String>, u64)> = HashMap::new();
    for r in rows.iter() {
        if let (Some(g), true) = (&r.group, r.keep) {
            kept.insert(g.clone(), (r.hash.clone(), r.size));
        }
    }
    for r in rows.iter_mut() {
        let Some(g) = &r.group else { continue };
        if r.keep || r.applied || !r.on_disk || r.error.is_some() {
            continue;
        }
        if !matches!(r.action, Action::KeepQuarantine | Action::KeepDelete) {
            continue;
        }
        let identical = kept
            .get(g)
            .map(|(h, size)| h.is_some() && *h == r.hash && *size == r.size)
            .unwrap_or(false);
        r.action = mode.action_for(identical);
    }
}

/// How deleted duplicate files are removed from disk.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum DeleteMode {
    RecycleBin,
    Permanent,
}
impl Default for DeleteMode {
    fn default() -> Self {
        DeleteMode::RecycleBin
    }
}
impl DeleteMode {
    pub fn label(&self) -> &'static str {
        match self {
            DeleteMode::RecycleBin => "Recycle Bin",
            DeleteMode::Permanent => "Permanent delete",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub prefer_existing: bool,
    pub prefer_quality: bool,
    pub prefer_valid_size: bool,
    pub min_size_mb: u64,
    pub prefer_root: bool,
    pub preferred_root: String,
    pub loser_action: LoserAction,
}
impl Default for Rules {
    fn default() -> Self {
        Rules {
            prefer_existing: true,
            prefer_quality: true,
            prefer_valid_size: true,
            min_size_mb: 100,
            prefer_root: true,
            preferred_root: String::new(),
            loser_action: LoserAction::Quarantine,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub sonarr_url: String,
    pub sonarr_key: String,
    pub sonarr_db: String,
    pub radarr_url: String,
    pub radarr_key: String,
    pub radarr_db: String,
    pub plex_url: String,
    pub plex_token: String,
    pub plex_db: String,
    pub jellyfin_url: String,
    pub jellyfin_key: String,
    pub jellyfin_db: String,
    /// Older versions: drives / folders to scan. Moved into `media_folders` on load.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub drives: Vec<String>,
    /// TV and Movies folders to scan (TV -> Sonarr, Movies -> Radarr, Plex/Jellyfin both).
    pub media_folders: Vec<MediaFolder>,
    /// Auto-found folders the user removed; they are not added back by the search.
    pub ignored_folders: Vec<String>,
    /// Search every drive for TV / Movies folders when SortCraft starts.
    pub auto_find_folders: bool,
    pub quarantine_dir: String,
    pub backup_dir: String,
    pub backup_fresh_minutes: i64,
    pub use_sonarr: bool,
    pub use_radarr: bool,
    pub use_plex: bool,
    pub use_jellyfin: bool,
    /// Deleted duplicates go to the Windows Recycle Bin by default.
    pub delete_mode: DeleteMode,
    /// Only move or delete files that sit inside the selected scan folders.
    pub only_inside_folders: bool,
    /// UI scale factor (0.75 - 1.50).
    pub ui_scale: f32,
    pub rules: Rules,
    /// Keep SortCraft's data on the fixed drive with the most free space.
    pub storage_auto: bool,
    /// Folder holding Backups, Quarantine, Logs and Exports (never a drive root).
    pub data_dir: String,
}

impl Default for Config {
    fn default() -> Self {
        let base = crate::storage::auto_data_root();
        Config {
            storage_auto: true,
            data_dir: base.to_string_lossy().into(),
            sonarr_url: "http://localhost:8989".into(),
            sonarr_key: String::new(),
            sonarr_db: r"C:\ProgramData\Sonarr\sonarr.db".into(),
            radarr_url: "http://localhost:7878".into(),
            radarr_key: String::new(),
            radarr_db: r"C:\ProgramData\Radarr\radarr.db".into(),
            plex_url: "http://localhost:32400".into(),
            plex_token: String::new(),
            plex_db: std::env::var("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|_| PathBuf::from(r"C:\Users\Default\AppData\Local"))
                .join(r"Plex Media Server\Plug-in Support\Databases\com.plexapp.plugins.library.db")
                .to_string_lossy()
                .into(),
            jellyfin_url: "http://localhost:8096".into(),
            jellyfin_key: String::new(),
            jellyfin_db: r"C:\ProgramData\Jellyfin\Server\data\library.db".into(),
            drives: vec![],
            media_folders: vec![],
            ignored_folders: vec![],
            auto_find_folders: true,
            quarantine_dir: base.join("Quarantine").to_string_lossy().into(),
            backup_dir: base.join("Backups").to_string_lossy().into(),
            backup_fresh_minutes: 120,
            use_sonarr: true,
            use_radarr: true,
            use_plex: false,
            use_jellyfin: false,
            delete_mode: DeleteMode::RecycleBin,
            only_inside_folders: true,
            ui_scale: 1.0,
            rules: Rules::default(),
        }
    }
}

pub fn app_dir() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            std::env::var("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|_| PathBuf::from("."))
        });
    base.join("SortCraft")
}

impl Config {
    pub fn path() -> PathBuf {
        app_dir().join("config.json")
    }
    pub fn load() -> Config {
        let raw = std::fs::read_to_string(Self::path()).ok();
        let mut cfg: Config = raw
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        if let Some(raw) = raw {
            if !raw.contains("\"storage_auto\"") {
                // Settings from an older version: folders that were left at the old
                // defaults on C: (or set to a bare drive root) move to the roomiest drive.
                let old = app_dir();
                let is_old = |p: &str| {
                    crate::storage::is_drive_root(p) || std::path::Path::new(p).starts_with(&old)
                };
                cfg.storage_auto = is_old(&cfg.backup_dir) && is_old(&cfg.quarantine_dir);
                if !cfg.storage_auto {
                    cfg.data_dir = std::path::Path::new(&cfg.backup_dir)
                        .parent()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_default();
                }
            }
        }
        cfg.fix_storage(false);
        cfg.migrate_drives();
        cfg
    }

    /// Settings from 1.5 and older listed whole drives / folders. Folders whose name says
    /// TV or Movies are kept with that role; whole drives are dropped (the startup search
    /// finds the TV and Movies folders on them).
    pub fn migrate_drives(&mut self) {
        for d in std::mem::take(&mut self.drives) {
            if is_whole_drive(&d) {
                continue;
            }
            let name = std::path::Path::new(&d)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let kind = MediaKind::from_folder_name(&name).unwrap_or_else(|| MediaKind::guess_loose(&d));
            let _ = add_media_folder(&mut self.media_folders, &d, kind, false);
        }
    }

    /// Enabled media folders of one kind (None = all).
    pub fn folders_of(&self, kind: Option<MediaKind>) -> Vec<String> {
        self.media_folders
            .iter()
            .filter(|f| f.enabled && kind.map(|k| k == f.kind).unwrap_or(true))
            .map(|f| f.path.clone())
            .collect()
    }

    /// Makes sure no data folder is a drive root, and (in auto mode) that the data
    /// folder sits on an existing drive. `repick` forces choosing the drive with the
    /// most free space again.
    pub fn fix_storage(&mut self, repick: bool) {
        use crate::storage::{auto_data_root, drive_exists, is_drive_root};
        if self.storage_auto
            && (repick || is_drive_root(&self.data_dir) || !drive_exists(&self.data_dir))
        {
            self.set_data_dir(auto_data_root());
        }
        if is_drive_root(&self.data_dir) {
            self.data_dir = std::path::Path::new(&self.data_dir)
                .join("SortCraft")
                .to_string_lossy()
                .into();
        }
        if self.storage_auto {
            let d = PathBuf::from(&self.data_dir);
            self.backup_dir = d.join("Backups").to_string_lossy().into();
            self.quarantine_dir = d.join("Quarantine").to_string_lossy().into();
        }
        let d = PathBuf::from(&self.data_dir);
        if is_drive_root(&self.backup_dir) {
            self.backup_dir = d.join("Backups").to_string_lossy().into();
        }
        if is_drive_root(&self.quarantine_dir) {
            self.quarantine_dir = d.join("Quarantine").to_string_lossy().into();
        }
    }

    /// Point every SortCraft data folder at `root`.
    pub fn set_data_dir(&mut self, root: PathBuf) {
        self.data_dir = root.to_string_lossy().into();
        self.backup_dir = root.join("Backups").to_string_lossy().into();
        self.quarantine_dir = root.join("Quarantine").to_string_lossy().into();
    }

    pub fn logs_dir(&self) -> PathBuf {
        PathBuf::from(&self.data_dir).join("Logs")
    }
    pub fn exports_dir(&self) -> PathBuf {
        PathBuf::from(&self.data_dir).join("Exports")
    }
    pub fn save(&self) -> Result<PathBuf, String> {
        let p = Self::path();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let s = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&p, s).map_err(|e| e.to_string())?;
        Ok(p)
    }
    pub fn url(&self, s: Service) -> &str {
        match s {
            Service::Sonarr => &self.sonarr_url,
            Service::Radarr => &self.radarr_url,
            Service::Plex => &self.plex_url,
            Service::Jellyfin => &self.jellyfin_url,
        }
    }
    pub fn key(&self, s: Service) -> &str {
        match s {
            Service::Sonarr => &self.sonarr_key,
            Service::Radarr => &self.radarr_key,
            Service::Plex => &self.plex_token,
            Service::Jellyfin => &self.jellyfin_key,
        }
    }
    pub fn db(&self, s: Service) -> &str {
        match s {
            Service::Sonarr => &self.sonarr_db,
            Service::Radarr => &self.radarr_db,
            Service::Plex => &self.plex_db,
            Service::Jellyfin => &self.jellyfin_db,
        }
    }
    pub fn uses(&self, s: Service) -> bool {
        match s {
            Service::Sonarr => self.use_sonarr,
            Service::Radarr => self.use_radarr,
            Service::Plex => self.use_plex,
            Service::Jellyfin => self.use_jellyfin,
        }
    }
    pub fn use_mut(&mut self, s: Service) -> &mut bool {
        match s {
            Service::Sonarr => &mut self.use_sonarr,
            Service::Radarr => &mut self.use_radarr,
            Service::Plex => &mut self.use_plex,
            Service::Jellyfin => &mut self.use_jellyfin,
        }
    }
    pub fn fields_mut(&mut self, s: Service) -> (&mut String, &mut String, &mut String) {
        match s {
            Service::Sonarr => (&mut self.sonarr_url, &mut self.sonarr_key, &mut self.sonarr_db),
            Service::Radarr => (&mut self.radarr_url, &mut self.radarr_key, &mut self.radarr_db),
            Service::Plex => (&mut self.plex_url, &mut self.plex_token, &mut self.plex_db),
            Service::Jellyfin => (&mut self.jellyfin_url, &mut self.jellyfin_key, &mut self.jellyfin_db),
        }
    }
    pub fn configured(&self, s: Service) -> bool {
        !self.url(s).trim().is_empty() && !self.key(s).trim().is_empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Info,
    Api,
    Scan,
    Ok,
    Warn,
    Error,
}
impl Level {
    pub fn tag(&self) -> &'static str {
        match self {
            Level::Info => "INFO",
            Level::Api => "API ",
            Level::Scan => "SCAN",
            Level::Ok => " OK ",
            Level::Warn => "WARN",
            Level::Error => "ERR ",
        }
    }
}

#[derive(Clone, Debug)]
pub struct BackupRecord {
    pub service: Service,
    pub time: chrono::DateTime<chrono::Local>,
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub verified: bool,
    pub method: String,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct DriveInfo {
    /// TV or Movies folder this entry is.
    pub kind: Option<MediaKind>,
    pub path: String,
    pub online: bool,
    pub files: usize,
    pub bytes: u64,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct LibCounts {
    pub series: usize,
    pub episode_files: usize,
    pub movies: usize,
    pub movie_files: usize,
    pub sonarr_roots: Vec<String>,
    pub radarr_roots: Vec<String>,
    /// Media items (movies + episodes) seen in Plex / Jellyfin.
    pub plex_items: usize,
    pub jellyfin_items: usize,
    /// "Library name — folder" for each Plex / Jellyfin library folder.
    pub plex_libs: Vec<String>,
    pub jellyfin_libs: Vec<String>,
}

pub struct ScanOutput {
    pub rows: Vec<Row>,
    pub drives: Vec<DriveInfo>,
    pub counts: LibCounts,
    pub banners: Vec<(Level, String)>,
}

pub enum Msg {
    Log(Level, String),
    Progress(f32, String),
    ScanDone(Result<ScanOutput, String>),
    BackupDone(Vec<BackupRecord>),
    /// Automatic backup made when Dry-Run was switched off. The number is the arming
    /// generation it belongs to; a stale generation must never arm live mode.
    AutoBackupDone(u64, Vec<BackupRecord>),
    /// Startup / manual search for TV and Movies folders: (found folders, drives searched).
    FoldersFound(Vec<(String, MediaKind)>, Vec<String>),
    ApplyRow(usize, Result<String, String>),
    DeleteDone {
        deleted: usize,
        quarantined: usize,
        kept: usize,
        errors: usize,
        reclaimed: u64,
    },
    Audit(AuditEntry),
    ApplyDone,
    Conn(Service, Result<String, String>),
    Banner(Level, String),
}

/// Sender that also wakes the UI.
#[derive(Clone)]
pub struct Tx {
    pub tx: std::sync::mpsc::Sender<Msg>,
    pub ctx: eframe::egui::Context,
}
impl Tx {
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        self.ctx.request_repaint();
    }
    pub fn log(&self, l: Level, s: impl Into<String>) {
        self.send(Msg::Log(l, s.into()));
    }
}

pub fn human_size(b: u64) -> String {
    let b = b as f64;
    if b >= 1e12 {
        format!("{:.2} TB", b / 1e12)
    } else if b >= 1e9 {
        format!("{:.2} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.1} MB", b / 1e6)
    } else if b > 0.0 {
        format!("{:.0} KB", b / 1e3)
    } else {
        "—".into()
    }
}

/// Lower-cased, forward-slash path for comparisons.
pub fn pkey(p: &str) -> String {
    p.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// Tidy a drive or folder path typed or picked by the user: `e:` -> `E:\`,
/// `E:\Media\` -> `E:\Media`.
pub fn normalize_folder(p: &str) -> String {
    let t = p.trim().trim_matches('"').replace('/', "\\");
    let t = t.trim_end_matches('\\');
    let mut c = t.chars();
    match (c.next(), c.next()) {
        (Some(l), Some(':')) if l.is_ascii_alphabetic() => {
            let rest = &t[2..];
            if rest.is_empty() {
                format!("{}:\\", l.to_ascii_uppercase())
            } else {
                format!("{}:{}", l.to_ascii_uppercase(), rest)
            }
        }
        _ => t.to_string(),
    }
}

/// True for a whole drive such as "D:\\".
pub fn is_whole_drive(p: &str) -> bool {
    let n = normalize_folder(p);
    n.len() == 3 && n.ends_with(":\\")
}

/// What a media folder holds. TV feeds Sonarr, Movies feeds Radarr; Plex and Jellyfin
/// look at both.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Hash)]
pub enum MediaKind {
    Tv,
    Movies,
}
impl MediaKind {
    pub fn label(&self) -> &'static str {
        match self {
            MediaKind::Tv => "TV = Sonarr",
            MediaKind::Movies => "Movies = Radarr",
        }
    }
    pub fn short(&self) -> &'static str {
        match self {
            MediaKind::Tv => "TV",
            MediaKind::Movies => "Movies",
        }
    }
    /// Exact folder names the startup search looks for.
    pub fn from_folder_name(name: &str) -> Option<MediaKind> {
        match name.trim().to_lowercase().as_str() {
            "tv" | "tv shows" | "tvshows" | "tv series" => Some(MediaKind::Tv),
            "movies" => Some(MediaKind::Movies),
            _ => None,
        }
    }
    /// Best guess for a folder picked by hand ("Backup TV" -> TV, "Old Movies" -> Movies).
    pub fn guess_loose(path: &str) -> MediaKind {
        let l = path.to_lowercase();
        let name = l.rsplit(['\\', '/']).next().unwrap_or(&l).to_string();
        let tvish = |s: &str| s.contains("tv") || s.contains("show") || s.contains("series") || s.contains("anime");
        if name.contains("movie") || name.contains("film") {
            MediaKind::Movies
        } else if tvish(&name) {
            MediaKind::Tv
        } else if l.contains("movie") || l.contains("film") {
            MediaKind::Movies
        } else {
            MediaKind::Tv
        }
    }
}

/// One TV or Movies folder SortCraft scans.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MediaFolder {
    pub path: String,
    pub kind: MediaKind,
    /// Found by the startup search (false = added by hand).
    #[serde(default)]
    pub auto: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
}
fn default_true() -> bool {
    true
}

/// Add a TV / Movies folder. Whole drives are refused (pick the TV or Movies folder on
/// the drive instead), as are duplicates and folders inside another listed folder.
pub fn add_media_folder(list: &mut Vec<MediaFolder>, p: &str, kind: MediaKind, auto: bool) -> Result<String, String> {
    let n = normalize_folder(p);
    if n.is_empty() {
        return Err("choose a folder first".into());
    }
    if is_whole_drive(&n) {
        return Err(format!("{n} is a whole drive — choose its TV or Movies folder instead"));
    }
    if let Some(e) = list.iter().find(|e| path_under(&n, &e.path)) {
        return Err(if pkey(&e.path) == pkey(&n) {
            format!("{n} is already in the list")
        } else {
            format!("{n} is inside {} which is already listed", e.path)
        });
    }
    if let Some(e) = list.iter().find(|e| path_under(&e.path, &n)) {
        return Err(format!("{} is already listed inside {n} — remove it first to use the parent folder", e.path));
    }
    list.push(MediaFolder { path: n.clone(), kind, auto, enabled: true });
    Ok(format!("Added {n} ({})", kind.label()))
}

/// Is `path` inside any of the scan folders?
pub fn in_folders(path: &str, folders: &[String]) -> bool {
    folders.iter().any(|f| path_under(path, f))
}

pub fn path_under(p: &str, root: &str) -> bool {
    let r = pkey(root);
    !r.is_empty() && (pkey(p) == r || pkey(p).starts_with(&(r + "/")))
}

/// Score shown in notes and the tooltip. Winner selection uses `rank_key`, which
/// follows the retention priority: verified copy on disk, resolution, quality-profile
/// rank, preferred root folder, then the larger valid file size.
fn rank_score(r: &Row, rules: &Rules) -> i32 {
    let mut s = 0;
    if rules.prefer_existing && r.on_disk && r.error.is_none() {
        s += 1_000_000;
    }
    if rules.prefer_quality {
        s += r.res * 1000 + r.quality_rank * 10;
    }
    if rules.prefer_valid_size && r.size >= rules.min_size_mb * 1_000_000 {
        s += 100;
    }
    if rules.prefer_root
        && !rules.preferred_root.trim().is_empty()
        && path_under(r.target_file(), &rules.preferred_root)
    {
        s += 50;
    }
    s + (r.size / 100_000_000).min(10_000) as i32
}

fn rank_key(r: &Row, rules: &Rules) -> (i32, i32, i32, u64, i32) {
    let res = if rules.prefer_quality { r.res } else { 0 };
    let qrank = if rules.prefer_quality {
        r.quality_rank
    } else {
        0
    };
    let root = if rules.prefer_root
        && !rules.preferred_root.trim().is_empty()
        && path_under(r.target_file(), &rules.preferred_root)
    {
        1
    } else {
        0
    };
    let size = if rules.prefer_valid_size && r.size >= rules.min_size_mb * 1_000_000 {
        r.size
    } else {
        0
    };
    let current = (pkey(r.target_file()) == pkey(&r.current_path)) as i32;
    (res, qrank, root, size, current)
}

/// Rank duplicate candidates in each group with the configured rules and set proposed actions.
/// Missing or offline paths are never selected to be kept.
pub fn consolidate(rows: &mut [Row], rules: &Rules) {
    use std::collections::BTreeMap;
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, r) in rows.iter().enumerate() {
        if let Some(g) = &r.group {
            groups.entry(g.clone()).or_default().push(i);
        }
    }
    for (_, idx) in groups {
        for &i in &idx {
            rows[i].score = rank_score(&rows[i], rules);
        }
        // A verified, existing file is mandatory; a missing/offline candidate can
        // never win, even when every copy in the group is offline.
        let eligible: Vec<usize> = idx
            .iter()
            .copied()
            .filter(|&i| rows[i].on_disk && rows[i].error.is_none() && !rows[i].applied)
            .collect();
        if eligible.is_empty() {
            for &i in &idx {
                let r = &mut rows[i];
                if r.applied {
                    continue;
                }
                r.keep = false;
                r.keep_overridden = false;
                r.selected = false;
                if r.error.is_some() {
                    r.action = Action::ManualReview;
                } else {
                    r.action = Action::NoChange;
                    r.note = "Path no longer exists — nothing to keep or remove".into();
                }
            }
            continue;
        }
        let win = *eligible
            .iter()
            .max_by_key(|&&i| (rank_key(&rows[i], rules), rank_score(&rows[i], rules)))
            .unwrap();
        let win_score = rows[win].score;
        let win_hash = rows[win].hash.clone();
        let win_size = rows[win].size;
        for &i in &idx {
            let r = &mut rows[i];
            r.keep_overridden = false;
            if r.applied {
                r.keep = i == win;
                r.selected = false;
                continue;
            }
            if r.error.is_some() || !r.on_disk {
                r.keep = false;
                r.selected = false;
                if r.error.is_some() {
                    r.action = Action::ManualReview;
                } else {
                    r.action = Action::NoChange;
                    r.note = "Path no longer exists — nothing to remove".into();
                }
                continue;
            }
            if i == win {
                r.keep = true;
                if pkey(r.target_file()) == pkey(&r.current_path) {
                    r.action = Action::NoChange;
                    r.note = format!("Best copy kept (score {}) — already linked", r.score);
                } else {
                    r.action = Action::Relink;
                    r.note = format!("Best copy kept (score {}) — relink library to it", r.score);
                }
            } else {
                r.keep = false;
                let same = r.hash.is_some() && r.hash == win_hash && r.size == win_size;
                r.action = rules.loser_action.action_for(same);
                r.note = format!(
                    "Lower rank (score {} vs {}){}",
                    r.score,
                    win_score,
                    if same { " — identical copy" } else { "" }
                );
            }
            r.selected = r.action.is_change();
        }
    }
}

/// Manually choose which copy to keep in a duplicate group.
/// Returns true when the selection changed.
pub fn override_keep(rows: &mut [Row], chosen: usize, rules: &Rules) -> bool {
    let Some(group) = rows.get(chosen).and_then(|r| r.group.clone()) else {
        return false;
    };
    if rows[chosen].applied
        || rows[chosen].error.is_some()
        || !rows[chosen].on_disk
        || rows[chosen].keep
    {
        return false;
    }
    let idx: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.group.as_deref() == Some(group.as_str()) && !r.applied)
        .map(|(i, _)| i)
        .collect();
    for &i in &idx {
        rows[i].keep = i == chosen;
        rows[i].keep_overridden = i == chosen;
    }
    for &i in &idx {
        let r = &mut rows[i];
        if i == chosen {
            r.note = format!(
                "Manual override — keeping this copy ({}, {}p)",
                if r.quality.is_empty() {
                    "unknown quality"
                } else {
                    &r.quality
                },
                r.res
            );
            if pkey(r.target_file()) == pkey(&r.current_path) {
                r.action = Action::NoChange;
                r.selected = false;
            } else {
                r.action = Action::Relink;
                r.selected = true;
            }
        } else if r.error.is_some() || !r.on_disk {
            r.keep = false;
            r.selected = false;
        } else {
            r.keep = false;
            r.action = rules.loser_action.action_for(false);
            r.selected = true;
            r.note = "Not kept after manual override — queued for duplicate cleanup".into();
        }
    }
    // "Both" deletes copies identical to the newly kept one.
    if rules.loser_action == LoserAction::Both {
        apply_loser_mode(rows, LoserAction::Both);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(found: &str, size: u64, res: i32) -> Row {
        let mut r = Row::new(Service::Radarr, "Glass Meridian", "(2019)");
        r.current_path =
            r"G:\Movies\Glass Meridian (2019)\Glass.Meridian.2019.1080p.BluRay.mkv".into();
        r.found_path = Some(found.into());
        r.status = Status::Duplicate;
        r.on_disk = true;
        r.size = size;
        r.res = res;
        r.quality = format!("Bluray-{res}p");
        r.quality_rank = if res >= 2160 {
            6
        } else if res >= 1080 {
            5
        } else {
            4
        };
        r.group = Some("M-1".into());
        r
    }

    #[test]
    fn duplicate_ranking_keeps_best_and_quarantines_losers() {
        let mut rows = vec![
            candidate(
                r"E:\Movies\Glass Meridian (2019)\Glass.Meridian.2019.1080p.BluRay.mkv",
                9_000_000_000,
                1080,
            ),
            candidate(
                r"F:\Backup\Glass.Meridian.2019.720p.mkv",
                2_000_000_000,
                720,
            ),
        ];
        let rules = Rules {
            preferred_root: r"E:\Movies".into(),
            ..Rules::default()
        };
        consolidate(&mut rows, &rules);
        assert!(rows[0].score > rows[1].score);
        assert_eq!(rows[0].action, Action::Relink);
        assert_eq!(rows[1].action, Action::KeepQuarantine);
        assert!(rows[0].selected && rows[1].selected);
        assert!(rows[0].keep && !rows[0].keep_overridden);
        assert!(!rows[1].keep);

        let delete_rules = Rules {
            loser_action: LoserAction::Delete,
            preferred_root: r"E:\Movies".into(),
            ..Rules::default()
        };
        consolidate(&mut rows, &delete_rules);
        assert_eq!(rows[0].action, Action::Relink);
        assert_eq!(rows[1].action, Action::KeepDelete);
    }

    #[test]
    fn preferred_root_breaks_ties_between_equal_candidates() {
        let mut rows = vec![
            candidate(
                r"F:\Old Movies\Glass.Meridian.2019.1080p.BluRay.mkv",
                9_000_000_000,
                1080,
            ),
            candidate(
                r"E:\Movies\Glass Meridian (2019)\Glass.Meridian.2019.1080p.BluRay.mkv",
                9_000_000_000,
                1080,
            ),
        ];
        let rules = Rules {
            preferred_root: r"E:\Movies".into(),
            ..Rules::default()
        };
        consolidate(&mut rows, &rules);
        assert_eq!(rows[1].action, Action::Relink);
        assert_eq!(rows[0].action, Action::KeepQuarantine);
    }

    #[test]
    fn larger_size_breaks_ties_only_when_resolution_and_quality_match() {
        let mut rows = vec![
            candidate(
                r"E:\Movies\Glass Meridian (2019)\small-1080p.mkv",
                8_000_000_000,
                1080,
            ),
            candidate(
                r"F:\Movies\Glass Meridian (2019)\large-1080p.mkv",
                12_000_000_000,
                1080,
            ),
            candidate(
                r"F:\Movies\Glass Meridian (2019)\huge-720p.mkv",
                40_000_000_000,
                720,
            ),
        ];
        consolidate(&mut rows, &Rules::default());
        assert!(
            rows[1].keep,
            "larger 1080p file wins over smaller 1080p and larger 720p"
        );
        assert!(!rows[0].keep);
        assert!(!rows[2].keep);
    }

    #[test]
    fn missing_candidate_is_never_kept() {
        let mut rows = vec![
            candidate(
                r"E:\Movies\Glass Meridian (2019)\Glass.Meridian.2019.2160p.Remux.mkv",
                50_000_000_000,
                2160,
            ),
            candidate(
                r"F:\Movies\Glass Meridian (2019)\Glass.Meridian.2019.720p.mkv",
                2_000_000_000,
                720,
            ),
        ];
        rows[0].on_disk = false;
        consolidate(&mut rows, &Rules::default());
        assert!(!rows[0].keep);
        assert_eq!(rows[0].action, Action::NoChange);
        assert!(rows[1].keep);
    }

    #[test]
    fn manual_override_switches_kept_copy_and_queues_previous_winner() {
        let mut rows = vec![
            candidate(
                r"E:\Movies\Glass Meridian (2019)\Glass.Meridian.2019.1080p.BluRay.mkv",
                9_000_000_000,
                1080,
            ),
            candidate(
                r"F:\Backup\Glass.Meridian.2019.720p.mkv",
                2_000_000_000,
                720,
            ),
        ];
        let rules = Rules::default();
        consolidate(&mut rows, &rules);
        assert!(rows[0].keep);
        assert!(override_keep(&mut rows, 1, &rules));
        assert!(rows[1].keep && rows[1].keep_overridden);
        assert!(!rows[0].keep);
        assert!(rows[0].selected);
        assert_eq!(rows[1].action, Action::Relink);
        assert!(!override_keep(&mut rows, 1, &rules), "already kept");
    }
}

#[cfg(test)]
mod dup_mode_tests {
    use super::*;
    fn copy(path: &str, size: u64, res: i32, hash: &str) -> Row {
        let mut r = Row::new(Service::Radarr, "Paper Lanterns", "(2021)");
        r.current_path = path.into();
        r.found_path = Some(path.into());
        r.status = Status::Duplicate;
        r.on_disk = true;
        r.size = size;
        r.res = res;
        r.hash = Some(hash.into());
        r.group = Some("M-9".into());
        r
    }
    #[test]
    fn consolidate_delete_and_both_choose_the_right_action() {
        let mut rows = vec![
            copy(r"E:\Movies\a.2160p.mkv", 48_000_000_000, 2160, "aa"),
            copy(r"F:\Movies\a.2160p.mkv", 48_000_000_000, 2160, "aa"),
            copy(r"D:\Downloads\a.1080p.mkv", 4_000_000_000, 1080, "bb"),
        ];
        consolidate(&mut rows, &Rules::default());
        let losers: Vec<Action> = rows.iter().filter(|r| !r.keep).map(|r| r.action).collect();
        assert!(losers.iter().all(|a| *a == Action::KeepQuarantine));
        apply_loser_mode(&mut rows, LoserAction::Delete);
        assert!(rows.iter().filter(|r| !r.keep).all(|r| r.action == Action::KeepDelete));
        apply_loser_mode(&mut rows, LoserAction::Both);
        let ident = rows.iter().find(|r| !r.keep && r.res == 2160).unwrap();
        let lower = rows.iter().find(|r| r.res == 1080).unwrap();
        assert_eq!(ident.action, Action::KeepDelete);
        assert_eq!(lower.action, Action::KeepQuarantine);
        assert_eq!(rows.iter().filter(|r| r.keep).count(), 1);
    }
}

#[cfg(test)]
mod folder_tests {
    use super::*;
    #[test]
    fn folder_paths_are_normalised() {
        assert_eq!(normalize_folder("e:"), "E:\\");
        assert_eq!(normalize_folder("e:/Media/"), "E:\\Media");
        assert!(is_whole_drive("d:"));
        assert!(!is_whole_drive("D:/TV"));
        let l = vec!["E:\\Media".to_string()];
        assert!(in_folders("E:/Media/TV/ep.mkv", &l));
        assert!(!in_folders("E:/Downloads/ep.mkv", &l));
    }
}

#[cfg(test)]
mod media_folder_tests {
    use super::*;
    #[test]
    fn media_folders_have_roles_and_refuse_whole_drives() {
        assert_eq!(MediaKind::from_folder_name("TV"), Some(MediaKind::Tv));
        assert_eq!(MediaKind::from_folder_name("movies"), Some(MediaKind::Movies));
        assert_eq!(MediaKind::from_folder_name("Downloads"), None);
        assert_eq!(MediaKind::guess_loose("F:/Old Movies"), MediaKind::Movies);
        assert_eq!(MediaKind::guess_loose("F:/Backup TV"), MediaKind::Tv);
        let mut l = vec![];
        assert!(add_media_folder(&mut l, "E:", MediaKind::Tv, false).is_err());
        assert!(add_media_folder(&mut l, "E:/Media/TV", MediaKind::Tv, true).is_ok());
        assert!(add_media_folder(&mut l, "e:/media/tv", MediaKind::Tv, true).is_err());
        assert!(add_media_folder(&mut l, "E:/Media/TV/Show", MediaKind::Tv, false).is_err());
        assert!(add_media_folder(&mut l, "E:/Media/Movies", MediaKind::Movies, true).is_ok());
        let mut c = Config::default();
        c.media_folders = l;
        c.media_folders[1].enabled = false;
        assert_eq!(c.folders_of(Some(MediaKind::Tv)).len(), 1);
        assert_eq!(c.folders_of(Some(MediaKind::Movies)).len(), 0);
        assert_eq!(c.folders_of(None).len(), 1);
    }
    #[test]
    fn old_drive_lists_are_migrated() {
        let mut c = Config::default();
        c.drives = vec!["D:/".into(), "E:/Media/TV".into(), "F:/Old Movies".into()];
        c.migrate_drives();
        assert!(c.drives.is_empty());
        assert_eq!(c.media_folders.len(), 2);
        assert_eq!(c.media_folders[0].kind, MediaKind::Tv);
        assert_eq!(c.media_folders[1].kind, MediaKind::Movies);
    }
}
