//! The pinned and recent items Windows keeps for each app: its jump list. The layout of these files is not
//! documented, so anything unexpected gives an empty list.

use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
use windows::Win32::System::Com::StructuredStorage::{IStorage, StgOpenStorage};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, IPersistStream, IStream, CLSCTX_INPROC_SERVER, STGM_READ, STGM_SHARE_DENY_WRITE, STGM_SHARE_EXCLUSIVE};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{IShellLinkW, SHGetNameFromIDList, ShellLink, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY};

#[derive(Clone, Debug, PartialEq)]
pub struct Jump {
    pub label: String,
    /// What opens it: a path or a shell name.
    pub target: String,
    pub pinned: bool,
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
        Some(Jump { label, target, pinned: e.pin >= 0 })
    }
}

/// Pinned ones in their order, then the recent ones, newest first. `ids` are the names the app may go by,
/// the likeliest first: the first that has a list with something in it wins.
pub fn of(ids: &[String]) -> Vec<Jump> {
    let Some(dir) = std::env::var_os("APPDATA") else { return vec![] };
    let dir = std::path::Path::new(&dir).join(r"Microsoft\Windows\Recent\AutomaticDestinations");
    ids.iter()
        .flat_map(|i| [Some(i.clone()), by_folder(i)])
        .flatten()
        .filter(|i| !i.is_empty())
        .map(|i| dir.join(format!("{:x}.automaticDestinations-ms", hash(&i))))
        .filter(|f| f.is_file())
        .map(|f| read(&f))
        .find(|list| !list.is_empty())
        .unwrap_or_default()
}

fn read(file: &std::path::Path) -> Vec<Jump> {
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
                *n <= 8
            })
            .filter_map(|e| jump(&storage, e))
            .collect()
    }
}
