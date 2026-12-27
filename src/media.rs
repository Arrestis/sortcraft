//! Minimal Plex and Jellyfin clients: list libraries and their media files, repoint a
//! library folder after a drive/path change, and ask the server to rescan.

use crate::model::{path_under, pkey, Level, Service, Tx};
use serde_json::{json, Value};
use std::time::Duration;

/// One library folder on a media server.
#[derive(Clone, Debug)]
pub struct Library {
    /// Plex section key, or Jellyfin library ItemId.
    pub id: String,
    pub name: String,
    /// "movie" / "show" (Plex) or "movies" / "tvshows" (Jellyfin).
    pub kind: String,
    pub locations: Vec<String>,
    /// Plex only: agent / scanner / language needed when editing the section.
    pub agent: String,
    pub scanner: String,
    pub language: String,
}

/// One media file referenced by a library.
#[derive(Clone, Debug)]
pub struct MediaItem {
    pub library: String,
    pub library_id: String,
    pub key: String,
    pub title: String,
    pub detail: String,
    pub path: String,
    pub size: u64,
    /// Number of versions (Plex Media entries / Jellyfin media sources).
    #[allow(dead_code)]
    pub versions: usize,
}

pub struct MediaClient {
    pub service: Service,
    base: String,
    key: String,
    agent: ureq::Agent,
}

fn err_str(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, resp) => {
            let body = resp.into_string().unwrap_or_default();
            let short: String = body.chars().take(160).collect();
            match code {
                401 => "HTTP 401 Unauthorized — check the token / API key".into(),
                _ => format!("HTTP {code} {short}"),
            }
        }
        ureq::Error::Transport(t) => format!("unreachable: {t}"),
    }
}

