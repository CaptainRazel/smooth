//! Quick settings: what the status island grows into.
use super::bar::{battery_glyph, net_glyph, percent, volume_glyph};
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform::power::Mode;
use std::rc::Rc;

const W: f32 = 384.0;
const PAD: f32 = 16.0;

fn tray(st: &State) -> Vec<usize> {
    st.tray.iter().enumerate().filter(|(_, i)| i.available()).map(|(i, _)| i).collect()
}

const HIDDEN_COLS: usize = 4;
const CELL: f32 = 40.0;

/// The icons that are not on the bar.
fn hidden(st: &State) -> Vec<usize> {
    tray(st).into_iter().filter(|i| !st.cfg.bar.tray_pins.contains(&st.tray[*i].pin_key)).collect()
}

const GROUP_HEAD: f32 = 30.0;
const CARD: f32 = 74.0;

/// The notifications of each app together, the app with the newest one first.
fn by_app(st: &State) -> Vec<Vec<usize>> {
    let mut all: Vec<usize> = (0..st.notes.len()).collect();
    all.sort_by_key(|i| std::cmp::Reverse(st.notes[*i].at));
    let mut groups: Vec<Vec<usize>> = vec![];
    for i in all {
        match groups.iter_mut().find(|g| st.notes[g[0]].app == st.notes[i].app) {
            Some(g) => g.push(i),
            None => groups.push(vec![i]),
        }
    }
    groups
}

fn notifications(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut top = a.cut_top(36.0);
    if !st.notes.is_empty() {
        ui.button(top.cut_right(86.0).inset(0.0, 3.0), None, tr("Clear all"), Kind::Normal, Act::NotesClear);
    }
    ui.text(tr("Notifications"), top, 14.0, 600, c.text);
    a.cut_top(12.0);
    if st.notes_denied {
        ui.button(a.center(170.0, 32.0), None, tr("Allow in Windows settings"), Kind::Normal, Act::Url("ms-settings:privacy-notifications".into()));
    } else if st.notes.is_empty() {
        ui.center(tr("No new notifications"), a, 13.0, 400, c.dim);
    } else {
        let high = by_app(st).iter().map(|g| GROUP_HEAD + g.len() as f32 * CARD).sum();
        ui.out.body = Some((a, high));
    }
}

