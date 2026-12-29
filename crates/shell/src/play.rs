//! How long each game has been running, counted a minute at a time and kept in a file of its own.

use std::collections::HashMap;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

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
pub fn running(path: &str, programs: &[&str]) -> bool {
    if let Some(id) = steam_id(path) {
        return smooth_platform::util::reg_u32(HKEY_CURRENT_USER, &format!(r"Software\Valve\Steam\Apps\{id}"), "Running") == Some(1);
    }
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