impl MediaClient {
    pub fn new(service: Service, base: &str, key: &str) -> MediaClient {
        MediaClient {
            service,
            base: base.trim().trim_end_matches('/').to_string(),
            key: key.trim().to_string(),
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(6))
                .timeout(Duration::from_secs(120))
                .build(),
        }
    }

    fn req(&self, method: &str, path: &str) -> ureq::Request {
        let r = self
            .agent
            .request(method, &format!("{}{}", self.base, path))
            .set("Accept", "application/json");
        match self.service {
            Service::Plex => r.set("X-Plex-Token", &self.key),
            _ => r
                .set("X-Emby-Token", &self.key)
                .set("Authorization", &format!("MediaBrowser Token=\"{}\"", self.key)),
        }
    }

    fn finish(&self, method: &str, path: &str, r: Result<ureq::Response, ureq::Error>, tx: &Tx) -> Result<Value, String> {
        let out = r.map_err(err_str).and_then(|r| {
            let s = r.into_string().map_err(|e| e.to_string())?;
            Ok(serde_json::from_str(&s).unwrap_or(Value::Null))
        });
        let shown = path.split('?').next().unwrap_or(path);
        match &out {
            Ok(_) => tx.log(Level::Api, format!("{} {method} {shown} -> OK", self.service.name())),
            Err(e) => tx.log(Level::Error, format!("{} {method} {shown} failed: {e}", self.service.name())),
        }
        out
    }

    pub fn get(&self, path: &str, tx: &Tx) -> Result<Value, String> {
        let r = self.req("GET", path).call();
        self.finish("GET", path, r, tx)
    }

    pub fn status(&self, tx: &Tx) -> Result<String, String> {
        match self.service {
            Service::Plex => {
                let v = self.get("/", tx)?;
                let m = &v["MediaContainer"];
                Ok(format!(
                    "Plex {} v{}",
                    m["friendlyName"].as_str().unwrap_or(""),
                    m["version"].as_str().unwrap_or("?")
                ))
            }
            _ => {
                let v = self.get("/System/Info", tx)?;
                Ok(format!(
                    "Jellyfin {} v{}",
                    v["ServerName"].as_str().unwrap_or(""),
                    v["Version"].as_str().unwrap_or("?")
                ))
            }
        }
    }

    /// Video libraries (movies and TV) with their folders.
    pub fn libraries(&self, tx: &Tx) -> Result<Vec<Library>, String> {
        match self.service {
            Service::Plex => {
                let v = self.get("/library/sections", tx)?;
                Ok(v["MediaContainer"]["Directory"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .filter(|d| matches!(d["type"].as_str(), Some("movie") | Some("show")))
                    .map(|d| Library {
                        id: d["key"].as_str().unwrap_or("").to_string(),
                        name: d["title"].as_str().unwrap_or("?").to_string(),
                        kind: d["type"].as_str().unwrap_or("").to_string(),
                        locations: d["Location"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|l| l["path"].as_str().map(String::from)).collect())
                            .unwrap_or_default(),
                        agent: d["agent"].as_str().unwrap_or("").to_string(),
                        scanner: d["scanner"].as_str().unwrap_or("").to_string(),
                        language: d["language"].as_str().unwrap_or("").to_string(),
                    })
                    .collect())
            }
            _ => {
                let v = self.get("/Library/VirtualFolders", tx)?;
                Ok(v.as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .filter(|d| {
                        matches!(
                            d["CollectionType"].as_str(),
                            Some("movies") | Some("tvshows") | Some("mixed") | None
                        )
                    })
                    .map(|d| Library {
                        id: d["ItemId"].as_str().unwrap_or("").to_string(),
                        name: d["Name"].as_str().unwrap_or("?").to_string(),
                        kind: d["CollectionType"].as_str().unwrap_or("mixed").to_string(),
                        locations: d["Locations"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|l| l.as_str().map(String::from)).collect())
                            .unwrap_or_default(),
                        agent: String::new(),
                        scanner: String::new(),
                        language: String::new(),
                    })
                    .collect())
            }
        }
    }

    /// Every movie / episode file in a library.
    pub fn items(&self, lib: &Library, tx: &Tx) -> Result<Vec<MediaItem>, String> {
        let mut out = vec![];
        match self.service {
            Service::Plex => {
                let t = if lib.kind == "show" { 4 } else { 1 };
                let v = self.get(&format!("/library/sections/{}/all?type={t}", lib.id), tx)?;
                for m in v["MediaContainer"]["Metadata"].as_array().cloned().unwrap_or_default() {
                    let media = m["Media"].as_array().cloned().unwrap_or_default();
                    let versions = media.len();
                    let (title, detail) = if t == 4 {
                        (
                            m["grandparentTitle"].as_str().unwrap_or("?").to_string(),
                            format!(
                                "S{:02}E{:02}",
                                m["parentIndex"].as_i64().unwrap_or(0),
                                m["index"].as_i64().unwrap_or(0)
                            ),
                        )
                    } else {
                        (
                            m["title"].as_str().unwrap_or("?").to_string(),
                            m["year"].as_i64().map(|y| format!("({y})")).unwrap_or_default(),
                        )
                    };
                    for md in &media {
                        for p in md["Part"].as_array().cloned().unwrap_or_default() {
                            if let Some(f) = p["file"].as_str() {
                                out.push(MediaItem {
                                    library: lib.name.clone(),
                                    library_id: lib.id.clone(),
                                    key: m["ratingKey"].as_str().unwrap_or("").to_string(),
                                    title: title.clone(),
                                    detail: detail.clone(),
                                    path: f.to_string(),
                                    size: p["size"].as_u64().unwrap_or(0),
                                    versions,
                                });
                            }
                        }
                    }
                }
            }
            _ => {
                let v = self.get(
                    &format!(
                        "/Items?ParentId={}&Recursive=true&IncludeItemTypes=Movie,Episode&Fields=Path,MediaSources&EnableImages=false",
                        lib.id
                    ),
                    tx,
                )?;
                for m in v["Items"].as_array().cloned().unwrap_or_default() {
                    let episode = m["Type"].as_str() == Some("Episode");
                    let (title, detail) = if episode {
                        (
                            m["SeriesName"].as_str().unwrap_or("?").to_string(),
                            format!(
                                "S{:02}E{:02}",
                                m["ParentIndexNumber"].as_i64().unwrap_or(0),
                                m["IndexNumber"].as_i64().unwrap_or(0)
                            ),
                        )
                    } else {
                        (
                            m["Name"].as_str().unwrap_or("?").to_string(),
                            m["ProductionYear"].as_i64().map(|y| format!("({y})")).unwrap_or_default(),
                        )
                    };
                    let sources = m["MediaSources"].as_array().cloned().unwrap_or_default();
                    let versions = sources.len().max(1);
                    let mut files: Vec<(String, u64)> = sources
                        .iter()
                        .filter_map(|s| s["Path"].as_str().map(|p| (p.to_string(), s["Size"].as_u64().unwrap_or(0))))
                        .collect();
                    if files.is_empty() {
                        if let Some(p) = m["Path"].as_str() {
                            files.push((p.to_string(), 0));
                        }
                    }
                    for (p, size) in files {
                        out.push(MediaItem {
                            library: lib.name.clone(),
                            library_id: lib.id.clone(),
                            key: m["Id"].as_str().unwrap_or("").to_string(),
                            title: title.clone(),
                            detail: detail.clone(),
                            path: p,
                            size,
                            versions,
                        });
                    }
                }
            }
        }
        Ok(out)
    }

    /// Replace library folders (old -> new) and keep every other folder.
    pub fn relink_library(&self, lib_id: &str, pairs: &[(String, String)], tx: &Tx) -> Result<String, String> {
        let libs = self.libraries(tx)?;
        let lib = libs
            .iter()
            .find(|l| l.id == lib_id)
            .ok_or_else(|| format!("library {lib_id} no longer exists"))?;
        match self.service {
            Service::Plex => {
                let mut locs: Vec<String> = vec![];
                for l in &lib.locations {
                    let n = pairs
                        .iter()
                        .find(|(o, _)| pkey(o) == pkey(l))
                        .map(|(_, n)| n.clone())
                        .unwrap_or_else(|| l.clone());
                    if !locs.iter().any(|x| pkey(x) == pkey(&n)) {
                        locs.push(n);
                    }
                }
                for (_, n) in pairs {
                    if !locs.iter().any(|x| pkey(x) == pkey(n)) {
                        locs.push(n.clone());
                    }
                }
                let path = format!("/library/sections/{}", lib.id);
                let mut r = self
                    .req("PUT", &path)
                    .query("name", &lib.name)
                    .query("type", &lib.kind)
                    .query("agent", &lib.agent)
                    .query("scanner", &lib.scanner)
                    .query("language", &lib.language);
                for l in &locs {
                    r = r.query("location", l);
                }
                let res = r.call();
                self.finish("PUT", &path, res, tx)?;
                Ok(format!("{} folders -> {}", lib.name, locs.join("; ")))
            }
            _ => {
                for (old, new) in pairs {
                    let r = self
                        .req("POST", "/Library/VirtualFolders/Paths")
                        .query("refreshLibrary", "false")
                        .send_json(json!({"Name": lib.name, "PathInfo": {"Path": new}}));
                    self.finish("POST", "/Library/VirtualFolders/Paths", r, tx)?;
                    if lib.locations.iter().any(|l| pkey(l) == pkey(old)) {
                        let r = self
                            .req("DELETE", "/Library/VirtualFolders/Paths")
                            .query("name", &lib.name)
                            .query("path", old)
                            .query("refreshLibrary", "false")
                            .call();
                        self.finish("DELETE", "/Library/VirtualFolders/Paths", r, tx)?;
                    }
                }
                Ok(format!(
                    "{} folders: {}",
                    lib.name,
                    pairs.iter().map(|(o, n)| format!("{o} -> {n}")).collect::<Vec<_>>().join("; ")
                ))
            }
        }
    }

    /// Ask the server to rescan one library (Plex) or all libraries (Jellyfin).
    pub fn refresh(&self, lib_id: &str, tx: &Tx) -> Result<(), String> {
        match self.service {
            Service::Plex => {
                let p = format!("/library/sections/{lib_id}/refresh");
                let r = self.req("GET", &p).call();
                self.finish("GET", &p, r, tx).map(|_| ())
            }
            _ => {
                let r = self.req("POST", "/Library/Refresh").call();
                self.finish("POST", "/Library/Refresh", r, tx).map(|_| ())
            }
        }
    }
}