fn note_cards(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for group in by_app(st) {
        let mut head = a.cut_top(GROUP_HEAD);
        ui.sender(&st.notes[group[0]], head.cut_left(22.0).center(18.0, 18.0));
        head.cut_left(8.0);
        ui.text(&st.notes[group[0]].app, head, 12.5, 600, c.text);
        for i in group {
            let n = &st.notes[i];
            let card = a.cut_top(CARD).inset(0.0, 3.0);
            ui.p.fill(card, if st.cfg.look.square { 6.0 } else { 12.0 }, c.track);
            ui.spot(card, &format!("{}: {}. {}", n.app, n.title, n.body), 8.0, Act::NoteOpen(n.id));
            let mut r = card.inset(12.0, 6.0);
            let mut first = r.cut_top(20.0);
            ui.icon_button(first.cut_right(24.0).center(22.0, 22.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
            ui.right(&super::home::ago(st, n.at), first.cut_right(52.0), 11.5, 400, c.faint);
            ui.text(&n.title, first, 13.0, 600, c.text);
            ui.p.text(&n.body.replace('\n', " "), r, smooth_compose::TextStyle { size: 12.0, weight: 400, align: smooth_compose::Align::Left, color: c.dim, wrap: true });
        }
    }
}



/// The picture of a dragged icon.
pub(super) fn ghost(ui: &mut Ui, key: &str) {
    if let Some(path) = key.strip_prefix("game:") {
        let a = ui.p.area();
        return ui.picture(&IconRef::File(path.to_string()), a.center(32.0, 32.0));
    }
    if let Some(i) = ui.st.tray.iter().position(|t| t.pin_key == key) {
        let a = ui.p.area();
        ui.picture(&IconRef::File(format!("tray:{i}")), a.center(20.0, 20.0));
    }
}

/// The player alone, with what the small bubble has no room for.
fn player(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(12.0, 12.0);
    let Some(t) = &st.track else { return };
    use smooth_platform::media::Cmd;
    // With two players, arrows around the name of the one on show.
    if t.sources > 1 {
        let mut head = a.cut_top(28.0);
        a.cut_top(6.0);
        ui.icon_button(head.cut_left(28.0), '\u{E76B}', tr("Previous player"), Act::Media(Cmd::Back));
        ui.icon_button(head.cut_right(28.0), '\u{E76C}', tr("Next player"), Act::Media(Cmd::Other));
        ui.center(&player_name(st, &t.app), head, 13.0, 600, c.text);
    }
    let card = a.cut_top(146.0);
    super::home::media_card(ui, card, false);
}

/// What a player is called, from the id it goes by.
fn player_name(st: &State, app: &str) -> String {
    if app.to_lowercase().contains("spotify") {
        return "Spotify".into();
    }
    st.app_name(app.trim_end_matches(".exe"))
}

fn flyout(ui: &mut Ui) {
    let icons = hidden(ui.st);
    let mut a = ui.p.area().inset(8.0, 8.0);
    if icons.is_empty() {
        ui.center(tr("No hidden icons"), a, 12.5, 400, ui.c.dim);
    }
    for row in icons.chunks(HIDDEN_COLS) {
        let mut line = a.cut_top(CELL);
        for i in row {
            tray_icon(ui, *i, line.cut_left(CELL).center(36.0, 36.0));
        }
    }
}

fn tray_label(st: &State, i: usize) -> String {
    let tip = &st.tray[i].tip;
    if tip.is_empty() {
        tr("App in the background").to_string()
    } else {
        tip.replace(['\r', '\n'], " ")
    }
}

pub(crate) fn toggle_pin(key: String) -> Act {
    Act::Set(Rc::new(move |cfg| cfg.bar.toggle_tray_pin(&key)))
}

pub(super) fn tray_icon(ui: &mut Ui, i: usize, q: Rect) {
    let tip = tray_label(ui.st, i);
    let key = format!("tray:{}", ui.st.tray[i].pin_key);
    let s = ui.spot(q, &tip, 11.0, Act::Tray(i));
    s.alt = Act::TrayMenu(i);
    s.tip = Some(tip);
    // It can be dragged to the bar, and back behind the arrow.
    s.drag = Some(key);
    ui.picture(&IconRef::File(format!("tray:{i}")), q.center(16.0, 16.0));
}
fn brightness(st: &State, ctx: Ctx) -> Option<&smooth_platform::power::Screen> {
    st.screens.iter().find(|s| s.monitor == ctx.monitor)
}

#[test]
fn brightness_never_controls_a_different_screen() {
    let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
    let mut st = State::new(Default::default(), look);
    let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
    st.screens.push(smooth_platform::power::Screen { monitor: 2, level: 0.5 });
    assert!(brightness(&st, ctx).is_none());
    st.screens.push(smooth_platform::power::Screen { monitor: 1, level: 0.3 });
    assert_eq!(brightness(&st, ctx).unwrap().level, 0.3);
}

pub fn size(st: &State, ctx: Ctx, q: Quick) -> (f32, f32) {
    let h = match q {
        Quick::Main => PAD * 2.0 + parts_height(st, ctx) + 14.0 + 36.0,
        Quick::Hidden => {
            let n = hidden(st).len();
            if n == 0 {
                return (180.0, 56.0);
            }
            let cols = n.min(HIDDEN_COLS);
            return (cols as f32 * CELL + 16.0, n.div_ceil(HIDDEN_COLS) as f32 * CELL + 16.0);
        }
        Quick::Hub => return super::hub::size(st, ctx),
        Quick::Player => {
            let head = if st.track.as_ref().is_some_and(|t| t.sources > 1) { 34.0 } else { 0.0 };
            return (460.0, 12.0 + head + 146.0 + 12.0);
        }
        Quick::Notes => {
            let list: f32 = by_app(st).iter().map(|g| GROUP_HEAD + g.len() as f32 * CARD).sum();
            PAD * 2.0 + 48.0 + if list > 0.0 { list } else { 90.0 }
        }
        Quick::Wifi | Quick::Bluetooth => 440.0,
        Quick::Tray => (PAD * 2.0 + 48.0 + tray(st).len().max(1) as f32 * 46.0).min(500.0),
        Quick::Sound => (PAD * 2.0 + 48.0 + 28.0 + st.sound.devices.len() as f32 * 44.0 + 44.0 + session_height(st)).min(620.0),
        Quick::Power => PAD * 2.0 + 48.0 + if st.battery.is_some() { 76.0 } else { 0.0 } + if st.mode.is_some() { 28.0 + 40.0 + 12.0 } else { 0.0 } + 28.0 + st.plans.len() as f32 * 42.0 + 44.0,
    };
    (W, h.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui, q: Quick) {
    if q == Quick::Hidden {
        return flyout(ui);
    }
    if q == Quick::Player {
        return player(ui);
    }
    if q == Quick::Hub {
        return super::hub::draw(ui);
    }
    let a = ui.p.area().inset(PAD, PAD);
    match q {
        Quick::Main => main(ui, a),
        Quick::Tray => {
            let mut a = a;
            head(ui, &mut a, tr("Show on the bar"), None);
            let n = tray(ui.st).len();
            if n == 0 {
                ui.center(tr("No tray icons"), a, 13.0, 400, ui.c.dim);
            } else {
                ui.out.body = Some((a, n as f32 * 46.0));
            }
        }
        Quick::Hidden => {}
        Quick::Notes => notifications(ui, a),
        Quick::Hub | Quick::Player => {}
        Quick::Wifi => wifi(ui, a),
        Quick::Bluetooth => bluetooth(ui, a),
        Quick::Sound => {
            let mut a = a;
            head(ui, &mut a, tr("Sound"), None);
            let st = ui.st;
            ui.out.body = Some((a, 28.0 + st.sound.devices.len() as f32 * 44.0 + 44.0 + session_height(st)));
        }
        Quick::Power => power(ui, a),
    }
}

fn head(ui: &mut Ui, a: &mut Rect, title: &str, switch: Option<(bool, Act)>) {
    let mut h = a.cut_top(36.0);
    a.cut_top(12.0);
    ui.icon_button(h.cut_left(34.0).center(32.0, 32.0), g::BACK, tr("Back"), Act::Open(What::Quick(Quick::Main)));
    h.cut_left(8.0);
    if let Some((on, act)) = switch {
        ui.toggle(h.cut_right(46.0), 0.0, 12.0, on, title, act);
    }
    ui.text(title, h, 15.0, 600, ui.c.text);
}

/// A wide tile: the left part switches, the arrow leads further.
#[allow(clippy::too_many_arguments)]
fn wide(ui: &mut Ui, r: Rect, glyph: char, title: &str, sub: &str, on: bool, act: Act, more: Option<Act>) {
    let c = ui.c;
    ui.p.fill(r, 17.0, if on { c.accent.alpha(0.24) } else { c.card });
    let s = ui.spot(r, &format!("{title}: {sub}"), 17.0, act);
    s.role = Role::Toggle(on);
    let mut a = r.inset(11.0, 0.0);
    let i = a.cut_left(36.0).center(36.0, 36.0);
    ui.p.circle(i.cx(), i.cy(), 18.0, if on { c.accent } else { c.track });
    ui.p.icon(glyph, i, 16.0, if on { c.on_accent } else { c.text });
    a.cut_left(10.0);
    if let Some(m) = more {
        let b = a.cut_right(22.0);
        ui.p.icon(g::RIGHT, b, 11.0, c.dim);
        ui.spot(rect(b.x - 6.0, r.y, r.right() - b.x + 6.0, r.h), &format!("{title}: {}", tr("more")), 17.0, m);
    }
    ui.text(title, rect(a.x, a.cy() - 18.0, a.w, 18.0), 13.0, 600, c.text);
    ui.text(sub, rect(a.x, a.cy() + 1.0, a.w, 16.0), 11.5, 400, c.dim);
}

fn small(ui: &mut Ui, r: Rect, glyph: char, label: &str, on: Option<bool>, act: Act) {
    let c = ui.c;
    let lit = on == Some(true);
    ui.p.fill(r, 15.0, if lit { c.accent } else { c.card });
    ui.p.icon(glyph, rect(r.x, r.y + 9.0, r.w, 24.0), 17.0, if lit { c.on_accent } else { c.text });
    ui.center(label, rect(r.x + 3.0, r.bottom() - 25.0, r.w - 6.0, 16.0), 10.8, 400, if lit { c.on_accent } else { c.dim });
    let s = ui.spot(r, label, 15.0, act);
    if let Some(v) = on {
        s.role = Role::Toggle(v);
    }
}

pub fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Efficiency => tr("Efficiency"),
        Mode::Balanced => tr("Balanced"),
        Mode::Performance => tr("Performance"),
    }
}

const IDS: [&str; 17] = ["network", "bluetooth", "sound", "power", "sliders", "quiet", "focus", "theme", "screenshot", "picker", "night", "cast", "access", "project", "hotspot", "nearby", "airplane"];
const BY_MIXER: f32 = 180.0;
const EDIT_ROW: f32 = 34.0;

/// A part of the menu: which, and how many of the four places in a row it takes.
type Part = (&'static str, usize);

fn parts(st: &State) -> Vec<Part> {
    let mut list: Vec<Part> = st
        .cfg
        .bar
        .menu
        .iter()
        .filter_map(|e| {
            let mut e = e.split(':');
            let name = e.next();
            let id = IDS.iter().copied().find(|i| Some(*i) == name)?;
            Some((id, if id == "sliders" { 4 } else if e.next() == Some("wide") { 2 } else { 1 }))
        })
        .collect();
    // While choosing, what was left out waits at the end; the sliders are always there.
    for id in IDS {
        if (st.tiles_edit || id == "sliders") && !list.iter().any(|p| p.0 == id) {
            list.push((id, if id == "sliders" { 4 } else { 1 }));
        }
    }
    list
}

fn rows(list: &[Part]) -> Vec<Vec<Part>> {
    let mut out: Vec<Vec<Part>> = vec![];
    let mut used = 4;
    for p in list {
        if used + p.1 > 4 {
            out.push(vec![]);
            used = 0;
        }
        used += p.1;
        if let Some(row) = out.last_mut() {
            row.push(*p);
        }
    }
    out
}

fn row_height(st: &State, ctx: Ctx, row: &[Part]) -> f32 {
    if row.first().is_some_and(|p| p.0 == "sliders") {
        return if brightness(st, ctx).is_some() { 96.0 } else { 48.0 };
    }
    if row.iter().all(|p| p.1 == 2) {
        70.0
    } else {
        74.0
    }
}

/// The height of all the parts, with room for the mixer under the sliders while it is open.
fn parts_height(st: &State, ctx: Ctx) -> f32 {
    if st.tiles_edit {
        return IDS.len() as f32 * EDIT_ROW;
    }
    let (mut before, mut after, mut past) = (0.0, 0.0f32, false);
    for row in rows(&parts(st)) {
        let h = row_height(st, ctx, &row);
        if past {
            after += h;
        } else {
            before += h;
            past = row.first().is_some_and(|p| p.0 == "sliders");
        }
    }
    before + if st.mixer { after.max(BY_MIXER) } else { after }
}

fn toggle_part(id: &'static str) -> Act {
    Act::Set(Rc::new(move |c| match c.bar.menu.iter().position(|e| e.split(':').next() == Some(id)) {
        Some(i) => {
            c.bar.menu.remove(i);
        }
        None => c.bar.menu.push(id.to_owned()),
    }))
}

fn resize_part(id: &'static str) -> Act {
    Act::Set(Rc::new(move |c| {
        if let Some(e) = c.bar.menu.iter_mut().find(|e| e.split(':').next() == Some(id)) {
            *e = if e.ends_with(":wide") { id.to_owned() } else { format!("{id}:wide") };
        }
    }))
}

struct Tile {
    glyph: char,
    title: String,
    sub: String,
    on: bool,
    act: Act,
    /// The page behind it.
    more: Option<Act>,
}

fn tile(ui: &Ui, id: &str) -> Tile {
    let (st, c) = (ui.st, ui.c);
    let t = |glyph, title: &str, sub: &str, on, act, more| Tile { glyph, title: title.into(), sub: sub.into(), on, act, more };
    let url = |u: &str| Act::Url(u.into());
    let n = &st.net;
    let focus = st.timer.as_ref().is_some_and(|t| t.focus);
    match id {
        "network" => {
            let name = if n.name.is_empty() { tr("Not connected") } else { &n.name };
            match n.wifi {
                Some(on) if n.wireless || n.name.is_empty() => t(if on { net_glyph(st) } else { g::WIFI[0] }, "Wi-Fi", if on { name } else { tr("Off") }, on, Act::Wifi(!on), Some(Act::Open(What::Quick(Quick::Wifi)))),
                w => t(net_glyph(st), tr("Network"), name, n.online, if w.is_some() { Act::Open(What::Quick(Quick::Wifi)) } else { url("ms-settings:network") }, w.map(|_| Act::Open(What::Quick(Quick::Wifi)))),
            }
        }
        "bluetooth" => {
            let bt = n.bluetooth.unwrap_or(false);
            let sub = match n.devices.iter().find(|d| d.connected) {
                _ if n.bluetooth.is_none() => tr("Not available"),
                _ if !bt => tr("Off"),
                Some(d) => &d.name,
                None => tr("On"),
            };
            t(g::BLUETOOTH, "Bluetooth", sub, bt, Act::Bluetooth(!bt), n.bluetooth.map(|_| Act::Open(What::Quick(Quick::Bluetooth))))
        }
        "sound" => {
            let out = st.sound.devices.iter().find(|d| d.id == st.sound.device);
            let glyph = if out.is_some_and(|d| d.headphones) { g::HEADPHONES } else { g::SPEAKER };
            t(glyph, tr("Sound"), out.map_or(tr("No output"), |d| &d.name), !st.sound.muted && out.is_some(), Act::Mute, Some(Act::Open(What::Quick(Quick::Sound))))
        }
        "power" => {
            let plan = st.mode.map(mode_name).or(st.plans.iter().find(|p| p.active).map(|p| p.name.as_str())).unwrap_or("");
            let saver = st.battery.is_some_and(|b| b.saver) || st.mode == Some(Mode::Efficiency);
            let page = Act::Open(What::Quick(Quick::Power));
            t(if saver { g::LEAF } else { g::SPEED }, tr("Power"), plan, saver, page.clone(), Some(page))
        }
        "quiet" => t(g::BELL, tr("Quiet"), "", st.cfg.alerts.do_not_disturb, Act::Set(Rc::new(|c| c.alerts.do_not_disturb ^= true)), None),
        "focus" => t(g::FOCUS, tr("Focus"), "", focus, if focus { Act::TimerStop } else { Act::Focus }, None),
        "theme" => {
            let dark = c.dark;
            t(g::BRUSH, if dark { tr("Dark") } else { tr("Light") }, "", dark, Act::Set(Rc::new(move |c| c.look.theme = if dark { smooth_core::config::Theme::Light } else { smooth_core::config::Theme::Dark })), None)
        }
        "screenshot" => t(g::PICTURE, tr("Screenshot"), "", false, url("ms-screenclip:"), None),
        "picker" => t(g::PICKER, tr("Colour picker"), "", false, Act::ColorPicker, None),
        "night" => t(g::NIGHT, tr("Night light"), "", false, url("ms-settings:nightlight"), None),
        "cast" => t(g::CAST, tr("Cast"), "", false, url("ms-settings-connectabledevices:devicediscovery"), None),
        "access" => t(g::ACCESS, tr("Accessibility"), "", false, url("ms-settings:easeofaccess"), None),
        "project" => t('\u{EBC6}', tr("Project"), "", false, url("DisplaySwitch.exe"), None),
        "hotspot" => t('\u{E704}', tr("Mobile hotspot"), "", false, url("ms-settings:network-mobilehotspot"), None),
        "nearby" => t('\u{E72D}', tr("Nearby sharing"), "", false, url("ms-settings:crossdevice"), None),
        "airplane" => t('\u{E709}', tr("Airplane mode"), "", false, url("ms-settings:network-airplanemode"), None),
        _ => t(g::SPEAKER, tr("Sliders"), "", false, Act::None, None),
    }
}

fn main(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    // Choosing is a list with a button for each change; otherwise the tiles.
    let list = if st.tiles_edit {
        editor(ui, a.cut_top(parts_height(st, ui.ctx)));
        vec![]
    } else {
        rows(&parts(st))
    };
    let mut list = list.into_iter();
    for row in list.by_ref() {
        let h = row_height(st, ui.ctx, &row);
        let mut r = a.cut_top(h);
        r.cut_bottom(if row[0].0 == "sliders" { 0.0 } else { 8.0 });
        if row[0].0 == "sliders" {
            r.cut_bottom(10.0);
            sliders(ui, r);
        } else {
            let unit = (r.w - 24.0) / 4.0;
            let mut x = r.x;
            for (id, span) in row {
                let w = unit * span as f32 + 8.0 * (span as f32 - 1.0);
                part(ui, rect(x, r.y, w, r.h), id, span);
                x += w + 8.0;
            }
            continue;
        }
        if st.mixer {
            break;
        }
    }
    if st.mixer && !st.tiles_edit {
        // In place of what is under the sliders, so that the volume stays under the pointer.
        let rest: f32 = list.map(|row| row_height(st, ui.ctx, &row)).sum();
        let mut area = a.cut_top(rest.max(BY_MIXER));
        ui.text(tr("Volume mixer"), area.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
        area.cut_bottom(12.0);
        ui.out.body = Some((area, session_height(st)));
    }
    a.cut_top(14.0);
    let mut foot = a.cut_top(36.0);
    ui.icon_button(foot.cut_right(36.0), g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power)));
    ui.icon_button(foot.cut_right(36.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General)));
    ui.icon_button(foot.cut_right(36.0), if st.tiles_edit { '\u{E73E}' } else { '\u{E70F}' }, if st.tiles_edit { tr("Done") } else { tr("Edit tiles") }, Act::TilesEdit);
    if let Some(b) = &st.battery {
        ui.p.icon(battery_glyph(b), foot.cut_left(24.0), 18.0, c.text);
        foot.cut_left(6.0);
        let left = b.minutes.map(|m| format!(" · {}", smooth_core::i18n::span(m as i64 * 60))).unwrap_or_default();
        ui.text(&(smooth_core::i18n::percent(b.percent) + &left), foot, 12.5, 400, c.dim);
    } else if let Some(m) = st.in_use.microphone.first() {
        ui.p.icon(g::MIC, foot.cut_left(20.0), 14.0, c.warn);
        foot.cut_left(6.0);
        ui.text(&tr("{} is listening").replace("{}", &st.app_name(m)), foot, 12.5, 400, c.dim);
    }
}

