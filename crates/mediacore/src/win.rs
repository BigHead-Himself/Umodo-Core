//! What Windows plays films with (Media Foundation's media engine). It decodes on the graphics card where it can.

use crate::{Do, Frame, MUTE, Shared, State, UNSEEN, fit};
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{BSTR, Error, HRESULT, Interface, Result, implement, s, w};

/// Tells the player's thread what the engine says.
#[implement(IMFMediaEngineNotify)]
struct Ear(Sender<Do>);

impl IMFMediaEngineNotify_Impl for Ear_Impl {
    fn EventNotify(&self, event: u32, one: usize, two: u32) -> Result<()> {
        let _ = self.0.send(Do::Heard(event as i32, one, two));
        Ok(())
    }
}

/// The functions of Media Foundation, looked up when they are needed: some editions of Windows come without them, and Umodo has to
/// start there too.
struct Base {
    attributes: unsafe extern "system" fn(*mut Option<IMFAttributes>, u32) -> HRESULT,
    manager: unsafe extern "system" fn(*mut u32, *mut Option<IMFDXGIDeviceManager>) -> HRESULT,
    down: unsafe extern "system" fn() -> HRESULT,
}

impl Base {
    fn new() -> Option<Base> {
        unsafe {
            let m = LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let up: unsafe extern "system" fn(u32, u32) -> HRESULT = std::mem::transmute(GetProcAddress(m, s!("MFStartup"))?);
            up(MF_VERSION, MFSTARTUP_FULL).ok().ok()?;
            Some(Base {
                attributes: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(GetProcAddress(m, s!("MFCreateAttributes"))?),
                manager: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(GetProcAddress(m, s!("MFCreateDXGIDeviceManager"))?),
                down: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(GetProcAddress(m, s!("MFShutdown"))?),
            })
        }
    }
}

impl Drop for Base {
    fn drop(&mut self) {
        let _ = unsafe { (self.down)() };
    }
}

/// Where the pictures are painted before they are read.
enum Canvas {
    /// On the graphics card: a picture there, and one that can be read.
    Card { device: ID3D11Device, context: ID3D11DeviceContext, now: Option<((u32, u32), ID3D11Texture2D, ID3D11Texture2D)> },
    Plain { maker: IWICImagingFactory, now: Option<((u32, u32), IWICBitmap)> },
}

/// The graphics card, and what hands it to the engine.
fn card(base: &Base) -> Option<(Canvas, IMFDXGIDeviceManager)> {
    unsafe {
        let (mut device, mut context) = (None, None);
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context)).ok()?;
        let (device, context) = (device?, context?);
        let _ = device.cast::<ID3D11Multithread>().ok()?.SetMultithreadProtected(true);
        let (mut token, mut m) = (0, None);
        (base.manager)(&mut token, &mut m).ok().ok()?;
        let m = m?;
        m.ResetDevice(&device, token).ok()?;
        Some((Canvas::Card { device, context, now: None }, m))
    }
}

/// Rows of blue, green, red and something else, as they are wanted.
fn rows(from: *const u8, row: usize, (w, h): (u32, u32)) -> Frame {
    let (w, h) = (w as usize, h as usize);
    let mut rgba = vec![255u8; w * h * 4];
    for y in 0..h {
        let r = unsafe { std::slice::from_raw_parts(from.add(y * row), w * 4) };
        for (to, p) in rgba[y * w * 4..].chunks_exact_mut(4).zip(r.chunks_exact(4)) {
            (to[0], to[1], to[2]) = (p[2], p[1], p[0]);
        }
    }
    Frame { wide: w, high: h, rgba }
}

