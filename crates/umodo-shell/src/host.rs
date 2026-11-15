//! Hosting: runs the apps that have code and shows what they draw.
//!
//! An app with `host: thread` runs on a thread of this program; one with
//! `host: process` runs as a separate program. Both speak the hand-over
//! contract of `umodo-sdk`: the shell tells the app about its views and the
//! input in them, the app answers with triangles, and the shell paints them
//! in its own pass. The shell never waits for an app, so an app that fails
//! or hangs leaves its last picture and nothing else.

use crate::theme::Theme;
use egui::{Align2, Color32, Pos2, Sense, Shape, pos2, vec2};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use umodo_layout::{AppDef, Host, InstanceId, SectionId, TabId, Workspace};
use umodo_sdk::link::{self, ShellLink, Wake};
use umodo_sdk::protocol as p;

/// One rectangle that an app is asked to fill.
pub struct ViewReq<'a> {
    pub instance: InstanceId,
    pub app: &'a AppDef,
    /// The id of the internal tab, or of the panel section.
    pub id: u64,
    pub kind: &'a str,
    pub title: &'a str,
    pub section: bool,
    pub rect: egui::Rect,
    pub focused: bool,
    /// Whether keys may go to apps now (not while a menu is open).
    pub keys: bool,
}

#[derive(Default)]
pub struct ViewResp {
    /// A pointer button went down in the view.
    pub pressed: bool,
}

#[derive(Default)]
struct HView {
    sent: Option<p::ViewIn>,
    meshes: Vec<p::Mesh>,
    /// The meshes moved to where the view was last painted.
    drawn: Option<(Pos2, Vec<(egui::Rect, Arc<egui::Mesh>)>)>,
    cursor: p::Cursor,
    inside: bool,
}

struct Hosted {
    name: String,
    link: Option<ShellLink>,
    child: Option<std::process::Child>,
    /// Why the app is not running, if it is not.
    stopped: Option<String>,
    seq: u64,
    pending: p::FrameIn,
    /// The oldest message with input that the app has not answered yet.
    waiting: Option<(u64, Instant)>,
    views: HashMap<u64, HView>,
    textures: HashMap<u64, egui::TextureId>,
    notes: Vec<String>,
    frames: u64,
    draw_micros: u32,
    latency: Duration,
    /// Bytes of triangles and texture pixels: in the last drawing, and in all.
    payload: u64,
    payload_total: u64,
    /// How long the shell took to turn the last drawing into egui's triangles.
    convert_micros: u32,
}