/// Every part on a line of its own: its size, its place, and whether it is there.
fn editor(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let list = parts(st);
    let shown = |id: &str| st.cfg.bar.menu.iter().any(|e| e.split(':').next() == Some(id));
    let last = list.iter().filter(|p| shown(p.0)).count();
    for (n, (id, span)) in list.into_iter().enumerate() {
        let mut row = a.cut_top(EDIT_ROW).inset(0.0, 2.0);
        let on = shown(id);
        ui.p.fill(row, 8.0, c.track);
        row.cut_left(10.0);
        let end = row.cut_right(34.0).center(28.0, 28.0);
        if id != "sliders" {
            ui.icon_button(end, if on { g::CLOSE } else { g::ADD }, if on { tr("Remove") } else { tr("Add") }, toggle_part(id));
        }
        let down = row.cut_right(30.0).center(28.0, 28.0);
        let up = row.cut_right(30.0).center(28.0, 28.0);
        if on && n > 0 {
            ui.icon_button(up, '\u{E70E}', tr("Move up"), move_part(id, -1));
        }
        if on && n + 1 < last {
            ui.icon_button(down, '\u{E70D}', tr("Move down"), move_part(id, 1));
        }
        let size = row.cut_right(62.0).inset(2.0, 2.0);
        if on && id != "sliders" {
            ui.button(size, None, if span == 2 { tr("Wide") } else { tr("Small") }, if span == 2 { Kind::Primary } else { Kind::Normal }, resize_part(id));
        }
        let t = tile(ui, id);
        let name = match id {
            "sliders" => tr("Volume sliders").to_string(),
            "theme" => tr("Dark mode").to_string(),
            "network" => tr("Network").to_string(),
            _ => t.title,
        };
        ui.p.icon(t.glyph, row.cut_left(22.0).center(18.0, 18.0), 13.0, if on { c.text } else { c.dim });
        row.cut_left(6.0);
        ui.text(&name, row, 12.5, 600, if on { c.text } else { c.dim });
    }
}