impl Canvas {
    /// The picture that the engine shows now, as large as `size`.
    fn take(&mut self, e: &IMFMediaEngine, size: (u32, u32)) -> Result<Frame> {
        let all = RECT { left: 0, top: 0, right: size.0 as i32, bottom: size.1 as i32 };
        let around = MFARGB { rgbAlpha: 255, ..Default::default() };
        unsafe {
            match self {
                Canvas::Card { device, context, now } => {
                    if now.as_ref().is_none_or(|n| n.0 != size) {
                        let d = D3D11_TEXTURE2D_DESC { Width: size.0, Height: size.1, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32, CPUAccessFlags: 0, MiscFlags: 0 };
                        let (mut a, mut b) = (None, None);
                        device.CreateTexture2D(&d, None, Some(&mut a))?;
                        device.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..d }, None, Some(&mut b))?;
                        *now = a.zip(b).map(|(a, b)| (size, a, b));
                    }
                    let Some((_, on, read)) = now else { return Err(Error::empty()) };
                    e.TransferVideoFrame(&*on, None, &all, Some(&around))?;
                    context.CopyResource(&*read, &*on);
                    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                    context.Map(&*read, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
                    let f = rows(m.pData as *const u8, m.RowPitch as usize, size);
                    context.Unmap(&*read, 0);
                    Ok(f)
                }
                Canvas::Plain { maker, now } => {
                    if now.as_ref().is_none_or(|n| n.0 != size) {
                        *now = Some((size, maker.CreateBitmap(size.0, size.1, &GUID_WICPixelFormat32bppBGR, WICBitmapCacheOnLoad)?));
                    }
                    let Some((_, on)) = now else { return Err(Error::empty()) };
                    e.TransferVideoFrame(&*on, None, &all, Some(&around))?;
                    let l = on.Lock(&WICRect { X: 0, Y: 0, Width: size.0 as i32, Height: size.1 as i32 }, WICBitmapLockRead.0 as u32)?;
                    let (row, mut n, mut p) = (l.GetStride()?, 0, std::ptr::null_mut());
                    l.GetDataPointer(&mut n, &mut p)?;
                    if p.is_null() || (n as usize) < row as usize * (size.1 as usize - 1) + size.0 as usize * 4 {
                        return Err(Error::empty());
                    }
                    Ok(rows(p, row as usize, size))
                }
            }
        }
    }
}

/// Why something can't be played, in plain words.
fn why(kind: usize, code: u32) -> String {
    match (kind as i32, code) {
        (_, 0xC00D4E85 | 0xC00D4E86 | 0xC00D4E87) => "Nothing is connected that sound could come out of".into(),
        (k, _) if k == MF_MEDIA_ENGINE_ERR_SRC_NOT_SUPPORTED.0 => "Windows can't play this kind of file".into(),
        (k, _) if k == MF_MEDIA_ENGINE_ERR_ENCRYPTED.0 => "It is protected, and can only be played by the program that it belongs to".into(),
        (k, _) if k == MF_MEDIA_ENGINE_ERR_DECODE.0 => "A part of it can't be read".into(),
        _ => format!("Windows can't play it ({code:08X})"),
    }
}

/// The whole life of a player.
pub fn run(path: &Path, from: Receiver<Do>, back: Sender<Do>, all: &Shared) {
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Err(e) = play(path, from, back, all) {
            let mut s = all.state.lock().unwrap();
            s.playing = false;
            s.wrong = Some(if e.code().is_ok() { "Windows comes without what plays sounds and films: it is among its optional features, as \"Media Feature Pack\"".into() } else { why(0, e.code().0 as u32) });
            drop(s);
            (all.wake)();
        }
        if com.is_ok() {
            CoUninitialize();
        }
    }
}

unsafe fn play(path: &Path, from: Receiver<Do>, back: Sender<Do>, all: &Shared) -> Result<()> {
    unsafe {
        let Some(base) = Base::new() else { return Err(Error::empty()) };
        let mut a = None;
        (base.attributes)(&mut a, 3).ok()?;
        let a = a.ok_or_else(Error::empty)?;
        let ear: IMFMediaEngineNotify = Ear(back).into();
        a.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &ear)?;
        a.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
        let mut canvas = match card(&base) {
            Some((c, m)) => {
                a.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &m)?;
                c
            }
            None => Canvas::Plain { maker: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?, now: None },
        };
        let mute = MUTE.load(Relaxed);
        let maker: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
        let e = maker.CreateInstance(if mute { MF_MEDIA_ENGINE_FORCEMUTE.0 as u32 } else { 0 }, &a)?;
        e.SetAutoPlay(false)?;
        let done = turn(&e, path, from, &mut canvas, all);
        let _ = e.Shutdown();
        drop((e, canvas, a, ear, maker));
        done
    }
}

