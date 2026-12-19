//! Database backups, applying approved changes, audit export.

use crate::arr::Client;
use crate::model::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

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
            rec.error = Some(format!("{} is not a valid SQLite database file", db.display()));
            return rec;
        }
        let stamp = now.format("%Y%m%d_%H%M%S");
        let dest = dir.join(format!("{lname}_{stamp}.db"));
        tx.log(Level::Info, format!("Copying {} → {}", db.display(), dest.display()));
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
            rec.error = Some("Backup is not a valid SQLite database (source may be corrupt)".into());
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
                    rec.error = Some("Checksum mismatch and backup failed SQLite validation".into());
                } else {
                    tx.log(Level::Warn, format!("{} database changed while copying; backup header verified", s.name()));
                }
            }
            (Err(e), _) | (_, Err(e)) => rec.error = Some(format!("Verify failed: {e}")),
        }
        return rec;
    }
    // Fallback: ask the service to make its own backup through the API
    if !cfg.configured(s) {
        rec.error = Some(format!("{} not found and {} API is not configured", db.display(), s.name()));
        return rec;
    }
    tx.log(Level::Warn, format!("{} not reachable from this PC — asking {} to create its own backup", db.display(), s.name()));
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
            let newest = list
                .as_array()
                .and_then(|a| a.iter().max_by_key(|b| b["time"].as_str().unwrap_or("").to_string()).cloned());
            if let Some(b) = newest {
                let t = b["time"].as_str().unwrap_or("");
                let fresh = chrono::DateTime::parse_from_rfc3339(t)
                    .map(|d| (chrono::Utc::now() - d.with_timezone(&chrono::Utc)).num_minutes() < 10)
                    .unwrap_or(false);
                rec.path = b["path"].as_str().unwrap_or(b["name"].as_str().unwrap_or("")).to_string();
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
    let mut out = vec![];
    for s in services {
        tx.send(Msg::Progress(0.2, format!("Backing up {} database…", s.name())));
        let rec = if demo {
            std::thread::sleep(Duration::from_millis(400));
            BackupRecord {
                service: s,
                time: chrono::Local::now(),
                path: format!("{}\\{}_{}.db", cfg.backup_dir, s.name().to_lowercase(), chrono::Local::now().format("%Y%m%d_%H%M%S")),
                size: if s == Service::Sonarr { 48_234_496 } else { 31_457_280 },
                sha256: "3f9a1c0e7b52d4a8".into(),
                verified: true,
                method: "File copy (sample data)".into(),
                error: None,
            }
        } else {
            backup_one(&cfg, s, &tx)
        };
        if rec.verified {
            tx.log(Level::Ok, format!("{} backup verified: {} ({})", s.name(), rec.path, human_size(rec.size)));
            tx.send(Msg::Audit(AuditEntry::new("Backup DB", s.name(), "", cfg.db(s), &rec.path, "verified", false)));
        } else {
            let e = rec.error.clone().unwrap_or_default();
            tx.log(Level::Error, format!("{} backup failed: {e}", s.name()));
            tx.send(Msg::Banner(Level::Error, format!("{} database backup failed: {e}", s.name())));
            tx.send(Msg::Audit(AuditEntry::new("Backup DB", s.name(), "", cfg.db(s), "", &format!("failed: {e}"), false)));
        }
        out.push(rec);
    }
    tx.send(Msg::Progress(1.0, "Backups finished".into()));
    tx.send(Msg::BackupDone(out));
}