fn move_part(id: &'static str, by: isize) -> Act {
    Act::Set(Rc::new(move |c| {
        let menu = &mut c.bar.menu;
        // The sliders are always there, also in a list that was saved without them.
        if !menu.iter().any(|e| e == "sliders") {
            menu.push("sliders".to_owned());
        }
        if let Some(i) = menu.iter().position(|e| e.split(':').next() == Some(id)) {
            if let Some(j) = i.checked_add_signed(by).filter(|j| *j < menu.len()) {
                menu.swap(i, j);
            }
        }
    }))
}

/// One tile, small or wide.
fn part(ui: &mut Ui, r: Rect, id: &'static str, span: usize) {
    let t = tile(ui, id);
    if span == 2 {
        wide(ui, r, t.glyph, &t.title, &t.sub, t.on, t.act, t.more);
    } else {
        // Small, one with a page of its own goes there.
        let act = t.more.unwrap_or(t.act);
        small(ui, r, t.glyph, &t.title, Some(t.on), act);
    }
}

fn sliders(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    if let Some(s) = brightness(st, ui.ctx) {
        ui.slider(a.cut_top(38.0), s.level, Some(g::SUN), tr("Brightness"), Slide::Brightness(s.monitor));
        a.cut_top(10.0);
    }
    let mut volume = a.cut_top(38.0);
    let button = volume.cut_right(38.0);
    volume.cut_right(6.0);
    ui.slider(volume, if st.sound.muted { 0.0 } else { st.sound.volume }, Some(volume_glyph(st)), tr("Volume"), Slide::Volume);

    let label = tr("Volume mixer");
    let toggle = ui.icon_button(button, if st.mixer { g::UP } else { g::DOWN }, label, Act::Mixer);
    toggle.role = Role::Toggle(st.mixer);
    toggle.tip = Some(label.into());
}

