//! The clipboard of Windows, in a window station of its own: it has another clipboard than the one that people use.

#![cfg(windows)]

use umodo_core::sys::Clip;

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateWindowStationW(name: *const u16, flags: u32, access: u32, security: *const u8) -> *mut u8;
    fn SetProcessWindowStation(station: *mut u8) -> i32;
    fn RegisterClipboardFormatW(name: *const u16) -> u32;
}

fn format(name: &str) -> u32 {
    let w: Vec<u16> = name.encode_utf16().chain([0]).collect();
    unsafe { RegisterClipboardFormatW(w.as_ptr()) }
}

#[test]
fn it_comes_back_in_every_form() {
    const ALL: u32 = 0x1000_0000;
    let own = unsafe {
        let s = CreateWindowStationW(std::ptr::null(), 0, ALL, std::ptr::null());
        !s.is_null() && SetProcessWindowStation(s) != 0
    };
    assert!(own, "this would change what somebody has copied");
    let sys = umodo_core::os::sys();
    let (html, tied) = (format("HTML Format"), format("Embed Source"));
    let text: Vec<u8> = "é 1\r\n2\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let dib: Vec<u8> = [40i32, 2, 1].iter().flat_map(|n| n.to_le_bytes()).chain([1, 0, 32, 0]).chain([0; 24]).chain([1, 2, 3, 255, 4, 5, 6, 255]).collect();
    let raw = vec![(13, text), (html, b"<b>1</b>".to_vec()), (tied, vec![1]), (8, dib)];
    sys.copy(&Clip { raw: raw.clone(), ..Default::default() }).unwrap();

    let was = sys.whole_clip().unwrap();
    assert_eq!((was.text.as_deref(), was.secret), (Some("é 1\r\n2"), false));
    // Windows makes other forms of these, and one means nothing without the program that it comes from.
    let forms = |c: &Clip| c.raw.iter().map(|f| f.0).collect::<Vec<_>>();
    assert_eq!(forms(&was), [13, html, 8]);
    assert!(was.raw.iter().all(|(f, v)| raw.iter().any(|(g, w)| f == g && v.starts_with(w))));

    // A text that is only there to be pasted: no history of the clipboard gets it.
    let n = sys.copied();
    sys.copy(&Clip { secret: true, ..Clip::text("other\ntext") }).unwrap();
    let c = sys.clip().unwrap();
    assert!(sys.copied() != n && c.secret && c.text.as_deref() == Some("other\r\ntext"));
    let all = forms(&sys.whole_clip().unwrap());
    assert!(["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"].iter().all(|f| all.contains(&format(f))));

    sys.copy(&was).unwrap();
    let now = sys.whole_clip().unwrap();
    assert_eq!((forms(&now), now.text, now.secret), (forms(&was), was.text, false));
    // And nothing at all, if that is what was there.
    sys.copy(&Clip::default()).unwrap();
    assert!(sys.whole_clip().unwrap().is_empty());
}
