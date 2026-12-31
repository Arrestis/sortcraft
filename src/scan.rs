//! Library fetch, HDD scan and matching.

use crate::arr::Client;
use crate::model::*;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

const VIDEO_EXT: &[&str] = &[
    "mkv", "mp4", "avi", "m4v", "ts", "m2ts", "wmv", "mov", "mpg", "mpeg", "webm", "flv",
];

pub fn norm(s: &str) -> String {
    let mut out = String::new();
    let mut last_space = true;
    for ch in s.chars() {
        if ch == '\'' || ch == '’' {
            continue;
        }
        if ch == '&' {
            out.push_str(" and ");
            last_space = true;
            continue;
        }
        if ch.is_alphanumeric() {
            for c in ch.to_lowercase() {
                out.push(c);
            }
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    let t: String = out.split_whitespace().collect::<Vec<_>>().join(" ");
    t.strip_prefix("the ").map(|x| x.to_string()).unwrap_or(t)
}

fn is_year(t: &str) -> Option<i32> {
    if t.len() == 4 && t.chars().all(|c| c.is_ascii_digit()) {
        let y: i32 = t.parse().ok()?;
        if (1910..=2040).contains(&y) {
            return Some(y);
        }
    }
    None
}

fn strip_year(n: &str) -> Option<String> {
    let mut parts: Vec<&str> = n.split(' ').collect();
    if parts.len() > 1 && is_year(parts[parts.len() - 1]).is_some() {
        parts.pop();
        Some(parts.join(" "))
    } else {
        None
    }
}

/// Finds SxxEyy or NxNN; returns (season, episode, byte offset of the match).
pub fn parse_se(name: &str) -> Option<(i32, i32, usize)> {
    let b: Vec<char> = name.to_lowercase().chars().collect();
    let n = b.len();
    for i in 0..n {
        let boundary = i == 0 || !b[i - 1].is_alphanumeric();
        if !boundary {
            continue;
        }
        if b[i] == 's' {
            let mut j = i + 1;
            while j < n && b[j].is_ascii_digit() && j - i <= 2 {
                j += 1;
            }
            if j > i + 1 && j < n && b[j] == 'e' {
                let mut k = j + 1;
                while k < n && b[k].is_ascii_digit() && k - j <= 3 {
                    k += 1;
                }
                if k > j + 1 {
                    let s: i32 = b[i + 1..j].iter().collect::<String>().parse().ok()?;
                    let e: i32 = b[j + 1..k].iter().collect::<String>().parse().ok()?;
                    return Some((s, e, i));
                }
            }
        }
        if b[i].is_ascii_digit() {
            let mut j = i;
            while j < n && b[j].is_ascii_digit() && j - i < 2 {
                j += 1;
            }
            if j < n && b[j] == 'x' {
                let mut k = j + 1;
                while k < n && b[k].is_ascii_digit() && k - j <= 3 {
                    k += 1;
                }
                let end_ok = k == n || !b[k].is_alphanumeric();
                if k >= j + 3 && end_ok {
                    let s: i32 = b[i..j].iter().collect::<String>().parse().ok()?;
                    let e: i32 = b[j + 1..k].iter().collect::<String>().parse().ok()?;
                    return Some((s, e, i));
                }
            }
        }
    }
    None
}

pub fn parse_res(name: &str) -> i32 {
    let l = name.to_lowercase();
    if l.contains("2160p") || l.contains("4k") || l.contains("uhd") {
        2160
    } else if l.contains("1080") {
        1080
    } else if l.contains("720p") {
        720
    } else if l.contains("576p") {
        576
    } else if l.contains("480p") || l.contains("dvd") || l.contains("sdtv") {
        480
    } else {
        0
    }
}

pub fn quality_from_name(name: &str) -> String {
    let l = name.to_lowercase();
    let src = if l.contains("remux") {
        "Remux"
    } else if l.contains("bluray") || l.contains("blu-ray") || l.contains("bdrip") {
        "Bluray"
    } else if l.contains("web-dl") || l.contains("webdl") {
        "WEBDL"
    } else if l.contains("webrip") || l.contains("web") {
        "WEBRip"
    } else if l.contains("hdtv") {
        "HDTV"
    } else if l.contains("dvd") {
        "DVD"
    } else {
        ""
    };
    let r = parse_res(name);
    match (src, r) {
        ("", 0) => "Unknown".into(),
        ("", r) => format!("{r}p"),
        (s, 0) => s.into(),
        (s, r) => format!("{s}-{r}p"),
    }
}

/// Quality source rank used when a service does not report a numeric quality id.
pub fn quality_source_rank(q: &str) -> i32 {
    let l = q.to_lowercase();
    if l.contains("remux") {
        60
    } else if l.contains("bluray") || l.contains("blu-ray") || l.contains("bdrip") {
        50
    } else if l.contains("web-dl") || l.contains("webdl") {
        40
    } else if l.contains("webrip") || l.contains("web") {
        30
    } else if l.contains("hdtv") {
        20
    } else if l.contains("dvd") || l.contains("sdtv") {
        10
    } else {
        0
    }
}

fn res_from_quality(q: &str) -> i32 {
    let r = parse_res(q);
    if r == 0 && q.to_lowercase().contains("sd") {
        480
    } else {
        r
    }
}

struct DiskFile {
    path: String,
    /// TV or Movies folder the file was found in.
    kind: MediaKind,
    size: u64,
    se: Option<(i32, i32)>,
    series_cands: Vec<String>,
    movie_keys: Vec<(String, i32)>,
    res: i32,
    quality: String,
    quality_rank: i32,
}

/// Every plausible (title, year) split, so titles that contain a year-like number
/// (for example "Blade Runner 2049 (2017)") still match their library year.
fn title_years(stem: &str) -> Vec<(String, i32)> {
    let n = norm(stem);
    let toks: Vec<&str> = n.split(' ').collect();
    let mut out = vec![];
    for (i, t) in toks.iter().enumerate().skip(1) {
        if let Some(y) = is_year(t) {
            out.push((toks[..i].join(" "), y));
        }
    }
    out
}

fn analyse(path: &Path, size: u64, kind: MediaKind) -> DiskFile {
    let ps = path.to_string_lossy().to_string();
    let file = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let se = parse_se(&file);
    let mut series_cands = vec![];
    let push = |v: &mut Vec<String>, n: String| {
        if n.is_empty() || n.starts_with("season ") || n == "specials" {
            return;
        }
        if let Some(s) = strip_year(&n) {
            v.push(s);
        }
        v.push(n);
    };
    if let Some((_, _, off)) = se {
        let prefix: String = file.chars().take(off).collect();
        push(&mut series_cands, norm(&prefix));
    }
    let mut movie_keys = vec![];
    movie_keys.extend(title_years(&stem));
    for (depth, anc) in path.ancestors().skip(1).take(4).enumerate() {
        if let Some(name) = anc.file_name() {
            let name = name.to_string_lossy();
            if se.is_some() {
                push(&mut series_cands, norm(&name));
            }
            if depth == 0 {
                movie_keys.extend(title_years(&name));
            }
        }
    }
    let quality = quality_from_name(&file);
    DiskFile {
        path: ps,
        kind,
        size,
        se: se.map(|(s, e, _)| (s, e)),
        series_cands,
        movie_keys,
        res: parse_res(&file),
        quality_rank: quality_source_rank(&quality),
        quality,
    }
}

fn walk_drives(cfg: &Config, tx: &Tx) -> (Vec<DiskFile>, Vec<DriveInfo>, Vec<(Level, String)>) {
    let mut files = vec![];
    let mut infos = vec![];
    let mut banners = vec![];
    let q = pkey(&cfg.quarantine_dir);
    // Only the enabled TV / Movies folders are scanned.
    let folders: Vec<MediaFolder> = cfg.media_folders.iter().filter(|f| f.enabled).cloned().collect();
    let total = folders.len().max(1);
    for (di, mf) in folders.iter().enumerate() {
        let d = &mf.path;
        let what = format!("{} folder {d}", mf.kind.short());
        let mut info = DriveInfo {
            path: d.clone(),
            kind: Some(mf.kind),
            ..Default::default()
        };
        let root = Path::new(d);
        if !root.exists() {
            info.error = Some("Folder not found (drive offline, or folder moved/renamed)".into());
            tx.log(Level::Error, format!("{what} is offline or not found — skipped"));
            banners.push((
                Level::Warn,
                format!(
                    "{what} is offline or not found. Entries on it are reported as Missing."
                ),
            ));
            infos.push(info);
            continue;
        }
        info.online = true;
        tx.log(Level::Scan, format!("Scanning {} for video files…", what.to_lowercase()));
        let mut errors = 0usize;
        let walker = walkdir::WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                let n = e.file_name().to_string_lossy().to_lowercase();
                !(n == "$recycle.bin"
                    || n == "system volume information"
                    || (!q.is_empty() && pkey(&e.path().to_string_lossy()) == q))
            });
        for entry in walker {
            match entry {
                Ok(e) => {
                    if !e.file_type().is_file() {
                        continue;
                    }
                    let ext = e
                        .path()
                        .extension()
                        .map(|x| x.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    if !VIDEO_EXT.contains(&ext.as_str()) {
                        continue;
                    }
                    let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                    let name = e.file_name().to_string_lossy().to_lowercase();
                    if name.contains("sample") && size < 300_000_000 {
                        continue;
                    }
                    info.files += 1;
                    info.bytes += size;
                    files.push(analyse(e.path(), size, mf.kind));
                    if info.files % 250 == 0 {
                        tx.send(Msg::Progress(
                            0.35 + 0.4 * (di as f32 / total as f32),
                            format!("{d}: {} video files found", info.files),
                        ));
                    }
                }
                Err(err) => {
                    errors += 1;
                    if errors <= 5 {
                        tx.log(Level::Warn, format!("Read error on {d}: {err}"));
                    }
                    if !root.exists() {
                        break;
                    }
                }
            }
        }
        if !root.exists() {
            let msg =
                format!("{what} disconnected during the scan — results for it are incomplete");
            tx.log(Level::Error, msg.clone());
            banners.push((Level::Error, msg.clone()));
            info.online = false;
            info.error = Some("Disconnected mid-scan".into());
        } else if errors > 0 {
            info.error = Some(format!("{errors} folders could not be read"));
        }
        tx.log(
            Level::Scan,
            format!(
                "{d}: {} video files, {}",
                info.files,
                human_size(info.bytes)
            ),
        );
        infos.push(info);
    }
    (files, infos, banners)
}

struct LSeries {
    id: i64,
    title: String,
    year: i64,
    path: String,
    norm: String,
}
struct LEpFile {
    series_id: i64,
    season: i32,
    ep: i32,
    file_id: i64,
    path: String,
    size: u64,
    quality: String,
    quality_rank: i32,
}
struct LEp {
    series_id: i64,
    season: i32,
    ep: i32,
}
struct LMovie {
    id: i64,
    title: String,
    year: i32,
    path: String,
    norm: String,
    file: Option<(i64, String, u64, String, i32)>,
}

fn qname(v: &Value) -> String {
    v["quality"]["quality"]["name"]
        .as_str()
        .unwrap_or("Unknown")
        .to_string()
}

fn qrank(v: &Value) -> i32 {
    let id = v["quality"]["quality"]["id"].as_i64().unwrap_or(0) as i32;
    if id > 0 {
        id
    } else {
        quality_source_rank(&qname(v))
    }
}

/// Maps each quality name to its position in the Sonarr/Radarr quality profiles.
/// Earlier entries in a profile rank higher; the numeric quality id breaks ties.
fn profile_ranks(v: &Value) -> HashMap<String, i32> {
    let mut map: HashMap<String, i32> = HashMap::new();
    let Some(profiles) = v.as_array() else {
        return map;
    };
    for p in profiles {
        let mut pos = 0i32;
        let mut add = |name: &str, id: i32, pos: i32| {
            let rank = (1000 - pos).max(1) * 100 + id;
            map.entry(name.to_string())
                .and_modify(|e| *e = (*e).max(rank))
                .or_insert(rank);
        };
        for item in p["items"].as_array().into_iter().flatten() {
            let nested = item["items"].as_array();
            let has_nested = nested.map(|s| !s.is_empty()).unwrap_or(false);
            if has_nested {
                for sub in nested.unwrap() {
                    if let Some(name) = sub["quality"]["name"].as_str() {
                        add(name, sub["quality"]["id"].as_i64().unwrap_or(0) as i32, pos);
                    }
                    pos += 1;
                }
            } else if let Some(name) = item["quality"]["name"].as_str() {
                add(
                    name,
                    item["quality"]["id"].as_i64().unwrap_or(0) as i32,
                    pos,
                );
                pos += 1;
            }
        }
    }
    map
}

fn roots(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|r| r["path"].as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

fn quick_hash(path: &str, size: u64) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; 1 << 20];
    let n = f.read(&mut buf).ok()?;
    let mut h = Sha256::new();
    h.update(&buf[..n]);
    h.update(size.to_le_bytes());
    let d = h.finalize();
    Some(d.iter().take(8).map(|b| format!("{b:02x}")).collect())
}

