//! The pinned and recent items Windows keeps for each app: its jump list. The layout of these files is not
//! documented, so anything unexpected gives an empty list.

use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
use windows::Win32::System::Com::StructuredStorage::{IStorage, StgOpenStorage};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, IPersistStream, IStream, CLSCTX_INPROC_SERVER, STGM_READ, STGM_SHARE_DENY_WRITE, STGM_SHARE_EXCLUSIVE};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Shell::{IShellLinkW, SHCreateMemStream, SHDefExtractIconW, SHGetFileInfoW, SHGetNameFromIDList, SHLoadIndirectString, ShellLink, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};
use crate::image::{self, Pixels};

#[derive(Clone, Debug, PartialEq)]
pub struct Jump {
    /// Empty for a line between tasks.
    pub label: String,
    /// What opens it: a path or a shell name.
    pub target: String,
    pub args: String,
    pub section: Section,
    /// For an app's own entries: the file the icon is in, and which of its icons.
    pub icon: Option<(String, i32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Section {
    Pinned,
    Recent,
    /// A list the app names itself.
    Named(String),
    Tasks,
}

/// The name of an app's file is this CRC of its id.
fn hash(id: &str) -> u64 {
    let mut c = u64::MAX;
    for b in id.to_uppercase().encode_utf16().flat_map(u16::to_le_bytes) {
        c ^= u64::from(b);
        for _ in 0..8 {
            c = (c >> 1) ^ if c & 1 == 1 { 0x92C6_4265_D321_39A4 } else { 0 };
        }
    }
    c
}

/// An app without an id of its own goes by its path, with the usual folders written as their GUIDs.
fn by_folder(path: &str) -> Option<String> {
    let folders = [
        ("ProgramW6432", "", "{6D809377-6AF0-444B-8957-A3773F02200E}"),
        ("ProgramFiles(x86)", "", "{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}"),
        ("SystemRoot", r"\System32", "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}"),
        ("SystemRoot", "", "{F38BF404-1D43-42F2-9305-67DE0B28FC23}"),
    ];
    folders.iter().find_map(|(var, under, guid)| {
        let folder = format!("{}{under}\\", std::env::var(var).ok()?);
        let start = path.get(..folder.len())?;
        start.eq_ignore_ascii_case(&folder).then(|| format!("{guid}\\{}", &path[folder.len()..]))
    })
}

struct Entry {
    stream: u32,
    used: u64,
    pin: i32,
}

fn number<const N: usize>(b: &[u8], at: usize) -> Option<[u8; N]> {
    b.get(at..at + N)?.try_into().ok()
}

/// The list of entries, as Windows 10 and 11 write it.
fn entries(b: &[u8]) -> Vec<Entry> {
    let mut out = vec![];
    if number(b, 0).map(u32::from_le_bytes).is_none_or(|v| v < 3) {
        return out;
    }
    let mut at = 32;
    while let (Some(stream), Some(used), Some(pin), Some(len)) = (number(b, at + 88), number(b, at + 100), number(b, at + 108), number(b, at + 128)) {
        out.push(Entry { stream: u32::from_le_bytes(stream), used: u64::from_le_bytes(used), pin: i32::from_le_bytes(pin) });
        at += 130 + usize::from(u16::from_le_bytes(len)) * 2 + 4;
    }
    out
}

unsafe fn stream(s: &IStorage, name: &str) -> Option<IStream> {
    unsafe { s.OpenStream(&HSTRING::from(name), None, STGM_READ | STGM_SHARE_EXCLUSIVE, 0).ok() }
}

unsafe fn take(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

unsafe fn jump(s: &IStorage, e: &Entry) -> Option<Jump> {
    unsafe {
        let data = stream(s, &format!("{:x}", e.stream))?;
        let file: IPersistStream = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        file.Load(&data).ok()?;
        let link: IShellLinkW = file.cast().ok()?;
        let list = link.GetIDList().ok()?;
        let name = SHGetNameFromIDList(list, SIGDN_NORMALDISPLAY).ok().map(|p| take(p));
        let target = SHGetNameFromIDList(list, SIGDN_DESKTOPABSOLUTEPARSING).ok().map(|p| take(p));
        CoTaskMemFree(Some(list as *const _));
        let title = link.cast::<IPropertyStore>().ok().and_then(|p| p.GetValue(&PKEY_Title).ok()).map(|v| v.to_string()).filter(|t| !t.is_empty());
        let (label, target) = (title.or(name)?, target?);
        // A web address goes by its last part, as on the taskbar.
        let label = if label.starts_with("http") { label.split('?').next().unwrap_or(&label).trim_end_matches('/').rsplit('/').next().unwrap_or(&label).to_owned() } else { label };
        let section = if e.pin >= 0 { Section::Pinned } else { Section::Recent };
        Some(Jump { label, target, args: String::new(), section, icon: None })
    }
}

/// How many entries the taskbar itself shows: the person's setting, or what Windows 11 starts with.
fn limit() -> usize {
    crate::util::reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "JumpListItems_Maximum").map_or(13, |n| (n as usize).clamp(1, 30))
}

/// Pinned entries, the app's own lists, recent ones, then its tasks. `ids` are the names the app may go by,
/// the likeliest first.
pub fn of(ids: &[String], program: &str) -> Vec<Jump> {
    let Some(dir) = std::env::var_os("APPDATA") else { return vec![] };
    let dir = std::path::Path::new(&dir).join(r"Microsoft\Windows\Recent");
    let names: Vec<u64> = ids.iter().flat_map(|i| [Some(i.clone()), by_folder(i)]).flatten().filter(|i| !i.is_empty()).map(|i| hash(&i)).collect();
    let max = limit();
    let first = |folder: &str, end: &str, read: &dyn Fn(&std::path::Path) -> Vec<Jump>| {
        names.iter().map(|n| dir.join(folder).join(format!("{n:x}.{end}"))).filter(|f| f.is_file()).map(|f| read(&f)).find(|l| !l.is_empty()).unwrap_or_default()
    };
    let mut all = first("AutomaticDestinations", "automaticDestinations-ms", &|f| read(f, max));
    let mut own_lists = first("CustomDestinations", "customDestinations-ms", &custom);
    if own_lists.is_empty() {
        own_lists = by_program(&dir.join("CustomDestinations"), program);
    }
    all.extend(own_lists);
    all.sort_by_key(|j| match j.section {
        Section::Pinned => 0,
        Section::Named(_) => 1,
        Section::Recent => 2,
        Section::Tasks => 3,
    });
    // Tasks do not count towards the limit.
    let mut counted = 0;
    all.retain(|j| {
        if j.section == Section::Tasks {
            return true;
        }
        counted += 1;
        counted <= max
    });
    all
}

/// Some apps (Steam) use a name that cannot be worked out. Their entries still start their own program, so the
/// newest list that does is theirs.
fn by_program(folder: &std::path::Path, program: &str) -> Vec<Jump> {
    if program.is_empty() {
        return vec![];
    }
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| f.path().extension().is_some_and(|e| e == "customDestinations-ms"))
        .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path())))
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files.into_iter().take(100).map(|f| custom(&f.1)).find(|l| l.iter().any(|j| j.target.eq_ignore_ascii_case(program))).unwrap_or_default()
}

