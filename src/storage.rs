//! Picks where SortCraft keeps its own data (backups, quarantine, audit log, exports).
//! Instead of the C: system drive, the fixed drive with the most free space is used,
//! always inside a "SortCraft" folder — never the root of a drive.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct DriveSpace {
    /// e.g. "E:\"
    pub root: String,
    pub free: u64,
    pub total: u64,
}

#[cfg(windows)]
mod win {
    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetLogicalDrives() -> u32;
        pub fn GetDriveTypeW(root: *const u16) -> u32;
        pub fn GetDiskFreeSpaceExW(
            dir: *const u16,
            free_to_caller: *mut u64,
            total: *mut u64,
            total_free: *mut u64,
        ) -> i32;
    }
    pub const DRIVE_FIXED: u32 = 3;
}

/// Every local fixed drive with its free and total space.
#[cfg(windows)]
pub fn fixed_drives() -> Vec<DriveSpace> {
    let mut out = vec![];
    let mask = unsafe { win::GetLogicalDrives() };
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + i as u8) as char);
        let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
        if unsafe { win::GetDriveTypeW(wide.as_ptr()) } != win::DRIVE_FIXED {
            continue;
        }
        let (mut free, mut total, mut tfree) = (0u64, 0u64, 0u64);
        let ok = unsafe { win::GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, &mut tfree) };
        if ok != 0 && total > 0 {
            out.push(DriveSpace { root, free, total });
        }
    }
    out
}

#[cfg(not(windows))]
pub fn fixed_drives() -> Vec<DriveSpace> {
    vec![]
}

/// The fixed drive with the most free space.
pub fn best_drive() -> Option<DriveSpace> {
    fixed_drives().into_iter().max_by_key(|d| d.free)
}

/// Data folder on the drive with the most free space, e.g. "E:\SortCraft".
pub fn auto_data_root() -> PathBuf {
    match best_drive() {
        Some(d) => PathBuf::from(d.root).join("SortCraft"),
        None => crate::model::app_dir(),
    }
}

/// True when the path is a bare drive root such as "C:\" or "C:".
pub fn is_drive_root(p: &str) -> bool {
    let t = p.trim().trim_end_matches(['\\', '/']);
    t.is_empty() || (t.len() == 2 && t.ends_with(':'))
}

/// Drive root ("E:\") a path lives on, if it has a drive letter.
pub fn drive_of(p: &str) -> Option<String> {
    let b = p.trim().as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        Some(format!("{}:\\", (b[0] as char).to_ascii_uppercase()))
    } else {
        None
    }
}

/// Free space on the drive a path lives on.
pub fn free_for(p: &str, drives: &[DriveSpace]) -> Option<u64> {
    let d = drive_of(p)?;
    drives.iter().find(|x| x.root.eq_ignore_ascii_case(&d)).map(|x| x.free)
}

pub fn drive_exists(p: &str) -> bool {
    match drive_of(p) {
        Some(d) => Path::new(&d).exists(),
        None => !p.trim().is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roots_are_detected() {
        assert!(is_drive_root("C:\\"));
        assert!(is_drive_root("c:"));
        assert!(is_drive_root(""));
        assert!(!is_drive_root("E:\\SortCraft"));
        assert_eq!(drive_of("e:\\x").as_deref(), Some("E:\\"));
    }
    #[cfg(windows)]
    #[test]
    fn best_drive_has_the_most_space() {
        let all = fixed_drives();
        if let Some(b) = best_drive() {
            assert!(all.iter().all(|d| d.free <= b.free));
            assert!(!is_drive_root(&auto_data_root().to_string_lossy()));
        }
    }
}
