//! The rules a workspace must always satisfy. The tests run this after every
//! command; the shell can run it after loading a file.

use crate::catalog::AppCatalog;
use crate::ids::*;
use crate::model::Workspace;
use crate::panels::PanelSet;
use std::collections::{BTreeMap, BTreeSet};

impl Workspace {
    pub fn check(&self, catalog: Option<&AppCatalog>) -> Result<(), String> {
        if self.windows.is_empty() {
            return Err("there is no window".into());
        }
        let mut ids: BTreeSet<u64> = BTreeSet::new();
        let mut claim = |what: &str, id: u64| -> Result<(), String> {
            if id >= self.next_id {
                return Err(format!("{what} {id} is not below next_id {}", self.next_id));
            }
            if !ids.insert(id) {
                return Err(format!("id {id} is used twice (last as {what})"));
            }
            Ok(())
        };

        let mut shown_areas = BTreeSet::new();
        for w in &self.windows {
            claim("window", w.id.0)?;
            w.tiling.check().map_err(|e| format!("window {}: {e}", w.id))?;
            for leaf in w.tiling.leaves() {
                if !self.areas.contains_key(&AreaId(leaf)) {
                    return Err(format!("window {} shows area {leaf}, which does not exist", w.id));
                }
                if !shown_areas.insert(leaf) {
                    return Err(format!("area {leaf} is shown twice"));
                }
            }
            if let Some(fs) = w.fullscreen {
                if !w.tiling.contains(fs.area.0) {
                    return Err(format!("window {} is full screen on area {}, which it does not have", w.id, fs.area));
                }
            }
        }
        if shown_areas.len() != self.areas.len() {
            return Err("an area is not shown in any window".into());
        }

        let mut shown_frames = BTreeSet::new();
        for (id, a) in &self.areas {
            claim("area", id.0)?;
            a.stack.check().map_err(|e| format!("area {id}: {e}"))?;
            if a.stack.is_empty() {
                return Err(format!("area {id} has no tab"));
            }
            for t in &a.stack.tabs {
                claim("app tab", t.id.0)?;
                if let Some(f) = t.frame {
                    if !self.frames.contains_key(&f) {
                        return Err(format!("tab {} shows frame {f}, which does not exist", t.id));
                    }
                    if !shown_frames.insert(f) {
                        return Err(format!("frame {f} is shown by two tabs"));
                    }
                }
            }
        }
        if shown_frames.len() != self.frames.len() {
            return Err("a frame is not shown by any tab".into());
        }

        let check_panels = |where_: String, set: &PanelSet, claim: &mut dyn FnMut(&str, u64) -> Result<(), String>| -> Result<(), String> {
            set.check().map_err(|e| format!("{where_}: {e}"))?;
            for p in &set.panels {
                for t in &p.stack.tabs {
                    claim("panel tab", t.id.0)?;
                    for s in &t.sections {
                        claim("section", s.id.0)?;
                    }
                }
            }
            Ok(())
        };

        let mut placed_iares = BTreeSet::new();
        for (id, f) in &self.frames {
            claim("frame", id.0)?;
            f.tiling.check().map_err(|e| format!("frame {id}: {e}"))?;
            let inst = self.instances.get(&f.instance).ok_or_else(|| format!("frame {id} belongs to instance {}, which does not exist", f.instance))?;
            let main = inst.main == *id;
            if !main && !inst.satellites.contains(id) {
                return Err(format!("frame {id} is not listed by its instance"));
            }
            if !main && !f.panels.is_empty() {
                return Err(format!("satellite frame {id} has app panels"));
            }
            check_panels(format!("frame {id}"), &f.panels, &mut claim)?;
            for leaf in f.tiling.leaves() {
                let ia = self.iares.get(&IareId(leaf)).ok_or_else(|| format!("frame {id} shows internal area {leaf}, which does not exist"))?;
                if ia.frame != *id {
                    return Err(format!("internal area {leaf} names frame {} but is shown in frame {id}", ia.frame));
                }
                placed_iares.insert(leaf);
            }
        }
        if placed_iares.len() != self.iares.len() {
            return Err("an internal area is not part of any frame".into());
        }

        for (id, inst) in &self.instances {
            claim("instance", id.0)?;
            let all = std::iter::once(&inst.main).chain(inst.satellites.iter());
            let mut seen = BTreeSet::new();
            for f in all {
                let frame = self.frames.get(f).ok_or_else(|| format!("instance {id} lists frame {f}, which does not exist"))?;
                if frame.instance != *id {
                    return Err(format!("instance {id} lists frame {f}, which belongs to instance {}", frame.instance));
                }
                if !seen.insert(*f) {
                    return Err(format!("instance {id} lists frame {f} twice"));
                }
            }
            if let Some(catalog) = catalog {
                if catalog.app(&inst.app).is_none() {
                    return Err(format!("instance {id} is of app \"{}\", which is not in the catalogue", inst.app));
                }
            }
        }

        let mut kinds: BTreeMap<(InstanceId, &str), usize> = BTreeMap::new();
        for (id, ia) in &self.iares {
            claim("internal area", id.0)?;
            ia.stack.check().map_err(|e| format!("internal area {id}: {e}"))?;
            if ia.stack.is_empty() {
                return Err(format!("internal area {id} has no tab"));
            }
            for t in &ia.stack.tabs {
                claim("internal tab", t.id.0)?;
                check_panels(format!("view {}", t.id), &t.panels, &mut claim)?;
                if let (Some(kind), Some(inst)) = (&t.kind, self.instance_of_frame(ia.frame)) {
                    *kinds.entry((inst, kind.as_str())).or_default() += 1;
                }
            }
        }
        if let Some(catalog) = catalog {
            for ((inst, kind), count) in kinds {
                let app = &self.instances[&inst].app;
                let multiple = catalog.app(app).and_then(|d| d.iare(kind)).is_some_and(|d| d.multiple);
                if count > 1 && !multiple {
                    return Err(format!("instance {inst} has {count} views of kind \"{kind}\", which may be open only once"));
                }
            }
        }

        let focus = self.focus.ok_or("nothing is focused")?;
        let w = self.window(focus.window).ok_or("the focused window does not exist")?;
        if !w.tiling.contains(focus.area.0) {
            return Err("the focused area is not in the focused window".into());
        }
        let leaves = self.active_frame(focus.area).and_then(|f| self.frames.get(&f)).map(|f| f.tiling.leaves()).unwrap_or_default();
        match focus.iare {
            Some(i) if !leaves.contains(&i.0) => return Err(format!("the focused internal area {i} is not shown by the focused area")),
            None if !leaves.is_empty() => return Err("an app is focused but none of its internal areas is".into()),
            _ => {}
        }
        Ok(())
    }
}
