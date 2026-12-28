//! Lets an app draw its views with egui. Each view has its own egui context,
//! so a view behaves like a small screen: pop-ups stay inside it.

use crate::link::AppLink;
use crate::protocol::*;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

/// What an app knows about the view it is drawing.
#[derive(Clone, Debug)]
pub struct ViewInfo {
    pub id: ViewId,
    pub kind: String,
    pub title: String,
    pub section: bool,
    pub focused: bool,
}

pub trait App {
    /// Draws one view.
    fn view(&mut self, ui: &mut egui::Ui, view: &ViewInfo);

    /// Lines for the log of the shell, collected after each drawing.
    fn notes(&mut self) -> Vec<String> {
        Vec::new()
    }
}

struct ViewState {
    last: ViewIn,
    ctx: egui::Context,
    textures: BTreeSet<u64>,
    /// When the view asked to be drawn again without new input.
    wake: Option<Instant>,
}

/// Texture ids are per egui context; the view id makes them unique per app.
fn texture_id(view: ViewId, id: egui::TextureId) -> u64 {
    let local = match id {
        egui::TextureId::Managed(n) => n,
        egui::TextureId::User(n) => n | (1 << 23),
    };
    (view.0 << 24) | (local & 0xff_ffff)
}

/// Runs the app until the shell ends it or the link closes.
pub fn run(mut app: impl App, name: &str, mut link: AppLink) {
    let started = Instant::now();
    let mut views: BTreeMap<ViewId, ViewState> = BTreeMap::new();
    let mut seq = 0;
    let (mut dark, mut font_size) = (true, 13.0);
    if link.send(FromApp::Hello { protocol: PROTOCOL, name: name.to_string() }).is_err() {
        return;
    }
    loop {
        let wait = views.values().filter_map(|v| v.wake).min().map(|t| t.saturating_duration_since(Instant::now()));
        let mut events: BTreeMap<ViewId, Vec<Event>> = BTreeMap::new();
        let mut out = FrameOut::default();
        let mut next = match link.recv(wait) {
            Ok(m) => m,
            Err(_) => return,
        };
        // Everything that is already waiting is handled in one drawing.
        while let Some(msg) = next {
            match msg {
                ToApp::Quit => return,
                ToApp::Frame(f) => {
                    seq = f.seq;
                    (dark, font_size) = (f.dark, f.font_size);
                    for id in f.gone {
                        if let Some(v) = views.remove(&id) {
                            out.textures.extend(v.textures.into_iter().map(|id| TextureUpdate { id, change: TextureChange::Free }));
                        }
                    }
                    for mut v in f.views {
                        events.entry(v.id).or_default().append(&mut v.events);
                        match views.get_mut(&v.id) {
                            Some(state) => state.last = v,
                            None => {
                                views.insert(v.id, ViewState { last: v, ctx: egui::Context::default(), textures: BTreeSet::new(), wake: None });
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
        for (id, v) in &views {
            if v.wake.is_some_and(|t| t <= now) {
                events.entry(*id).or_default();
            }
        }
        if events.is_empty() && out.textures.is_empty() {
            continue;
        }
        out.seq = seq;
        for (id, events) in events {
            let Some(state) = views.get_mut(&id) else { continue };
            out.views.push(draw(&mut app, state, events, started.elapsed().as_secs_f64(), dark, font_size, &mut out.textures, &mut out.copy_text));
        }
        out.draw_micros = now.elapsed().as_micros() as u32;
        for note in app.notes() {
            if link.send(FromApp::Note(note)).is_err() {
                return;
            }
        }
        if link.send(FromApp::Frame(out)).is_err() {
            return;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw(app: &mut impl App, state: &mut ViewState, events: Vec<Event>, time: f64, dark: bool, font_size: f32, textures: &mut Vec<TextureUpdate>, copy_text: &mut Option<String>) -> ViewOut {
    let v = &state.last;
    let id = v.id;
    let info = ViewInfo { id, kind: v.kind.clone(), title: v.title.clone(), section: v.section, focused: v.focused };
    let mut raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(v.size[0].max(1.0), v.size[1].max(1.0)))),
        time: Some(time),
        focused: v.focused,
        system_theme: Some(if dark { egui::Theme::Dark } else { egui::Theme::Light }),
        ..Default::default()
    };
    raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(v.scale);
    raw.events = std::iter::once(egui::Event::ModifiersChanged(mods(v.mods))).chain(events.into_iter().filter_map(event)).collect();
    state.ctx.all_styles_mut(|style| {
        for (text_style, font) in style.text_styles.iter_mut() {
            font.size = match text_style {
                egui::TextStyle::Heading => font_size * 1.4,
                egui::TextStyle::Small => font_size * 0.8,
                _ => font_size,
            };
        }
    });
    let margin = if info.section { 4 } else { 8 };
    let mut full = state.ctx.run_ui(raw, |ui| {
        egui::Frame::new().fill(ui.visuals().panel_fill).inner_margin(margin).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            app.view(ui, &info);
        });
    });
    for (tex, delta) in full.textures_delta.set.iter().flat_map(|(tex, deltas)| deltas.iter().map(move |d| (tex, d))) {
        let tex = texture_id(id, *tex);
        state.textures.insert(tex);
        let egui::ImageData::Color(image) = &delta.image;
        let change = TextureChange::Set {
            size: [image.size[0] as u32, image.size[1] as u32],
            pos: delta.pos.map(|p| [p[0] as u32, p[1] as u32]),
            linear: delta.options.magnification == egui::TextureFilter::Linear,
            rgba: image.as_raw().to_vec(),
        };
        textures.push(TextureUpdate { id: tex, change });
    }
    for tex in &full.textures_delta.free {
        let tex = texture_id(id, *tex);
        state.textures.remove(&tex);
        textures.push(TextureUpdate { id: tex, change: TextureChange::Free });
    }
    // The changes were passed on; egui insists on being told so.
    full.textures_delta.clear();
    for command in &full.platform_output.commands {
        if let egui::OutputCommand::CopyText(text) = command {
            *copy_text = Some(text.clone());
        }
    }
    let delay = full.viewport_output.get(&egui::ViewportId::ROOT).map(|o| o.repaint_delay).unwrap_or(Duration::MAX);
    // An app that animates draws at most sixty times a second.
    state.wake = (delay < Duration::from_secs(3600)).then(|| Instant::now() + delay.max(Duration::from_millis(16)));
    let cursor = cursor(full.platform_output.cursor_icon);
    let mut meshes = Vec::new();
    for prim in state.ctx.tessellate(full.shapes, full.pixels_per_point) {
        if let egui::epaint::Primitive::Mesh(mesh) = prim.primitive {
            let c = prim.clip_rect;
            meshes.push(Mesh {
                clip: [c.min.x, c.min.y, c.width(), c.height()],
                texture: texture_id(id, mesh.texture_id),
                vertices: bytemuck::cast_slice::<egui::epaint::Vertex, u8>(&mesh.vertices).to_vec(),
                indices: bytemuck::cast_slice::<u32, u8>(&mesh.indices).to_vec(),
            });
        }
    }
    ViewOut { id, meshes, cursor }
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

fn cursor(c: egui::CursorIcon) -> Cursor {
    match c {
        egui::CursorIcon::PointingHand => Cursor::Hand,
        egui::CursorIcon::Text => Cursor::Text,
        egui::CursorIcon::Grab => Cursor::Grab,
        egui::CursorIcon::Grabbing => Cursor::Grabbing,
        egui::CursorIcon::ResizeHorizontal | egui::CursorIcon::ResizeColumn => Cursor::ResizeHorizontal,
        egui::CursorIcon::ResizeVertical | egui::CursorIcon::ResizeRow => Cursor::ResizeVertical,
        egui::CursorIcon::Crosshair => Cursor::Crosshair,
        egui::CursorIcon::NotAllowed => Cursor::NotAllowed,
        _ => Cursor::Default,
    }
}