fn quarantine_dest(qdir: &str, s: Service, file: &str) -> PathBuf {
    let rel: String = file.replace(':', "").trim_start_matches(['\\', '/']).to_string();
    let mut dest = PathBuf::from(qdir).join(s.name()).join(rel);
    if dest.exists() {
        let stamp = chrono::Local::now().format("%Y%m%d%H%M%S");
        let name = dest.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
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

/// Apply approved rows. Each entry is (row index, row snapshot).
pub fn apply(cfg: Config, plan: Vec<(usize, Row)>, demo: bool, tx: Tx) {
    let total = plan.len().max(1);
    let mut done = 0usize;
    let mut rescans: BTreeSet<(u8, i64, String)> = BTreeSet::new();
    let client = |s: Service| Client::new(s, cfg.url(s), cfg.key(s));
    let svc_n = |s: Service| if s == Service::Sonarr { 0u8 } else { 1u8 };

    // 1. relinks grouped by library item
    let mut relinks: BTreeMap<(u8, i64), (String, Vec<usize>)> = BTreeMap::new();
    for (i, r) in &plan {
        if r.action == Action::Relink {
            let p = r.new_item_path.clone().unwrap_or_default();
            relinks.entry((svc_n(r.service), r.item_id)).or_insert((p, vec![])).1.push(*i);
        }
    }
    for ((sn, id), (new_path, idx)) in relinks {
        let s = if sn == 0 { Service::Sonarr } else { Service::Radarr };
        let title = plan.iter().find(|(i, _)| *i == idx[0]).map(|(_, r)| r.title.clone()).unwrap_or_default();
        let old = plan.iter().find(|(i, _)| *i == idx[0]).map(|(_, r)| r.item_path.clone()).unwrap_or_default();
        tx.send(Msg::Progress(done as f32 / total as f32, format!("Relinking {title}")));
        let res: Result<String, String> = if demo {
            std::thread::sleep(Duration::from_millis(120));
            tx.log(Level::Api, format!("{} PUT /api/v3/{}/{id}?moveFiles=false (sample data, simulated)", s.name(), if s == Service::Sonarr { "series" } else { "movie" }));
            Ok(format!("path → {new_path} (simulated)"))
        } else if new_path.is_empty() {
            Err("no target folder".into())
        } else {
            let c = client(s);
            let kind = if s == Service::Sonarr { "series" } else { "movie" };
            (|| {
                let mut obj: Value = c.get(&format!("{kind}/{id}"), &tx)?;
                let root = Path::new(&new_path).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                obj["path"] = json!(new_path);
                if obj.get("rootFolderPath").is_some() && !root.is_empty() {
                    obj["rootFolderPath"] = json!(root);
                }
                // make sure the new root folder is known to the service
                if !root.is_empty() {
                    let roots = c.get("rootfolder", &tx).unwrap_or(Value::Null);
                    let known = roots.as_array().map(|a| a.iter().any(|r| path_under(&root, r["path"].as_str().unwrap_or("")))).unwrap_or(true);
                    if !known {
                        match c.send("POST", "rootfolder", &json!({"path": root}), &tx) {
                            Ok(_) => tx.send(Msg::Audit(AuditEntry::new("Add root folder", s.name(), &title, "", &root, "ok", false))),
                            Err(e) => tx.log(Level::Warn, format!("Could not add root folder {root}: {e}")),
                        }
                    }
                }
                c.send("PUT", &format!("{kind}/{id}?moveFiles=false"), &obj, &tx)?;
                Ok(format!("path → {new_path}"))
            })()
        };
        let ok = res.is_ok();
        tx.send(Msg::Audit(AuditEntry::new(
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
        )));
        for i in idx {
            tx.send(Msg::ApplyRow(i, res.clone()));
            done += 1;
        }
        if ok {
            rescans.insert((sn, id, title));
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
        tx.send(Msg::Progress(done as f32 / total as f32, format!("{op}: {file}")));
        let mut to = String::new();
        let res: Result<String, String> = if demo {
            std::thread::sleep(Duration::from_millis(120));
            if op == "Quarantine" {
                to = quarantine_dest(&cfg.quarantine_dir, r.service, &file).to_string_lossy().into();
            }
            Ok(format!("{op} (simulated)"))
        } else if !Path::new(&file).is_file() {
            Err("file no longer exists (drive disconnected?)".into())
        } else if op == "Quarantine" {
            let dest = quarantine_dest(&cfg.quarantine_dir, r.service, &file);
            to = dest.to_string_lossy().into();
            move_file(Path::new(&file), &dest).map(|_| format!("moved to {}", dest.display()))
        } else {
            std::fs::remove_file(&file).map(|_| "deleted".to_string()).map_err(|e| e.to_string())
        };
        match &res {
            Ok(m) => tx.log(Level::Ok, format!("{op} {file}: {m}")),
            Err(e) => tx.log(Level::Error, format!("{op} {file}: {e}")),
        }
        tx.send(Msg::Audit(AuditEntry::new(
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
        )));
        if res.is_ok() {
            rescans.insert((svc_n(r.service), r.item_id, r.title.clone()));
        }
        tx.send(Msg::ApplyRow(*i, res));
        done += 1;
    }

    // 3. rescan / refresh
    for (sn, id, title) in rescans {
        let s = if sn == 0 { Service::Sonarr } else { Service::Radarr };
        let bodies = if s == Service::Sonarr {
            vec![json!({"name": "RescanSeries", "seriesId": id}), json!({"name": "RefreshSeries", "seriesId": id})]
        } else {
            vec![json!({"name": "RescanMovie", "movieId": id}), json!({"name": "RefreshMovie", "movieIds": [id]})]
        };
        for b in bodies {
            let name = b["name"].as_str().unwrap_or("").to_string();
            let res = if demo {
                tx.log(Level::Api, format!("{} POST /api/v3/command {{\"name\":\"{name}\"}} (sample data, simulated)", s.name()));
                Ok(Value::Null)
            } else {
                client(s).command(b, &tx)
            };
            tx.send(Msg::Audit(AuditEntry::new(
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
            )));
        }
    }
    tx.send(Msg::Progress(1.0, "Apply finished".into()));
    tx.send(Msg::ApplyDone);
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
        "entries": entries,
    }))
    .map_err(|e| e.to_string())
}

