//! A headless shell for the tests: no window and no graphics card, but the
//! jobs of the real one that borrowing touches. It starts apps (thread or
//! program), places their views, creates the views that hosts embed, keeps
//! links between ports, routes input by geometry and keys by declaration,
//! notices apps that end, and puts every picture together (`compose`), with
//! embedded views spliced into their host's triangles at their slot.

use crate::link::{self, ShellLink};
use crate::proto::*;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    Thread,
    Process,
}

pub struct AppRt {
    pub name: String,
    pub host: Host,
    pub kinds: Vec<String>,
    pub link: Option<ShellLink>,
    pub stopped: Option<String>,
    pub stopped_at: Option<Instant>,
    seq: u64,
    gone: Vec<ViewId>,
    /// The oldest message the app has not answered yet.
    pub waiting: Option<(u64, Instant)>,
    pub spawned_at: Instant,
    pub hello_after: Option<Duration>,
    pub first_frame_after: Option<Duration>,
    pub frames: u64,
    pub draw_micros: u32,
    /// Bytes of triangles and texture pixels: last message, and all.
    pub payload: u64,
    pub payload_total: u64,
    pub texture_bytes_total: u64,
    /// Drawing time of each message, in microseconds.
    pub draw_hist: Vec<u32>,
}

pub struct ViewRt {
    pub id: u64,
    pub app: usize,
    pub kind: String,
    /// Stable name, so that saved state finds its view again after a restart.
    pub stable: String,
    /// For an embedded view: the host view and the host's key for it.
    pub parent: Option<(u64, String)>,
    /// Top level: the rectangle in the window. Embedded: in the host's logical coordinates.
    pub rect: [f32; 4],
    pub clip: [f32; 4],
    pub zoom: f32,
    pub params: Params,
    pub inputs: Params,
    pub focused: bool,
    pub live: bool,
    pub scale: f32,
    pub size: [f32; 2],
    pub embeds_live: Vec<(String, bool)>,
    pub events: Vec<Event>,
    pub dirty: bool,
    pub restore: Option<Vec<u8>>,
    pub out: Option<ViewOut>,
    pub out_at: Option<Instant>,
    /// Where keys go that this view does not declare (top-level views; embedded ones go to their host).
    pub bubble_to: Option<u64>,
}

pub enum Src {
    View(u64),
    /// Any view of this kind: survives the provider being started again.
    Kind(String),
}

pub enum Dst {
    View(u64),
    /// A subscriber that is not a view (a recorder).
    Sink(Sender<(Instant, String, Value)>),
}

pub struct Binding {
    pub src: Src,
    pub port: String,
    pub dst: Dst,
    pub dst_port: String,
}

pub struct Tex {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
    pub linear: bool,
}

/// One piece of the final picture, in window coordinates.
pub struct Prim {
    pub app: usize,
    pub texture: u64,
    pub clip: [f32; 4],
    pub vertices: Vec<egui::epaint::Vertex>,
    pub indices: Vec<u32>,
}

#[derive(Default)]
pub struct Composed {
    pub prims: Vec<Prim>,
    /// Views in the picture, in drawing order, with what they say they show.
    pub views: Vec<(u64, String, Vec<(String, String)>)>,
    pub vertices: usize,
}

impl Composed {
    pub fn mark(&self, view: u64, key: &str) -> Option<&str> {
        self.views.iter().find(|(v, _, _)| *v == view).and_then(|(_, _, m)| m.iter().find(|(k, _)| k == key)).map(|(_, v)| v.as_str())
    }
    pub fn mark_of_kind(&self, kind: &str, key: &str) -> Vec<String> {
        self.views.iter().filter(|(_, k, _)| k == kind).filter_map(|(_, _, m)| m.iter().find(|(k, _)| k == key)).map(|(_, v)| v.clone()).collect()
    }
}

