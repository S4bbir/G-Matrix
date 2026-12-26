//! Finds installed Steam and Epic games.
use crate::{Result, config::Game, system};
use std::{fs, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command};

/// Reads `"key" "value"` pairs from Valve's text format, ignoring nesting.
fn vdf_pairs(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let mut parts = Vec::new();
            let mut chars = line.trim().chars();
            while let Some(c) = chars.next() {
                if c != '"' {
                    continue;
                }
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => s.extend(chars.next()),
                        '"' => break,
                        c => s.push(c),
                    }
                }
                parts.push(s);
            }
            (parts.len() == 2).then(|| {
                let value = parts.pop().unwrap();
                (parts.pop().unwrap(), value)
            })
        })
        .collect()
}

fn find<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
}

fn steam_game(manifest: &str, library: &Path) -> Option<Game> {
    let pairs = vdf_pairs(manifest);
    let id = find(&pairs, "appid")?;
    let dir = find(&pairs, "installdir")?;
    // Steamworks shared files are not a game.
    if id == "228980" || dir.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(Game {
        name: find(&pairs, "name")?.to_owned(),
        launch: format!("steam://rungameid/{id}"),
        path: library.join("steamapps").join("common").join(dir),
        ..Default::default()
    })
}

fn steam() -> Vec<Game> {
    let Some(root) = system::read_user_registry(r"Software\Valve\Steam", "SteamPath") else { return vec![] };
    let root = PathBuf::from(root.replace('/', "\\"));
    let index = fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")).unwrap_or_default();
    let mut libraries: Vec<PathBuf> = vdf_pairs(&index)
        .into_iter()
        .filter(|(k, _)| k == "path")
        .map(|(_, v)| PathBuf::from(v))
        .collect();
    if libraries.is_empty() {
        libraries.push(root);
    }
    let mut games = Vec::new();
    for library in libraries {
        for entry in fs::read_dir(library.join("steamapps")).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.starts_with("appmanifest_") && name.ends_with(".acf") {
                games.extend(fs::read_to_string(entry.path()).ok().and_then(|t| steam_game(&t, &library)));
            }
        }
    }
    games
}

fn epic_game(manifest: &str) -> Option<Game> {
    let json: serde_json::Value = serde_json::from_str(manifest).ok()?;
    let get = |key: &str| json.get(key)?.as_str().filter(|s| !s.is_empty());
    let app = get("AppName")?;
    if !app.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return None;
    }
    Some(Game {
        name: get("DisplayName")?.to_owned(),
        launch: format!("com.epicgames.launcher://apps/{app}?action=launch&silent=true"),
        path: PathBuf::from(get("InstallLocation")?),
        ..Default::default()
    })
}

fn epic() -> Vec<Game> {
    let data = PathBuf::from(std::env::var_os("ProgramData").unwrap_or_default());
    fs::read_dir(data.join(r"Epic\EpicGamesLauncher\Data\Manifests"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "item"))
        .filter_map(|e| epic_game(&fs::read_to_string(e.path()).ok()?))
        .collect()
}

pub fn scan() -> Vec<Game> {
    let mut games = steam();
    games.extend(epic());
    games.sort_by_key(|g| g.name.to_lowercase());
    games
}

/// Adds newly found games and keeps the user's choices for known ones. Returns how many are new.
pub fn merge(saved: &mut Vec<Game>, found: Vec<Game>) -> usize {
    let before = saved.len();
    for game in found {
        if !saved.iter().any(|g| g.launch == game.launch) {
            saved.push(game);
        }
    }
    saved.sort_by_key(|g| g.name.to_lowercase());
    saved.len() - before
}

/// Starts a program in its own folder.
pub fn start(exe: &Path) -> Result<()> {
    let folder = exe.parent().filter(|p| p.is_dir()).unwrap_or(Path::new("."));
    let started = Command::new(exe).current_dir(folder).spawn();
    started.map(|_| ()).map_err(|e| format!("{} could not be started: {e}", exe.display()))
}

pub fn launch(game: &Game) -> Result<()> {
    let result = if game.launch.contains("://") {
        Command::new("explorer").arg(&game.launch).creation_flags(0x0800_0000).spawn()
    } else {
        let exe = Path::new(&game.launch);
        Command::new(exe).current_dir(exe.parent().unwrap_or(Path::new("."))).spawn()
    };
    result.map(|_| ()).map_err(|e| format!("{} could not be started: {e}", game.name))
}

/// Compares paths the way Windows does, so `...\Game` never matches `...\Game 2`.
pub fn is_inside(process: &Path, game: &Path) -> bool {
    let parts = |p: &Path| p.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect::<Vec<_>>();
    let game = parts(game);
    !game.is_empty() && parts(process).starts_with(&game)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_steam_manifest() {
        let text = "\"AppState\"\n{\n\t\"appid\"\t\t\"620\"\n\t\"name\"\t\t\"Portal 2\"\n\t\"installdir\"\t\t\"Portal 2\"\n}";
        let game = steam_game(text, Path::new(r"D:\Steam")).unwrap();
        assert_eq!((game.name.as_str(), game.launch.as_str()), ("Portal 2", "steam://rungameid/620"));
        assert_eq!(game.path, Path::new(r"D:\Steam\steamapps\common\Portal 2"));
        assert!(steam_game("\"appid\" \"1&calc\"\n\"name\" \"x\"\n\"installdir\" \"x\"", Path::new("D:")).is_none());
    }

    #[test]
    fn unescapes_library_paths() {
        assert_eq!(vdf_pairs(r#"  "path"  "D:\\Games\\Steam""#)[0].1, r"D:\Games\Steam");
    }

    #[test]
    fn reads_an_epic_manifest() {
        let g = epic_game(r#"{"AppName":"Fortnite","DisplayName":"Fortnite","InstallLocation":"C:\\Epic\\Fortnite"}"#).unwrap();
        assert!(g.launch.contains("/Fortnite?"));
        assert!(epic_game(r#"{"AppName":"a b&c","DisplayName":"x","InstallLocation":"C:\\x"}"#).is_none());
    }

    #[test]
    fn matches_processes_to_games() {
        assert!(is_inside(Path::new(r"D:\games\portal\bin\p.exe"), Path::new(r"D:\Games\Portal")));
        assert!(!is_inside(Path::new(r"D:\Games\Portal 2\p.exe"), Path::new(r"D:\Games\Portal")));
        assert!(!is_inside(Path::new(r"D:\x.exe"), Path::new("")));
    }

    #[test]
    fn merging_keeps_choices() {
        let game = |mode| Game { name: "A".into(), launch: "x".into(), path: "y".into(), mode, ..Default::default() };
        let mut saved = vec![game(Some(crate::tuning::TURBO))];
        assert_eq!(merge(&mut saved, vec![game(None)]), 0);
        assert!(saved[0].mode.is_some());
    }
}