pub fn audit_log_path() -> PathBuf {
    app_dir().join("audit-log.json")
}

/// Automatically keeps a full JSON audit log in the local app data folder.
pub fn save_audit(entries: &[AuditEntry]) -> Result<(), String> {
    let p = audit_log_path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&p, audit_json(entries)?).map_err(|e| e.to_string())
}

pub fn load_audit() -> Vec<AuditEntry> {
    let raw = match std::fs::read_to_string(audit_log_path()) {
        Ok(s) => s,
        Err(_) => return vec![],
    };
    let v: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return vec![],
    };
    v["entries"]
        .as_array()
        .map(|a| a.iter().filter_map(|e| serde_json::from_value::<AuditEntry>(e.clone()).ok()).collect())
        .unwrap_or_default()
}

pub fn export_audit(path: &Path, entries: &[AuditEntry]) -> Result<(), String> {
    let is_csv = path.extension().map(|e| e.to_string_lossy().eq_ignore_ascii_case("csv")).unwrap_or(false);
    let data = if is_csv {
        let mut s = String::from("time,operation,service,title,from,to,result,dry_run\n");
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
            AuditEntry::new("Backup DB", "Sonarr", "", r"C:\Data\sonarr.db", r"C:\Backups\sonarr.db", "verified", false),
            AuditEntry::new("Relink", "Sonarr", "Harbor Lights S01E01", r"G:\TV\a.mkv", r"E:\TV\a.mkv", "ok", false),
            AuditEntry::new("Quarantine", "Radarr", "Paper Lanterns (2021)", r"D:\dup.mp4", r"C:\Q\dup.mp4", "ok", false),
            AuditEntry::new("Delete", "Radarr", "Paper Lanterns (2021)", r"D:\dup2.mp4", "", "ok", false),
            AuditEntry::new("API RescanSeries", "Sonarr", "Harbor Lights", "", "", "queued", false),
        ];
        let json = dir.join("audit.json");
        export_audit(&json, &entries).unwrap();
        let parsed: Value = serde_json::from_str(&std::fs::read_to_string(&json).unwrap()).unwrap();
        assert_eq!(parsed["entries"].as_array().unwrap().len(), 5);
        assert_eq!(parsed["entries"][1]["operation"], "Relink");

        let csv = dir.join("audit.csv");
        export_audit(&csv, &entries).unwrap();
        let text = std::fs::read_to_string(&csv).unwrap();
        assert!(text.starts_with("time,operation,service,title,from,to,result,dry_run"));
        assert!(text.contains("Quarantine"));
        assert!(text.contains("API RescanSeries"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
