# SortCraft

**SortCraft** is a native desktop utility for Windows, macOS and Linux that repairs out-of-sync
Sonarr and Radarr libraries after a hard-drive failure, a drive-letter change, or a moved media
folder. It is built with Rust and `eframe`/`egui`, ships as a real desktop window (no browser, no
Docker, no server), and is licensed under the **GNU General Public License v3.0 or later**.

Version 1.1 adds a **post-sync duplicate deletion workflow** with best-quality retention, per-file
manual overrides, a Recycle Bin default, and a scalable window layout.

![SortCraft dashboard](docs/dashboard.png)

## What it does

- **Select Sonarr, Radarr, or both** from the top bar. The blue/indigo accent marks Sonarr and the
  amber/gold accent marks Radarr throughout the interface.
- **Backup DBs** creates timestamped copies of `sonarr.db` and `radarr.db` in the backup folder,
  checks that each copy is a real SQLite database, verifies its SHA-256 checksum, and records the
  result. If the database file is not reachable from this PC, SortCraft asks the running
  Sonarr/Radarr service to create its own backup through the v3 API.
- **Dry-Run Scan** (on by default) fetches series, episodes, episode files and root folders from
  Sonarr, and movies, movie files and root folders from Radarr. It scans the selected HDD drives and
  folders for video files and matches them by parsed title, season/episode, year, file size and a
  quick content hash.
- **Sync Libraries to Disk** turns matches into proposed relinks (series/movie folder and root
  folder), then updates Sonarr/Radarr and queues rescan/refresh commands once approved.
- **Consolidate Duplicates** groups multiple files or duplicate library entries for the same
  episode/movie. Candidates are ranked with configurable rules: existing file on disk, resolution /
  quality, valid minimum size, and preferred root folder. Lower-ranked copies can be quarantined or
  permanently deleted.
- **Post-sync duplicate deletion** unlocks only after **Sync Libraries to Disk** has completed and
  every path in the duplicate groups has been verified on an active HDD. The default retention rule
  keeps the best copy in this order:
  1. a verified existing file on disk (a missing or offline path is never kept);
  2. higher video resolution, then higher quality-profile rank reported by Sonarr/Radarr;
  3. larger valid file size as the tie-breaker.

  The **Duplicates** view shows every candidate's exact path, quality, resolution, quality-profile
  rank, size, kept/deleted decision and total space reclaimable. Pick any **Keep** radio button to
  override the automatic choice for that duplicate group; the audit log records the override.
  **Delete Duplicates** is a big red launch button on a hazard-striped plate. While any safety gate
  is open it sits under a locked safety cover; once armed, the cover flips open and the button glows.
  Pressing it opens a confirmation modal listing every file being kept and every file being
  deleted, the exact file count, and the total GB/TB reclaimed, with a second launch button that
  arms only after typing `DELETE`. Choose **Recycle Bin** (default, recoverable) or **Permanent
  delete** right on the Duplicates page or in **Settings → Deletion safety**. When Dry-Run is the
  only remaining gate, an **Arm** button switches it off from the same panel.
  Immediately after deletion, SortCraft queues Sonarr/Radarr refresh and rescan commands for every
  affected item and records every kept file, deletion, override decision and reclaimed-space total in
  the JSON/CSV audit log, Activity Log view and live console.
- **Export Audit Log** saves the full audit trail as JSON or CSV. The same audit log is also saved
  automatically to the SortCraft data folder (`Logsudit-log.json`) after every operation.
- **Safety-locked Apply Changes** stays disabled until:
  1. fresh, verified database backups exist for every selected service;
  2. a Dry-Run scan has completed for the selected services;
  3. (for post-sync duplicate deletion) library sync has completed and active HDD paths are verified;
  4. Dry-Run mode has been switched off; and
  5. at least one row with a change action is selected.

  Clicking it opens a confirmation dialog that summarizes the actions and requires typing `APPLY`.
  **Delete Duplicates** requires typing `DELETE`; permanent deletion also requires an extra
  acknowledgement checkbox.

### Clear options: relink libraries, and Consolidate / Delete / Both for duplicates

SortCraft works with **Sonarr, Radarr, Plex and Jellyfin**. Pick any combination with the four
toggles at the top (or the checkboxes on the Dashboard). The Dashboard opens with two cards:

