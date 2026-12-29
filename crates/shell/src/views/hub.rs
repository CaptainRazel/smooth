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
const GAME: f32 = 78.0;
const COLS: usize = 4;

const ALL: [&str; 4] = ["games", "media", "devices", "folders"];

fn name(id: &str) -> &'static str {
    match id {
        "games" => tr("Games"),
        "media" => tr("Now playing"),
        "devices" => tr("Device batteries"),
        _ => tr("Quick folders"),
    }
}

/// Where shortcuts for the games go.
pub fn games_folder() -> std::path::PathBuf {
    smooth_platform::util::data_dir().join("Games")
}

/// The shortcuts in the games folder: name and path.
pub fn games() -> Vec<(String, String)> {
    let mut all: Vec<_> = std::fs::read_dir(games_folder())
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| ["lnk", "url", "exe"].iter().any(|x| e.eq_ignore_ascii_case(x))))
        .filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), p.to_string_lossy().into_owned())))
        .take(24)
        .collect();
    all.sort_by_key(|g| g.0.to_lowercase());
    all
}

fn blocks(st: &State) -> Vec<&'static str> {
    st.cfg.bar.hub.iter().filter_map(|b| ALL.iter().copied().find(|a| a == b)).collect()
}

fn height(st: &State, id: &str) -> f32 {
    match id {
        "games" => {
            let rows = st.games.len().div_ceil(COLS);
            24.0 + if rows == 0 { 62.0 } else { rows as f32 * GAME } + 34.0
        }
        "media" => {
            if st.track.is_some() {
                116.0
            } else {
                0.0
            }
        }
        "devices" => {
            if st.wireless.is_empty() {
                0.0
            } else {
                24.0 + st.wireless.len() as f32 * 30.0
            }
        }
        _ => 24.0 + 34.0,
    }
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let y = if st.hub_edit {
        PAD * 2.0 + HEAD + ALL.len() as f32 * 40.0
    } else {
        PAD * 2.0 + HEAD + blocks(st).iter().map(|b| height(st, b)).filter(|h| *h > 0.0).map(|h| h + GAP).sum::<f32>()
    };
    (W, y.min(ctx.h - 24.0))
}

fn set(change: impl Fn(&mut Vec<String>) + 'static) -> Act {
    Act::Set(Rc::new(move |c: &mut smooth_core::config::Config| change(&mut c.bar.hub)))
}

fn edit(ui: &mut Ui, mut a: Rect) {
    let c = ui.c;
    let on = blocks(ui.st);
    let off = ALL.iter().copied().filter(|b| !on.contains(b));
    for (n, id) in on.iter().copied().chain(off).enumerate() {
        let mut row = a.cut_top(40.0).inset(0.0, 3.0);
        let shown = on.contains(&id);
        ui.p.fill(row, 8.0, c.track);
        row.cut_left(12.0);
        let end = row.cut_right(40.0).center(30.0, 30.0);
        if shown {
            ui.icon_button(end, g::CLOSE, tr("Remove"), set(move |h| h.retain(|b| b != id)));
            let down = row.cut_right(34.0).center(30.0, 30.0);
            let up = row.cut_right(34.0).center(30.0, 30.0);
            if n > 0 {
                ui.icon_button(up, '\u{E70E}', tr("Move up"), set(move |h| swap(h, id, -1)));
            }
            if n + 1 < on.len() {
                ui.icon_button(down, '\u{E70D}', tr("Move down"), set(move |h| swap(h, id, 1)));
            }
        } else {
            ui.icon_button(end, g::ADD, tr("Add"), set(move |h| h.push(id.to_owned())));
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
        return edit(ui, a);
    }
    for id in blocks(st) {
        let h = height(st, id);
        if h <= 0.0 {
            continue;
        }
        let mut r = a.cut_top(h);
        a.cut_top(GAP);
        match id {
            "media" => super::home::media(ui, r),
            "games" => {
                ui.text(name(id), r.cut_top(24.0), 12.0, 600, c.dim);
                let mut foot = r.cut_bottom(34.0);
                ui.button(foot.cut_left(180.0).inset(0.0, 3.0), Some(g::FOLDER), tr("Open games folder"), Kind::Normal, Act::GamesFolder);
                if st.games.is_empty() {
                    ui.center(tr("Put your game shortcuts in the games folder"), r, 12.5, 400, c.dim);
                }
                for (row, chunk) in st.games.chunks(COLS).enumerate() {
                    for (cell, (title, path)) in rect(r.x, r.y + row as f32 * GAME, r.w, GAME).columns(COLS, 6.0).into_iter().zip(chunk) {
                        ui.spot(cell, title, 10.0, Act::Play(path.clone()));
                        ui.picture(&IconRef::File(path.clone()), rect(cell.cx() - 20.0, cell.y + 6.0, 40.0, 40.0));
                        ui.center(title, rect(cell.x + 2.0, cell.y + 50.0, cell.w - 4.0, 20.0), 11.0, 400, c.text);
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
