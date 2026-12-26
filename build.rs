//! Draws the app icon and embeds it in the Windows executables.
use std::{env, fs, path::PathBuf};
mod icon {
    include!("src/icon.rs");
}

fn ico(sizes: &[u32]) -> Vec<u8> {
    let mut head = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut body = Vec::new();
    let start = 6 + 16 * sizes.len() as u32;
    for &size in sizes {
        let pixels = icon::rgba(size);
        let mask = (size.div_ceil(32) * 4 * size) as usize;
        let mut image = Vec::new();
        for v in [40, size, size * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0u32] {
            image.extend(v.to_le_bytes());
        }
        for row in pixels.chunks(size as usize * 4).rev() {
            for p in row.chunks(4) {
                image.extend([p[2], p[1], p[0], p[3]]);
            }
        }
        image.resize(image.len() + mask, 0);
        head.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]); // 256 is stored as 0
        head.extend((image.len() as u32).to_le_bytes());
        head.extend((start + body.len() as u32).to_le_bytes());
        body.extend(image);
    }
    head.extend(body);
    head
}

fn main() {
    println!("cargo:rerun-if-changed=src/icon.rs");
    println!("cargo:rerun-if-changed=build.rs");
    let path = PathBuf::from(env::var("OUT_DIR").unwrap()).join("g-matrix.ico");
    fs::write(&path, ico(&[16, 24, 32, 48, 64, 256])).unwrap();
    winresource::WindowsResource::new()
        .set_icon(path.to_str().unwrap())
        .set("ProductName", "G-Matrix")
        .set("FileDescription", "G-Matrix")
        .compile()
        .unwrap();
}
