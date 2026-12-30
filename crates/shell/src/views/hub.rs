//! What the middle bubble opens: blocks that can be added, taken away and put in any order.

use super::Ctx;
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use std::rc::Rc;

const W: f32 = 400.0;
const PAD: f32 = 16.0;
const HEAD: f32 = 36.0;
const GAP: f32 = 10.0;

/// Icon, row height and games in a row, for the chosen size.
fn grid(st: &State) -> (f32, f32, usize) {
    let (icon, cols) = match st.cfg.bar.game_size {
        0 => (32.0, 5),
        2 => (64.0, 3),
        _ => (48.0, 4),
    };
    (icon, icon + 34.0 + if st.cfg.bar.playtime { 14.0 } else { 0.0 }, cols)
}
const SHOT: f32 = 76.0;

/// The newest files of a folder.
fn newest(folder: std::path::PathBuf, pictures: bool, most: usize) -> Vec<String> {
    let mut all: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let meta = f.metadata().ok()?;
            let p = f.path();
            let end = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            // Not what is still being downloaded, nor the folder's own settings.
            let wanted = if pictures { ["png", "jpg", "jpeg"].contains(&end.as_str()) } else { !["ini", "tmp", "crdownload", "part"].contains(&end.as_str()) };
            (meta.is_file() && wanted).then(|| Some((meta.modified().ok()?, p.to_string_lossy().into_owned())))?
        })
        .collect();
    all.sort_by_key(|f| std::cmp::Reverse(f.0));
    all.into_iter().take(most).map(|f| f.1).collect()
}

/// Where Win + Shift + S and Win + PrtScn save, also when OneDrive keeps the pictures.
pub fn screenshots() -> Vec<String> {
    let folders = [("USERPROFILE", r"Pictures\Screenshots"), ("OneDrive", r"Pictures\Screenshots")];
    let mut all: Vec<_> = folders.iter().filter_map(|(v, under)| Some(std::path::Path::new(&std::env::var_os(v)?).join(under))).flat_map(|f| newest(f, true, 6)).collect();
    all.sort_by_key(|p| std::cmp::Reverse(std::fs::metadata(p).and_then(|m| m.modified()).ok()));
    all.truncate(6);
    all
}

pub fn downloads() -> Vec<String> {
    std::env::var_os("USERPROFILE").map(|home| newest(std::path::Path::new(&home).join("Downloads"), false, 5)).unwrap_or_default()
}

const ALL: [&str; 9] = ["games", "media", "devices", "folders", "screenshots", "downloads", "timer", "lists", "calendar"];

fn name(id: &str) -> &'static str {
    match id {
        "games" => tr("Games"),
        "media" => tr("Now playing"),
        "devices" => tr("Device batteries"),
        "screenshots" => tr("Recent screenshots"),
        "downloads" => tr("Recent downloads"),
        "timer" => tr("Timer and focus"),
        "lists" => tr("Stash, to do, notifications"),
        "calendar" => tr("Calendar"),
        _ => tr("Quick folders"),
    }
}

/// Where shortcuts for the games go.
pub fn games_folder() -> std::path::PathBuf {
    smooth_platform::util::data_dir().join("Games")
}

/// The shortcuts in the games folder: name and path.
pub fn games(programs: &[String], order: &[String]) -> Vec<(String, String)> {
    let mut all: Vec<_> = std::fs::read_dir(games_folder())
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .chain(programs.iter().map(std::path::PathBuf::from).filter(|p| p.is_file()))
        .filter(|p| p.extension().is_some_and(|e| ["lnk", "url", "exe"].iter().any(|x| e.eq_ignore_ascii_case(x))))
        .filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), p.to_string_lossy().into_owned())))
        .take(24)
        .collect();
    // As they were put, and the ones never moved after those by name.
    all.sort_by_key(|g| (order.iter().position(|p| *p == g.1).unwrap_or(usize::MAX), g.0.to_lowercase()));
    all
}

/// The blocks of the clock's panel (`home`) or of the middle bubble's.
fn blocks(st: &State, home: bool) -> Vec<&'static str> {
    let list = if home { &st.cfg.home.blocks } else { &st.cfg.bar.hub };
    list.iter().filter_map(|b| ALL.iter().copied().find(|a| a == b)).collect()
}