1. **Scan drives & relink libraries.** **Scan drives** is a Dry-Run that reads the selected apps and
   the selected HDDs and changes nothing. **Relink libraries** shows every relink and asks before
   applying. Sonarr/Radarr relinks update the series/movie folder and root folder. Plex/Jellyfin
   relinks repoint the library folder, using the folder most moved files agree on. Every changed
   library is then rescanned (Sonarr/Radarr refresh commands, Plex section refresh, Jellyfin
   library refresh).
2. **Duplicates: what should happen to the extra copies?**
   - **Consolidate.** Keep the best copy, point the libraries at it, and move the extra copies to
     the Quarantine folder. Nothing is deleted.
   - **Delete.** Keep the best copy and delete the extra copies (Recycle Bin by default).
   - **Both.** Keep the best copy, delete copies that are identical to it (same size and
     fingerprint), and move other lower-quality versions to Quarantine.

The same three choices are on the toolbar and on the Duplicates page, above the red launch
button. The confirmation dialog lists every kept, quarantined and deleted file. To confirm, type
`DELETE`, or `MOVE` when nothing will be deleted.

Plex needs its server URL (default `http://localhost:32400`) and an `X-Plex-Token`. Jellyfin needs
its URL (default `http://localhost:8096`) and an API key from **Dashboard → API Keys**. Their
database files (`com.plexapp.plugins.library.db`, `library.db`) are backed up with the others
before anything is changed. Plex/Jellyfin files are matched to the scanned drives by file name
(with size as a tie-breaker). Copies that Sonarr/Radarr already track are cleaned up through those
rows, so the same file is never handled twice.

### TV and Movies folders (found automatically)

SortCraft never scans a whole drive. When it starts, it searches every local, USB and mapped
network drive (up to four folders deep, two for network drives) for folders named **TV**
(also *TV Shows*, *TVShows*, *TV Series*) and **Movies**. It skips system folders like Windows
and Program Files, and SortCraft's own data folder.

| Folder | Used by |
| --- | --- |
| **TV** | Sonarr (episodes are only matched to files in TV folders) |
| **Movies** | Radarr (movies are only matched to files in Movies folders) |
| both | Plex and Jellyfin look at TV and Movies folders |

Each folder is listed separately in **Settings → Media folders** (at the top of Settings) and on
the Dashboard under *TV = Sonarr* and *Movies = Radarr*. For each folder you can:

- switch it on or off;
- change whether it holds TV or Movies;
- see whether it was **Auto-found** or **Added by you**, and whether it can be found right now;
- remove it. A removed auto-found folder is not added back by the next search, and
  **Show removed folders again** brings them back.

**Search all drives for TV & Movies** runs the search again at any time. **Add a folder…** (or a
typed path) adds any other folder, for example `F:\Backup TV`; TV or Movies is guessed from the
name and can be changed. Whole drives are refused, so choose the TV or Movies folder on that
drive instead. **Only move or delete files inside these folders** (on by default) keeps duplicate
clean-up from ever touching a copy outside the list, such as one in a Downloads folder. Lists of
drives / folders from 1.5 and older are moved over automatically: folders whose name says TV or
Movies keep that role, and whole drives are replaced by the folders the search finds on them.

### Dry-Run switch and automatic database backup

The Dry-Run switch, the mode banner, the **Safety Lock** list in the sidebar and **Apply Changes**
all read the same state, so they always agree.

- **Switching Dry-Run off** immediately ticks "Dry-Run mode switched off" and starts a background
  backup of every selected database (Sonarr, Radarr, Plex, Jellyfin). The window stays
  responsive. The banner reads *Live Mode — Creating database backup before arming...* and Apply
  stays locked.
- **When the backup is verified**, the banner reads *Live Mode — Armed (fresh DB backup verified)*
  with the backup time. Apply unlocks once a Dry-Run scan is complete and at least one change is
  selected.
- **If the backup fails**, SortCraft switches Dry-Run back on, shows the error in the banner and
  logs it in the console.
- **Switching Dry-Run back on** (even while the backup is running) disarms immediately. A backup
  that finishes later is kept in the history but never arms live mode.
- With Dry-Run on, the banner reads *Dry-Run — Preview only (no changes)*.

The left navigation rail contains **Dashboard**, **Backups & Safety**, **Drives & Sync**,
**Duplicates**, **Missing Files**, **Activity Log** and **Settings**. A live console dock at the
bottom shows Sonarr/Radarr API calls, drive scan progress, warnings and errors. Offline or
disconnected drives and unreachable APIs are reported in inline banners and per-row error badges.

