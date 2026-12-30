//! How long each game has been running, counted a minute at a time and kept in a file of its own.

use std::collections::HashMap;

fn file() -> std::path::PathBuf {
    smooth_platform::util::data_dir().join("playtime.json")
}

pub fn load() -> HashMap<String, u32> {
    std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save(minutes: &HashMap<String, u32>) {
    if let Ok(text) = serde_json::to_string(minutes) {
        let _ = std::fs::write(file(), text);
    }
}

/// The number Steam knows a game by, from its web shortcut.
pub fn steam_id(path: &str) -> Option<String> {
    if !path.to_lowercase().ends_with(".url") {
        return None;
    }
    let text = String::from_utf8_lossy(&std::fs::read(path).ok()?).into_owned();
    let id = text.lines().find_map(|l| l.trim().strip_prefix("URL=steam://rungameid/"))?;
    Some(id.trim().to_owned()).filter(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether the game is running: Steam says so itself, and others are known by their open window.
/// Games of a shop's launcher keep their own time, so they are neither counted nor given one.
pub fn launcher(path: &str) -> bool {
    // A web shortcut always goes through a launcher.
    if path.to_lowercase().ends_with(".url") {
        return true;
    }
    let target = if path.to_lowercase().ends_with(".lnk") { smooth_platform::jumps::link_target(path).unwrap_or_default() } else { path.to_owned() };
    let target = target.to_lowercase();
    // A shortcut that starts no program of its own belongs to a shop.
    target.is_empty()
        || [r"\steamapps\", r"\steam\", r"\epic games\", r"\ubisoft", r"\rockstar games\", r"\riot games\", r"\gog galaxy\", r"\ea games\", r"\electronic arts\", r"\battle.net\", r"\xboxgames\", r"\windowsapps\"]
            .iter()
            .any(|shop| target.contains(shop))
}

pub fn running(path: &str, programs: &[&str]) -> bool {
    let target = if path.to_lowercase().ends_with(".lnk") { smooth_platform::jumps::link_target(path) } else { Some(path.to_owned()) };
    target.is_some_and(|t| programs.iter().any(|p| p.eq_ignore_ascii_case(&t)))
}

pub fn words(minutes: u32) -> String {
    if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{:.1} h", f64::from(minutes) / 60.0)
    }
}