fn height(st: &State, id: &str) -> f32 {
    match id {
        "games" => {
            let (_, tall, cols) = grid(st);
            let rows = st.games.len().div_ceil(cols);
            24.0 + if rows == 0 { 62.0 } else { rows as f32 * tall } + 34.0
        }
        "media" => {
            if st.track.is_some() {
                146.0
            } else {
                52.0
            }
        }
        "devices" => {
            if st.wireless.is_empty() {
                0.0
            } else {
                24.0 + st.wireless.len() as f32 * 30.0
            }
        }
        "screenshots" => 24.0 + if st.shots.len() > 3 { 2.0 * SHOT } else { SHOT },
        "downloads" => 24.0 + st.downloads.len().max(1) as f32 * 30.0,
        "timer" => 52.0,
        "lists" => super::home::LISTS,
        "calendar" => super::home::calendar_height(st),
        _ => 24.0 + 34.0,
    }
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let y = if st.hub_edit {
        PAD * 2.0 + HEAD + ALL.len() as f32 * 40.0
    } else {
        PAD * 2.0 + HEAD + blocks(st, false).iter().map(|b| height(st, b)).filter(|h| *h > 0.0).map(|h| h + GAP).sum::<f32>()
    };
    (W, y.min(ctx.h - 24.0))
}

fn set(home: bool, change: impl Fn(&mut Vec<String>) + 'static) -> Act {
    Act::Set(Rc::new(move |c: &mut smooth_core::config::Config| change(if home { &mut c.home.blocks } else { &mut c.bar.hub })))
}

fn edit(ui: &mut Ui, mut a: Rect, home: bool) {
    let c = ui.c;
    let on = blocks(ui.st, home);
    let off = ALL.iter().copied().filter(|b| !on.contains(b));
    for (n, id) in on.iter().copied().chain(off).enumerate() {
        let mut row = a.cut_top(40.0).inset(0.0, 3.0);
        let shown = on.contains(&id);
        ui.p.fill(row, 8.0, c.track);
        row.cut_left(12.0);
        let end = row.cut_right(40.0).center(30.0, 30.0);
        if shown {
            ui.icon_button(end, g::CLOSE, tr("Remove"), set(home, move |h| h.retain(|b| b != id)));
            let down = row.cut_right(34.0).center(30.0, 30.0);
            let up = row.cut_right(34.0).center(30.0, 30.0);
            if n > 0 {
                ui.icon_button(up, '\u{E70E}', tr("Move up"), set(home, move |h| swap(h, id, -1)));
            }
            if n + 1 < on.len() {
                ui.icon_button(down, '\u{E70D}', tr("Move down"), set(home, move |h| swap(h, id, 1)));
            }
        } else {
            ui.icon_button(end, g::ADD, tr("Add"), set(home, move |h| h.push(id.to_owned())));
        }
        ui.text(name(id), row, 13.0, 600, if shown { c.text } else { c.dim });
    }
}

