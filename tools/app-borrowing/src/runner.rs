//! The app side of the v2 sketch, for apps drawn with egui: what an SDK would
//! do for them. Views in, triangles out, as in umodo-sdk, plus parameters,
//! ports, embeds, declared keys and saved state.
//!
//! An embed is a shape in the host's own painter (`embed`), so its place in
//! the z-order is wherever the host paints it: under a selection outline drawn
//! afterwards, above the box's frame drawn before.

use crate::link::AppLink;
use crate::proto::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub trait App: Send {
    fn name(&self) -> String;
    fn kinds(&self) -> Vec<String>;
    /// Draws one view.
    fn view(&mut self, ui: &mut egui::Ui, v: &mut ViewCx);
    /// Work between frames (a file changed on disk...). True: draw every view again.
    fn tick(&mut self) -> bool {
        false
    }
    fn tick_every(&self) -> Option<Duration> {
        None
    }
    /// After the views with input were drawn: did the engine change in a way
    /// that the app's other views show? Then they are drawn in the same message.
    fn take_changed(&mut self) -> bool {
        false
    }
    fn gone(&mut self, _id: ViewId) {}
    fn max_texture_side(&self) -> usize {
        2048
    }
    /// One egui context (and so one font atlas) for all views, instead of one per view.
    fn shared_context(&self) -> bool {
        false
    }
}

pub struct ViewCx<'a> {
    pub id: ViewId,
    pub kind: &'a str,
    pub size: [f32; 2],
    pub scale: f32,
    pub focused: bool,
    pub live: bool,
    pub params: &'a Params,
    pub inputs: &'a Params,
    pub restore: Option<Vec<u8>>,
    pub embeds_live: &'a [(String, bool)],
    pub outputs: Params,
    pub keys: Vec<String>,
    pub state: Option<Vec<u8>>,
    pub marks: Vec<(String, String)>,
}

impl ViewCx<'_> {
    pub fn param(&self, k: &str) -> Option<&Value> {
        get(self.params, k)
    }
    pub fn input(&self, k: &str) -> Option<&Value> {
        get(self.inputs, k)
    }
    /// The linked input if there is one, otherwise the parameter of the same name.
    pub fn value(&self, k: &str) -> Option<&Value> {
        self.input(k).or_else(|| self.param(k))
    }
    pub fn text(&self, k: &str) -> Option<String> {
        self.value(k).and_then(|v| v.text()).map(str::to_string)
    }
    pub fn num(&self, k: &str) -> Option<f64> {
        self.value(k).and_then(|v| v.num())
    }
    pub fn items(&self, k: &str) -> Vec<String> {
        self.value(k).and_then(|v| v.items()).map(<[String]>::to_vec).unwrap_or_default()
    }
    pub fn output(&mut self, k: &str, v: Value) {
        set(&mut self.outputs, k, v)
    }
    pub fn mark(&mut self, k: &str, v: impl ToString) {
        self.marks.push((k.to_string(), v.to_string()));
    }
    pub fn embed_live(&self, key: &str) -> bool {
        self.embeds_live.iter().any(|(k, l)| k == key && *l)
    }
}

/// What a host paints where a view of another app goes.
pub struct EmbedMark {
    pub key: String,
    pub kind: String,
    pub params: Params,
    pub zoom: f32,
    pub live: bool,
}

pub fn embed(painter: &egui::Painter, rect: egui::Rect, mark: EmbedMark) {
    painter.add(egui::Shape::Callback(egui::PaintCallback { rect, callback: Arc::new(mark) }));
}

struct ViewState {
    last: ViewIn,
    ctx: Option<egui::Context>,
    textures: BTreeSet<u64>,
    wake: Option<Instant>,
    restore: Option<Vec<u8>>,
    sent_outputs: Params,
}

fn texture_id(ctx_key: u64, id: egui::TextureId) -> u64 {
    let local = match id {
        egui::TextureId::Managed(n) => n,
        egui::TextureId::User(n) => n | (1 << 23),
    };
    (ctx_key << 24) | (local & 0xff_ffff)
}