fn wifi(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let on = st.net.wifi.unwrap_or(false);
    head(ui, &mut a, "Wi-Fi", st.net.wifi.map(|on| (on, Act::Wifi(!on))));
    let mut foot = a.cut_bottom(36.0);
    if on {
        let refresh = foot.cut_left(132.0);
        foot.cut_left(8.0);
        if st.net.scanning {
            ui.button(refresh, None, tr("Refreshing…"), Kind::Quiet, Act::None).glow = None;
        } else {
            ui.button(refresh, Some(g::REFRESH), tr("Refresh"), Kind::Normal, Act::RefreshWifi);
        }
    }
    ui.button(foot, None, tr("Network settings"), Kind::Normal, Act::Url("ms-settings:network-wifi".into()));
    a.cut_bottom(10.0);
    if !on {
        ui.empty(a, g::WIFI[0], tr("Wi-Fi is off"), "");
    } else if st.net.blocked {
        ui.empty(rect(a.x, a.y, a.w, a.h - 40.0), g::PLACE, tr("Windows hides the network list"), tr("Allow location access for desktop apps"));
        ui.button(rect(a.cx() - 90.0, a.bottom() - 110.0, 180.0, 34.0), None, tr("Open settings"), Kind::Normal, Act::Url("ms-settings:privacy-location".into()));
    } else if st.net.networks.is_empty() {
        ui.empty(a, g::WIFI[4], tr("Looking for networks…"), "");
    } else {
        let ask = st.wifi_ask.is_some() as u8 as f32 * 46.0;
        ui.out.body = Some((a, st.net.networks.len() as f32 * 48.0 + ask));
    }
}