fn swap(h: &mut [String], id: &str, by: isize) {
    if let Some(i) = h.iter().position(|b| b == id) {
        if let Some(j) = i.checked_add_signed(by).filter(|j| *j < h.len()) {
            h.swap(i, j);
        }
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(HEAD);
    let pencil = head.cut_right(34.0).center(30.0, 30.0);
    ui.icon_button(pencil, if st.hub_edit { '\u{E73E}' } else { '\u{E70F}' }, if st.hub_edit { tr("Done") } else { tr("Edit") }, Act::HubEdit);
    ui.text(&super::bar::greeting(st), head, 15.0, 600, c.text);
    if st.hub_edit {
        return edit(ui, a, false);
    }
    stack(ui, a, false);
}

pub(super) fn stack_height(st: &State, home: bool) -> f32 {
    if home && st.home_edit {
        return ALL.len() as f32 * 40.0;
    }
    blocks(st, home).iter().map(|b| height(st, b)).filter(|h| *h > 0.0).map(|h| h + GAP).sum()
}

/// The chosen blocks one under the other, or the list to choose them from.
pub(super) fn stack(ui: &mut Ui, mut a: Rect, home: bool) {
    let (st, c) = (ui.st, ui.c);
    if home && st.home_edit {
        return edit(ui, a, true);
    }
    for id in blocks(st, home) {
        let h = height(st, id);
        if h <= 0.0 {
            continue;
        }
        let mut r = a.cut_top(h);
        a.cut_top(GAP);
        match id {
            "media" => {
                if st.track.is_some() {
                    super::home::media(ui, r);
                } else {
                    ui.p.fill(r, 12.0, c.track);
                    ui.center(tr("Nothing is playing"), r, 12.5, 400, c.dim);
                }
            }
            "timer" => super::home::timer(ui, r),
            "lists" => super::home::lists(ui, r),
            "calendar" => super::home::calendar(ui, r),
            "screenshots" => {
                ui.text(name(id), r.cut_top(24.0), 12.0, 600, c.dim);
                if st.shots.is_empty() {
                    ui.center(tr("Screenshots you take show up here"), r, 12.5, 400, c.dim);
                }
                for (row, chunk) in st.shots.chunks(3).enumerate() {
                    for (cell, path) in rect(r.x, r.y + row as f32 * SHOT, r.w, SHOT - 6.0).columns(3, 6.0).into_iter().zip(chunk) {
                        ui.spot(cell, tr("Screenshot"), 8.0, Act::Url(path.clone())).alt = Act::Open(What::Menu(Menu::File(path.clone())));
                        ui.picture(&IconRef::File(format!("preview:{path}")), cell.inset(2.0, 2.0));
                    }
                }
            }
            "downloads" => {
                ui.text(name(id), r.cut_top(24.0), 12.0, 600, c.dim);
                if st.downloads.is_empty() {
                    ui.center(tr("Nothing downloaded"), r, 12.5, 400, c.dim);
                }
                for path in &st.downloads {
                    let mut row = r.cut_top(30.0);
                    let title = std::path::Path::new(path).file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                    ui.spot(row, &title, 8.0, Act::Url(path.clone())).alt = Act::Open(What::Menu(Menu::File(path.clone())));
                    ui.picture(&IconRef::File(format!("type:{path}")), row.cut_left(28.0).center(18.0, 18.0));
                    ui.text(&title, row, 12.5, 400, c.text);
                }
            }
            "games" => {
                ui.text(name(id), r.cut_top(24.0), 12.0, 600, c.dim);
                let mut foot = r.cut_bottom(34.0);
                ui.button(foot.cut_left(140.0).inset(0.0, 3.0), Some(g::ADD), tr("Add game"), Kind::Normal, Act::GameAdd);
                if st.games.is_empty() {
                    ui.center(tr("Add your games with the button below"), r, 12.5, 400, c.dim);
                }
                let (icon, tall, cols) = grid(st);
                for (row, chunk) in st.games.chunks(cols).enumerate() {
                    for (cell, (title, path)) in rect(r.x, r.y + row as f32 * tall, r.w, tall).columns(cols, 6.0).into_iter().zip(chunk) {
                        let s = ui.spot(cell, title, 10.0, Act::Play(path.clone()));
                        s.alt = Act::Open(What::Menu(Menu::Game(path.clone())));
                        s.drag = Some(format!("game:{path}"));
                        ui.picture(&IconRef::File(path.clone()), rect(cell.cx() - icon / 2.0, cell.y + 4.0, icon, icon));
                        ui.center(title, rect(cell.x + 2.0, cell.y + icon + 9.0, cell.w - 4.0, 18.0), 11.0, 400, c.text);
                        if st.cfg.bar.playtime && !st.launched.contains(path) {
                            let time = st.played.get(path).map_or_else(|| "-".to_string(), |m| crate::play::words(*m));
                            ui.center(&time, rect(cell.x + 2.0, cell.y + icon + 26.0, cell.w - 4.0, 14.0), 10.0, 400, c.dim);
                        }
                    }
                }
            }
            "devices" => {
                ui.text(name(id), r.cut_top(24.0), 12.0, 600, c.dim);
                for (n, (kind, percent, _, device)) in st.wireless.iter().enumerate() {
                    let mut row = r.cut_top(30.0);
                    let glyph = match kind.as_str() {
                        "mouse" => '\u{E962}',
                        "headset" => '\u{E7F6}',
                        "keyboard" => '\u{E765}',
                        "gamepad" => '\u{E7FC}',
                        _ => '\u{E702}',
                    };
                    ui.spot(row, device, 8.0, Act::Battery(device.clone(), n + 1));
                    ui.p.icon(glyph, row.cut_left(30.0).center(20.0, 20.0), 15.0, c.text);
                    ui.right(&smooth_core::i18n::percent(*percent), row.cut_right(48.0), 12.5, 600, c.text);
                    ui.text(device, row, 12.5, 400, c.text);
                }
            }
            _ => {
                ui.text(name(id), r.cut_top(24.0), 12.0, 600, c.dim);
                let folders = [(tr("Downloads"), "shell:Downloads"), (tr("Documents"), "shell:Personal"), (tr("Pictures"), "shell:My Pictures"), (tr("Screenshots"), "shell:::{b7bede81-df94-4682-a7d8-57a52620b86f}")];
                for (cell, (label, target)) in r.columns(4, 6.0).into_iter().zip(folders) {
                    ui.button(cell.inset(0.0, 2.0), None, label, Kind::Normal, Act::Url(target.into()));
                }
            }
        }
    }
}