/// The library folder a file lives in (longest match).
pub fn location_of<'a>(file: &str, locations: &'a [String]) -> Option<&'a String> {
    locations
        .iter()
        .filter(|l| path_under(file, l))
        .max_by_key(|l| l.len())
}

/// Given a file's old path under `old_loc` and where it was found now, work out the
/// new library folder: the found path with the same relative tail removed.
pub fn new_location(old_file: &str, old_loc: &str, found: &str) -> Option<String> {
    let of = old_file.replace('/', "\\");
    let ol = old_loc.replace('/', "\\").trim_end_matches('\\').to_string();
    if of.len() <= ol.len() {
        return None;
    }
    let rel = &of[ol.len()..]; // starts with '\'
    let fd = found.replace('/', "\\");
    if fd.len() > rel.len() && fd.to_lowercase().ends_with(&rel.to_lowercase()) {
        let base = fd[..fd.len() - rel.len()].to_string();
        if base.is_empty() {
            None
        } else if base.ends_with(':') {
            Some(format!("{base}\\"))
        } else {
            Some(base)
        }
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_location_keeps_the_relative_tail() {
        assert_eq!(
            new_location(r"G:\Movies\Paper Lanterns (2021)\a.mkv", r"G:\Movies", r"E:\Media\Movies\Paper Lanterns (2021)\a.mkv").as_deref(),
            Some(r"E:\Media\Movies")
        );
        assert_eq!(
            new_location(r"G:\TV\Show\S01\e1.mkv", r"G:\TV", r"F:\Show\S01\e1.mkv").as_deref(),
            Some(r"F:\")
        );
        assert_eq!(new_location(r"G:\TV\Show\e1.mkv", r"G:\TV", r"F:\Other\e2.mkv"), None);
    }
}