fn bluetooth(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let on = st.net.bluetooth.unwrap_or(false);
    head(ui, &mut a, "Bluetooth", st.net.bluetooth.map(|on| (on, Act::Bluetooth(!on))));
    let foot = a.cut_bottom(36.0);
    ui.button(foot, Some(g::ADD), tr("Devices"), Kind::Normal, Act::Url("ms-settings:bluetooth".into()));
    a.cut_bottom(10.0);
    if !on {
        ui.empty(a, g::BLUETOOTH, tr("Bluetooth is off"), "");
    } else if st.net.devices.is_empty() {
        ui.empty(a, g::BLUETOOTH, tr("No paired devices"), "");
    } else {
        ui.out.body = Some((a, st.net.devices.len() as f32 * 48.0));
    }
}

fn power(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    head(ui, &mut a, tr("Power"), None);
    if let Some(b) = &st.battery {
        let mut r = a.cut_top(64.0);
        a.cut_top(12.0);
        ui.card(r);
        r = r.inset(16.0, 0.0);
        let ring = r.cut_left(44.0);
        let col = if b.percent <= 15 && !b.plugged { c.bad } else { c.good };
        ui.p.ring(ring.cx(), ring.cy(), 18.0, 4.5, b.percent as f32 / 100.0, col, c.track);
        r.cut_left(12.0);
        ui.text(&smooth_core::i18n::percent(b.percent), rect(r.x, r.cy() - 21.0, r.w, 22.0), 17.0, 600, c.text);
        let sub = if b.charging {
            tr("Charging").to_string()
        } else if b.plugged {
            tr("Plugged in").to_string()
        } else {
            b.minutes.map_or(tr("On battery").to_string(), |m| tr("{} left").replace("{}", &smooth_core::i18n::span(m as i64 * 60)))
        };
        ui.text(&sub, rect(r.x, r.cy() + 2.0, r.w, 18.0), 12.5, 400, c.dim);
    }
    if let Some(m) = st.mode {
        ui.text(tr("Mode"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
        let items: Vec<_> = [Mode::Efficiency, Mode::Balanced, Mode::Performance].into_iter().map(|x| (mode_name(x).to_string(), x == m, Act::Mode(x))).collect();
        ui.segments(a.cut_top(40.0), &items);
        a.cut_top(12.0);
    }
    ui.text(tr("Plan"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
    for p in &st.plans {
        let r = a.cut_top(42.0).inset(0.0, 2.0);
        choice(ui, r, &p.name, p.active, Act::Plan(p.id));
    }
    a.cut_top(8.0);
    ui.button(a.cut_top(36.0), None, tr("Power settings"), Kind::Normal, Act::Url("ms-settings:powersleep".into()));
}

fn choice(ui: &mut Ui, r: Rect, label: &str, on: bool, act: Act) {
    let c = ui.c;
    ui.p.fill(r, 12.0, if on { c.accent.alpha(0.22) } else { c.card });
    let mut a = r.inset(14.0, 0.0);
    if on {
        ui.p.icon(g::CHECK, a.cut_right(20.0), 13.0, c.accent);
    }
    ui.text(label, a, 13.0, if on { 600 } else { 400 }, c.text);
    ui.spot(r, label, 12.0, act).role = Role::Radio(on);
}

pub fn body(ui: &mut Ui, q: Quick) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    match q {
        Quick::Hidden => {}
        Quick::Notes => note_cards(ui),
        Quick::Hub => super::home::body(ui),
        Quick::Player => {}
        Quick::Tray => {
            for i in tray(st) {
                let r = a.cut_top(46.0).inset(0.0, 2.0);
                let key = st.tray[i].pin_key.clone();
                let label = tray_label(st, i);
                let on = st.cfg.bar.tray_pins.contains(&key);
                ui.p.fill(r, 13.0, c.card);
                ui.toggle(r, 12.0, 13.0, on, &label, toggle_pin(key));
                let mut row = r.inset(12.0, 0.0);
                ui.picture(&IconRef::File(format!("tray:{i}")), row.cut_left(22.0).center(16.0, 16.0));
                row.cut_left(10.0);
                row.cut_right(54.0);
                ui.text(&label, row, 13.0, 500, c.text);
            }
        }
        Quick::Wifi => {
            for w in &st.net.networks {
                let r = a.cut_top(48.0).inset(0.0, 2.0);
                let ask = w.secure && !w.known;
                ui.spot(r, &w.ssid, 12.0, if w.connected { Act::Disconnect } else { Act::Connect(w.ssid.clone(), ask) }).role = Role::Radio(w.connected);
                let mut r = r.inset(12.0, 0.0);
                ui.p.icon(g::WIFI[(w.signal as usize / 25).clamp(1, 4)], r.cut_left(20.0), 16.0, if w.connected { c.accent } else { c.text });
                r.cut_left(12.0);
                if w.secure {
                    ui.p.icon(g::LOCK, r.cut_right(18.0), 11.0, c.faint);
                }
                if w.connected {
                    ui.text(&w.ssid, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 600, c.text);
                    ui.text(tr("Connected"), rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.dim);
                } else if st.net.failed.as_deref() == Some(&w.ssid) {
                    ui.text(&w.ssid, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 400, c.text);
                    ui.text(tr("Could not connect"), rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.warn);
                } else {
                    ui.text(&w.ssid, r, 13.0, 400, c.text);
                }
                if st.wifi_ask.as_deref() == Some(&w.ssid) {
                    let mut f = a.cut_top(46.0).inset(0.0, 4.0);
                    ui.button(f.cut_right(90.0), None, tr("Connect"), Kind::Primary, Act::Submit(Field::WifiPassword));
                    f.cut_right(8.0);
                    ui.field(f, Field::WifiPassword, tr("Password"), Some(g::KEY), 13.0);
                }
            }
        }
        Quick::Bluetooth => {
            for d in &st.net.devices {
                let mut r = a.cut_top(48.0).inset(12.0, 2.0);
                ui.p.icon(g::BLUETOOTH, r.cut_left(20.0), 15.0, if d.connected { c.accent } else { c.dim });
                r.cut_left(12.0);
                if let Some(b) = d.battery {
                    ui.right(&smooth_core::i18n::percent(b), r.cut_right(44.0), 12.5, 600, c.dim);
                }
                ui.text(&d.name, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 600, c.text);
                ui.text(if d.connected { tr("Connected") } else { tr("Paired") }, rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.dim);
            }
        }
        Quick::Sound => {
            ui.text(tr("Play through"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
            for d in &st.sound.devices {
                let r = a.cut_top(44.0).inset(0.0, 2.0);
                choice(ui, r, &d.name, d.id == st.sound.device, Act::Output(d.id.clone()));
            }
            a.cut_top(12.0);
            ui.text(tr("Apps"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
            a.cut_top(4.0);
            sessions(ui, a);
        }
        Quick::Main if st.mixer => sessions(ui, a),
        _ => {}
    }
}

fn session_height(st: &State) -> f32 {
    st.sound.sessions.len().max(1) as f32 * 56.0
}

fn sessions(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    if st.sound.sessions.is_empty() {
        ui.text(tr("Nothing is playing"), a.cut_top(40.0).inset(4.0, 0.0), 13.0, 400, c.faint);
    }
    for s in &st.sound.sessions {
        let mut r = a.cut_top(56.0).inset(4.0, 2.0);
        let name = if s.exe.is_empty() { tr("System sounds").to_string() } else { st.app_name(&s.exe) };
        let i = r.cut_left(32.0).center(30.0, 30.0);
        if s.exe.is_empty() {
            ui.p.icon(g::SPEAKER, i, 18.0, c.dim);
        } else {
            ui.picture(&IconRef::App(s.exe.clone()), i);
        }
        ui.spot(i, &format!("{} {name}", if s.muted { tr("Unmute") } else { tr("Mute") }), 9.0, Act::MuteApp(s.exe.clone(), !s.muted)).role = Role::Toggle(s.muted);
        r.cut_left(12.0);
        let mut top = r.cut_top(24.0);
        ui.right(&if s.muted { tr("Muted").to_string() } else { percent(s.volume) }, top.cut_right(64.0), 11.5, 400, c.dim);
        ui.text(&name, top, 12.5, 600, c.text);
        let line = r.cut_top(18.0);
        let v = if s.muted { 0.0 } else { s.volume };
        let b = rect(line.x, line.cy() - 3.0, line.w, 6.0);
        ui.p.fill(b, 3.0, c.track);
        ui.p.fill(rect(b.x, b.y, (b.w * v).max(6.0), 6.0), 3.0, c.accent);
        ui.p.circle(b.x + 6.0 + (b.w - 12.0) * v, b.cy(), 7.0, c.accent.mix(c.text, 0.35));
        let s = ui.spot(line, &name, 0.0, Act::Slide(Slide::App(s.exe.clone())));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixer_keeps_volume_and_tray_in_place() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let closed = size(&st, ctx, Quick::Main);
        st.mixer = true;
        assert_eq!(size(&st, ctx, Quick::Main), closed);
        assert_eq!(session_height(&st), 56.0);
        st.sound.sessions = vec![smooth_platform::audio::Session { exe: String::new(), volume: 0.5, muted: false, playing: true }; 10];
        assert_eq!(size(&st, ctx, Quick::Main), closed);
        assert_eq!(session_height(&st), 560.0);
    }
}