/// A shortcut as it starts, both in the stored form and right after its class id.
const LINK: [u8; 20] = [0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46, 0x4C, 0, 0, 0];

/// The heading that stands right before the entry at `at`, if one does.
fn heading(b: &[u8], at: usize) -> Option<Section> {
    let word = |p: usize| number(b, p).map(u32::from_le_bytes);
    for n in 1..=200usize {
        let Some(start) = at.checked_sub(10 + 2 * n) else { break };
        if word(start) == Some(0) && number(b, start + 4).map(u16::from_le_bytes) == Some(n as u16) {
            let name: Vec<u16> = b[start + 6..start + 6 + 2 * n].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            if !name.contains(&0) {
                return Some(Section::Named(indirect(&String::from_utf16_lossy(&name))));
            }
        }
    }
    let tasks = at.checked_sub(8).and_then(word) == Some(2) && at.checked_sub(4).and_then(word).is_some_and(|n| (1..200).contains(&n));
    tasks.then_some(Section::Tasks)
}

/// Some names are only a pointer to a text inside a program.
fn indirect(s: &str) -> String {
    if !s.starts_with('@') {
        return s.to_owned();
    }
    let mut out = [0u16; 512];
    unsafe {
        if SHLoadIndirectString(&HSTRING::from(s), &mut out, None).is_err() {
            return String::new();
        }
    }
    wide(&out)
}