### Scaling and readability

- Zoom the whole interface with **Ctrl +**, **Ctrl −**, **Ctrl 0**, **Ctrl + mouse wheel**, the
  `− 100% +` controls in the top bar, or **Settings → Display & scaling** (75%–150%). The zoom level
  is saved with the configuration.
- The top bar, toolbar, statistics cards, filter bar, tables, modals and settings form reflow at
  narrow widths. Toolbars wrap, tables gain horizontal scrolling when needed, and small windows gain
  vertical scrolling so labels, paths and buttons stay inside the window.

## Safety before deleting or moving media

SortCraft follows a strict preview-first workflow:

1. Back up the selected service databases (**Backup DBs**).
2. Run **Dry-Run Scan** with Dry-Run mode on. Nothing is changed while Dry-Run is on.
3. Review the proposed **Relink**, **Keep & Quarantine**, **Keep & Delete** or **Manual Review**
   actions. Change any proposed action from the table if needed.
4. Turn Dry-Run off, select the rows to apply, and press **Apply Changes**.
5. Confirm in the modal dialog.
6. For duplicate cleanup, finish **Sync Libraries to Disk** and confirm the sync completed. Review
   the **Duplicates** view, override the kept copy on any group if needed, turn Dry-Run off, press
   **Delete Duplicates**, review the kept/deleted file lists and reclaimed space, type `DELETE`, and
   confirm.

Before any media file is moved or deleted, SortCraft re-checks the safety gates. Quarantined files
are moved into `Quarantine\<Service>\...` (cross-drive moves are copied, size-checked, then the
original is removed). Duplicate deletions use the Windows Recycle Bin by default (permanent deletion
is opt-in with an extra acknowledgement). If the manually kept copy needs a relink, SortCraft updates
Sonarr/Radarr first and skips deleting that group's old copies if the relink fails.

## Downloads and releases