/// Runs the app until the shell ends it or the link closes.
pub fn run(mut app: impl App, mut link: AppLink) {
    let started = Instant::now();
    let shared = app.shared_context().then(egui::Context::default);
    let max_side = app.max_texture_side();
    let mut views: BTreeMap<ViewId, ViewState> = BTreeMap::new();
    let mut shared_textures: BTreeSet<u64> = BTreeSet::new();
    let mut seq = 0;
    let mut next_tick = app.tick_every().map(|d| Instant::now() + d);
    if link.send(FromApp::Hello { protocol: PROTOCOL, name: app.name(), kinds: app.kinds() }).is_err() {
        return;
    }
    loop {
        let now = Instant::now();
        let mut wake = views.values().filter_map(|v| v.wake).min();
        if let Some(t) = next_tick {
            wake = Some(wake.map_or(t, |w| w.min(t)));
        }
        let timeout = wake.map(|t| t.saturating_duration_since(now));
        let mut events: BTreeMap<ViewId, Vec<Event>> = BTreeMap::new();
        let mut dirty: BTreeSet<ViewId> = BTreeSet::new();
        let mut out = FrameOut::default();
        let mut next = match link.recv(timeout) {
            Ok(m) => m,
            Err(_) => return,
        };
        while let Some(msg) = next {
            match msg {
                ToApp::Quit => return,
                ToApp::Frame(f) => {
                    seq = f.seq;
                    for id in f.gone {
                        if let Some(v) = views.remove(&id) {
                            app.gone(id);
                            out.textures.extend(v.textures.into_iter().map(|id| TextureUpdate { id, change: TextureChange::Free }));
                        }
                        dirty.remove(&id);
                    }
                    for mut v in f.views {
                        let evs = std::mem::take(&mut v.events);
                        events.entry(v.id).or_default().extend(evs);
                        dirty.insert(v.id);
                        let restore = v.restore.take();
                        match views.get_mut(&v.id) {
                            Some(s) => {
                                s.last = v;
                                if restore.is_some() {
                                    s.restore = restore;
                                }
                            }
                            None => {
                                let ctx = if shared.is_some() { None } else { Some(egui::Context::default()) };
                                views.insert(v.id, ViewState { last: v, ctx, textures: BTreeSet::new(), wake: None, restore, sent_outputs: Vec::new() });
                            }
                        }
                    }
                }
            }
            next = match link.recv(Some(Duration::ZERO)) {
                Ok(m) => m,
                Err(_) => return,
            };
        }
        let now = Instant::now();
        if next_tick.is_some_and(|t| t <= now) {
            if app.tick() {
                dirty.extend(views.keys().copied());
            }
            next_tick = app.tick_every().map(|d| now + d);
        }
        for (id, v) in &views {
            if v.wake.is_some_and(|t| t <= now) {
                dirty.insert(*id);
            }
        }
        if dirty.is_empty() && out.textures.is_empty() {
            continue;
        }
        out.seq = seq;
        let time = started.elapsed().as_secs_f64();
        let mut drawn: BTreeMap<ViewId, ViewOut> = BTreeMap::new();
        for id in &dirty {
            let evs = events.remove(id).unwrap_or_default();
            if let Some(vo) = draw(&mut app, &mut views, *id, evs, time, shared.as_ref(), &mut shared_textures, max_side, &mut out.textures) {
                drawn.insert(*id, vo);
            }
        }
        // The engine changed: every view of the app shows it, in this same message.
        if app.take_changed() {
            let ids: Vec<ViewId> = views.keys().copied().collect();
            for id in ids {
                if let Some(mut vo) = draw(&mut app, &mut views, id, Vec::new(), time, shared.as_ref(), &mut shared_textures, max_side, &mut out.textures) {
                    if let Some(prev) = drawn.remove(&id) {
                        for (k, v) in prev.outputs {
                            if get(&vo.outputs, &k).is_none() {
                                vo.outputs.push((k, v));
                            }
                        }
                        if vo.state.is_none() {
                            vo.state = prev.state;
                        }
                    }
                    drawn.insert(id, vo);
                }
            }
            let _ = app.take_changed();
        }
        out.views = drawn.into_values().collect();
        out.draw_micros = now.elapsed().as_micros() as u32;
        if link.send(FromApp::Frame(out)).is_err() {
            return;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw(
    app: &mut impl App,
    views: &mut BTreeMap<ViewId, ViewState>,
    id: ViewId,
    events: Vec<Event>,
    time: f64,
    shared: Option<&egui::Context>,
    shared_textures: &mut BTreeSet<u64>,
    max_side: usize,
    textures: &mut Vec<TextureUpdate>,
) -> Option<ViewOut> {
    let state = views.get_mut(&id)?;
    let v = state.last.clone();
    let (ctx, ctx_key) = match (&state.ctx, shared) {
        (Some(c), _) => (c.clone(), id.0),
        (None, Some(s)) => (s.clone(), 0),
        _ => return None,
    };
    let mut raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(v.size[0].max(1.0), v.size[1].max(1.0)))),
        time: Some(time),
        focused: v.focused,
        max_texture_side: Some(max_side),
        ..Default::default()
    };
    raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(v.scale);
    raw.events = events.into_iter().filter_map(event).collect();
    let mut cx = ViewCx {
        id,
        kind: &v.kind,
        size: v.size,
        scale: v.scale,
        focused: v.focused,
        live: v.live,
        params: &v.params,
        inputs: &v.inputs,
        restore: state.restore.take(),
        embeds_live: &v.embeds_live,
        outputs: Vec::new(),
        keys: Vec::new(),
        state: None,
        marks: Vec::new(),
    };
    // No background: each app paints its own, so a view can be see-through (a drawing layer).
    let mut full = ctx.run_ui(raw, |ui| {
        app.view(ui, &mut cx);
    });
    for (tex, delta) in full.textures_delta.set.iter().flat_map(|(tex, deltas)| deltas.iter().map(move |d| (tex, d))) {
        let tid = texture_id(ctx_key, *tex);
        if ctx_key == 0 {
            shared_textures.insert(tid);
        } else {
            state.textures.insert(tid);
        }
        let egui::ImageData::Color(image) = &delta.image;
        textures.push(TextureUpdate {
            id: tid,
            change: TextureChange::Set {
                size: [image.size[0] as u32, image.size[1] as u32],
                pos: delta.pos.map(|p| [p[0] as u32, p[1] as u32]),
                linear: delta.options.magnification == egui::TextureFilter::Linear,
                rgba: image.as_raw().to_vec(),
            },
        });
    }
    for tex in &full.textures_delta.free {
        let tid = texture_id(ctx_key, *tex);
        state.textures.remove(&tid);
        shared_textures.remove(&tid);
        textures.push(TextureUpdate { id: tid, change: TextureChange::Free });
    }
    full.textures_delta.clear();
    let delay = full.viewport_output.get(&egui::ViewportId::ROOT).map(|o| o.repaint_delay).unwrap_or(Duration::MAX);
    state.wake = (delay < Duration::from_secs(3600)).then(|| Instant::now() + delay.max(Duration::from_millis(16)));
    let mut meshes = Vec::new();
    let mut embeds = Vec::new();
    for prim in ctx.tessellate(full.shapes, full.pixels_per_point) {
        let c = prim.clip_rect;
        match prim.primitive {
            egui::epaint::Primitive::Mesh(mesh) => meshes.push(Mesh {
                clip: [c.min.x, c.min.y, c.width(), c.height()],
                texture: texture_id(ctx_key, mesh.texture_id),
                vertices: bytemuck::cast_slice::<egui::epaint::Vertex, u8>(&mesh.vertices).to_vec(),
                indices: bytemuck::cast_slice::<u32, u8>(&mesh.indices).to_vec(),
            }),
            egui::epaint::Primitive::Callback(cb) => {
                if let Some(m) = cb.callback.downcast_ref::<EmbedMark>() {
                    let r = cb.rect;
                    embeds.push(Embed {
                        key: m.key.clone(),
                        kind: m.kind.clone(),
                        params: m.params.clone(),
                        slot: meshes.len() as u32,
                        rect: [r.min.x, r.min.y, r.width(), r.height()],
                        clip: [c.min.x, c.min.y, c.width(), c.height()],
                        zoom: m.zoom,
                        live: m.live,
                    });
                }
            }
        }
    }
    // Only output ports whose value changed travel.
    let mut outputs = Vec::new();
    for (k, val) in std::mem::take(&mut cx.outputs) {
        if get(&state.sent_outputs, &k) != Some(&val) {
            set(&mut state.sent_outputs, &k, val.clone());
            outputs.push((k, val));
        }
    }
    let cursor = match full.platform_output.cursor_icon {
        egui::CursorIcon::PointingHand => Cursor::Hand,
        egui::CursorIcon::Text => Cursor::Text,
        egui::CursorIcon::Grab => Cursor::Grab,
        egui::CursorIcon::Grabbing => Cursor::Grabbing,
        _ => Cursor::Default,
    };
    Some(ViewOut { id, meshes, embeds, outputs, keys: cx.keys, state: cx.state, marks: cx.marks, cursor })
}