fn wide(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}

/// The lists an app writes itself: its own headings and its tasks.
fn custom(file: &std::path::Path) -> Vec<Jump> {
    let Ok(b) = std::fs::read(file) else { return vec![] };
    if b.len() > 1 << 22 {
        return vec![];
    }
    let mut section = None;
    let mut out = vec![];
    for at in 0..b.len().saturating_sub(LINK.len()) {
        if b[at..at + LINK.len()] != LINK {
            continue;
        }
        if let Some(found) = heading(&b, at) {
            section = Some(found);
        }
        let Some(section) = section.clone() else { continue };
        if let Some(j) = unsafe { own(&b[at + 16..], section) } {
            out.push(j);
        }
    }
    out
}

unsafe fn own(data: &[u8], section: Section) -> Option<Jump> {
    unsafe {
        let data = SHCreateMemStream(Some(data))?;
        let file: IPersistStream = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        file.Load(&data).ok()?;
        let link: IShellLinkW = file.cast().ok()?;
        let title = link.cast::<IPropertyStore>().ok().and_then(|p| p.GetValue(&PKEY_Title).ok()).map(|v| v.to_string()).unwrap_or_default();
        let (mut path, mut args, mut icon, mut index) = ([0u16; 1024], [0u16; 2048], [0u16; 1024], 0);
        let _ = link.GetPath(&mut path, std::ptr::null_mut(), 0);
        let _ = link.GetArguments(&mut args);
        let _ = link.GetIconLocation(&mut icon, &mut index);
        let mut target = wide(&path);
        let mut label = indirect(&title);
        if target.is_empty() {
            if let Ok(list) = link.GetIDList() {
                target = SHGetNameFromIDList(list, SIGDN_DESKTOPABSOLUTEPARSING).ok().map(|p| take(p)).unwrap_or_default();
                if label.is_empty() {
                    label = SHGetNameFromIDList(list, SIGDN_NORMALDISPLAY).ok().map(|p| take(p)).unwrap_or_default();
                }
                CoTaskMemFree(Some(list as *const _));
            }
        }
        // A line has no name; anything else without one cannot be shown.
        if label.is_empty() && section != Section::Tasks {
            return None;
        }
        let icon = Some(wide(&icon)).filter(|p| !p.is_empty()).map(|p| (p, index));
        let icon = icon.or_else(|| (!target.is_empty()).then(|| (target.clone(), 0)));
        Some(Jump { label, target, args: wide(&args), section, icon })
    }
}

/// The icon Windows gives a kind of file, whether or not the file is still there.
pub fn type_icon(path: &str) -> Option<Pixels> {
    unsafe {
        let mut info = SHFILEINFOW::default();
        let got = SHGetFileInfoW(&HSTRING::from(path), FILE_ATTRIBUTE_NORMAL, Some(&mut info), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES);
        if got == 0 || info.hIcon.is_invalid() {
            return None;
        }
        let p = image::from_hicon(info.hIcon);
        let _ = DestroyIcon(info.hIcon);
        p
    }
}

