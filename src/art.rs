//! Pictures for the game library, only from files already on this PC.
use crate::{config::Game, system};
use std::{fs, mem, path::{Path, PathBuf}, ptr};
use windows_sys::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};

pub struct Picture {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
    /// A tall cover, and not a program's small icon.
    pub is_cover: bool,
}

/// The number in `steam://rungameid/620`.
fn steam_id(launch: &str) -> Option<&str> {
    launch.strip_prefix("steam://rungameid/").filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

/// Steam keeps the cover in the game's own folder, or one folder deeper.
fn steam_cover(cache: &Path, id: &str) -> Option<PathBuf> {
    const NAME: &str = "library_600x900.jpg";
    let folder = cache.join(id);
    let direct = folder.join(NAME);
    if direct.is_file() {
        return Some(direct);
    }
    fs::read_dir(folder).ok()?.flatten().map(|e| e.path().join(NAME)).find(|p| p.is_file())
}

fn load(path: &Path) -> Option<Picture> {
    let picture = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?.thumbnail(400, 600).into_rgba8();
    Some(Picture { size: [picture.width() as usize, picture.height() as usize], rgba: picture.into_raw(), is_cover: true })
}

/// The largest program in a folder is nearly always the game itself.
fn main_program(folder: &Path, depth: u8) -> Option<(u64, PathBuf)> {
    let mut best = None;
    for entry in fs::read_dir(folder).ok()?.flatten().take(400) {
        let path = entry.path();
        let found = if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) {
            entry.metadata().ok().map(|m| (m.len(), path))
        } else if depth > 0 && entry.file_type().is_ok_and(|t| t.is_dir()) {
            main_program(&path, depth - 1)
        } else {
            None
        };
        best = best.max(found);
    }
    best
}

fn program_icon(exe: &Path) -> Option<Picture> {
    let name: Vec<u16> = exe.to_string_lossy().encode_utf16().collect();
    let mut wide = [0u16; 260];
    if name.len() >= wide.len() {
        return None;
    }
    wide[..name.len()].copy_from_slice(&name);
    unsafe {
        let mut icon: HICON = ptr::null_mut();
        let count = PrivateExtractIconsW(wide.as_ptr(), 0, 256, 256, &mut icon, ptr::null_mut(), 1, 0);
        if count == 0 || count == u32::MAX || icon.is_null() {
            return None;
        }
        let mut info: ICONINFO = mem::zeroed();
        let known = GetIconInfo(icon, &mut info) != 0;
        let mut rgba = vec![0u8; 256 * 256 * 4];
        let mut rows = 0;
        if known && !info.hbmColor.is_null() {
            let mut header: BITMAPINFO = mem::zeroed();
            header.bmiHeader = BITMAPINFOHEADER {
                biSize: mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: 256,
                biHeight: -256,
                biPlanes: 1,
                biBitCount: 32,
                ..mem::zeroed()
            };
            let screen = GetDC(ptr::null_mut());
            rows = GetDIBits(screen, info.hbmColor, 0, 256, rgba.as_mut_ptr().cast(), &mut header, DIB_RGB_COLORS);
            ReleaseDC(ptr::null_mut(), screen);
        }
        if known {
            DeleteObject(info.hbmColor);
            DeleteObject(info.hbmMask);
        }
        DestroyIcon(icon);
        // Old icons without transparency have no alpha at all; those are left out.
        if rows != 256 || rgba.chunks_exact(4).all(|p| p[3] == 0) {
            return None;
        }
        rgba.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
        Some(Picture { size: [256, 256], rgba, is_cover: false })
    }
}

pub fn find(game: &Game) -> Option<Picture> {
    let cover = || {
        let id = steam_id(&game.launch)?;
        let root = system::read_user_registry(r"Software\Valve\Steam", "SteamPath")?;
        load(&steam_cover(&Path::new(&root).join("appcache").join("librarycache"), id)?)
    };
    cover().or_else(|| {
        let exe = if game.launch.contains("://") { main_program(&game.path, 2)?.1 } else { PathBuf::from(&game.launch) };
        program_icon(&exe)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_are_found_in_both_places() {
        assert_eq!(steam_id("steam://rungameid/620"), Some("620"));
        assert_eq!(steam_id(r"steam://rungameid/..\x"), None);
        let cache = std::env::temp_dir().join(format!("gmatrix-art-{}", std::process::id()));
        for (id, folder) in [("1", cache.join("1")), ("2", cache.join("2").join("abc"))] {
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("library_600x900.jpg"), "x").unwrap();
            assert_eq!(steam_cover(&cache, id), Some(folder.join("library_600x900.jpg")));
        }
        assert!(steam_cover(&cache, "3").is_none());
        assert!(load(&cache.join("1").join("library_600x900.jpg")).is_none(), "a broken picture is no picture");
        fs::remove_dir_all(cache).unwrap();
    }

    #[test]
    fn programs_have_icons() {
        let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let icon = program_icon(&windows.join("explorer.exe")).expect("Explorer has an icon");
        assert!(icon.size == [256, 256] && !icon.is_cover);
        assert!(program_icon(Path::new("q")).is_none());
    }
}