pub struct Report {
    pub total: Duration,
    pub compose: Duration,
    pub hops: usize,
    pub composed: Composed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ptr {
    Move,
    Down,
    Up,
}

pub struct Shell {
    pub apps: Vec<AppRt>,
    pub views: BTreeMap<u64, ViewRt>,
    next_id: u64,
    pub bindings: Vec<Binding>,
    pub textures: HashMap<(usize, u64), Tex>,
    /// Keep app textures (for pictures of the result); otherwise only counted.
    pub keep_textures: bool,
    /// How long a frame waits for apps to answer what it sent them.
    pub wait: Duration,
    /// How many rounds of "send, wait, route the outputs" fit in one frame.
    pub hops: usize,
    /// Steps per doubling of the zoom, for the scale embedded views are drawn at; None = exact.
    pub quantize: Option<f32>,
    /// During a zoom gesture: embedded views keep the scale they were drawn at and are only
    /// stretched; they are drawn again at the right scale when this is set back to false.
    pub freeze_scale: bool,
    pub started: Instant,
    pub saved: HashMap<String, Vec<u8>>,
    pub exe: PathBuf,
    pub log: Vec<String>,
    hovered: Option<u64>,
    count_by_stable: HashMap<String, u32>,
}

impl Shell {
    pub fn new(exe: PathBuf) -> Shell {
        Shell {
            apps: Vec::new(),
            views: BTreeMap::new(),
            next_id: 1,
            bindings: Vec::new(),
            textures: HashMap::new(),
            keep_textures: true,
            wait: Duration::from_millis(8),
            hops: 4,
            quantize: None,
            freeze_scale: false,
            started: Instant::now(),
            saved: HashMap::new(),
            exe,
            log: Vec::new(),
            hovered: None,
            count_by_stable: HashMap::new(),
        }
    }

    pub fn add_app(&mut self, name: &str, host: Host) -> usize {
        let kinds = crate::apps::kinds_of(name).iter().map(|s| s.to_string()).collect();
        self.apps.push(AppRt {
            name: name.to_string(),
            host,
            kinds,
            link: None,
            stopped: Some("not started".into()),
            stopped_at: None,
            seq: 0,
            gone: Vec::new(),
            waiting: None,
            spawned_at: Instant::now(),
            hello_after: None,
            first_frame_after: None,
            frames: 0,
            draw_micros: 0,
            payload: 0,
            payload_total: 0,
            texture_bytes_total: 0,
            draw_hist: Vec::new(),
        });
        let i = self.apps.len() - 1;
        self.start(i);
        i
    }

    pub fn start(&mut self, i: usize) {
        let name = self.apps[i].name.clone();
        let link = match self.apps[i].host {
            Host::Thread => link::spawn_thread(&name.clone(), move |l| crate::apps::run_named(&name, l)),
            Host::Process => {
                let mut cmd = std::process::Command::new(&self.exe);
                cmd.args(["--app", &name]);
                link::spawn_process(cmd)
            }
        };
        let a = &mut self.apps[i];
        a.spawned_at = Instant::now();
        a.hello_after = None;
        a.first_frame_after = None;
        a.waiting = None;
        a.seq = 0;
        match link {
            Ok(l) => {
                a.link = Some(l);
                a.stopped = None;
                a.stopped_at = None;
            }
            Err(e) => a.stopped = Some(format!("could not start: {e}")),
        }
        // Views of this app are sent again in full, with their saved state.
        let ids: Vec<u64> = self.views.values().filter(|v| v.app == i).map(|v| v.id).collect();
        for id in ids {
            let v = self.views.get_mut(&id).unwrap();
            v.dirty = true;
            v.restore = self.saved.get(&v.stable).cloned();
        }
        // Hosts whose embeds this app provides get them back.
        let hosts: Vec<u64> = self.views.values().filter(|v| v.out.as_ref().is_some_and(|o| !o.embeds.is_empty())).map(|v| v.id).collect();
        for h in hosts {
            self.sync_embeds(h);
        }
    }

    /// Ends an app's program from outside, as Task Manager would.
    pub fn kill(&mut self, i: usize) -> bool {
        match self.apps[i].link.as_mut().and_then(|l| l.child.as_mut()) {
            Some(c) => c.kill().is_ok(),
            None => false,
        }
    }

    pub fn place(&mut self, app: usize, kind: &str, rect: [f32; 4], params: Params) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let base = format!("{}:{}", self.apps[app].name, kind);
        let n = self.count_by_stable.entry(base.clone()).or_default();
        *n += 1;
        let stable = format!("{base}:{n}");
        let restore = self.saved.get(&stable).cloned();
        self.views.insert(id, ViewRt {
            id,
            app,
            kind: kind.to_string(),
            stable,
            parent: None,
            rect,
            clip: rect,
            zoom: 1.0,
            params,
            inputs: Vec::new(),
            focused: false,
            live: true,
            scale: 1.0,
            size: [rect[2], rect[3]],
            embeds_live: Vec::new(),
            events: Vec::new(),
            dirty: true,
            restore,
            out: None,
            out_at: None,
            bubble_to: None,
        });
        id
    }