fn drive_root(p: &str) -> Option<String> {
    let c: Vec<char> = p.chars().collect();
    if c.len() >= 2 && c[1] == ':' {
        Some(format!("{}:\\", c[0].to_ascii_uppercase()))
    } else {
        None
    }
}

fn series_folder(file: &str, series_norm: &str) -> String {
    let p = Path::new(file);
    for anc in p.ancestors().skip(1) {
        if let Some(n) = anc.file_name() {
            let nn = norm(&n.to_string_lossy());
            if nn == series_norm || strip_year(&nn).as_deref() == Some(series_norm) {
                return anc.to_string_lossy().into();
            }
        }
    }
    let parent = p.parent().unwrap_or(p);
    let pn = parent
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if pn.starts_with("season") || pn == "specials" {
        parent.parent().unwrap_or(parent).to_string_lossy().into()
    } else {
        parent.to_string_lossy().into()
    }
}

fn movie_folder(file: &str) -> String {
    Path::new(file)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn missing_note(path: &str) -> String {
    match drive_root(path) {
        Some(r) if !Path::new(&r).exists() => format!("Drive {r} is offline"),
        _ => "File not found on any selected drive".into(),
    }
}

pub fn run(cfg: Config, sel: [bool; 4], tx: Tx) -> Result<ScanOutput, String> {
    let (use_s, use_r) = (sel[0], sel[1]);
    let mut banners: Vec<(Level, String)> = vec![];
    let mut counts = LibCounts::default();
    let mut series: Vec<LSeries> = vec![];
    let mut efiles: Vec<LEpFile> = vec![];
    let mut missing_eps: Vec<LEp> = vec![];
    let mut movies: Vec<LMovie> = vec![];
    let mut s_ok = false;
    let mut r_ok = false;

    // ---- 1. Sonarr
    if use_s {
        tx.send(Msg::Progress(0.02, "Fetching Sonarr library…".into()));
        if !cfg.configured(Service::Sonarr) {
            banners.push((
                Level::Warn,
                "Sonarr is selected but has no URL / API key — open Settings.".into(),
            ));
        } else {
            let c = Client::new(Service::Sonarr, &cfg.sonarr_url, &cfg.sonarr_key);
            match c.get("series", &tx) {
                Err(e) => banners.push((Level::Error, format!("Sonarr API unreachable: {e}"))),
                Ok(list) => {
                    s_ok = true;
                    counts.sonarr_roots = c
                        .get("rootfolder", &tx)
                        .map(|v| roots(&v))
                        .unwrap_or_default();
                    let s_qmap = c
                        .get("qualityprofile", &tx)
                        .map(|v| profile_ranks(&v))
                        .unwrap_or_default();
                    let arr = list.as_array().cloned().unwrap_or_default();
                    let now = chrono::Utc::now().to_rfc3339();
                    for (i, s) in arr.iter().enumerate() {
                        let id = s["id"].as_i64().unwrap_or(0);
                        let title = s["title"].as_str().unwrap_or("?").to_string();
                        tx.send(Msg::Progress(
                            0.02 + 0.18 * (i as f32 / arr.len().max(1) as f32),
                            format!("Sonarr: {title}"),
                        ));
                        let mut file_eps: HashMap<i64, (i32, i32)> = HashMap::new();
                        if let Ok(eps) = c.get(&format!("episode?seriesId={id}"), &tx) {
                            for e in eps.as_array().cloned().unwrap_or_default() {
                                let sn = e["seasonNumber"].as_i64().unwrap_or(0) as i32;
                                let en = e["episodeNumber"].as_i64().unwrap_or(0) as i32;
                                let fid = e["episodeFileId"].as_i64().unwrap_or(0);
                                if e["hasFile"].as_bool().unwrap_or(false) && fid > 0 {
                                    file_eps.entry(fid).or_insert((sn, en));
                                } else if e["monitored"].as_bool().unwrap_or(false)
                                    && sn > 0
                                    && e["airDateUtc"]
                                        .as_str()
                                        .map(|d| d < now.as_str())
                                        .unwrap_or(false)
                                {
                                    missing_eps.push(LEp {
                                        series_id: id,
                                        season: sn,
                                        ep: en,
                                    });
                                }
                            }
                        }
                        if let Ok(files) = c.get(&format!("episodefile?seriesId={id}"), &tx) {
                            for f in files.as_array().cloned().unwrap_or_default() {
                                let fid = f["id"].as_i64().unwrap_or(0);
                                let (sn, en) = file_eps
                                    .get(&fid)
                                    .cloned()
                                    .unwrap_or((f["seasonNumber"].as_i64().unwrap_or(0) as i32, 0));
                                let path =
                                    f["path"].as_str().map(String::from).unwrap_or_else(|| {
                                        format!(
                                            "{}\\{}",
                                            s["path"].as_str().unwrap_or(""),
                                            f["relativePath"].as_str().unwrap_or("")
                                        )
                                    });
                                let quality = qname(&f);
                                let quality_rank =
                                    s_qmap.get(&quality).copied().unwrap_or_else(|| qrank(&f));
                                efiles.push(LEpFile {
                                    series_id: id,
                                    season: sn,
                                    ep: en,
                                    file_id: fid,
                                    path,
                                    size: f["size"].as_u64().unwrap_or(0),
                                    quality,
                                    quality_rank,
                                });
                            }
                        }
                        series.push(LSeries {
                            id,
                            norm: norm(&title),
                            title,
                            year: s["year"].as_i64().unwrap_or(0),
                            path: s["path"].as_str().unwrap_or("").to_string(),
                        });
                    }
                    counts.series = series.len();
                    counts.episode_files = efiles.len();
                    tx.log(
                        Level::Ok,
                        format!(
                            "Sonarr: {} series, {} episode files, {} root folders",
                            series.len(),
                            efiles.len(),
                            counts.sonarr_roots.len()
                        ),
                    );
                }
            }
        }
    }

    // ---- 1b. Radarr
    if use_r {
        tx.send(Msg::Progress(0.22, "Fetching Radarr library…".into()));
        if !cfg.configured(Service::Radarr) {
            banners.push((
                Level::Warn,
                "Radarr is selected but has no URL / API key — open Settings.".into(),
            ));
        } else {
            let c = Client::new(Service::Radarr, &cfg.radarr_url, &cfg.radarr_key);
            match c.get("movie", &tx) {
                Err(e) => banners.push((Level::Error, format!("Radarr API unreachable: {e}"))),
                Ok(list) => {
                    r_ok = true;
                    counts.radarr_roots = c
                        .get("rootfolder", &tx)
                        .map(|v| roots(&v))
                        .unwrap_or_default();
                    let r_qmap = c
                        .get("qualityprofile", &tx)
                        .map(|v| profile_ranks(&v))
                        .unwrap_or_default();
                    for m in list.as_array().cloned().unwrap_or_default() {
                        let title = m["title"].as_str().unwrap_or("?").to_string();
                        let mpath = m["path"].as_str().unwrap_or("").to_string();
                        let file = if m["hasFile"].as_bool().unwrap_or(false)
                            || m["movieFile"].is_object()
                        {
                            let f = &m["movieFile"];
                            if f.is_object() {
                                let p = f["path"].as_str().map(String::from).unwrap_or_else(|| {
                                    format!(
                                        "{}\\{}",
                                        mpath,
                                        f["relativePath"].as_str().unwrap_or("")
                                    )
                                });
                                let quality = qname(f);
                                let quality_rank =
                                    r_qmap.get(&quality).copied().unwrap_or_else(|| qrank(f));
                                Some((
                                    f["id"].as_i64().unwrap_or(0),
                                    p,
                                    f["size"].as_u64().unwrap_or(0),
                                    quality,
                                    quality_rank,
                                ))
                            } else {
                                None
                            }
                        } else {
                            None
                        };
                        movies.push(LMovie {
                            id: m["id"].as_i64().unwrap_or(0),
                            norm: norm(&title),
                            title,
                            year: m["year"].as_i64().unwrap_or(0) as i32,
                            path: mpath,
                            file,
                        });
                    }
                    counts.movies = movies.len();
                    counts.movie_files = movies.iter().filter(|m| m.file.is_some()).count();
                    tx.log(
                        Level::Ok,
                        format!(
                            "Radarr: {} movies, {} movie files, {} root folders",
                            counts.movies,
                            counts.movie_files,
                            counts.radarr_roots.len()
                        ),
                    );
                }
            }
        }
    }

    // ---- 1c. Plex / Jellyfin
    let mut media: Vec<(Service, Vec<crate::media::Library>, Vec<crate::media::MediaItem>)> = vec![];
    for (svc, on) in [(Service::Plex, sel[2]), (Service::Jellyfin, sel[3])] {
        if !on {
            continue;
        }
        tx.send(Msg::Progress(0.28, format!("Fetching {} libraries…", svc.name())));
        if !cfg.configured(svc) {
            banners.push((
                Level::Warn,
                format!("{} is selected but has no URL / {} — open Settings.", svc.name(), svc.key_label()),
            ));
            continue;
        }
        let c = crate::media::MediaClient::new(svc, cfg.url(svc), cfg.key(svc));
        match c.libraries(&tx) {
            Err(e) => banners.push((Level::Error, format!("{} unreachable: {e}", svc.name()))),
            Ok(libs) => {
                let mut items = vec![];
                for l in &libs {
                    tx.send(Msg::Progress(0.3, format!("{}: {}", svc.name(), l.name)));
                    match c.items(l, &tx) {
                        Ok(v) => items.extend(v),
                        Err(e) => banners.push((
                            Level::Error,
                            format!("{} library '{}' could not be read: {e}", svc.name(), l.name),
                        )),
                    }
                    for loc in &l.locations {
                        if !Path::new(loc).exists() {
                            banners.push((
                                Level::Warn,
                                format!("{} library '{}' folder {loc} is offline or moved.", svc.name(), l.name),
                            ));
                        }
                    }
                }
                let names: Vec<String> = libs
                    .iter()
                    .flat_map(|l| l.locations.iter().map(move |loc| format!("{} — {loc}", l.name)))
                    .collect();
                if svc == Service::Plex {
                    counts.plex_items = items.len();
                    counts.plex_libs = names;
                } else {
                    counts.jellyfin_items = items.len();
                    counts.jellyfin_libs = names;
                }
                tx.log(
                    Level::Ok,
                    format!("{}: {} libraries, {} media files", svc.name(), libs.len(), items.len()),
                );
                media.push((svc, libs, items));
            }
        }
    }

    if !s_ok && !r_ok && media.is_empty() {
        if banners.is_empty() {
            return Err("No service selected.".into());
        }
        return Err(banners
            .iter()
            .map(|b| b.1.clone())
            .collect::<Vec<_>>()
            .join("  •  "));
    }

    // ---- 2. Drives
    if cfg.folders_of(None).is_empty() {
        banners.push((
            Level::Warn,
            "No TV or Movies folders yet — use Settings > Media folders to search the drives or add one.".into(),
        ));
    } else {
        if use_s && cfg.folders_of(Some(MediaKind::Tv)).is_empty() {
            banners.push((Level::Warn, "Sonarr is selected but there is no TV folder to look in.".into()));
        }
        if use_r && cfg.folders_of(Some(MediaKind::Movies)).is_empty() {
            banners.push((Level::Warn, "Radarr is selected but there is no Movies folder to look in.".into()));
        }
    }
    tx.send(Msg::Progress(0.35, "Scanning drives…".into()));
    let (disk, drives, dbanners) = walk_drives(&cfg, &tx);
    banners.extend(dbanners);
    let interrupted: Vec<String> = drives
        .iter()
        .filter(|d| d.error.as_deref() == Some("Disconnected mid-scan"))
        .map(|d| d.path.clone())
        .collect();

    // ---- 3. Matching
    tx.send(Msg::Progress(0.8, "Matching files to library…".into()));
    let series_norms: HashSet<String> = series.iter().map(|s| s.norm.clone()).collect();
    let mut ep_index: HashMap<(String, i32, i32), Vec<usize>> = HashMap::new();
    let mut mv_index: HashMap<(String, i32), Vec<usize>> = HashMap::new();
    for (i, f) in disk.iter().enumerate() {
        // TV folders feed Sonarr, Movies folders feed Radarr.
        if f.kind == MediaKind::Tv {
            if let Some((s, e)) = f.se {
                let mut seen = HashSet::new();
                for c in &f.series_cands {
                    if series_norms.contains(c) && seen.insert(c.clone()) {
                        ep_index.entry((c.clone(), s, e)).or_default().push(i);
                    }
                }
            }
        } else if f.se.is_none() {
            let mut seen = HashSet::new();
            for k in &f.movie_keys {
                if seen.insert(k.clone()) {
                    mv_index.entry(k.clone()).or_default().push(i);
                }
            }
        }
    }
    let sid: HashMap<i64, &LSeries> = series.iter().map(|s| (s.id, s)).collect();
    let mut rows: Vec<Row> = vec![];
    let in_roots =
        |p: &str, roots: &[String]| roots.is_empty() || roots.iter().any(|r| path_under(p, r));

    // build rows for one library item given the DB file (optional) and disk candidates
    struct Item<'a> {
        service: Service,
        title: String,
        detail: String,
        item_id: i64,
        item_path: String,
        file: Option<(i64, &'a str, u64, &'a str, i32)>,
        cands: Vec<usize>,
        group: String,
        folder: Box<dyn Fn(&str) -> String + 'a>,
        roots: &'a [String],
    }
    let emit = |it: Item, rows: &mut Vec<Row>| {
        let mut base = Row::new(it.service, &it.title, &it.detail);
        base.item_id = it.item_id;
        base.item_path = it.item_path.clone();
        let cur_exists = it.file.map(|f| Path::new(f.1).exists()).unwrap_or(false);
        if let Some((fid, p, size, q, qr)) = it.file {
            base.file_id = Some(fid);
            base.current_path = p.to_string();
            base.size = size;
            base.quality = q.to_string();
            base.res = res_from_quality(q);
            base.quality_rank = qr;
        } else {
            base.current_path = "(no file in library)".into();
        }
        let cur_key = pkey(&base.current_path);
        let mut cands: Vec<(String, u64, String, i32, i32)> = vec![];
        if cur_exists {
            cands.push((
                base.current_path.clone(),
                base.size,
                base.quality.clone(),
                base.res,
                base.quality_rank,
            ));
        }
        for &i in &it.cands {
            let d = &disk[i];
            if pkey(&d.path) != cur_key && !cands.iter().any(|c| pkey(&c.0) == pkey(&d.path)) {
                cands.push((
                    d.path.clone(),
                    d.size,
                    d.quality.clone(),
                    d.res,
                    d.quality_rank,
                ));
            }
        }
        if cands.len() > 1 {
            for (p, size, q, res, qr) in cands {
                let mut r = base.clone();
                r.status = Status::Duplicate;
                r.on_disk = true;
                r.size = size;
                r.quality = q;
                r.res = res;
                r.quality_rank = qr;
                r.new_item_path = Some((it.folder)(&p));
                r.hash = quick_hash(&p, size);
                r.found_path = Some(p);
                r.group = Some(it.group.clone());
                rows.push(r);
            }
        } else if cur_exists {
            let mut r = base;
            r.on_disk = true;
            if !in_roots(&r.current_path, it.roots) {
                r.action = Action::ManualReview;
                r.note = "Path is outside the configured root folders".into();
            } else {
                r.note = "File present at library path".into();
            }
            rows.push(r);
        } else if let Some((p, size, q, res, qr)) = cands.pop() {
            let mut r = base;
            r.status = Status::Relink;
            r.on_disk = true;
            if r.size > 0 && r.size == size {
                r.note = "Matched by title + episode/year, size identical".into();
            } else if r.size > 0 {
                r.note = format!(
                    "Matched by title + episode/year (size differs: {})",
                    human_size(size)
                );
            } else {
                r.note = "Found on disk but not imported".into();
            }
            r.size = size;
            if r.quality.is_empty() {
                r.quality = q;
                r.res = res;
            }
            if r.quality_rank == 0 {
                r.quality_rank = qr;
            }
            r.new_item_path = Some((it.folder)(&p));
            r.found_path = Some(p);
            r.action = Action::Relink;
            r.selected = true;
            rows.push(r);
        } else if it.file.is_some() {
            let mut r = base;
            r.status = Status::Missing;
            r.note = missing_note(&r.current_path);
            r.action = Action::ManualReview;
            rows.push(r);
        }
    };

    for f in &efiles {
        let Some(s) = sid.get(&f.series_id) else {
            continue;
        };
        let cands = ep_index
            .get(&(s.norm.clone(), f.season, f.ep))
            .cloned()
            .unwrap_or_default();
        let sn = s.norm.clone();
        emit(
            Item {
                service: Service::Sonarr,
                title: s.title.clone(),
                detail: format!("S{:02}E{:02}", f.season, f.ep),
                item_id: s.id,
                item_path: s.path.clone(),
                file: Some((f.file_id, &f.path, f.size, &f.quality, f.quality_rank)),
                cands,
                group: format!("S{}-{}-{}", s.id, f.season, f.ep),
                folder: Box::new(move |p| series_folder(p, &sn)),
                roots: &counts.sonarr_roots,
            },
            &mut rows,
        );
    }
    for e in &missing_eps {
        let Some(s) = sid.get(&e.series_id) else {
            continue;
        };
        let Some(cands) = ep_index.get(&(s.norm.clone(), e.season, e.ep)).cloned() else {
            continue;
        };
        let sn = s.norm.clone();
        emit(
            Item {
                service: Service::Sonarr,
                title: s.title.clone(),
                detail: format!("S{:02}E{:02}", e.season, e.ep),
                item_id: s.id,
                item_path: s.path.clone(),
                file: None,
                cands,
                group: format!("S{}-{}-{}", s.id, e.season, e.ep),
                folder: Box::new(move |p| series_folder(p, &sn)),
                roots: &counts.sonarr_roots,
            },
            &mut rows,
        );
    }
    for m in &movies {
        let mut cands = mv_index
            .get(&(m.norm.clone(), m.year))
            .cloned()
            .unwrap_or_default();
        if cands.is_empty() {
            if let Some(n) = strip_year(&m.norm) {
                cands = mv_index.get(&(n, m.year)).cloned().unwrap_or_default();
            }
        }
        if m.file.is_none() && cands.is_empty() {
            continue;
        }
        emit(
            Item {
                service: Service::Radarr,
                title: m.title.clone(),
                detail: if m.year > 0 {
                    format!("({})", m.year)
                } else {
                    String::new()
                },
                item_id: m.id,
                item_path: m.path.clone(),
                file: m
                    .file
                    .as_ref()
                    .map(|f| (f.0, f.1.as_str(), f.2, f.3.as_str(), f.4)),
                cands,
                group: format!("M{}", m.id),
                folder: Box::new(movie_folder),
                roots: &counts.radarr_roots,
            },
            &mut rows,
        );
    }

    // library-level duplicates (same title + year added more than once)
    let mut seen_s: HashMap<(String, i64), Vec<&LSeries>> = HashMap::new();
    for s in &series {
        seen_s.entry((s.norm.clone(), s.year)).or_default().push(s);
    }
    for group in seen_s.values().filter(|g| g.len() > 1) {
        let ids = group
            .iter()
            .map(|s| s.id.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        for s in group {
            let mut r = Row::new(Service::Sonarr, &s.title, "series entry");
            r.status = Status::Duplicate;
            r.current_path = s.path.clone();
            r.item_id = s.id;
            r.action = Action::ManualReview;
            r.note = format!(
                "Series added {} times (ids {ids}) — remove the extra entries in Sonarr",
                group.len()
            );
            rows.push(r);
        }
    }
    let mut seen_m: HashMap<(String, i32), Vec<&LMovie>> = HashMap::new();
    for m in &movies {
        seen_m.entry((m.norm.clone(), m.year)).or_default().push(m);
    }
    for group in seen_m.values().filter(|g| g.len() > 1) {
        let ids = group
            .iter()
            .map(|m| m.id.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        for m in group {
            let mut r = Row::new(Service::Radarr, &m.title, &format!("({})", m.year));
            r.status = Status::Duplicate;
            r.current_path = m.path.clone();
            r.item_id = m.id;
            r.action = Action::ManualReview;
            r.note = format!(
                "Movie added {} times (ids {ids}) — remove the extra entries in Radarr",
                group.len()
            );
            rows.push(r);
        }
    }

    // ---- media servers: match each file by name on the scanned drives
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, f) in disk.iter().enumerate() {
        if let Some(n) = Path::new(&f.path).file_name() {
            by_name.entry(n.to_string_lossy().to_lowercase()).or_default().push(i);
        }
    }
    let arr_paths: HashSet<String> = rows
        .iter()
        .flat_map(|r| [pkey(&r.current_path), pkey(r.target_file())])
        .collect();
    for (svc, libs, items) in &media {
        let mut mrows = media_rows(*svc, libs, items, &disk, &by_name);
        // Copies Sonarr/Radarr already track are cleaned up through those rows.
        mrows.retain(|r| r.group.is_none() || !arr_paths.contains(&pkey(r.target_file())));
        let mut gcount: HashMap<String, usize> = HashMap::new();
        for r in &mrows {
            if let Some(g) = &r.group {
                *gcount.entry(g.clone()).or_default() += 1;
            }
        }
        mrows.retain(|r| r.group.as_ref().map(|g| gcount[g] > 1).unwrap_or(true));
        rows.extend(mrows);
    }

    finalize(&mut rows, &interrupted);
    consolidate(&mut rows, &cfg.rules);
    tx.send(Msg::Progress(1.0, "Scan complete".into()));
    Ok(ScanOutput {
        rows,
        drives,
        counts,
        banners,
    })
}

/// Rows for one media server: relinks for files that moved, duplicates for files that
/// exist more than once, and missing files. Files that are fine are only counted.
fn media_rows(
    svc: Service,
    libs: &[crate::media::Library],
    items: &[crate::media::MediaItem],
    disk: &[DiskFile],
    by_name: &HashMap<String, Vec<usize>>,
) -> Vec<Row> {
    use crate::media::{location_of, new_location};
    let mut rows = vec![];
    let lib_by_id: HashMap<&str, &crate::media::Library> = libs.iter().map(|l| (l.id.as_str(), l)).collect();
    // votes: (library id, old folder) -> new folder -> count
    let mut votes: HashMap<(String, String), HashMap<String, usize>> = HashMap::new();
    let mut seen_paths: HashSet<String> = HashSet::new();
    for it in items {
        if !seen_paths.insert(pkey(&it.path)) {
            continue;
        }
        let Some(lib) = lib_by_id.get(it.library_id.as_str()) else { continue };
        let loc = location_of(&it.path, &lib.locations).cloned().unwrap_or_default();
        let name = Path::new(&it.path)
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let cur_exists = Path::new(&it.path).exists();
        let cands: Vec<&DiskFile> = by_name
            .get(&name)
            .map(|v| v.iter().map(|&i| &disk[i]).filter(|d| pkey(&d.path) != pkey(&it.path)).collect())
            .unwrap_or_default();
        let mut base = Row::new(svc, &it.title, &it.detail);
        base.library = it.library.clone();
        base.library_id = it.library_id.clone();
        base.item_id = it.library_id.parse::<i64>().unwrap_or(0);
        base.item_path = loc.clone();
        base.current_path = it.path.clone();
        base.size = it.size;
        base.quality = quality_from_name(&name);
        base.res = parse_res(&name);
        base.quality_rank = quality_source_rank(&base.quality);
        if cur_exists && !cands.is_empty() {
            let group = format!("{}-{}-{}", svc.name(), it.library_id, it.key);
            let mut all: Vec<(String, u64)> = vec![(it.path.clone(), it.size)];
            all.extend(cands.iter().map(|d| (d.path.clone(), d.size)));
            for (p, size) in all {
                let mut r = base.clone();
                r.status = Status::Duplicate;
                r.on_disk = true;
                r.size = size;
                r.hash = quick_hash(&p, size);
                r.found_path = Some(p);
                r.group = Some(group.clone());
                r.note = format!("{} library '{}' — same file found on more than one drive", svc.name(), it.library);
                rows.push(r);
            }
        } else if cur_exists {
            continue; // fine
        } else if let Some(d) = cands
            .iter()
            .find(|d| it.size > 0 && d.size == it.size)
            .or_else(|| cands.first())
        {
            let mut r = base;
            r.status = Status::Relink;
            r.on_disk = true;
            r.found_path = Some(d.path.clone());
            if r.size == 0 {
                r.size = d.size;
            }
            match new_location(&it.path, &loc, &d.path) {
                Some(nl) if !loc.is_empty() => {
                    *votes
                        .entry((it.library_id.clone(), loc.clone()))
                        .or_default()
                        .entry(nl.clone())
                        .or_default() += 1;
                    r.note = format!("{} library '{}': folder {} -> {}", svc.name(), it.library, loc, nl);
                    r.new_item_path = Some(nl);
                    r.action = Action::Relink;
                    r.selected = true;
                }
                _ => {
                    r.note = format!("Found on disk under a different folder layout — add the folder to '{}' manually", it.library);
                    r.action = Action::ManualReview;
                }
            }
            rows.push(r);
        } else {
            let mut r = base;
            r.status = Status::Missing;
            r.note = missing_note(&it.path);
            r.action = Action::ManualReview;
            rows.push(r);
        }
    }
    // Each old library folder moves to one new folder: the one most files agree on.
    let winners: HashMap<(String, String), String> = votes
        .into_iter()
        .filter_map(|(k, v)| v.into_iter().max_by_key(|(_, n)| *n).map(|(p, _)| (k, p)))
        .collect();
    for r in rows.iter_mut().filter(|r| r.action == Action::Relink) {
        let lib_key = (r.library_id.clone(), r.item_path.clone());
        if let (Some(w), Some(n)) = (winners.get(&lib_key), &r.new_item_path) {
            if pkey(w) != pkey(n) {
                r.action = Action::ManualReview;
                r.selected = false;
                r.note = format!("Most files of '{}' moved to {w}; this one is elsewhere — review manually", r.library);
            }
        }
    }
    rows
}

/// Conflicting relink targets and drives that vanished mid-scan.
pub fn finalize(rows: &mut [Row], interrupted: &[String]) {
    let mut targets: HashMap<(Service, i64), HashSet<String>> = HashMap::new();
    for r in rows.iter() {
        if r.status == Status::Relink {
            if let Some(p) = &r.new_item_path {
                targets
                    .entry((r.service, r.item_id))
                    .or_default()
                    .insert(pkey(p));
            }
        }
    }
    for r in rows.iter_mut() {
        if r.status == Status::Relink
            && targets
                .get(&(r.service, r.item_id))
                .map(|s| s.len() > 1)
                .unwrap_or(false)
        {
            r.action = Action::ManualReview;
            r.selected = false;
            r.note =
                "Episodes of this series were found in more than one folder — pick one manually"
                    .into();
        }
        for d in interrupted {
            if path_under(r.target_file(), d) || path_under(&r.current_path, d) {
                r.error = Some(format!("{d} disconnected during the scan"));
                r.action = Action::ManualReview;
                r.selected = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parsing() {
        assert_eq!(
            parse_se("Show.Name.S01E17.720p.mkv").map(|x| (x.0, x.1)),
            Some((1, 17))
        );
        assert_eq!(
            parse_se("Show Name - 3x05 - Title.mkv").map(|x| (x.0, x.1)),
            Some((3, 5))
        );
        assert_eq!(parse_se("Movie.2019.1080p.mkv"), None);
        assert_eq!(norm("The Grey's Anatomy & Co."), "greys anatomy and co");
        assert!(title_years("Glass.Meridian.2019.1080p.BluRay")
            .contains(&("glass meridian".to_string(), 2019)));
        assert!(title_years("Blade.Runner.2049.2017.1080p.BluRay")
            .contains(&("blade runner 2049".to_string(), 2017)));
        let f = analyse(
            Path::new(
                r"E:\TV\Harbor Lights (2020)\Season 01\Harbor.Lights.S01E02.1080p.WEB-DL.mkv",
            ),
            5,
            MediaKind::Tv,
        );
        assert!(f.series_cands.contains(&"harbor lights".to_string()));
        assert_eq!(f.kind, MediaKind::Tv);
        assert_eq!(
            series_folder(
                r"E:\TV\Harbor Lights\Season 01\x.S01E01.mkv",
                "harbor lights"
            ),
            r"E:\TV\Harbor Lights"
        );
        assert_eq!(quality_from_name("a.2160p.WEB-DL.mkv"), "WEBDL-2160p");
    }

    #[test]
    fn quality_profile_order_is_used_for_ranking() {
        let profiles = serde_json::json!([
            {"name": "Any", "items": [
                {"quality": {"id": 31, "name": "Bluray-2160p"}, "items": []},
                {"quality": {"id": 13, "name": "HDTV-720p"}, "items": []}
            ]}
        ]);
        let ranks = profile_ranks(&profiles);
        assert!(ranks["Bluray-2160p"] > ranks["HDTV-720p"]);
        assert!(quality_source_rank("Remux-2160p") > quality_source_rank("WEBRip-1080p"));
    }
}
