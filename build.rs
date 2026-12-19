fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    embed_windows_resources();
}

#[cfg(windows)]
fn embed_windows_resources() {
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico");
    res.set("ProductName", "SortCraft");
    res.set("FileDescription", "SortCraft — Sonarr & Radarr Library Repair");
    res.set("CompanyName", "SortCraft contributors");
    res.set("LegalCopyright", "Copyright (C) 2026 SortCraft contributors. Licensed under GPL-3.0-or-later.");
    res.set("FileVersion", env!("CARGO_PKG_VERSION"));
    res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
    if let Err(e) = res.compile() {
        println!("cargo:warning=Could not embed the Windows icon and version resource: {e}");
    }
}