    /// Ends a zoom gesture: embedded views are drawn again at their right scale.
    pub fn unfreeze(&mut self) {
        self.freeze_scale = false;
        let hosts: Vec<u64> = self.views.values().filter(|v| v.out.as_ref().is_some_and(|o| !o.embeds.is_empty())).map(|v| v.id).collect();
        for h in hosts {
            self.sync_embeds(h);
        }
    }

    pub fn set_param(&mut self, view: u64, k: &str, v: Value) {
        if let Some(view) = self.views.get_mut(&view) {
            if get(&view.params, k) != Some(&v) {
                set(&mut view.params, k, v);
                view.dirty = true;
            }
        }
    }

    pub fn bind(&mut self, src: Src, port: &str, dst: Dst, dst_port: &str) {
        self.bindings.push(Binding { src, port: port.into(), dst, dst_port: dst_port.into() });
    }

    pub fn child_of(&self, host: u64, key: &str) -> Option<u64> {
        self.views.values().find(|v| v.parent.as_ref().is_some_and(|(h, k)| *h == host && k == key)).map(|v| v.id)
    }

    pub fn first_of_kind(&self, kind: &str) -> Option<u64> {
        self.views.values().find(|v| v.kind == kind).map(|v| v.id)
    }

    pub fn mark(&self, view: u64, key: &str) -> Option<String> {
        let o = self.views.get(&view)?.out.as_ref()?;
        o.marks.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    fn provider_of(&self, kind: &str) -> Option<usize> {
        self.apps.iter().position(|a| a.stopped.is_none() && a.kinds.iter().any(|k| k == kind))
    }

    /// Takes in everything that has arrived, without waiting.
    pub fn pump(&mut self) {
        for i in 0..self.apps.len() {
            loop {
                let Some(link) = self.apps[i].link.as_mut() else { break };
                match link.try_recv() {
                    Ok(Some(m)) => self.apply(i, m),
                    Ok(None) => break,
                    Err(_) => {
                        self.stop(i, "its link closed");
                        break;
                    }
                }
            }
        }
    }

    fn stop(&mut self, i: usize, why: &str) {
        let a = &mut self.apps[i];
        if a.stopped.is_some() {
            return;
        }
        let code = a.link.as_mut().and_then(|l| l.child.as_mut()).and_then(|c| c.wait().ok()).map(|s| format!(" (exit {s})")).unwrap_or_default();
        a.stopped = Some(format!("{why}{code}"));
        a.stopped_at = Some(Instant::now());
        a.waiting = None;
        a.link = None;
        self.log.push(format!("{:>8.1} ms  {} stopped: {why}{code}", self.started.elapsed().as_secs_f64() * 1e3, a.name));
        // Hosts of its embedded views must know, to draw their fallback.
        self.refresh_embeds_live();
        // Embedded views of a stopped app are dropped; hosts create them again when it returns.
        let orphans: Vec<u64> = self.views.values().filter(|v| v.app == i && v.parent.is_some()).map(|v| v.id).collect();
        for id in orphans {
            self.views.remove(&id);
        }
        self.refresh_embeds_live();
    }

    fn apply(&mut self, i: usize, m: FromApp) {
        let now = Instant::now();
        match m {
            FromApp::Hello { kinds, .. } => {
                let a = &mut self.apps[i];
                a.hello_after = Some(now - a.spawned_at);
                if !kinds.is_empty() {
                    a.kinds = kinds;
                }
            }
            FromApp::Frame(out) => {
                {
                    let a = &mut self.apps[i];
                    a.frames += 1;
                    a.draw_micros = out.draw_micros;
                    a.draw_hist.push(out.draw_micros);
                    if a.first_frame_after.is_none() {
                        a.first_frame_after = Some(now - a.spawned_at);
                    }
                    if a.waiting.is_some_and(|(seq, _)| out.seq >= seq) {
                        a.waiting = None;
                    }
                    let meshes: usize = out.views.iter().flat_map(|v| v.meshes.iter()).map(|m| m.vertices.len() + m.indices.len()).sum();
                    let pixels: usize = out.textures.iter().map(|t| if let TextureChange::Set { rgba, .. } = &t.change { rgba.len() } else { 0 }).sum();
                    a.payload = (meshes + pixels) as u64;
                    a.payload_total += a.payload;
                    a.texture_bytes_total += pixels as u64;
                }
                for t in out.textures {
                    match t.change {
                        TextureChange::Set { size, pos, linear, rgba } => {
                            if !self.keep_textures {
                                continue;
                            }
                            let size = [size[0] as usize, size[1] as usize];
                            if rgba.len() != size[0] * size[1] * 4 {
                                continue;
                            }
                            match pos {
                                None => {
                                    self.textures.insert((i, t.id), Tex { size, rgba, linear });
                                }
                                Some(p) => {
                                    if let Some(tex) = self.textures.get_mut(&(i, t.id)) {
                                        for row in 0..size[1] {
                                            let y = p[1] as usize + row;
                                            if y >= tex.size[1] {
                                                break;
                                            }
                                            let w = size[0].min(tex.size[0].saturating_sub(p[0] as usize));
                                            let dst = (y * tex.size[0] + p[0] as usize) * 4;
                                            let src = row * size[0] * 4;
                                            tex.rgba[dst..dst + w * 4].copy_from_slice(&rgba[src..src + w * 4]);
                                        }
                                    } else {
                                        // A partial change to a texture we do not have: grow it.
                                        let w = p[0] as usize + size[0];
                                        let h = p[1] as usize + size[1];
                                        let mut tex = Tex { size: [w, h], rgba: vec![0; w * h * 4], linear };
                                        for row in 0..size[1] {
                                            let dst = ((p[1] as usize + row) * w + p[0] as usize) * 4;
                                            tex.rgba[dst..dst + size[0] * 4].copy_from_slice(&rgba[row * size[0] * 4..(row + 1) * size[0] * 4]);
                                        }
                                        self.textures.insert((i, t.id), tex);
                                    }
                                }
                            }
                        }
                        TextureChange::Free => {
                            self.textures.remove(&(i, t.id));
                        }
                    }
                }
                for vo in out.views {
                    let id = vo.id.0;
                    let Some(v) = self.views.get_mut(&id) else { continue };
                    if v.app != i {
                        continue;
                    }
                    if let Some(st) = &vo.state {
                        self.saved.insert(v.stable.clone(), st.clone());
                    }
                    let outputs = vo.outputs.clone();
                    let kind = v.kind.clone();
                    v.out = Some(vo);
                    v.out_at = Some(now);
                    for (port, val) in outputs {
                        self.route(id, &kind, &port, val, now);
                    }
                    self.sync_embeds(id);
                }
                self.refresh_embeds_live();
            }
        }
    }

    fn route(&mut self, src: u64, kind: &str, port: &str, val: Value, now: Instant) {
        let mut targets = Vec::new();
        for b in &self.bindings {
            let matches = match &b.src {
                Src::View(v) => *v == src,
                Src::Kind(k) => k == kind,
            };
            if !matches || b.port != port {
                continue;
            }
            match &b.dst {
                Dst::View(d) => targets.push((*d, b.dst_port.clone())),
                Dst::Sink(tx) => {
                    let _ = tx.send((now, port.to_string(), val.clone()));
                }
            }
        }
        for (d, p) in targets {
            if let Some(v) = self.views.get_mut(&d) {
                if get(&v.inputs, &p) != Some(&val) {
                    set(&mut v.inputs, &p, val.clone());
                    v.dirty = true;
                }
            }
        }
    }

    /// Creates, moves and removes the views a host embeds.
    fn sync_embeds(&mut self, host: u64) {
        let Some(h) = self.views.get(&host) else { return };
        let Some(out) = &h.out else { return };
        let embeds = out.embeds.clone();
        let host_scale = h.scale;
        let host_stable = h.stable.clone();
        let mut keys = Vec::new();
        for e in embeds {
            keys.push(e.key.clone());
            let zoom = e.zoom.max(0.01);
            let size = [e.rect[2] / zoom, e.rect[3] / zoom];
            let exact = host_scale * zoom;
            let scale = match self.quantize {
                Some(steps) => 2f32.powf((exact.log2() * steps).round() / steps),
                None => exact,
            };
            match self.child_of(host, &e.key) {
                Some(cid) => {
                    let freeze = self.freeze_scale;
                    let c = self.views.get_mut(&cid).unwrap();
                    let scale = if freeze { c.scale } else { scale };
                    let changed = c.size != size || c.scale != scale || c.params != e.params || c.live != e.live || c.kind != e.kind;
                    c.rect = e.rect;
                    c.clip = e.clip;
                    c.zoom = zoom;
                    c.size = size;
                    c.scale = scale;
                    c.params = e.params;
                    c.live = e.live;
                    if !e.live && c.focused {
                        c.focused = false;
                        c.dirty = true;
                    }
                    if changed {
                        c.dirty = true;
                    }
                }
                None => {
                    if let Some(app) = self.provider_of(&e.kind) {
                        let id = self.next_id;
                        self.next_id += 1;
                        let stable = format!("{host_stable}/{}", e.key);
                        let restore = self.saved.get(&stable).cloned();
                        self.views.insert(id, ViewRt {
                            id,
                            app,
                            kind: e.kind.clone(),
                            stable,
                            parent: Some((host, e.key.clone())),
                            rect: e.rect,
                            clip: e.clip,
                            zoom,
                            params: e.params,
                            inputs: Vec::new(),
                            focused: false,
                            live: e.live,
                            scale,
                            size,
                            embeds_live: Vec::new(),
                            events: Vec::new(),
                            dirty: true,
                            restore,
                            out: None,
                            out_at: None,
                            bubble_to: None,
                        });
                    }
                }
            }
        }
        let stale: Vec<u64> = self.views.values().filter(|v| v.parent.as_ref().is_some_and(|(h, k)| *h == host && !keys.contains(k))).map(|v| v.id).collect();
        for id in stale {
            if let Some(v) = self.views.remove(&id) {
                self.apps[v.app].gone.push(ViewId(id));
            }
        }
    }

    fn refresh_embeds_live(&mut self) {
        let hosts: Vec<u64> = self.views.values().filter(|v| v.out.as_ref().is_some_and(|o| !o.embeds.is_empty())).map(|v| v.id).collect();
        for host in hosts {
            let keys: Vec<String> = self.views[&host].out.as_ref().unwrap().embeds.iter().map(|e| e.key.clone()).collect();
            let live: Vec<(String, bool)> = keys
                .into_iter()
                .map(|k| {
                    let ok = self.child_of(host, &k).and_then(|c| self.views.get(&c)).is_some_and(|c| c.out.is_some() && self.apps[c.app].stopped.is_none());
                    (k, ok)
                })
                .collect();
            let h = self.views.get_mut(&host).unwrap();
            if h.embeds_live != live {
                h.embeds_live = live;
                h.dirty = true;
            }
        }
    }

    /// Sends each app the views that changed or have input. Returns how many apps got a message.
    pub fn send_dirty(&mut self) -> usize {
        let time = self.started.elapsed().as_secs_f64();
        let mut per_app: BTreeMap<usize, Vec<ViewIn>> = BTreeMap::new();
        for v in self.views.values_mut() {
            if !v.dirty || self.apps[v.app].stopped.is_some() {
                continue;
            }
            v.dirty = false;
            per_app.entry(v.app).or_default().push(ViewIn {
                id: ViewId(v.id),
                kind: v.kind.clone(),
                size: v.size,
                scale: v.scale,
                focused: v.focused,
                live: v.live,
                params: v.params.clone(),
                inputs: v.inputs.clone(),
                restore: v.restore.take(),
                embeds_live: v.embeds_live.clone(),
                events: std::mem::take(&mut v.events),
            });
        }
        let mut sent = 0;
        for i in 0..self.apps.len() {
            let views = per_app.remove(&i).unwrap_or_default();
            let gone = std::mem::take(&mut self.apps[i].gone);
            if views.is_empty() && gone.is_empty() {
                continue;
            }
            let a = &mut self.apps[i];
            if a.stopped.is_some() {
                continue;
            }
            a.seq += 1;
            let frame = FrameIn { seq: a.seq, time, views, gone };
            if a.waiting.is_none() {
                a.waiting = Some((a.seq, Instant::now()));
            }
            let ok = a.link.as_mut().map(|l| l.send(ToApp::Frame(frame)).is_ok()).unwrap_or(false);
            if !ok {
                self.stop(i, "it could not be reached");
            } else {
                sent += 1;
            }
        }
        sent
    }

    /// One frame of the shell: take in what arrived, send what changed, wait
    /// up to `wait` for the answers (routing outputs to linked views, which
    /// may need another round), then put the picture together.
    pub fn frame(&mut self) -> Report {
        let t0 = Instant::now();
        let deadline = t0 + self.wait;
        self.pump();
        let mut hops = 0;
        for _ in 0..self.hops.max(1) {
            if self.send_dirty() == 0 {
                break;
            }
            hops += 1;
            loop {
                let pending: Vec<usize> = (0..self.apps.len()).filter(|&i| self.apps[i].waiting.is_some() && self.apps[i].stopped.is_none()).collect();
                if pending.is_empty() {
                    break;
                }
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                let i = pending[0];
                let got = self.apps[i].link.as_mut().map(|l| l.recv_timeout(left.min(Duration::from_micros(300))));
                match got {
                    Some(Ok(Some(m))) => self.apply(i, m),
                    Some(Ok(None)) => {}
                    _ => self.stop(i, "its link closed"),
                }
                self.pump();
            }
            if Instant::now() >= deadline {
                break;
            }
        }
        let tc = Instant::now();
        let composed = self.compose();
        Report { total: t0.elapsed(), compose: tc.elapsed(), hops, composed }
    }

    /// Runs frames until `done` holds for the composed picture, at most `max` frames.
    /// Returns the time from the start and the number of frames, or None.
    pub fn until(&mut self, max: usize, frame_gap: Duration, mut done: impl FnMut(&Shell, &Composed) -> bool) -> Option<(Duration, usize)> {
        let t0 = Instant::now();
        for n in 1..=max {
            let start = Instant::now();
            let r = self.frame();
            if done(self, &r.composed) {
                return Some((t0.elapsed(), n));
            }
            let spent = start.elapsed();
            if spent < frame_gap {
                std::thread::sleep(frame_gap - spent);
            }
        }
        None
    }

    // ----- input -----

    fn top_views(&self) -> Vec<u64> {
        self.views.values().filter(|v| v.parent.is_none()).map(|v| v.id).collect()
    }

    /// The view under a window position and the position in its own coordinates.
    pub fn hit(&self, pos: [f32; 2]) -> Option<(u64, [f32; 2])> {
        for id in self.top_views().into_iter().rev() {
            let v = &self.views[&id];
            if inside(v.rect, pos) {
                return Some(self.descend(id, [v.rect[0], v.rect[1]], 1.0, pos, 0));
            }
        }
        None
    }

    fn descend(&self, id: u64, origin: [f32; 2], s: f32, pos: [f32; 2], depth: usize) -> (u64, [f32; 2]) {
        let local = [(pos[0] - origin[0]) / s, (pos[1] - origin[1]) / s];
        if depth < 4 {
            if let Some(out) = self.views.get(&id).and_then(|v| v.out.as_ref()) {
                for e in out.embeds.iter().rev() {
                    if !e.live || !inside(e.rect, local) || !inside(e.clip, local) {
                        continue;
                    }
                    if let Some(c) = self.child_of(id, &e.key) {
                        let co = [origin[0] + s * e.rect[0], origin[1] + s * e.rect[1]];
                        return self.descend(c, co, s * e.zoom.max(0.01), pos, depth + 1);
                    }
                }
            }
        }
        (id, local)
    }

    pub fn pointer(&mut self, pos: [f32; 2], what: Ptr) -> Option<u64> {
        let (target, local) = self.hit(pos)?;
        if self.hovered != Some(target) {
            if let Some(prev) = self.hovered.and_then(|h| self.views.get_mut(&h)) {
                prev.events.push(Event::PointerGone);
                prev.dirty = true;
            }
            self.hovered = Some(target);
        }
        let ev = match what {
            Ptr::Move => Event::PointerMoved(local),
            Ptr::Down | Ptr::Up => Event::PointerButton { pos: local, button: 0, pressed: what == Ptr::Down, mods: Mods::default() },
        };
        if what == Ptr::Down {
            self.focus(target);
        }
        let v = self.views.get_mut(&target)?;
        if what != Ptr::Move {
            v.events.push(Event::PointerMoved(local));
        }
        v.events.push(ev);
        v.dirty = true;
        Some(target)
    }

    pub fn focus(&mut self, id: u64) {
        for v in self.views.values_mut() {
            let f = v.id == id;
            if v.focused != f {
                v.focused = f;
                v.dirty = true;
            }
        }
    }

    /// A key press and release, such as "ArrowDown" or "Ctrl+S". It goes to
    /// the focused view if that view declared it, otherwise up to whoever
    /// borrowed or hosts the view, without asking the focused app.
    pub fn key(&mut self, name: &str) -> Option<u64> {
        let mut target = self.views.values().find(|v| v.focused).map(|v| v.id)?;
        for _ in 0..4 {
            let v = &self.views[&target];
            let declared = v.out.as_ref().is_some_and(|o| o.keys.iter().any(|k| k == name));
            if declared {
                break;
            }
            match v.parent.as_ref().map(|(h, _)| *h).or(v.bubble_to) {
                Some(up) => target = up,
                None => break,
            }
        }
        let (ctrl, key) = match name.strip_prefix("Ctrl+") {
            Some(k) => (true, k),
            None => (false, name),
        };
        let mods = Mods { ctrl, ..Default::default() };
        let v = self.views.get_mut(&target)?;
        v.events.push(Event::Key { key: key.to_string(), pressed: true, repeat: false, mods });
        v.events.push(Event::Key { key: key.to_string(), pressed: false, repeat: false, mods });
        v.dirty = true;
        Some(target)
    }

    // ----- composition -----

    pub fn compose(&self) -> Composed {
        let mut c = Composed::default();
        for id in self.top_views() {
            let v = &self.views[&id];
            self.compose_view(id, [v.rect[0], v.rect[1]], 1.0, v.rect, &mut c, 0);
        }
        c
    }

    fn compose_view(&self, id: u64, origin: [f32; 2], s: f32, clip: [f32; 4], c: &mut Composed, depth: usize) {
        let Some(v) = self.views.get(&id) else { return };
        let Some(out) = &v.out else { return };
        c.views.push((id, v.kind.clone(), out.marks.clone()));
        let mut embeds: Vec<&Embed> = out.embeds.iter().collect();
        embeds.sort_by_key(|e| e.slot);
        let mut ei = 0;
        for (mi, m) in out.meshes.iter().enumerate() {
            while ei < embeds.len() && embeds[ei].slot as usize <= mi {
                self.compose_embed(id, embeds[ei], origin, s, clip, c, depth);
                ei += 1;
            }
            let mclip = intersect(clip, map_rect(m.clip, origin, s));
            if mclip[2] <= 0.0 || mclip[3] <= 0.0 {
                continue;
            }
            let n = m.vertices.len() / VERTEX_BYTES;
            let src: &[egui::epaint::Vertex] = bytemuck::cast_slice(&m.vertices[..n * VERTEX_BYTES]);
            let vertices: Vec<egui::epaint::Vertex> = src.iter().map(|vx| egui::epaint::Vertex { pos: egui::pos2(origin[0] + s * vx.pos.x, origin[1] + s * vx.pos.y), uv: vx.uv, color: vx.color }).collect();
            let indices: Vec<u32> = bytemuck::cast_slice::<u8, u32>(&m.indices).to_vec();
            c.vertices += vertices.len();
            c.prims.push(Prim { app: v.app, texture: m.texture, clip: mclip, vertices, indices });
        }
        while ei < embeds.len() {
            self.compose_embed(id, embeds[ei], origin, s, clip, c, depth);
            ei += 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn compose_embed(&self, host: u64, e: &Embed, origin: [f32; 2], s: f32, clip: [f32; 4], c: &mut Composed, depth: usize) {
        if depth >= 4 {
            return;
        }
        let Some(child) = self.child_of(host, &e.key) else { return };
        let co = [origin[0] + s * e.rect[0], origin[1] + s * e.rect[1]];
        let cclip = intersect(intersect(clip, map_rect(e.clip, origin, s)), map_rect(e.rect, origin, s));
        if cclip[2] <= 0.0 || cclip[3] <= 0.0 {
            return;
        }
        self.compose_view(child, co, s * e.zoom.max(0.01), cclip, c, depth + 1);
    }
}

fn inside(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[1] >= r[1] && p[0] < r[0] + r[2] && p[1] < r[1] + r[3]
}

fn map_rect(r: [f32; 4], origin: [f32; 2], s: f32) -> [f32; 4] {
    [origin[0] + s * r[0], origin[1] + s * r[1], s * r[2], s * r[3]]
}

pub fn intersect(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = (a[0] + a[2]).min(b[0] + b[2]);
    let y1 = (a[1] + a[3]).min(b[1] + b[3]);
    [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)]
}
