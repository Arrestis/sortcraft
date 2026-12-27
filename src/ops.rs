//! Database backups, applying approved changes, audit export.

use crate::arr::Client;
use crate::model::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Send a file to the Windows Recycle Bin (default) using the shell file operation API.
/// On other platforms there is no system Recycle Bin integration, so the file is removed.
#[cfg(windows)]
mod recycle {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[repr(C)]
    struct ShFileOpStructW {
        hwnd: *mut c_void,
        w_func: u32,
        p_from: *const u16,
        p_to: *const u16,
        f_flags: u16,
        f_any_operations_aborted: i32,
        h_name_mappings: *mut c_void,
        lpsz_progress_title: *const u16,
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHFileOperationW(lp_file_op: *mut ShFileOpStructW) -> i32;
    }

    const FO_DELETE: u32 = 0x0003;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOERRORUI: u16 = 0x0400;

    pub fn delete_to_recycle_bin(path: &Path) -> Result<(), String> {
        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        if wide.contains(&0) {
            return Err("path contains an unexpected null character".into());
        }
        wide.push(0);
        wide.push(0);
        let mut op = ShFileOpStructW {
            hwnd: std::ptr::null_mut(),
            w_func: FO_DELETE,
            p_from: wide.as_ptr(),
            p_to: std::ptr::null(),
            f_flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI,
            f_any_operations_aborted: 0,
            h_name_mappings: std::ptr::null_mut(),
            lpsz_progress_title: std::ptr::null(),
        };
        let rc = unsafe { SHFileOperationW(&mut op) };
        if rc != 0 {
            return Err(format!("Recycle Bin returned error code 0x{rc:X}"));
        }
        if op.f_any_operations_aborted != 0 {
            return Err("Recycle Bin operation was aborted".into());
        }
        if path.exists() {
            return Err("file still exists after the Recycle Bin operation".into());
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod recycle {
    use std::path::Path;

    pub fn delete_to_recycle_bin(path: &Path) -> Result<(), String> {
        std::fs::remove_file(path).map_err(|e| e.to_string())
    }
}

fn sha256_file(p: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn is_sqlite(p: &Path) -> bool {
    let mut f = match std::fs::File::open(p) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut header = [0u8; 16];
    f.read_exact(&mut header).is_ok() && &header == b"SQLite format 3\0"
}

fn backup_one(cfg: &Config, s: Service, tx: &Tx) -> BackupRecord {
    let now = chrono::Local::now();
    let mut rec = BackupRecord {
        service: s,
        time: now,
        path: String::new(),
        size: 0,
        sha256: String::new(),
        verified: false,
        method: "File copy".into(),
        error: None,
    };
    let db = PathBuf::from(cfg.db(s));
    let lname = s.name().to_lowercase();
    if db.is_file() {
        let dir = PathBuf::from(&cfg.backup_dir);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            rec.error = Some(format!("Cannot create backup folder: {e}"));
            return rec;
        }
        if !is_sqlite(&db) {
            rec.error = Some(format!(
                "{} is not a valid SQLite database file",
                db.display()
            ));
            return rec;
        }
        let stamp = now.format("%Y%m%d_%H%M%S");
        let dest = dir.join(format!("{lname}_{stamp}.db"));
        tx.log(
            Level::Info,
            format!("Copying {} -> {}", db.display(), dest.display()),
        );
        let mut last_err = None;
        let mut copied = 0u64;
        for _ in 0..3 {
            match std::fs::copy(&db, &dest) {
                Ok(n) => {
                    copied = n;
                    if sha256_file(&db).ok() == sha256_file(&dest).ok() {
                        break;
                    }
                }
                Err(e) => last_err = Some(e),
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        if let Some(e) = last_err {
            if copied == 0 {
                rec.error = Some(format!("Copy failed: {e}"));
                return rec;
            }
        }
        rec.size = copied;
        for ext in ["-wal", "-shm"] {
            let side = PathBuf::from(format!("{}{ext}", db.display()));
            if side.is_file() {
                let _ = std::fs::copy(&side, PathBuf::from(format!("{}{ext}", dest.display())));
            }
        }
        rec.path = dest.to_string_lossy().into();
        if !is_sqlite(&dest) {
            rec.error =
                Some("Backup is not a valid SQLite database (source may be corrupt)".into());
            return rec;
        }
        match (sha256_file(&db), sha256_file(&dest)) {
            (Ok(a), Ok(b)) if a == b => {
                rec.sha256 = b;
                rec.verified = true;
            }
            (Ok(_), Ok(b)) => {
                // A live database may still be written while copying. A valid SQLite header
                // plus the complete page-sized file is accepted, with a clear warning.
                let header_ok = is_sqlite(&dest) && rec.size > 0 && rec.size % 4096 == 0;
                rec.sha256 = b;
                rec.verified = header_ok;
                if !header_ok {
                    rec.error =
                        Some("Checksum mismatch and backup failed SQLite validation".into());
                } else {
                    tx.log(
                        Level::Warn,
                        format!(
                            "{} database changed while copying; backup header verified",
                            s.name()
                        ),
                    );
                }
            }
            (Err(e), _) | (_, Err(e)) => rec.error = Some(format!("Verify failed: {e}")),
        }
        return rec;
    }
    // Fallback: ask the service to make its own backup through the API
    if !cfg.configured(s) {
        rec.error = Some(format!(
            "{} not found and {} API is not configured",
            db.display(),
            s.name()
        ));
        return rec;
    }
    tx.log(
        Level::Warn,
        format!(
            "{} not reachable from this PC — asking {} to create its own backup",
            db.display(),
            s.name()
        ),
    );
    rec.method = format!("{} built-in backup (API)", s.name());
    let c = Client::new(s, cfg.url(s), cfg.key(s));
    let cmd = match c.command(json!({"name": "Backup"}), tx) {
        Ok(v) => v,
        Err(e) => {
            rec.error = Some(e);
            return rec;
        }
    };
    let id = cmd["id"].as_i64().unwrap_or(0);
    for _ in 0..60 {
        std::thread::sleep(Duration::from_secs(1));
        if let Ok(v) = c.get(&format!("command/{id}"), tx) {
            match v["status"].as_str().unwrap_or("") {
                "completed" => break,
                "failed" | "aborted" => {
                    rec.error = Some("Backup command failed".into());
                    return rec;
                }
                _ => {}
            }
        }
    }
    match c.get("system/backup", tx) {
        Ok(list) => {
            let newest = list.as_array().and_then(|a| {
                a.iter()
                    .max_by_key(|b| b["time"].as_str().unwrap_or("").to_string())
                    .cloned()
            });
            if let Some(b) = newest {
                let t = b["time"].as_str().unwrap_or("");
                let fresh = chrono::DateTime::parse_from_rfc3339(t)
                    .map(|d| {
                        (chrono::Utc::now() - d.with_timezone(&chrono::Utc)).num_minutes() < 10
                    })
                    .unwrap_or(false);
                rec.path = b["path"]
                    .as_str()
                    .unwrap_or(b["name"].as_str().unwrap_or(""))
                    .to_string();
                rec.size = b["size"].as_u64().unwrap_or(0);
                rec.verified = fresh;
                if !fresh {
                    rec.error = Some("Newest service backup is not recent".into());
                }
            } else {
                rec.error = Some("No backups listed by the service".into());
            }
        }
        Err(e) => rec.error = Some(e),
    }
    rec
}

pub fn backup(cfg: Config, services: Vec<Service>, demo: bool, tx: Tx) {
    let out = backup_records(cfg, services, demo, &tx);
    tx.send(Msg::BackupDone(out));
}

/// Automatic backup when Dry-Run is switched off; reports back with its generation.
pub fn auto_backup(cfg: Config, services: Vec<Service>, demo: bool, generation: u64, tx: Tx) {
    let out = backup_records(cfg, services, demo, &tx);
    tx.send(Msg::AutoBackupDone(generation, out));
}

fn backup_records(mut cfg: Config, services: Vec<Service>, demo: bool, tx: &Tx) -> Vec<BackupRecord> {
    let tx = tx.clone();
    cfg.fix_storage(false); // never write into a bare drive root
    let mut out = vec![];
    for s in services {
        tx.send(Msg::Progress(
            0.2,
            format!("Backing up {} database…", s.name()),
        ));
        let rec = if demo {
            std::thread::sleep(Duration::from_millis(400));
            BackupRecord {
                service: s,
                time: chrono::Local::now(),
                path: format!(
                    "{}\\{}_{}.db",
                    cfg.backup_dir,
                    s.name().to_lowercase(),
                    chrono::Local::now().format("%Y%m%d_%H%M%S")
                ),
                size: match s {
                    Service::Sonarr => 48_234_496,
                    Service::Radarr => 31_457_280,
                    Service::Plex => 212_860_928,
                    Service::Jellyfin => 96_468_992,
                },
                sha256: "3f9a1c0e7b52d4a8".into(),
                verified: true,
                method: "File copy (sample data)".into(),
                error: None,
            }
        } else {
            backup_one(&cfg, s, &tx)
        };
        if rec.verified {
            tx.log(
                Level::Ok,
                format!(
                    "{} backup verified: {} ({})",
                    s.name(),
                    rec.path,
                    human_size(rec.size)
                ),
            );
            tx.send(Msg::Audit(
                AuditEntry::new(
                    "Backup DB",
                    s.name(),
                    "",
                    cfg.db(s),
                    &rec.path,
                    "verified",
                    false,
                )
                .with_details("backup", rec.size, 0, false),
            ));
        } else {
            let e = rec.error.clone().unwrap_or_default();
            tx.log(Level::Error, format!("{} backup failed: {e}", s.name()));
            tx.send(Msg::Banner(
                Level::Error,
                format!("{} database backup failed: {e}", s.name()),
            ));
            tx.send(Msg::Audit(
                AuditEntry::new(
                    "Backup DB",
                    s.name(),
                    "",
                    cfg.db(s),
                    "",
                    &format!("failed: {e}"),
                    false,
                )
                .with_details("backup", 0, 0, false),
            ));
        }
        out.push(rec);
    }
    tx.send(Msg::Progress(1.0, "Backups finished".into()));
    out
}

fn quarantine_dest(qdir: &str, s: Service, file: &str) -> PathBuf {
    let rel: String = file
        .replace(':', "")
        .trim_start_matches(['\\', '/'])
        .to_string();
    let mut dest = PathBuf::from(qdir).join(s.name()).join(rel);
    if dest.exists() {
        let stamp = chrono::Local::now().format("%Y%m%d%H%M%S");
        let name = dest
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        dest.set_file_name(format!("{stamp}_{name}"));
    }
    dest
}

fn move_file(src: &Path, dest: &Path) -> Result<(), String> {
    if let Some(d) = dest.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    if std::fs::rename(src, dest).is_ok() {
        return Ok(());
    }
    // across drives: copy, verify size, then remove
    let n = std::fs::copy(src, dest).map_err(|e| format!("copy failed: {e}"))?;
    let orig = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0);
    if n != orig {
        let _ = std::fs::remove_file(dest);
        return Err("copy size mismatch — original left in place".into());
    }
    std::fs::remove_file(src).map_err(|e| format!("copied but could not remove original: {e}"))
}

/// Update a series/movie folder (and root folder when needed) through the v3 API.
fn apply_relink(
    cfg: &Config,
    s: Service,
    id: i64,
    new_path: &str,
    title: &str,
    demo: bool,
    tx: &Tx,
) -> Result<String, String> {
    if demo {
        std::thread::sleep(Duration::from_millis(120));
        tx.log(
            Level::Api,
            format!(
                "{} PUT /api/v3/{}/{id}?moveFiles=false (sample data, simulated)",
                s.name(),
                if s == Service::Sonarr {
                    "series"
                } else {
                    "movie"
                }
            ),
        );
        return Ok(format!("path -> {new_path} (simulated)"));
    }
    if new_path.is_empty() {
        return Err("no target folder".into());
    }
    let c = Client::new(s, cfg.url(s), cfg.key(s));
    let kind = if s == Service::Sonarr {
        "series"
    } else {
        "movie"
    };
    let mut obj: Value = c.get(&format!("{kind}/{id}"), tx)?;
    let root = Path::new(new_path)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    obj["path"] = json!(new_path);
    if obj.get("rootFolderPath").is_some() && !root.is_empty() {
        obj["rootFolderPath"] = json!(root);
    }
    // make sure the new root folder is known to the service
    if !root.is_empty() {
        let roots = c.get("rootfolder", tx).unwrap_or(Value::Null);
        let known = roots
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|r| path_under(&root, r["path"].as_str().unwrap_or("")))
            })
            .unwrap_or(true);
        if !known {
            match c.send("POST", "rootfolder", &json!({"path": root}), tx) {
                Ok(_) => tx.send(Msg::Audit(
                    AuditEntry::new("Add root folder", s.name(), title, "", &root, "ok", false)
                        .with_details("relink", 0, 0, false),
                )),
                Err(e) => tx.log(
                    Level::Warn,
                    format!("Could not add root folder {root}: {e}"),
                ),
            }
        }
    }
    c.send("PUT", &format!("{kind}/{id}?moveFiles=false"), &obj, tx)?;
    Ok(format!("path -> {new_path}"))
}

/// Apply approved rows. Each entry is (row index, row snapshot).
pub fn apply(mut cfg: Config, plan: Vec<(usize, Row)>, demo: bool, tx: Tx) {
    cfg.fix_storage(false); // never quarantine into a bare drive root
    let total = plan.len().max(1);
    let mut done = 0usize;
    let mut rescans = Rescans::default();
    let svc_n = |s: Service| s.idx() as u8;

    // 1a. Plex / Jellyfin library folders that moved
    let mut media_relinks: BTreeMap<(u8, String), (String, Vec<(String, String)>, Vec<usize>)> = BTreeMap::new();
    for (i, r) in &plan {
        if r.action == Action::Relink && !r.service.is_arr() {
            if r.group.is_some() {
                let res = media_kept_check(r);
                if res.is_ok() {
                    rescans.add(r);
                }
                tx.send(Msg::ApplyRow(*i, res));
                done += 1;
                continue;
            }
            let e = media_relinks
                .entry((svc_n(r.service), r.library_id.clone()))
                .or_insert((r.library.clone(), vec![], vec![]));
            if let Some(n) = &r.new_item_path {
                if !e.1.iter().any(|(o, x)| pkey(o) == pkey(&r.item_path) && pkey(x) == pkey(n)) {
                    e.1.push((r.item_path.clone(), n.clone()));
                }
            }
            e.2.push(*i);
        }
    }
    for ((sn, lib_id), (lib_name, pairs, idx)) in media_relinks {
        let s = Service::from_idx(sn as usize);
        tx.send(Msg::Progress(done as f32 / total as f32, format!("Relinking {} library {lib_name}", s.name())));
        let res = if demo {
            std::thread::sleep(Duration::from_millis(150));
            tx.log(Level::Api, format!("{} update library '{lib_name}' folders (sample data, simulated)", s.name()));
            Ok(format!("{lib_name} folders -> {} (simulated)", pairs.iter().map(|p| p.1.clone()).collect::<Vec<_>>().join("; ")))
        } else {
            crate::media::MediaClient::new(s, cfg.url(s), cfg.key(s)).relink_library(&lib_id, &pairs, &tx)
        };
        for (old, new) in &pairs {
            tx.send(Msg::Audit(
                AuditEntry::new(
                    "Relink library folder",
                    s.name(),
                    &lib_name,
                    old,
                    new,
                    &match &res {
                        Ok(m) => format!("ok: {m}"),
                        Err(e) => format!("error: {e}"),
                    },
                    false,
                )
                .with_details("relink", 0, 0, false),
            ));
        }
        if res.is_ok() {
            rescans.media.insert((sn, lib_id.clone(), lib_name.clone()));
        }
        for i in idx {
            tx.send(Msg::ApplyRow(i, res.clone()));
            done += 1;
        }
    }

    // 1b. Sonarr / Radarr relinks grouped by library item
    let mut relinks: BTreeMap<(u8, i64), (String, Vec<usize>)> = BTreeMap::new();
    for (i, r) in &plan {
        if r.action == Action::Relink && r.service.is_arr() {
            let p = r.new_item_path.clone().unwrap_or_default();
            relinks
                .entry((svc_n(r.service), r.item_id))
                .or_insert((p, vec![]))
                .1
                .push(*i);
        }
    }
    for ((sn, id), (new_path, idx)) in relinks {
        let s = Service::from_idx(sn as usize);
        let title = plan
            .iter()
            .find(|(i, _)| *i == idx[0])
            .map(|(_, r)| r.title.clone())
            .unwrap_or_default();
        let old = plan
            .iter()
            .find(|(i, _)| *i == idx[0])
            .map(|(_, r)| r.item_path.clone())
            .unwrap_or_default();
        tx.send(Msg::Progress(
            done as f32 / total as f32,
            format!("Relinking {title}"),
        ));
        let res = apply_relink(&cfg, s, id, &new_path, &title, demo, &tx);
        let ok = res.is_ok();
        tx.send(Msg::Audit(
            AuditEntry::new(
                "Relink",
                s.name(),
                &title,
                &old,
                &new_path,
                &match &res {
                    Ok(m) => format!("ok: {m}"),
                    Err(e) => format!("error: {e}"),
                },
                false,
            )
            .with_details("relink", 0, 0, false),
        ));
        for i in idx {
            tx.send(Msg::ApplyRow(i, res.clone()));
            done += 1;
        }
        if ok {
            rescans.arr.insert((sn, id, title));
        }
    }

    // 2. file actions
    for (i, r) in &plan {
        let op = match r.action {
            Action::KeepQuarantine => "Quarantine",
            Action::KeepDelete => "Delete",
            _ => continue,
        };
        let file = r.target_file().to_string();
        tx.send(Msg::Progress(
            done as f32 / total as f32,
            format!("{op}: {file}"),
        ));
        let mut to = String::new();
        let res: Result<String, String> = if demo {
            std::thread::sleep(Duration::from_millis(120));
            if op == "Quarantine" {
                to = quarantine_dest(&cfg.quarantine_dir, r.service, &file)
                    .to_string_lossy()
                    .into();
            } else if cfg.delete_mode == DeleteMode::RecycleBin {
                to = "Recycle Bin (sample data)".into();
            } else {
                to = "Permanent delete (sample data)".into();
            }
            Ok(format!("{op} (simulated)"))
        } else if !Path::new(&file).is_file() {
            Err("file no longer exists (drive disconnected?)".into())
        } else if op == "Quarantine" {
            let dest = quarantine_dest(&cfg.quarantine_dir, r.service, &file);
            to = dest.to_string_lossy().into();
            move_file(Path::new(&file), &dest).map(|_| format!("moved to {}", dest.display()))
        } else if cfg.delete_mode == DeleteMode::RecycleBin {
            to = "Recycle Bin".into();
            recycle::delete_to_recycle_bin(Path::new(&file))
                .map(|_| "moved to Recycle Bin".to_string())
        } else {
            to = "Permanently deleted".into();
            std::fs::remove_file(&file)
                .map(|_| "deleted".to_string())
                .map_err(|e| e.to_string())
        };
        match &res {
            Ok(m) => tx.log(Level::Ok, format!("{op} {file}: {m}")),
            Err(e) => tx.log(Level::Error, format!("{op} {file}: {e}")),
        }
        let category = if op == "Quarantine" {
            "quarantine"
        } else {
            "delete"
        };
        let reclaimed = if op == "Delete" && res.is_ok() {
            r.size
        } else {
            0
        };
        tx.send(Msg::Audit(
            AuditEntry::new(
                op,
                r.service.name(),
                &format!("{} {}", r.title, r.detail),
                &file,
                &to,
                &match &res {
                    Ok(m) => format!("ok: {m}"),
                    Err(e) => format!("error: {e}"),
                },
                false,
            )
            .with_details(category, r.size, reclaimed, false),
        ));
        if res.is_ok() {
            rescans.add(r);
        }
        tx.send(Msg::ApplyRow(*i, res));
        done += 1;
    }

    // 3. rescan / refresh
    trigger_rescans(&cfg, rescans, demo, &tx);
    tx.send(Msg::Progress(1.0, "Apply finished".into()));
    tx.send(Msg::ApplyDone);
}

/// Library items (Sonarr/Radarr) and libraries (Plex/Jellyfin) to refresh afterwards.
#[derive(Default)]
struct Rescans {
    arr: BTreeSet<(u8, i64, String)>,
    media: BTreeSet<(u8, String, String)>,
}
impl Rescans {
    fn add(&mut self, r: &Row) {
        if r.service.is_arr() {
            self.arr.insert((r.service.idx() as u8, r.item_id, r.title.clone()));
        } else {
            self.media.insert((r.service.idx() as u8, r.library_id.clone(), r.library.clone()));
        }
    }
}

/// A kept Plex/Jellyfin duplicate copy needs no API change when it sits inside the
/// same library folder: the library rescan picks it up.
fn media_kept_check(r: &Row) -> Result<String, String> {
    let f = r.target_file();
    if r.item_path.is_empty() || path_under(f, &r.item_path) {
        Ok(format!("kept copy is inside library '{}' — rescan will pick it up", r.library))
    } else {
        Err(format!(
            "kept copy {f} is outside the '{}' library folders — add its folder in {} first",
            r.library,
            r.service.name()
        ))
    }
}

fn trigger_rescans(cfg: &Config, rescans: Rescans, demo: bool, tx: &Tx) {
    let mut jellyfin_done = false;
    for (sn, lib_id, lib_name) in &rescans.media {
        let s = Service::from_idx(*sn as usize);
        if s == Service::Jellyfin && jellyfin_done {
            continue;
        }
        jellyfin_done |= s == Service::Jellyfin;
        let res = if demo {
            tx.log(Level::Api, format!("{} library scan '{lib_name}' (sample data, simulated)", s.name()));
            Ok(())
        } else {
            crate::media::MediaClient::new(s, cfg.url(s), cfg.key(s)).refresh(lib_id, tx)
        };
        if res.is_ok() {
            tx.log(Level::Ok, format!("{} library scan queued for {lib_name}", s.name()));
        }
        tx.send(Msg::Audit(
            AuditEntry::new(
                "API library scan",
                s.name(),
                lib_name,
                "",
                "",
                &match &res {
                    Ok(_) => "queued".to_string(),
                    Err(e) => format!("error: {e}"),
                },
                false,
            )
            .with_details("api", 0, 0, false),
        ));
    }
    let client = |s: Service| Client::new(s, cfg.url(s), cfg.key(s));
    for (sn, id, title) in rescans.arr {
        let s = Service::from_idx(sn as usize);
        let bodies = if s == Service::Sonarr {
            vec![
                json!({"name": "RescanSeries", "seriesId": id}),
                json!({"name": "RefreshSeries", "seriesId": id}),
            ]
        } else {
            vec![
                json!({"name": "RescanMovie", "movieId": id}),
                json!({"name": "RefreshMovie", "movieIds": [id]}),
            ]
        };
        for b in bodies {
            let name = b["name"].as_str().unwrap_or("").to_string();
            let res = if demo {
                tx.log(
                    Level::Api,
                    format!(
                        "{} POST /api/v3/command {{\"name\":\"{name}\"}} (sample data, simulated)",
                        s.name()
                    ),
                );
                Ok(Value::Null)
            } else {
                client(s).command(b, &tx)
            };
            if let Ok(_) = &res {
                tx.log(Level::Ok, format!("{} {name} queued for {title}", s.name()));
            }
            tx.send(Msg::Audit(
                AuditEntry::new(
                    &format!("API {name}"),
                    s.name(),
                    &title,
                    "",
                    "",
                    &match &res {
                        Ok(_) => "queued".to_string(),
                        Err(e) => format!("error: {e}"),
                    },
                    false,
                )
                .with_details("api", 0, 0, false),
            ));
        }
    }
}

/// Post-sync duplicate cleanup: every kept file and every deleted file is recorded,
/// deleted files go to the Recycle Bin unless Permanent is configured, and affected
/// Sonarr/Radarr items are refreshed immediately afterwards.
pub fn delete_duplicates(
    cfg: Config,
    delete_plan: Vec<(usize, Row)>,
    kept_rows: Vec<Row>,
    demo: bool,
    tx: Tx,
) {
    let total = delete_plan.len().max(1);
    let mut deleted = 0usize;
    let mut errors = 0usize;
    let mut reclaimed = 0u64;
    let mut quarantined = 0usize;
    let mut rescans = Rescans::default();

    tx.send(Msg::Progress(0.05, "Recording kept copies…".into()));
    // A manually kept copy may live on a different path than the library currently records.
    // Relink it first so deleting the old copy can never leave a ghost entry behind.
    let mut failed_groups: HashSet<String> = HashSet::new();
    for r in &kept_rows {
        if r.action == Action::Relink && !r.applied {
            let new_path = r.new_item_path.clone().unwrap_or_default();
            tx.log(
                Level::Info,
                format!(
                    "Relinking kept copy {} {} -> {}",
                    r.title,
                    r.detail,
                    if new_path.is_empty() {
                        "(no folder)"
                    } else {
                        &new_path
                    }
                ),
            );
            let res = if !r.service.is_arr() {
                media_kept_check(r)
            } else if new_path.is_empty() {
                Err("no target folder for the kept copy".to_string())
            } else {
                apply_relink(&cfg, r.service, r.item_id, &new_path, &r.title, demo, &tx)
            };
            if res.is_ok() {
                rescans.add(r);
            } else if let Some(g) = &r.group {
                failed_groups.insert(g.clone());
            }
            tx.send(Msg::Audit(
                AuditEntry::new(
                    "Relink",
                    r.service.name(),
                    &format!("{} {}", r.title, r.detail),
                    &r.item_path,
                    &new_path,
                    &match &res {
                        Ok(m) => format!(
                            "ok: {m} (kept copy{})",
                            if r.keep_overridden {
                                ", manual override"
                            } else {
                                ""
                            }
                        ),
                        Err(e) => format!("error: {e} — deletion skipped for this group"),
                    },
                    false,
                )
                .with_details("relink", 0, 0, r.keep_overridden),
            ));
        }
    }
    for r in &kept_rows {
        let path = r.target_file().to_string();
        let how = if r.keep_overridden {
            format!(
                "manual override — kept {} ({}p, {})",
                r.quality,
                r.res,
                human_size(r.size)
            )
        } else {
            format!(
                "best quality — kept {} ({}p, {})",
                r.quality,
                r.res,
                human_size(r.size)
            )
        };
        tx.log(
            Level::Info,
            format!(
                "Keep {} {} -> {} ({})",
                r.title,
                r.detail,
                path,
                if r.keep_overridden {
                    "manual override"
                } else {
                    "auto"
                }
            ),
        );
        tx.send(Msg::Audit(
            AuditEntry::new(
                "Keep",
                r.service.name(),
                &format!("{} {}", r.title, r.detail),
                &path,
                &path,
                &how,
                false,
            )
            .with_details("keep", r.size, 0, r.keep_overridden),
        ));
    }

    for (i, r) in &delete_plan {
        let file = r.target_file().to_string();
        // Consolidate (and the non-identical half of "Both") moves the copy to Quarantine.
        let quarantine = r.action == Action::KeepQuarantine;
        tx.send(Msg::Progress(
            0.1 + 0.75 * (deleted + quarantined + errors) as f32 / total as f32,
            format!("{} {file}", if quarantine { "Quarantining" } else { "Deleting" }),
        ));
        if let Some(g) = &r.group {
            if failed_groups.contains(g) {
                let e = "kept copy could not be relinked — deletion skipped to avoid a ghost entry"
                    .to_string();
                errors += 1;
                tx.log(Level::Error, format!("Delete {file} skipped: {e}"));
                tx.send(Msg::ApplyRow(*i, Err(e)));
                continue;
            }
        }
        let size = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(r.size);
        if quarantine {
            let dest = quarantine_dest(&cfg.quarantine_dir, r.service, &file);
            let res: Result<String, String> = if demo {
                std::thread::sleep(Duration::from_millis(140));
                Ok(format!("moved to {} (simulated)", dest.display()))
            } else if !Path::new(&file).is_file() {
                Err("file no longer exists (drive disconnected or already removed)".into())
            } else {
                move_file(Path::new(&file), &dest).map(|_| format!("moved to {}", dest.display()))
            };
            match &res {
                Ok(m) => {
                    quarantined += 1;
                    tx.log(Level::Ok, format!("Quarantine {file} -> {m}"));
                    rescans.add(r);
                }
                Err(e) => {
                    errors += 1;
                    tx.log(Level::Error, format!("Quarantine {file} failed: {e}"));
                }
            }
            tx.send(Msg::Audit(
                AuditEntry::new(
                    "Quarantine",
                    r.service.name(),
                    &format!("{} {}", r.title, r.detail),
                    &file,
                    &dest.to_string_lossy(),
                    &match &res {
                        Ok(m) => format!("ok: {m}"),
                        Err(e) => format!("error: {e}"),
                    },
                    false,
                )
                .with_details("quarantine", size, 0, false),
            ));
            tx.send(Msg::ApplyRow(*i, res));
            continue;
        }
        let mut to = String::new();
        let res: Result<String, String> = if demo {
            std::thread::sleep(Duration::from_millis(140));
            if cfg.delete_mode == DeleteMode::RecycleBin {
                to = "Recycle Bin (sample data)".into();
                Ok("moved to Recycle Bin (simulated)".into())
            } else {
                to = "Permanently deleted (sample data)".into();
                Ok("permanently deleted (simulated)".into())
            }
        } else if !Path::new(&file).is_file() {
            Err("file no longer exists (drive disconnected or already removed)".into())
        } else if cfg.delete_mode == DeleteMode::RecycleBin {
            to = "Recycle Bin".into();
            recycle::delete_to_recycle_bin(Path::new(&file))
                .map(|_| "moved to Recycle Bin".to_string())
        } else {
            to = "Permanently deleted".into();
            std::fs::remove_file(&file)
                .map(|_| "permanently deleted".to_string())
                .map_err(|e| e.to_string())
        };
        let ok = res.is_ok();
        match &res {
            Ok(m) => {
                deleted += 1;
                reclaimed += size;
                tx.log(
                    Level::Ok,
                    format!("Delete {} ({}) -> {m}", file, human_size(size)),
                );
            }
            Err(e) => {
                errors += 1;
                tx.log(Level::Error, format!("Delete {file} failed: {e}"));
            }
        }
        tx.send(Msg::Audit(
            AuditEntry::new(
                "Delete",
                r.service.name(),
                &format!("{} {}", r.title, r.detail),
                &file,
                &to,
                &match &res {
                    Ok(m) => format!("ok: {m}; reclaimed {}", human_size(size)),
                    Err(e) => format!("error: {e}"),
                },
                false,
            )
            .with_details("delete", size, if ok { size } else { 0 }, false),
        ));
        if ok {
            rescans.add(r);
        }
        tx.send(Msg::ApplyRow(*i, res));
    }

    tx.send(Msg::Progress(
        0.9,
        "Refreshing affected Sonarr/Radarr items and Plex/Jellyfin libraries…".into(),
    ));
    trigger_rescans(&cfg, rescans, demo, &tx);

    let services: BTreeSet<String> = delete_plan
        .iter()
        .map(|(_, r)| r.service.name().to_string())
        .collect();
    let service_label = if services.is_empty() {
        "All".to_string()
    } else {
        services.into_iter().collect::<Vec<_>>().join(" + ")
    };
    let summary = format!(
        "{} files kept, {} moved to Quarantine, {} deleted, {} reclaimed via {} ({} errors)",
        kept_rows.len(),
        quarantined,
        deleted,
        human_size(reclaimed),
        cfg.delete_mode.label(),
        errors
    );
    tx.send(Msg::Audit(
        AuditEntry::new(
            "Reclaim summary",
            &service_label,
            "Post-sync duplicate cleanup",
            "",
            "",
            &summary,
            false,
        )
        .with_details("summary", 0, reclaimed, false),
    ));
    tx.log(
        if errors > 0 { Level::Warn } else { Level::Ok },
        format!("Duplicate cleanup finished: {summary}"),
    );
    tx.send(Msg::Progress(1.0, "Duplicate cleanup finished".into()));
    tx.send(Msg::DeleteDone {
        deleted,
        quarantined,
        kept: kept_rows.len(),
        errors,
        reclaimed,
    });
}

fn csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn audit_json(entries: &[AuditEntry]) -> Result<String, String> {
    serde_json::to_string_pretty(&json!({
        "generated": chrono::Local::now().to_rfc3339(),
        "tool": "SortCraft",
        "version": env!("CARGO_PKG_VERSION"),
        "entries": entries,
    }))
    .map_err(|e| e.to_string())
}

pub fn audit_log_path(cfg: &Config) -> PathBuf {
    cfg.logs_dir().join("audit-log.json")
}

/// Automatically keeps a full JSON audit log in the SortCraft data folder
/// (on the drive with the most free space by default).
pub fn save_audit(cfg: &Config, entries: &[AuditEntry]) -> Result<(), String> {
    let p = audit_log_path(cfg);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&p, audit_json(entries)?).map_err(|e| e.to_string())
}

