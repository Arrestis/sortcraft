//! Finds the TV and Movies folders on every drive. TV folders feed Sonarr, Movies
//! folders feed Radarr; Plex and Jellyfin look at both.

use crate::model::{pkey, MediaKind};
use std::path::{Path, PathBuf};

/// How deep below a drive root to look (D:\TV is 1, D:\Media\TV is 2, ...).
const MAX_DEPTH: usize = 4;
/// Network drives are slower: look less deep.
const MAX_DEPTH_REMOTE: usize = 2;

#[cfg(windows)]
mod win {
    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetLogicalDrives() -> u32;
        pub fn GetDriveTypeW(root: *const u16) -> u32;
    }
    pub const DRIVE_REMOVABLE: u32 = 2;
    pub const DRIVE_FIXED: u32 = 3;
    pub const DRIVE_REMOTE: u32 = 4;
}

/// Every drive worth searching: local, removable (USB) and mapped network drives.
/// Returns (root, is_network).
#[cfg(windows)]
pub fn search_roots() -> Vec<(String, bool)> {
    let mut out = vec![];
    let mask = unsafe { win::GetLogicalDrives() };
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + i as u8) as char);
        let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
        let t = unsafe { win::GetDriveTypeW(wide.as_ptr()) };
        if matches!(t, win::DRIVE_FIXED | win::DRIVE_REMOVABLE | win::DRIVE_REMOTE) && Path::new(&root).exists() {
            out.push((root, t == win::DRIVE_REMOTE));
        }
    }
    out
}

#[cfg(not(windows))]
pub fn search_roots() -> Vec<(String, bool)> {
    let mut out = vec![];
    for base in ["/mnt", "/media", "/Volumes"] {
        if let Ok(rd) = std::fs::read_dir(base) {
            for e in rd.flatten() {
                if e.path().is_dir() {
                    out.push((e.path().to_string_lossy().to_string(), false));
                }
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        out.push((home, false));
    }
    out
}

/// Folders never worth looking inside.
fn skip_dir(name: &str) -> bool {
    let n = name.to_lowercase();
    n.starts_with('$')
        || n.starts_with('.')
        || matches!(
            n.as_str(),
            "windows"
                | "program files"
                | "program files (x86)"
                | "programdata"
                | "appdata"
                | "system volume information"
                | "recovery"
                | "perflogs"
                | "msocache"
                | "node_modules"
                | "steamapps"
                | "sortcraft"
        )
}

/// Search every drive for TV / Movies folders. `skip` holds folders to stay out of
/// (SortCraft's own data and quarantine folders).
pub fn discover(skip: &[String]) -> (Vec<(String, MediaKind)>, Vec<String>) {
    let roots = search_roots();
    let mut found = vec![];
    for (root, remote) in &roots {
        let depth = if *remote { MAX_DEPTH_REMOTE } else { MAX_DEPTH };
        walk(Path::new(root), 0, depth, skip, &mut found);
    }
    (found, roots.into_iter().map(|r| r.0).collect())
}

fn walk(dir: &Path, depth: usize, max: usize, skip: &[String], found: &mut Vec<(String, MediaKind)>) {
    if depth >= max {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut subdirs: Vec<PathBuf> = vec![];
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if !ft.is_dir() || ft.is_symlink() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        let p = e.path();
        let ps = p.to_string_lossy().to_string();
        if skip_dir(&name) || skip.iter().any(|s| !s.is_empty() && pkey(s) == pkey(&ps)) {
            continue;
        }
        if let Some(kind) = MediaKind::from_folder_name(&name) {
            // A media folder: record it and don't look for more media folders inside it.
            found.push((ps, kind));
        } else {
            subdirs.push(p);
        }
    }
    for d in subdirs {
        walk(&d, depth + 1, max, skip, found);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_tv_and_movies_folders_and_skips_inside_them() {
        let base = std::env::temp_dir().join(format!("sortcraft-find-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        for d in [
            "Media/TV/Some Show/Season 01",
            "Media/Movies/Film (2020)",
            "Movies",
            "Other/Stuff",
            "Media/TV/Movies", // inside a TV folder: not a separate Movies folder
            "Windows/Movies",  // system folder: skipped
        ] {
            std::fs::create_dir_all(base.join(d)).unwrap();
        }
        let mut found = vec![];
        walk(&base, 0, 4, &[], &mut found);
        let mut names: Vec<(String, MediaKind)> = found
            .into_iter()
            .map(|(p, k)| (p[base.to_string_lossy().len() + 1..].replace('\\', "/"), k))
            .collect();
        names.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            names,
            vec![
                ("Media/Movies".to_string(), MediaKind::Movies),
                ("Media/TV".to_string(), MediaKind::Tv),
                ("Movies".to_string(), MediaKind::Movies),
            ]
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod live {
    /// Run by hand: `cargo test real_drive_search -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_drive_search() {
        let t = std::time::Instant::now();
        let (found, roots) = super::discover(&[]);
        println!("searched {:?} in {:?}", roots, t.elapsed());
        for (p, k) in found {
            println!("  {:?}  {p}", k);
        }
    }
}