/// One of the icons inside a program or icon file.
pub fn icon_at(path: &str, index: i32, px: i32) -> Option<Pixels> {
    unsafe {
        let mut h = HICON::default();
        SHDefExtractIconW(&HSTRING::from(path), index, 0, Some(&mut h), None, px as u32).ok().ok()?;
        let p = image::from_hicon(h);
        let _ = DestroyIcon(h);
        p
    }
}

fn read(file: &std::path::Path, max: usize) -> Vec<Jump> {
    unsafe {
        let path = HSTRING::from(file.as_os_str());
        let Ok(storage) = StgOpenStorage(PCWSTR(path.as_ptr()), None, STGM_READ | STGM_SHARE_DENY_WRITE, None, 0) else { return vec![] };
        let Some(list) = stream(&storage, "DestList") else { return vec![] };
        let mut bytes = Vec::new();
        let mut part = [0u8; 4096];
        while bytes.len() < 1 << 20 {
            let mut read = 0u32;
            if list.Read(part.as_mut_ptr().cast(), part.len() as u32, Some(&mut read)).is_err() || read == 0 {
                break;
            }
            bytes.extend_from_slice(&part[..read as usize]);
        }
        let mut all = entries(&bytes);
        all.sort_by_key(|e| (e.pin < 0, if e.pin < 0 { u64::MAX - e.used } else { e.pin as u64 }));
        let (mut pinned, mut recent) = (0, 0);
        all.iter()
            .filter(|e| {
                let n = if e.pin >= 0 { &mut pinned } else { &mut recent };
                *n += 1;
                *n <= max
            })
            .filter_map(|e| jump(&storage, e))
            .collect()
    }
}

/// The program a shortcut starts.
pub fn link_target(path: &str) -> Option<String> {
    unsafe {
        let file: IPersistStream = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let as_file: windows::Win32::System::Com::IPersistFile = file.cast().ok()?;
        as_file.Load(&HSTRING::from(path), STGM_READ).ok()?;
        let link: IShellLinkW = file.cast().ok()?;
        let mut out = [0u16; 1024];
        link.GetPath(&mut out, std::ptr::null_mut(), 0).ok()?;
        Some(wide(&out)).filter(|p| !p.is_empty())
    }
}

/// The window being looked at: itself, whether it was minimized, and the one it lay under.
static PEEKED: std::sync::Mutex<Option<(isize, bool, isize)>> = std::sync::Mutex::new(None);

/// Shows a window for as long as the pointer is on its preview, without giving it the keyboard; nothing puts it
/// back where it was. Only documented window calls, none of which wait for the other program.
pub fn peek(window: Option<isize>) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::*;
    let Ok(mut peeked) = PEEKED.lock() else { return };
    let quiet = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    let top = |h: HWND| unsafe { GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 };
    unsafe {
        if let Some((old, minimized, under)) = peeked.take() {
            let h = HWND(old as *mut _);
            if minimized {
                let _ = ShowWindowAsync(h, SW_SHOWMINNOACTIVE);
            } else if under != 0 {
                let _ = SetWindowPos(h, Some(HWND(under as *mut _)), 0, 0, 0, 0, quiet);
            }
        }
        let Some(new) = window else { return };
        let h = HWND(new as *mut _);
        let minimized = IsIconic(h).as_bool();
        let mut under = GetWindow(h, GW_HWNDPREV).ok();
        while let Some(u) = under.filter(|u| !IsWindowVisible(*u).as_bool() || top(*u)) {
            under = GetWindow(u, GW_HWNDPREV).ok();
        }
        if minimized {
            let _ = ShowWindowAsync(h, SW_SHOWNOACTIVATE);
        }
        // Over the others: on top for a moment, then an ordinary window again.
        if !top(h) {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, quiet);
            let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, quiet);
        }
        *peeked = Some((new, minimized, under.map_or(0, |u| u.0 as isize)));
    }
}

/// The window looked at was chosen: it stays.
pub fn keep() {
    if let Ok(mut peeked) = PEEKED.lock() {
        *peeked = None;
    }
}
