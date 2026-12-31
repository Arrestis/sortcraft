//! Sample data so the workflow can be explored without a live Sonarr / Radarr.

use crate::model::*;

fn row(
    s: Service,
    title: &str,
    detail: &str,
    cur: &str,
    found: Option<&str>,
    status: Status,
    size_mb: u64,
    quality: &str,
    note: &str,
) -> Row {
    let mut r = Row::new(s, title, detail);
    r.current_path = cur.into();
    r.found_path = found.map(String::from);
    r.status = status;
    r.size = size_mb * 1_000_000;
    r.quality = quality.into();
    r.res = crate::scan::parse_res(quality);
    r.quality_rank = crate::scan::quality_source_rank(quality);
    r.note = note.into();
    r.on_disk = status != Status::Missing;
    r.item_id = title.len() as i64 * 7 + detail.len() as i64;
    let folder = |p: &str| {
        let pp = std::path::Path::new(p);
        let parent = pp.parent().unwrap_or(pp);
        let n = parent
            .file_name()
            .map(|x| x.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if n.starts_with("season") {
            parent.parent().unwrap_or(parent)
        } else {
            parent
        }
        .to_string_lossy()
        .to_string()
    };
    r.item_path = folder(cur);
    r.new_item_path = found.map(folder);
    match status {
        Status::Relink => {
            r.action = Action::Relink;
            r.selected = true;
        }
        Status::Missing => r.action = Action::ManualReview,
        _ => {}
    }
    r
}

pub fn rows() -> Vec<Row> {
    use Service::*;
    use Status::*;
    let mut v = vec![
        row(
            Sonarr,
            "Harbor Lights",
            "S01E01",
            r"G:\TV\Harbor Lights\Season 01\Harbor.Lights.S01E01.1080p.WEB-DL.mkv",
            Some(r"E:\TV\Harbor Lights\Season 01\Harbor.Lights.S01E01.1080p.WEB-DL.mkv"),
            Relink,
            2140,
            "WEBDL-1080p",
            "Drive G: offline — matched by title + episode, size identical",
        ),
        row(
            Sonarr,
            "Harbor Lights",
            "S01E02",
            r"G:\TV\Harbor Lights\Season 01\Harbor.Lights.S01E02.1080p.WEB-DL.mkv",
            Some(r"E:\TV\Harbor Lights\Season 01\Harbor.Lights.S01E02.1080p.WEB-DL.mkv"),
            Relink,
            2098,
            "WEBDL-1080p",
            "Drive G: offline — matched by title + episode, size identical",
        ),
        row(
            Sonarr,
            "Harbor Lights",
            "S01E03",
            r"G:\TV\Harbor Lights\Season 01\Harbor.Lights.S01E03.1080p.WEB-DL.mkv",
            Some(r"E:\TV\Harbor Lights\Season 01\Harbor.Lights.S01E03.1080p.WEB-DL.mkv"),
            Relink,
            2211,
            "WEBDL-1080p",
            "Drive G: offline — matched by title + episode, size identical",
        ),
        row(
            Sonarr,
            "Northwind Station",
            "S02E04",
            r"D:\TV\Northwind Station\Season 02\Northwind.Station.S02E04.720p.HDTV.mkv",
            None,
            Ok,
            922,
            "HDTV-720p",
            "File present at library path",
        ),
        row(
            Sonarr,
            "Northwind Station",
            "S02E05",
            r"D:\TV\Northwind Station\Season 02\Northwind.Station.S02E05.720p.HDTV.mkv",
            None,
            Ok,
            829,
            "HDTV-720p",
            "File present at library path",
        ),
        row(
            Sonarr,
            "The Quiet Orbit",
            "S03E07",
            r"D:\TV\The Quiet Orbit\Season 03\The.Quiet.Orbit.S03E07.2160p.WEB-DL.mkv",
            Some(r"D:\TV\The Quiet Orbit\Season 03\The.Quiet.Orbit.S03E07.2160p.WEB-DL.mkv"),
            Duplicate,
            6420,
            "WEBDL-2160p",
            "",
        ),
        row(
            Sonarr,
            "The Quiet Orbit",
            "S03E07",
            r"D:\TV\The Quiet Orbit\Season 03\The.Quiet.Orbit.S03E07.2160p.WEB-DL.mkv",
            Some(r"F:\Backup TV\Quiet Orbit\The.Quiet.Orbit.S03E07.720p.HDTV.mkv"),
            Duplicate,
            1180,
            "HDTV-720p",
            "",
        ),
        row(
            Sonarr,
            "Copper Valley",
            "S01E10",
            r"G:\TV\Copper Valley\Season 01\Copper.Valley.S01E10.1080p.BluRay.mkv",
            None,
            Missing,
            3400,
            "Bluray-1080p",
            "Drive G:\\ is offline",
        ),
        row(
            Sonarr,
            "Copper Valley",
            "S01E11",
            r"G:\TV\Copper Valley\Season 01\Copper.Valley.S01E11.1080p.BluRay.mkv",
            None,
            Missing,
            3380,
            "Bluray-1080p",
            "Drive G:\\ is offline",
        ),
        row(
            Sonarr,
            "Midnight Cartographers",
            "S01E01",
            r"\\NAS\old-share\Midnight Cartographers\S01E01.mkv",
            None,
            Ok,
            1640,
            "WEBRip-1080p",
            "Path is outside the configured root folders",
        ),
        row(
            Radarr,
            "Glass Meridian",
            "(2019)",
            r"G:\Movies\Glass Meridian (2019)\Glass.Meridian.2019.1080p.BluRay.mkv",
            Some(r"F:\Movies\Glass Meridian (2019)\Glass.Meridian.2019.1080p.BluRay.mkv"),
            Relink,
            9800,
            "Bluray-1080p",
            "Drive G: offline — matched by title + year, size identical",
        ),
        row(
            Radarr,
            "Paper Lanterns",
            "(2021)",
            r"E:\Movies\Paper Lanterns (2021)\Paper.Lanterns.2021.2160p.Remux.mkv",
            Some(r"E:\Movies\Paper Lanterns (2021)\Paper.Lanterns.2021.2160p.Remux.mkv"),
            Duplicate,
            48200,
            "Remux-2160p",
            "",
        ),
        row(
            Radarr,
            "Paper Lanterns",
            "(2021)",
            r"E:\Movies\Paper Lanterns (2021)\Paper.Lanterns.2021.2160p.Remux.mkv",
            Some(r"D:\Downloads\Paper.Lanterns.2021.1080p.WEBRip.mp4"),
            Duplicate,
            3900,
            "WEBRip-1080p",
            "",
        ),
        row(
            Radarr,
            "Paper Lanterns",
            "(2021)",
            r"E:\Movies\Paper Lanterns (2021)\Paper.Lanterns.2021.2160p.Remux.mkv",
            Some(r"F:\Movies\Paper Lanterns (2021)\Paper.Lanterns.2021.2160p.Remux.mkv"),
            Duplicate,
            48200,
            "Remux-2160p",
            "",
        ),
        row(
            Radarr,
            "Ironwood",
            "(2016)",
            r"E:\Movies\Ironwood (2016)\Ironwood.2016.720p.BluRay.mkv",
            None,
            Ok,
            4300,
            "Bluray-720p",
            "File present at library path",
        ),
        row(
            Radarr,
            "The Long Tide",
            "(2022)",
            r"G:\Movies\The Long Tide (2022)\The.Long.Tide.2022.1080p.WEB-DL.mkv",
            Some(r"E:\Movies\The Long Tide (2022)\The.Long.Tide.2022.1080p.WEB-DL.mkv"),
            Relink,
            5600,
            "WEBDL-1080p",
            "Drive G: offline — matched by title + year (size differs: 5.61 GB)",
        ),
        row(
            Radarr,
            "Echo Basin",
            "(2018)",
            r"G:\Movies\Echo Basin (2018)\Echo.Basin.2018.1080p.BluRay.mkv",
            None,
            Missing,
            8800,
            "Bluray-1080p",
            "Drive G:\\ is offline",
        ),
        row(
            Radarr,
            "Saltwater Kings",
            "(2020)",
            r"D:\Movies\Saltwater Kings (2020)\Saltwater.Kings.2020.2160p.WEB-DL.mkv",
            None,
            Ok,
            15800,
            "WEBDL-2160p",
            "File present at library path",
        ),
        row(
            Radarr,
            "Lantern Hill",
            "(2015)",
            r"G:\Movies\Lantern Hill (2015)\Lantern.Hill.2015.480p.DVD.avi",
            Some(r"F:\Old Movies\Lantern Hill (2015)\Lantern.Hill.2015.480p.DVD.avi"),
            Relink,
            1400,
            "DVD-480p",
            "Drive G: offline — matched by title + year, size identical",
        ),
    ];
    for (g, ids) in [("S-qo-3-7", 5..7usize), ("M-pl", 11..14)] {
        for i in ids {
            v[i].group = Some(g.into());
            v[i].new_item_path = v[i].found_path.as_deref().map(|p| {
                std::path::Path::new(p)
                    .parent()
                    .unwrap()
                    .to_string_lossy()
                    .to_string()
            });
        }
    }
    v[13].hash = Some("a1b2c3d4".into());
    v[11].hash = Some("a1b2c3d4".into());
    v[9].action = Action::ManualReview;
    let mut lib_dup = Row::new(Radarr, "Ironwood", "(2016)");
    lib_dup.status = Duplicate;
    lib_dup.current_path = r"F:\Movies\Ironwood (2016)".into();
    lib_dup.action = Action::ManualReview;
    lib_dup.note = "Movie added twice (ids 41 and 97) — remove one in Radarr".into();
    v.push(lib_dup);
    // Plex / Jellyfin: library folders on the failed G: drive now live on E: and F:.
    let media = [
        (Plex, "Movies", "1", "Glass Meridian", "(2019)", r"G:\Movies\Glass Meridian (2019)\Glass.Meridian.2019.1080p.BluRay.mkv", r"F:\Movies\Glass Meridian (2019)\Glass.Meridian.2019.1080p.BluRay.mkv", 9800, "Bluray-1080p"),
        (Plex, "Movies", "1", "The Long Tide", "(2022)", r"G:\Movies\The Long Tide (2022)\The.Long.Tide.2022.1080p.WEB-DL.mkv", r"F:\Movies\The Long Tide (2022)\The.Long.Tide.2022.1080p.WEB-DL.mkv", 5600, "WEBDL-1080p"),
        (Jellyfin, "Movies", "f3a9c1", "Glass Meridian", "(2019)", r"G:\Movies\Glass Meridian (2019)\Glass.Meridian.2019.1080p.BluRay.mkv", r"F:\Movies\Glass Meridian (2019)\Glass.Meridian.2019.1080p.BluRay.mkv", 9800, "Bluray-1080p"),
        (Jellyfin, "Shows", "b7d204", "Harbor Lights", "S01E01", r"G:\TV\Harbor Lights\Season 01\Harbor.Lights.S01E01.1080p.WEB-DL.mkv", r"E:\TV\Harbor Lights\Season 01\Harbor.Lights.S01E01.1080p.WEB-DL.mkv", 2140, "WEBDL-1080p"),
    ];
    for (s, lib, lib_id, title, detail, cur, found, mb, q) in media {
        let mut r = row(s, title, detail, cur, Some(found), Relink, mb, q, "");
        let old = if cur.contains(r"\TV\") { r"G:\TV" } else { r"G:\Movies" };
        let new = if cur.contains(r"\TV\") { r"E:\TV" } else { r"F:\Movies" };
        r.library = lib.into();
        r.library_id = lib_id.into();
        r.item_path = old.into();
        r.new_item_path = Some(new.into());
        r.note = format!("{} library '{lib}': folder {old} -> {new}", s.name());
        v.push(r);
    }
    let mut m = row(
        Plex,
        "Echo Basin",
        "(2018)",
        r"G:\Movies\Echo Basin (2018)\Echo.Basin.2018.1080p.BluRay.mkv",
        None,
        Missing,
        8800,
        "Bluray-1080p",
        "Drive G:\\ is offline",
    );
    m.library = "Movies".into();
    m.library_id = "1".into();
    v.push(m);
    v
}

/// Sample TV / Movies folders: most found by the startup search, two added by hand.
pub fn folders() -> Vec<MediaFolder> {
    use MediaKind::*;
    [
        (r"D:\TV", Tv, true),
        (r"D:\Movies", Movies, true),
        (r"E:\TV", Tv, true),
        (r"E:\Movies", Movies, true),
        (r"F:\Movies", Movies, true),
        (r"F:\Backup TV", Tv, false),
        (r"F:\Old Movies", Movies, false),
        (r"G:\TV", Tv, true),
        (r"G:\Movies", Movies, true),
    ]
    .into_iter()
    .map(|(p, kind, auto)| MediaFolder { path: p.into(), kind, auto, enabled: true })
    .collect()
}

pub fn drives() -> Vec<DriveInfo> {
    let stats: [(usize, u64); 9] = [
        (1102, 2_480_000_000_000),
        (182, 640_000_000_000),
        (1402, 3_910_000_000_000),
        (908, 3_570_000_000_000),
        (611, 1_710_000_000_000),
        (288, 260_000_000_000),
        (42, 80_000_000_000),
        (0, 0),
        (0, 0),
    ];
    folders()
        .into_iter()
        .zip(stats)
        .map(|(f, (files, bytes))| {
            let offline = f.path.starts_with("G:");
            DriveInfo {
                kind: Some(f.kind),
                online: !offline,
                files,
                bytes,
                error: if offline {
                    Some("Folder not found (drive offline, or folder moved/renamed)".into())
                } else if f.path == r"F:\Movies" {
                    Some("3 folders could not be read".into())
                } else {
                    None
                },
                path: f.path,
            }
        })
        .collect()
}

pub fn counts() -> LibCounts {
    LibCounts {
        series: 214,
        episode_files: 9_412,
        movies: 1_286,
        movie_files: 1_241,
        sonarr_roots: vec![r"D:\TV".into(), r"E:\TV".into()],
        radarr_roots: vec![r"E:\Movies".into(), r"F:\Movies".into()],
        plex_items: 10_498,
        jellyfin_items: 10_377,
        plex_libs: vec![r"Movies — G:\Movies".into(), r"TV Shows — D:\TV".into()],
        jellyfin_libs: vec![r"Movies — G:\Movies".into(), r"Shows — G:\TV".into()],
    }
}
