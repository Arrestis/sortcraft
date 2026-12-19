//! Regenerates assets/icon.png and assets/icon.ico from the same hat geometry
//! that the app paints in its title bar and uses as its window icon.
//! Run with: cargo run --example make_icon

#[allow(dead_code)]
#[path = "../src/hat.rs"]
mod hat;

use std::fs;

fn main() {
    fs::create_dir_all("assets").expect("create assets folder");
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let mut images: Vec<(u32, Vec<u8>)> = Vec::new();
    for size in sizes {
        let data = hat::icon_data(size);
        let img = image::RgbaImage::from_raw(size, size, data.rgba).expect("icon pixels");
        let mut cursor = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut cursor, image::ImageFormat::Png)
            .expect("encode PNG");
        let png = cursor.into_inner();
        if size == 256 {
            fs::write("assets/icon.png", &png).expect("write icon.png");
        }
        images.push((size, png));
    }

    // ICO container with one PNG-compressed image per size (supported by Windows 10/11).
    let count = images.len() as u16;
    let mut ico = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&count.to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, png) in &images {
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        ico.push(dim);
        ico.push(dim);
        ico.push(0);
        ico.push(0);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in &images {
        ico.extend_from_slice(png);
    }
    fs::write("assets/icon.ico", &ico).expect("write icon.ico");
    println!("wrote assets/icon.png and assets/icon.ico ({} bytes)", ico.len());
}