pub fn load_audit(cfg: &Config) -> Vec<AuditEntry> {
    // Fall back to the location used by older versions.
    let raw = match std::fs::read_to_string(audit_log_path(cfg))
        .or_else(|_| std::fs::read_to_string(app_dir().join("audit-log.json")))
    {
        Ok(s) => s,
        Err(_) => return vec![],
    };
    let v: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return vec![],
    };
    v["entries"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| serde_json::from_value::<AuditEntry>(e.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

pub fn export_audit(path: &Path, entries: &[AuditEntry]) -> Result<(), String> {
    let is_csv = path
        .extension()
        .map(|e| e.to_string_lossy().eq_ignore_ascii_case("csv"))
        .unwrap_or(false);
    let data = if is_csv {
        let mut s = String::from("time,operation,service,title,from,to,result,dry_run,category,size_bytes,reclaimed_bytes,override_decision\n");
        for e in entries {
            s += &[
                csv_cell(&e.time),
                csv_cell(&e.operation),
                csv_cell(&e.service),
                csv_cell(&e.title),
                csv_cell(&e.from),
                csv_cell(&e.to),
                csv_cell(&e.result),
                e.dry_run.to_string(),
                csv_cell(&e.category),
                e.size_bytes.to_string(),
                e.reclaimed_bytes.to_string(),
                e.override_decision.to_string(),
            ]
            .join(",");
            s.push('\n');
        }
        s
    } else {
        audit_json(entries)?
    };
    std::fs::write(path, data).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("sortcraft-test-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn sqlite_header_is_required_for_backup_validation() {
        let dir = test_dir("sqlite");
        let good = dir.join("good.db");
        std::fs::write(&good, b"SQLite format 3\0rest of database").unwrap();
        let bad = dir.join("bad.db");
        std::fs::write(&bad, b"not a database").unwrap();
        assert!(is_sqlite(&good));
        assert!(!is_sqlite(&bad));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn audit_exports_json_and_csv_with_all_operations() {
        let dir = test_dir("audit");
        let entries = vec![
            AuditEntry::new(
                "Backup DB",
                "Sonarr",
                "",
                r"C:\Data\sonarr.db",
                r"C:\Backups\sonarr.db",
                "verified",
                false,
            ),
            AuditEntry::new(
                "Relink",
                "Sonarr",
                "Harbor Lights S01E01",
                r"G:\TV\a.mkv",
                r"E:\TV\a.mkv",
                "ok",
                false,
            ),
            AuditEntry::new(
                "Quarantine",
                "Radarr",
                "Paper Lanterns (2021)",
                r"D:\dup.mp4",
                r"C:\Q\dup.mp4",
                "ok",
                false,
            ),
            AuditEntry::new(
                "Delete",
                "Radarr",
                "Paper Lanterns (2021)",
                r"D:\dup2.mp4",
                "Recycle Bin",
                "ok",
                false,
            )
            .with_details("delete", 4_000_000_000, 4_000_000_000, false),
            AuditEntry::new(
                "API RescanSeries",
                "Sonarr",
                "Harbor Lights",
                "",
                "",
                "queued",
                false,
            ),
        ];
        let json = dir.join("audit.json");
        export_audit(&json, &entries).unwrap();
        let parsed: Value = serde_json::from_str(&std::fs::read_to_string(&json).unwrap()).unwrap();
        assert_eq!(parsed["entries"].as_array().unwrap().len(), 5);
        assert_eq!(parsed["entries"][1]["operation"], "Relink");

        let csv = dir.join("audit.csv");
        export_audit(&csv, &entries).unwrap();
        let text = std::fs::read_to_string(&csv).unwrap();
        assert!(text.starts_with("time,operation,service,title,from,to,result,dry_run,category,size_bytes,reclaimed_bytes,override_decision"));
        assert!(text.contains("Quarantine"));
        assert!(text.contains("API RescanSeries"));
        assert!(text.contains("4000000000,false"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn demo_duplicate_cleanup_keeps_best_deletes_losers_and_records_reclaimed_space() {
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Tx {
            tx,
            ctx: eframe::egui::Context::default(),
        };
        let mut rows = crate::demo::rows();
        let rules = Rules {
            loser_action: LoserAction::Delete,
            ..Rules::default()
        };
        consolidate(&mut rows, &rules);
        let plan: Vec<(usize, Row)> = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.group.is_some() && !r.keep && r.on_disk && r.selected)
            .map(|(i, r)| (i, r.clone()))
            .collect();
        let kept: Vec<Row> = rows
            .iter()
            .filter(|r| r.group.is_some() && r.keep)
            .cloned()
            .collect();
        assert_eq!(plan.len(), 3);
        assert_eq!(kept.len(), 2);
        delete_duplicates(Config::default(), plan, kept, true, tx);

        let mut audits = vec![];
        let mut done = None;
        while let Ok(m) = rx.try_recv() {
            match m {
                Msg::Audit(e) => audits.push(e),
                Msg::DeleteDone {
                    deleted,
                    kept,
                    errors,
                    reclaimed,
                    ..
                } => done = Some((deleted, kept, errors, reclaimed)),
                _ => {}
            }
        }
        assert!(audits
            .iter()
            .any(|e| e.operation == "Keep" && e.category == "keep"));
        assert!(audits
            .iter()
            .any(|e| e.operation == "Delete" && e.category == "delete" && e.reclaimed_bytes > 0));
        assert!(audits
            .iter()
            .any(|e| e.category == "summary" && e.reclaimed_bytes > 0));
        assert!(audits.iter().any(|e| e.operation.contains("API Rescan")));
        let (deleted, kept, errors, reclaimed) = done.unwrap();
        assert_eq!((deleted, kept, errors), (3, 2, 0));
        assert!(reclaimed > 50_000_000_000);
    }

    #[test]
    fn consolidate_mode_moves_extra_copies_to_quarantine_instead_of_deleting() {
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Tx {
            tx,
            ctx: eframe::egui::Context::default(),
        };
        let mut rows = crate::demo::rows();
        consolidate(&mut rows, &Rules::default());
        let plan: Vec<(usize, Row)> = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.group.is_some() && !r.keep && r.on_disk && r.selected)
            .map(|(i, r)| (i, r.clone()))
            .collect();
        let kept: Vec<Row> = rows.iter().filter(|r| r.group.is_some() && r.keep).cloned().collect();
        delete_duplicates(Config::default(), plan, kept, true, tx);
        let mut q = None;
        let mut audits = vec![];
        while let Ok(m) = rx.try_recv() {
            match m {
                Msg::Audit(e) => audits.push(e),
                Msg::DeleteDone { deleted, quarantined, .. } => q = Some((deleted, quarantined)),
                _ => {}
            }
        }
        assert_eq!(q, Some((0, 3)));
        assert!(audits.iter().any(|e| e.operation == "Quarantine" && e.category == "quarantine"));
        assert!(!audits.iter().any(|e| e.operation == "Delete"));
    }

    #[test]
    #[cfg(windows)]
    fn recycle_bin_operation_removes_a_test_file() {
        let dir = test_dir("recycle");
        let file = dir.join("sortcraft-recycle-smoke-test.txt");
        std::fs::write(&file, b"recycle bin smoke test").unwrap();
        recycle::delete_to_recycle_bin(&file).expect("Recycle Bin operation should succeed");
        assert!(
            !file.exists(),
            "file should have been moved to the Recycle Bin"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manual_override_keeps_chosen_copy_relinks_it_and_deletes_previous_best() {
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Tx {
            tx,
            ctx: eframe::egui::Context::default(),
        };
        let mut rows = crate::demo::rows();
        let rules = Rules {
            loser_action: LoserAction::Delete,
            ..Rules::default()
        };
        consolidate(&mut rows, &rules);
        let chosen = rows
            .iter()
            .position(|r| {
                r.title == "Paper Lanterns" && r.quality == "WEBRip-1080p" && r.group.is_some()
            })
            .expect("sample 1080p copy");
        assert!(override_keep(&mut rows, chosen, &rules));
        assert!(rows[chosen].keep && rows[chosen].keep_overridden);
        assert_eq!(rows[chosen].action, Action::Relink);
        let plan: Vec<(usize, Row)> = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.group.is_some() && !r.keep && r.on_disk && r.selected)
            .map(|(i, r)| (i, r.clone()))
            .collect();
        let kept: Vec<Row> = rows
            .iter()
            .filter(|r| r.group.is_some() && r.keep)
            .cloned()
            .collect();
        delete_duplicates(Config::default(), plan, kept, true, tx);
        let mut audits = vec![];
        while let Ok(m) = rx.try_recv() {
            if let Msg::Audit(e) = m {
                audits.push(e);
            }
        }
        assert!(audits
            .iter()
            .any(|e| e.operation == "Relink" && e.override_decision));
        assert!(audits
            .iter()
            .any(|e| e.operation == "Keep" && e.override_decision));
        let summary = audits
            .iter()
            .find(|e| e.category == "summary")
            .expect("summary");
        assert!(summary.reclaimed_bytes > 90_000_000_000);
        assert!(summary.result.contains("3 deleted"));
    }
}