impl Drop for Hosted {
    fn drop(&mut self) {
        if let Some(link) = &mut self.link {
            let _ = link.send(p::ToApp::Quit);
        }
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// What a test or a status line can know about a hosted app.
#[derive(Clone, Debug)]
pub struct HostStatus {
    pub name: String,
    pub running: bool,
    pub why: Option<String>,
    /// Drawings received.
    pub frames: u64,
    pub has_picture: bool,
    pub notes: Vec<String>,
    pub draw_micros: u32,
    pub latency: Duration,
    /// Bytes received through a process link (none for a thread).
    pub bytes: u64,
    /// Bytes of triangles and texture pixels in the last drawing, and in all.
    pub payload: u64,
    pub payload_total: u64,
    /// How long the shell took to turn the last drawing into egui's triangles.
    pub convert_micros: u32,
}

/// A view whose triangles go into places kept for them among the shell's
/// shapes, once the app has had a moment to answer this frame's input.
struct Deferred {
    instance: InstanceId,
    view: u64,
    layer: egui::LayerId,
    rect: egui::Rect,
    slots: Vec<egui::layers::ShapeIdx>,
}

pub struct Hosts {
    apps: HashMap<InstanceId, Hosted>,
    started: Instant,
    restart: Vec<InstanceId>,
    deferred: Vec<Deferred>,
    /// Set while the shell drags something: the pointer then says nothing to the apps.
    pub quiet: bool,
    /// How long a window's frame waits for apps to answer its input, so that
    /// the answer shows in the same frame. A slower app shows it in the next.
    pub wait: Duration,
}

impl Default for Hosts {
    fn default() -> Self {
        Hosts { apps: HashMap::new(), started: Instant::now(), restart: Vec::new(), deferred: Vec::new(), quiet: false, wait: Duration::from_millis(4) }
    }
}

impl Hosts {
    /// Takes in what the apps have sent since the last frame.
    pub fn begin(&mut self, ctx: &egui::Context) {
        for h in self.apps.values_mut() {
            loop {
                let Some(link) = &mut h.link else { break };
                match link.try_recv() {
                    Ok(Some(msg)) => h.apply(ctx, msg),
                    Ok(None) => break,
                    Err(_) => {
                        h.stop();
                        break;
                    }
                }
            }
            // The reason a thread ended arrives a moment after its link closes.
            if h.stopped.is_some() {
                if let Some(why) = h.link.as_ref().and_then(|l| l.ended.lock().ok().and_then(|e| e.clone())) {
                    h.stopped = Some(why);
                }
            }
        }
    }

    /// Shows one view of a hosted app and passes it the input meant for it.
    /// Returns `None` for an app without code, which the caller draws itself.
    pub fn view(&mut self, ui: &egui::Ui, th: &Theme, req: ViewReq<'_>) -> Option<ViewResp> {
        if req.app.host == Host::Placeholder {
            return None;
        }
        let ctx = ui.ctx();
        let h = self.apps.entry(req.instance).or_insert_with(|| {
            let ctx = ctx.clone();
            Hosted::start(req.app, Arc::new(move || ctx.request_repaint()))
        });
        let v = h.views.entry(req.id).or_default();
        let resp = ui.interact(req.rect, egui::Id::unique(("view", req.id)), Sense::click_and_drag());
        let mut out = ViewResp::default();
        let over = !self.quiet && (resp.contains_pointer() || resp.is_pointer_button_down_on());
        let origin = req.rect.min;

        if h.stopped.is_none() {
            let mut events = Vec::new();
            let local = |pos: &Pos2| [pos.x - origin.x, pos.y - origin.y];
            let typing = req.keys && req.focused;
            let mods = ctx.input(|i| {
                for e in &i.events {
                    match e {
                        egui::Event::PointerMoved(pos) if over => events.push(p::Event::PointerMoved(local(pos))),
                        egui::Event::PointerButton { pos, button, pressed, modifiers } if over => {
                            out.pressed |= *pressed;
                            let button = match button {
                                egui::PointerButton::Primary => 0,
                                egui::PointerButton::Secondary => 1,
                                _ => 2,
                            };
                            events.push(p::Event::PointerButton { pos: local(pos), button, pressed: *pressed, mods: mods(*modifiers) });
                        }
                        egui::Event::MouseWheel { unit, delta, modifiers, .. } if resp.contains_pointer() => {
                            events.push(p::Event::Wheel { delta: [delta.x, delta.y], lines: *unit != egui::MouseWheelUnit::Point, mods: mods(*modifiers) });
                        }
                        egui::Event::Key { key, pressed, repeat, modifiers, .. } if typing => {
                            events.push(p::Event::Key { key: key.name().to_string(), pressed: *pressed, repeat: *repeat, mods: mods(*modifiers) });
                        }
                        egui::Event::Text(t) if typing => events.push(p::Event::Text(t.clone())),
                        egui::Event::Copy if typing => events.push(p::Event::Copy),
                        egui::Event::Cut if typing => events.push(p::Event::Cut),
                        egui::Event::Paste(t) if typing => events.push(p::Event::Paste(t.clone())),
                        _ => {}
                    }
                }
                mods(i.modifiers)
            });
            if v.inside && !over {
                events.push(p::Event::PointerGone);
            }
            v.inside = over;
            let desc = p::ViewIn {
                id: p::ViewId(req.id),
                kind: req.kind.to_string(),
                title: req.title.to_string(),
                section: req.section,
                size: [req.rect.width(), req.rect.height()],
                scale: ctx.pixels_per_point(),
                focused: req.focused,
                mods,
                events: Vec::new(),
            };
            // The app hears about a view only when it changed or has input.
            if v.sent.as_ref() != Some(&desc) || !events.is_empty() {
                v.sent = Some(desc.clone());
                h.pending.views.push(p::ViewIn { events, ..desc });
            }
        }

        let painter = ui.painter().with_clip_rect(req.rect);
        painter.rect_filled(req.rect, 0.0, th.colors.content.0);
        if v.meshes.is_empty() && h.stopped.is_none() {
            painter.text(req.rect.center(), Align2::CENTER_CENTER, format!("Starting {}", h.name), th.font(), th.colors.dim.0);
        }
        // Places for the app's triangles, kept in their place among the shell's
        // shapes; `end_window` fills them.
        let slots = (0..v.meshes.len().max(4) + 4).map(|_| painter.add(Shape::Noop)).collect();
        self.deferred.push(Deferred { instance: req.instance, view: req.id, layer: ui.layer_id(), rect: req.rect, slots });
        match &h.stopped {
            Some(why) => {
                painter.rect_filled(req.rect, 0.0, th.colors.veil.0);
                if !req.section {
                    let text = format!("{} stopped: {why}.\nClick to start it again.", h.name);
                    painter.text(req.rect.center(), Align2::CENTER_CENTER, text, th.font(), th.colors.text.0);
                }
                if resp.clicked() {
                    self.restart.push(req.instance);
                }
            }
            None => {
                if over {
                    ctx.set_cursor_icon(cursor(v.cursor));
                }
                if h.waiting.is_some_and(|(_, since)| since.elapsed() > Duration::from_millis(1500)) && !req.section {
                    let badge = egui::Rect::from_min_size(req.rect.min + vec2(8.0, 8.0), vec2(150.0, 22.0));
                    painter.rect_filled(badge, 4.0, th.colors.danger.0);
                    painter.text(badge.center(), Align2::CENTER_CENTER, format!("{} is not answering", h.name), th.font(), Color32::BLACK);
                    ctx.request_repaint_after(Duration::from_millis(500));
                }
            }
        }
        Some(out)
    }

    /// Ends the frame of one window: sends each app what changed for it,
    /// waits a moment for the answers to input, and puts the apps' triangles
    /// into the places kept for them. So an app that answers within `wait`
    /// shows the answer in the same frame as the input.
    pub fn end_window(&mut self, ctx: &egui::Context, th: &Theme) {
        self.send(th);
        let deadline = Instant::now() + self.wait;
        for h in self.apps.values_mut() {
            while h.stopped.is_none() && h.waiting.is_some() {
                let left = deadline.saturating_duration_since(Instant::now());
                let Some(link) = h.link.as_mut().filter(|_| !left.is_zero()) else { break };
                match link.recv_timeout(left) {
                    Ok(Some(msg)) => h.apply(ctx, msg),
                    Ok(None) => break,
                    Err(_) => h.stop(),
                }
            }
        }
        for d in std::mem::take(&mut self.deferred) {
            let Some(h) = self.apps.get_mut(&d.instance) else { continue };
            let Some(v) = h.views.get_mut(&d.view) else { continue };
            let origin = d.rect.min;
            if !v.meshes.is_empty() && v.drawn.as_ref().is_none_or(|(at, _)| *at != origin) {
                let started = Instant::now();
                let meshes = v.meshes.iter().filter_map(|m| to_egui(m, origin, &h.textures)).collect();
                v.drawn = Some((origin, meshes));
                h.convert_micros = started.elapsed().as_micros() as u32;
            }
            let Some((_, drawn)) = &v.drawn else { continue };
            let painter = ctx.layer_painter(d.layer);
            let room = d.slots.len() - 1;
            for (slot, (clip, mesh)) in d.slots.iter().zip(drawn.iter().take(room)) {
                painter.with_clip_rect(clip.intersect(d.rect)).set(*slot, Shape::mesh(mesh.clone()));
            }
            // More pieces than places (rare): the rest share the last place.
            if drawn.len() > room {
                let rest: Vec<Shape> = drawn[room..].iter().map(|(_, m)| Shape::mesh(m.clone())).collect();
                painter.with_clip_rect(d.rect).set(d.slots[room], Shape::Vec(rest));
            }
        }
    }

    /// Sends each app what changed for it since the last time.
    fn send(&mut self, th: &Theme) {
        let time = self.started.elapsed().as_secs_f64();
        for h in self.apps.values_mut() {
            if h.pending.views.is_empty() && h.pending.gone.is_empty() {
                continue;
            }
            h.seq += 1;
            let has_input = h.pending.views.iter().any(|v| !v.events.is_empty());
            let frame = p::FrameIn { seq: h.seq, time, dark: true, font_size: th.font_size, ..std::mem::take(&mut h.pending) };
            if has_input && h.waiting.is_none() {
                h.waiting = Some((h.seq, Instant::now()));
            }
            let sent = h.link.as_mut().map(|l| l.send(p::ToApp::Frame(frame)));
            if matches!(sent, Some(Err(_))) {
                h.stop();
            }
        }
    }

    /// Ends the frame: tells the apps about views that are gone, and ends the
    /// apps that are no longer part of the workspace.
    pub fn end(&mut self, ctx: &egui::Context, ws: &Workspace, th: &Theme) {
        for id in self.restart.drain(..) {
            if let Some(h) = self.apps.remove(&id) {
                h.free_textures(ctx);
            }
        }
        let closed: Vec<InstanceId> = self.apps.keys().filter(|id| !ws.instances.contains_key(id)).copied().collect();
        for id in closed {
            if let Some(h) = self.apps.remove(&id) {
                h.free_textures(ctx);
            }
        }
        for h in self.apps.values_mut() {
            let gone: Vec<u64> = h.views.keys().filter(|id| !view_exists(ws, **id)).copied().collect();
            for id in gone {
                h.views.remove(&id);
                h.pending.gone.push(p::ViewId(id));
            }
        }
        // Places kept by a window that did not end its frame stay empty.
        self.deferred.clear();
        self.send(th);
    }

    pub fn status(&self, instance: InstanceId) -> Option<HostStatus> {
        self.apps.get(&instance).map(|h| HostStatus {
            name: h.name.clone(),
            running: h.stopped.is_none(),
            why: h.stopped.clone(),
            frames: h.frames,
            has_picture: h.views.values().any(|v| !v.meshes.is_empty()),
            notes: h.notes.clone(),
            draw_micros: h.draw_micros,
            latency: h.latency,
            bytes: h.link.as_ref().map(|l| l.bytes.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0),
            payload: h.payload,
            payload_total: h.payload_total,
            convert_micros: h.convert_micros,
        })
    }

    pub fn instances(&self) -> Vec<InstanceId> {
        self.apps.keys().copied().collect()
    }

    /// Ends the program of an app from outside, as Task Manager would.
    pub fn kill(&mut self, instance: InstanceId) -> bool {
        match self.apps.get_mut(&instance).and_then(|h| h.child.as_mut()) {
            Some(child) => child.kill().is_ok(),
            None => false,
        }
    }
}

impl Hosted {
    fn start(def: &AppDef, wake: Wake) -> Hosted {
        let mut h = Hosted {
            name: def.name.clone(),
            link: None,
            child: None,
            stopped: None,
            seq: 0,
            pending: p::FrameIn::default(),
            waiting: None,
            views: HashMap::new(),
            textures: HashMap::new(),
            notes: Vec::new(),
            frames: 0,
            draw_micros: 0,
            latency: Duration::ZERO,
            payload: 0,
            payload_total: 0,
            convert_micros: 0,
        };
        let started = match def.host {
            Host::Process => {
                let program = def.program.as_deref().unwrap_or("umodo-mock-app");
                match find_program(program) {
                    Some(path) => {
                        let mut cmd = std::process::Command::new(path);
                        if def.args.is_empty() {
                            cmd.args(["--app", def.id.as_str()]);
                        } else {
                            cmd.args(&def.args);
                        }
                        link::spawn_process(cmd, wake).map(|(link, child)| {
                            h.child = Some(child);
                            link
                        })
                    }
                    None => Err(std::io::Error::other(format!("the program \"{program}\" was not found beside Umodo; build it with `cargo build`"))),
                }
            }
            // The built-in apps of the prototype are the mock apps.
            _ => {
                let id = def.id.clone();
                link::spawn_thread(&def.id, wake, move |link| umodo_mock_app::run(&id, link))
            }
        };
        match started {
            Ok(link) => h.link = Some(link),
            Err(e) => h.stopped = Some(format!("it could not start ({e})")),
        }
        h
    }

    fn apply(&mut self, ctx: &egui::Context, msg: p::FromApp) {
        match msg {
            p::FromApp::Hello { protocol, name } => {
                if protocol != p::PROTOCOL {
                    self.notes.push(format!("{name} speaks version {protocol} of the contract; the shell speaks {}", p::PROTOCOL));
                }
            }
            p::FromApp::Note(note) => {
                self.notes.push(note);
                if self.notes.len() > 200 {
                    self.notes.remove(0);
                }
            }
            p::FromApp::Frame(out) => {
                self.frames += 1;
                self.draw_micros = out.draw_micros;
                let meshes: usize = out.views.iter().flat_map(|v| v.meshes.iter()).map(|m| m.vertices.len() + m.indices.len()).sum();
                let pixels: usize = out.textures.iter().map(|t| if let p::TextureChange::Set { rgba, .. } = &t.change { rgba.len() } else { 0 }).sum();
                self.payload = (meshes + pixels) as u64;
                self.payload_total += self.payload;
                if let Some((seq, since)) = self.waiting {
                    if out.seq >= seq {
                        self.latency = since.elapsed();
                        self.waiting = None;
                    }
                }
                let manager = ctx.tex_manager();
                let mut manager = manager.write();
                for update in out.textures {
                    match update.change {
                        p::TextureChange::Set { size, pos, linear, rgba } => {
                            let size = [size[0] as usize, size[1] as usize];
                            // A wrong size must not be able to stop the shell.
                            if rgba.len() != size[0] * size[1] * 4 || rgba.is_empty() {
                                continue;
                            }
                            let image = egui::ColorImage::from_rgba_premultiplied(size, &rgba);
                            let options = if linear { egui::TextureOptions::LINEAR } else { egui::TextureOptions::NEAREST };
                            match (pos, self.textures.get(&update.id)) {
                                (None, None) => {
                                    let id = manager.alloc(format!("app-{}", update.id), image.into(), options);
                                    self.textures.insert(update.id, id);
                                }
                                (None, Some(id)) => manager.set(*id, egui::epaint::ImageDelta::full(image, options)),
                                (Some(at), Some(id)) => manager.set(*id, egui::epaint::ImageDelta::partial([at[0] as usize, at[1] as usize], image, options)),
                                (Some(_), None) => {}
                            }
                        }
                        p::TextureChange::Free => {
                            if let Some(id) = self.textures.remove(&update.id) {
                                manager.free(id);
                            }
                        }
                    }
                }
                drop(manager);
                for view in out.views {
                    if let Some(v) = self.views.get_mut(&view.id.0) {
                        v.meshes = view.meshes;
                        v.drawn = None;
                        v.cursor = view.cursor;
                    }
                }
                if let Some(text) = out.copy_text {
                    ctx.copy_text(text);
                }
            }
        }
    }

    fn stop(&mut self) {
        if self.stopped.is_some() {
            return;
        }
        let from_thread = self.link.as_ref().and_then(|l| l.ended.lock().ok().and_then(|e| e.clone()));
        let from_child = self.child.as_mut().and_then(|c| c.wait().ok()).map(|status| match status.code() {
            Some(code) => format!("its program ended with code {code}"),
            None => "its program was ended".to_string(),
        });
        self.stopped = Some(from_thread.or(from_child).unwrap_or_else(|| "it ended".to_string()));
        self.waiting = None;
    }

    fn free_textures(&self, ctx: &egui::Context) {
        let manager = ctx.tex_manager();
        let mut manager = manager.write();
        for id in self.textures.values() {
            manager.free(*id);
        }
    }
}

/// Is there still an internal tab or a panel section with this id?
fn view_exists(ws: &Workspace, id: u64) -> bool {
    if ws.view(TabId(id)).is_some() {
        return true;
    }
    let section = SectionId(id);
    let app_panels = ws.frames.values().flat_map(|f| f.panels.panels.iter());
    let view_panels = ws.iares.values().flat_map(|ia| ia.stack.tabs.iter()).flat_map(|t| t.panels.panels.iter());
    app_panels.chain(view_panels).flat_map(|p| p.stack.tabs.iter()).any(|t| t.sections.iter().any(|s| s.id == section))
}

/// Looks for a program beside this one, and in the folders above it (a test
/// runs from a folder below the one that holds the programs).
fn find_program(name: &str) -> Option<std::path::PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().skip(1).take(6).map(|dir| dir.join(&file)).find(|p| p.is_file())
}

fn mods(m: egui::Modifiers) -> p::Mods {
    p::Mods { alt: m.alt, ctrl: m.ctrl || m.command, shift: m.shift }
}

/// Turns the triangles of an app into a mesh the shell can paint, placed at
/// `origin`. Anything malformed is dropped: an app must not be able to stop
/// the shell with bad data.
fn to_egui(m: &p::Mesh, origin: Pos2, textures: &HashMap<u64, egui::TextureId>) -> Option<(egui::Rect, Arc<egui::Mesh>)> {
    if m.vertices.len() % p::VERTEX_BYTES != 0 || m.indices.len() % 12 != 0 {
        return None;
    }
    let count = m.vertices.len() / p::VERTEX_BYTES;
    let mut mesh = egui::Mesh::with_texture(*textures.get(&m.texture)?);
    mesh.vertices.reserve(count);
    for c in m.vertices.chunks_exact(p::VERTEX_BYTES) {
        let f = |i: usize| f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]);
        let (x, y) = (f(0), f(4));
        if !(x.is_finite() && y.is_finite()) {
            return None;
        }
        mesh.vertices.push(egui::epaint::Vertex { pos: pos2(x + origin.x, y + origin.y), uv: pos2(f(8), f(12)), color: Color32::from_rgba_premultiplied(c[16], c[17], c[18], c[19]) });
    }
    mesh.indices.reserve(m.indices.len() / 4);
    for c in m.indices.chunks_exact(4) {
        let i = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        if i as usize >= count {
            return None;
        }
        mesh.indices.push(i);
    }
    let clip = egui::Rect::from_min_size(origin + vec2(m.clip[0], m.clip[1]), vec2(m.clip[2], m.clip[3]));
    Some((clip, Arc::new(mesh)))
}

fn cursor(c: p::Cursor) -> egui::CursorIcon {
    match c {
        p::Cursor::Default => egui::CursorIcon::Default,
        p::Cursor::Hand => egui::CursorIcon::PointingHand,
        p::Cursor::Text => egui::CursorIcon::Text,
        p::Cursor::Grab => egui::CursorIcon::Grab,
        p::Cursor::Grabbing => egui::CursorIcon::Grabbing,
        p::Cursor::ResizeHorizontal => egui::CursorIcon::ResizeHorizontal,
        p::Cursor::ResizeVertical => egui::CursorIcon::ResizeVertical,
        p::Cursor::Crosshair => egui::CursorIcon::Crosshair,
        p::Cursor::NotAllowed => egui::CursorIcon::NotAllowed,
    }
}