fn mods(m: Mods) -> egui::Modifiers {
    egui::Modifiers { alt: m.alt, ctrl: m.ctrl, shift: m.shift, mac_cmd: false, command: m.ctrl }
}

fn event(e: Event) -> Option<egui::Event> {
    let pos = |p: [f32; 2]| egui::pos2(p[0], p[1]);
    Some(match e {
        Event::PointerMoved(p) => egui::Event::PointerMoved(pos(p)),
        Event::PointerButton { pos: p, button, pressed, mods: m } => egui::Event::PointerButton {
            pos: pos(p),
            button: match button {
                0 => egui::PointerButton::Primary,
                1 => egui::PointerButton::Secondary,
                _ => egui::PointerButton::Middle,
            },
            pressed,
            modifiers: mods(m),
        },
        Event::PointerGone => egui::Event::PointerGone,
        Event::Wheel { delta, lines, mods: m } => egui::Event::MouseWheel {
            unit: if lines { egui::MouseWheelUnit::Line } else { egui::MouseWheelUnit::Point },
            delta: egui::vec2(delta[0], delta[1]),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: mods(m),
        },
        Event::Key { key, pressed, repeat, mods: m } => egui::Event::Key { key: egui::Key::from_name(&key)?, physical_key: None, pressed, repeat, modifiers: mods(m) },
        Event::Text(t) => egui::Event::Text(t),
        Event::Copy => egui::Event::Copy,
        Event::Cut => egui::Event::Cut,
        Event::Paste(t) => egui::Event::Paste(t),
    })
}