/// Does what it is told, and says what is new, until it is told to end.
unsafe fn turn(e: &IMFMediaEngine, path: &Path, from: Receiver<Do>, canvas: &mut Canvas, all: &Shared) -> Result<()> {
    let mut room = (640, 640);
    let mut size = None;
    let mut wants = None::<f64>;
    // When it was told to go somewhere, until it is there.
    let mut going = None::<Instant>;
    let mut fresh = false;
    // Since when there is a picture: what is asked for before that is black.
    let mut first = None::<Instant>;
    let mut told = Instant::now();
    let mut speed = 1.0;
    unsafe {
        e.SetSource(&BSTR::from(path.to_string_lossy().as_ref()))?;
        loop {
            let busy = e.IsPaused().0 == 0 || going.is_some() || wants.is_some() || fresh || all.state.lock().unwrap().ready && size.is_some() && first.is_none();
            let mut next = match from.recv_timeout(if busy { Duration::from_millis(6) } else { Duration::from_millis(250) }) {
                Ok(d) => Some(d),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            };
            let (mut say, mut done) = (false, 0);
            while let Some(d) = next {
                if matches!(d, Do::Play(_) | Do::Go(_)) {
                    done += 1;
                }
                match d {
                    Do::End => return Ok(()),
                    Do::Play(true) => {
                        // At its end it begins again.
                        if wants.is_none() && going.is_none() && e.GetDuration() - e.GetCurrentTime() < 0.05 {
                            wants = Some(0.0);
                        }
                        e.Play()?;
                        // The engine forgets it when it begins again.
                        let _ = e.SetPlaybackRate(speed);
                    }
                    Do::Play(false) => e.Pause()?,
                    Do::Go(at) => wants = Some(at),
                    Do::Speed(x) => {
                        speed = x.clamp(0.1, 8.0);
                        let _ = e.SetDefaultPlaybackRate(speed);
                        let _ = e.SetPlaybackRate(speed);
                    }
                    Do::Loud(v) => e.SetVolume(v)?,
                    Do::Again(on) => e.SetLoop(on)?,
                    Do::Room(w, h) => {
                        fresh |= room != (w, h);
                        room = (w, h);
                    }
                    Do::Heard(n, one, two) => {
                        let n = MF_MEDIA_ENGINE_EVENT(n);
                        say = true;
                        if n == MF_MEDIA_ENGINE_EVENT_ERROR {
                            let mut s = all.state.lock().unwrap();
                            s.playing = false;
                            s.wrong = Some(why(one, two));
                        } else if n == MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA || n == MF_MEDIA_ENGINE_EVENT_FORMATCHANGE || n == MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY {
                            let (mut w, mut h, mut x, mut y) = (0, 0, 0, 0);
                            let video = e.HasVideo().as_bool() && e.GetNativeVideoSize(Some(&mut w), Some(&mut h)).is_ok() && w > 0 && h > 0;
                            // Pixels aren't always square.
                            if video && e.GetVideoAspectRatio(Some(&mut x), Some(&mut y)).is_ok() && x > 0 && y > 0 {
                                w = ((h as u64 * x as u64 + y as u64 / 2) / y as u64) as u32;
                            }
                            size = video.then_some((w, h));
                            fresh |= video;
                            if n == MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY {
                                first = first.or(Some(Instant::now()));
                            }
                            all.state.lock().unwrap().ready = true;
                        } else if n == MF_MEDIA_ENGINE_EVENT_ENDED {
                            // The engine doesn't call this a pause: it would go on by itself as soon as it is to begin again when it is over.
                            e.Pause()?;
                        } else if n == MF_MEDIA_ENGINE_EVENT_SEEKED {
                            going = None;
                            fresh = true;
                        }
                    }
                }
                next = from.try_recv().ok();
            }
            // One step after the other: while somebody drags the slider only the last place counts.
            if let Some(at) = wants && going.is_none_or(|t| t.elapsed().as_secs_f64() > 1.0) && all.state.lock().unwrap().ready {
                wants = None;
                if e.SetCurrentTime(at).is_ok() {
                    going = Some(Instant::now());
                }
            }
            if let Some(size) = size {
                let mut at = 0i64;
                let new = (Interface::vtable(e).OnVideoStreamTick)(Interface::as_raw(e), &mut at) == HRESULT(0);
                if new {
                    first = Some(Instant::now() - Duration::from_secs(1));
                }
                if (new || fresh) && first.is_some_and(|t| t.elapsed().as_millis() > 200) && let Ok(f) = canvas.take(e, fit(size, room)) {
                    fresh = false;
                    *all.frame.lock().unwrap() = Some(f);
                    say = true;
                }
            } else {
                fresh = false;
            }
            let playing = e.IsPaused().0 == 0 && e.IsEnded().0 == 0;
            if playing && all.seen.lock().unwrap().elapsed().as_secs_f64() > UNSEEN {
                e.Pause()?;
            }
            let long = e.GetDuration();
            let mut s = all.state.lock().unwrap();
            let was = s.clone();
            let asked = all.asked.fetch_sub(done, Relaxed) > done;
            let at = if let Some(w) = wants { w } else if going.is_some() || asked { s.at } else { e.GetCurrentTime() };
            *s = State { playing: if asked { s.playing } else { playing } && s.wrong.is_none(), at, long: if long.is_finite() { long } else { s.long }, size, ..was.clone() };
            // Its clock is worth showing 20 times a second.
            say |= s.playing != was.playing || s.ready != was.ready || (s.at != was.at && told.elapsed().as_millis() >= 50);
            drop(s);
            if say {
                told = Instant::now();
                (all.wake)();
            }
        }
    }
}
