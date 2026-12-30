//! What only Windows' own shell knows: which folders Explorer shows, and shortcuts.

use std::path::{Path, PathBuf};
use windows::Win32::Foundation::SIZE;
use windows::Win32::System::Com::{CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, STGM_READ};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{AssocQueryStringW, ASSOCF_NONE, ASSOCSTR_EXECUTABLE, IShellItemImageFactory, IShellLinkW, IShellWindows, IWebBrowser2, SHCreateItemFromIDList, SHCreateItemFromParsingName, SIIGBF_ICONONLY, ShellLink, ShellWindows};
use windows::core::{HSTRING, Interface, PCWSTR, PWSTR};

fn begin() {
    // It may have been done before.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
}

/// Explorer's windows, each with the folder in the tab that is in front. The last used one isn't known: any order.
pub fn folders(title: impl Fn(i64) -> String) -> Vec<(i64, PathBuf)> {
    begin();
    let look = || -> windows::core::Result<Vec<(i64, PathBuf, String)>> {
        let all: IShellWindows = unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_ALL) }?;
        let mut l = vec![];
        for i in 0..unsafe { all.Count() }? {
            let Ok(w) = unsafe { all.Item(&VARIANT::from(i)) }.and_then(|d| d.cast::<IWebBrowser2>()) else { continue };
            let (Ok(h), Ok(url), Ok(name)) = (unsafe { w.HWND() }, unsafe { w.LocationURL() }, unsafe { w.LocationName() }) else { continue };
            if let Some(p) = crate::launch::path_in(&url.to_string()) {
                l.push((h.0 as i64, p, name.to_string()));
            }
        }
        Ok(l)
    };
    let l = look().unwrap_or_default();
    // Each tab counts as a window of its own. That of the others isn't what one would see.
    l.iter().filter(|(id, p, name)| {
        if l.iter().filter(|x| x.0 == *id).count() < 2 {
            return true;
        }
        let t = title(*id).to_lowercase();
        t.starts_with(&name.to_lowercase()) || t.starts_with(&p.to_string_lossy().to_lowercase())
    }).map(|(id, p, _)| (*id, p.clone())).collect()
}

/// Makes a shortcut.
pub fn link(at: &Path, to: &Path, args: &str) -> Result<(), String> {
    begin();
    let make = || -> windows::core::Result<()> {
        unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(&HSTRING::from(to))?;
            if !args.is_empty() {
                l.SetArguments(&HSTRING::from(args))?;
            }
            if let Some(d) = to.parent().filter(|d| d.is_dir()) {
                l.SetWorkingDirectory(&HSTRING::from(d))?;
            }
            l.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
        }
    };
    make().map_err(|e| format!("{}: {e}", at.display()))
}

/// Where the picture of a shortcut is: a file, and which one in it. Its own, or that of what it leads to.
pub fn picture(at: &Path) -> Option<(PathBuf, i32)> {
    let whole = |s: &str| {
        let s = s.trim_matches('"');
        let (mut out, mut rest) = (String::new(), s);
        while let Some((a, b)) = rest.split_once('%') {
            let Some((name, c)) = b.split_once('%') else { break };
            out += a;
            out += &std::env::var(name).unwrap_or_default();
            rest = c;
        }
        PathBuf::from(out + rest)
    };
    if at.extension().is_some_and(|e| e.eq_ignore_ascii_case("url")) {
        let s = String::from_utf8_lossy(&std::fs::read(at).ok()?).into_owned();
        let of = |k: &str| s.lines().find_map(|l| l.trim().strip_prefix(k)).map(str::to_string);
        return Some((whole(&of("IconFile=")?), of("IconIndex=").and_then(|n| n.parse().ok()).unwrap_or(0))).filter(|p| p.0.is_file());
    }
    begin();
    let look = || -> windows::core::Result<(String, i32, String)> {
        unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.cast::<IPersistFile>()?.Load(&HSTRING::from(at), STGM_READ)?;
            let (mut a, mut b, mut n) = ([0u16; 1024], [0u16; 1024], 0);
            l.GetIconLocation(&mut a, &mut n)?;
            let _ = l.GetPath(&mut b, std::ptr::null_mut(), 0);
            let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]);
            Ok((text(&a), n, text(&b)))
        }
    };
    let (own, n, to) = look().ok()?;
    [(whole(&own), n), (whole(&to), 0)].into_iter().find(|p| p.0.is_file())
}

/// What a shortcut leads to. That needn't be a file: apps from the store, the recycle bin.
unsafe fn behind(at: &str) -> windows::core::Result<IShellItemImageFactory> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.cast::<IPersistFile>()?.Load(&HSTRING::from(at), STGM_READ)?;
        let id = l.GetIDList()?;
        let f = SHCreateItemFromIDList(id);
        CoTaskMemFree(Some(id as *const _));
        f
    }
}

/// The icon that Explorer shows for a thing, also for shortcuts to apps that aren't files. A bitmap, which belongs to who asked.
pub fn icon(at: &str, size: u32) -> Option<isize> {
    begin();
    let look = || -> windows::core::Result<isize> {
        unsafe {
            let f = if at.to_lowercase().ends_with(".lnk") { behind(at) } else { SHCreateItemFromParsingName(&HSTRING::from(at), None) };
            let f: IShellItemImageFactory = f.or_else(|_| SHCreateItemFromParsingName(&HSTRING::from(at), None))?;
            Ok(f.GetImage(SIZE { cx: size as i32, cy: size as i32 }, SIIGBF_ICONONLY)?.0 as isize)
        }
    };
    look().ok().filter(|b| *b != 0)
}

/// The program that opens files with this ending, or addresses that begin like this: ".txt", "http".
pub fn opens(what: &str) -> Option<PathBuf> {
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, &HSTRING::from(what), PCWSTR::null(), Some(PWSTR(b.as_mut_ptr())), &mut n) }.ok().ok()?;
    let s = String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1).min(b.len())]);
    Some(PathBuf::from(s)).filter(|p| p.is_file())
}