Signed release builds are produced by GitHub Actions and attached to the
[Releases](https://github.com/Arrestis/sortcraft/releases) page:

| Platform | Package | Notes |
| --- | --- | --- |
| Windows 10 / 11 (64-bit) | `SortCraft-<version>-windows-x64.zip` | Recommended for all modern Windows 10 and Windows 11 PCs |
| Windows 10 (32-bit) | `SortCraft-<version>-windows-x86.zip` | For 32-bit Windows 10 installs |
| Windows 11 on ARM | `SortCraft-<version>-windows-arm64.zip` | Native ARM64 build |
| macOS (Intel + Apple Silicon) | `SortCraft-<version>-macos-universal.zip` / `.tar.gz` | Universal binary inside `SortCraft.app`; ad-hoc signed, not notarized |
| Linux (x86_64) | `SortCraft-<version>-linux-x64.tar.gz` | Generic archive with `install.sh`, `.desktop` file and icon; built on Ubuntu 22.04 (glibc 2.35+) |
| Debian / Ubuntu (x86_64) | `SortCraft-<version>-linux-x64.deb` | Install with `sudo apt install ./SortCraft-<version>-linux-x64.deb` |

**Windows:** extract the ZIP and run `SortCraft.exe`. Windows 10 and 11 x64 share the same build.

**macOS:** unzip, move `SortCraft.app` to Applications, and open it. Because the build is not
notarized with an Apple Developer ID, the first launch may need right-click → **Open**, or run
`xattr -dr com.apple.quarantine /Applications/SortCraft.app`.

**Linux:** unpack the tarball and run `./install.sh` (installs to `~/.local`), or run the binary
directly. A desktop environment with OpenGL (X11 or Wayland) is required. The `.deb` is built on
Ubuntu 22.04 and targets glibc 2.35 or newer; the generic tarball can be used on other modern
distributions.

## Build from source

Requirements: Rust stable (1.85 or newer recommended) and Cargo.

```sh
git clone https://github.com/Arrestis/sortcraft.git
cd sortcraft
cargo build --release
```

The binary is written to `target/release/sortcraft` (`sortcraft.exe` on Windows).

On Debian/Ubuntu the Linux build needs:

```sh
sudo apt-get install -y pkg-config libwayland-dev libxkbcommon-dev libx11-dev \
  libxcursor-dev libxi-dev libxrandr-dev libgl1-mesa-dev libegl1-mesa-dev libdbus-1-dev
```

Run the unit tests with:

```sh
cargo test
```

### Screenshot mode

```sh
sortcraft --screenshot shots/now.png
```

This opens the window without stealing focus (and behind other windows on Windows), draws about
120 frames with the built-in sample library, writes the window contents to the PNG file, and exits.
Without `--screenshot`, the app opens normally.

### Regenerate the icon

The hat icon is original vector-style artwork drawn in code and reused for the title bar, window
icon, Windows executable icon, macOS app icon and Linux desktop icon.

```sh
cargo run --example make_icon
```

## Sonarr / Radarr API usage

SortCraft only talks to the base URLs you configure in **Settings** and sends your API key in the
`X-Api-Key` header. Keys are stored locally in `config.json` (in `%APPDATA%\SortCraft` on Windows,
or `$HOME/SortCraft` on macOS/Linux) and are never hardcoded or sent anywhere else.

For Sonarr it reads `/api/v3/series`, `/api/v3/episode?seriesId=...`,
`/api/v3/episodefile?seriesId=...`, `/api/v3/rootfolder`, `/api/v3/qualityprofile`, and can call `/api/v3/command`
(`RescanSeries`, `RefreshSeries`, `Backup`). For Radarr it reads `/api/v3/movie`,
`/api/v3/rootfolder`, `/api/v3/qualityprofile`, and can call `/api/v3/command` (`RescanMovie`, `RefreshMovie`, `Backup`).
Relinks use `PUT /api/v3/series/{id}` or `PUT /api/v3/movie/{id}` with `moveFiles=false`, adding a
new root folder first when needed.

## Configuration and data files

All data stays local:

| File | Location | Purpose |
| --- | --- | --- |
| `config.json` | `%APPDATA%\SortCraft\config.json` (Windows) or `$HOME/SortCraft/config.json` | URLs, API keys, database paths, HDD drives, quarantine/backup folders, ranking rules, Recycle Bin/permanent delete mode, UI scale |
| `audit-log.json` | `<data folder>\Logsudit-log.json` | Full automatic audit history (operations, kept/deleted files, overrides, reclaimed space, API rescans) |
| Database backups | `<data folder>\Backups` (configurable) | Timestamped `sonarr_*.db` / `radarr_*.db` copies |
| Quarantined media | `<data folder>\Quarantine` (configurable) | Lower-ranked duplicate files moved here |
| Audit exports | `<data folder>\Exports` (default location of the save dialog) | JSON/CSV exports |

### Data folder on the drive with the most free space

SortCraft's data folder is `<drive>:\SortCraft`, created on the **local fixed drive with the most
free space** (it is never the root of C: or any other drive). The drive is chosen on first run and
kept; it is picked again automatically if that drive disappears. **Settings → Save location** lists
every local drive with its free space and lets you re-pick the roomiest drive, choose a specific
drive, or browse to any folder. Settings from older versions whose backup/quarantine folders were
left at the old `%APPDATA%` defaults move to the new data folder automatically (existing files are
not moved, and the old audit log is still read).

## Known limitations

- Matching uses `SxxEyy`, `NxNN`, title + year and folder-name heuristics. Anime absolute numbering
  or heavily renamed files may need **Manual Review**.
- SortCraft never writes directly to the Sonarr/Radarr SQLite databases; all library changes go
  through the official v3 API so the services stay consistent.
- If a direct SQLite copy is impossible because the database path is on another machine, the backup
  uses Sonarr/Radarr's own `Backup` command and verifies the newest service-side backup is fresh.
- macOS builds are ad-hoc signed rather than notarized with a paid Apple Developer ID.
- Drive letters are a Windows concept; on macOS/Linux add mount folders instead.
- The Recycle Bin option uses the Windows shell; on macOS/Linux the Recycle Bin setting falls back to
  removing the file directly, so use a backup/quarantine workflow there.

## License

Copyright (C) 2026 SortCraft contributors.

This program is free software: you can redistribute it and/or modify it under the terms of the GNU
General Public License as published by the Free Software Foundation, either version 3 of the
License, or (at your option) any later version.

This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without
even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the GNU
General Public License for more details.

You should have received a copy of the GNU General Public License along with this program. If not,
see <https://www.gnu.org/licenses/>. The full license text is in [LICENSE](LICENSE).
