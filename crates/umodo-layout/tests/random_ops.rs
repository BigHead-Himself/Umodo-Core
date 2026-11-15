//! The unattended test of stage A: thousands of random commands never produce
//! a broken layout, and a layout survives being written to YAML and read back.

use umodo_layout::tiling::Tiling;
use umodo_layout::*;

fn catalog() -> AppCatalog {
    AppCatalog::from_yaml(include_str!("../../../config/apps.yaml")).expect("the catalogue parses")
}

fn pick<T: Copy>(rng: &mut fastrand::Rng, items: &[T]) -> Option<T> {
    if items.is_empty() { None } else { Some(items[rng.usize(..items.len())]) }
}

/// Pairs of leaves that share a whole edge, found through the splitters.
fn neighbours(tiling: &Tiling) -> Vec<(u64, u64)> {
    let (_, splitters) = tiling.layout(Rect::new(0.0, 0.0, 1600.0, 900.0), 4.0);
    splitters.iter().filter_map(|s| Some((s.before?, s.after?))).collect()
}

fn random_command(ws: &Workspace, catalog: &AppCatalog, rng: &mut fastrand::Rng) -> Option<Command> {
    let areas: Vec<AreaId> = ws.areas.keys().copied().collect();
    let iares: Vec<IareId> = ws.iares.keys().copied().collect();
    let atabs: Vec<TabId> = ws.areas.values().flat_map(|a| a.stack.tabs.iter().map(|t| t.id)).collect();
    let itabs: Vec<TabId> = ws.iares.values().flat_map(|a| a.stack.tabs.iter().map(|t| t.id)).collect();
    let apps: Vec<&str> = catalog.apps.iter().map(|a| a.id.as_str()).collect();
    let mut panels: Vec<(PanelOwner, Edge)> = Vec::new();
    let mut ptabs: Vec<(PanelOwner, Edge, TabId)> = Vec::new();
    let mut sections: Vec<SectionId> = Vec::new();
    let mut note = |owner: PanelOwner, set: &PanelSet| {
        for p in &set.panels {
            panels.push((owner, p.edge));
            for t in &p.stack.tabs {
                ptabs.push((owner, p.edge, t.id));
                sections.extend(t.sections.iter().map(|s| s.id));
            }
        }
    };
    for (id, f) in &ws.frames {
        note(PanelOwner::Frame(*id), &f.panels);
    }
    for ia in ws.iares.values() {
        for t in &ia.stack.tabs {
            note(PanelOwner::View(t.id), &t.panels);
        }
    }
    let area_pairs: Vec<(u64, u64)> = ws.windows.iter().flat_map(|w| neighbours(&w.tiling)).collect();
    let iare_pairs: Vec<(u64, u64)> = ws.frames.values().flat_map(|f| neighbours(&f.tiling)).collect();
    let axis = if rng.bool() { Axis::Vertical } else { Axis::Horizontal };
    let edge = Edge::ALL[rng.usize(..4)];
    let window = ws.windows[rng.usize(..ws.windows.len())].id;
    let any_tabs: &[TabId] = if rng.bool() { &atabs } else { &itabs };
    let crowded = areas.len() > 10 || iares.len() > 40;
    let roll = if crowded { rng.u32(10..40) } else { rng.u32(0..40) };

    Some(match roll {
        0..=3 => Command::TileSplit { leaf: Leaf::Area(pick(rng, &areas)?), axis, frac: rng.f32(), new_first: rng.bool() },
        4..=6 => Command::TileSplit { leaf: Leaf::Iare(pick(rng, &iares)?), axis, frac: rng.f32(), new_first: rng.bool() },
        7..=9 => Command::AppOpen { app: pick(rng, &apps)?.to_string(), area: pick(rng, &areas)?, tab: None },
        10..=12 => {
            let (a, b) = pick(rng, &area_pairs)?;
            let (keep, absorb) = if rng.bool() { (a, b) } else { (b, a) };
            Command::TileJoin { keep: Leaf::Area(AreaId(keep)), absorb: Leaf::Area(AreaId(absorb)) }
        }
        13..=14 => {
            let (a, b) = pick(rng, &iare_pairs)?;
            let (keep, absorb) = if rng.bool() { (a, b) } else { (b, a) };
            Command::TileJoin { keep: Leaf::Iare(IareId(keep)), absorb: Leaf::Iare(IareId(absorb)) }
        }
        15 => Command::TileSwap { a: Leaf::Area(pick(rng, &areas)?), b: Leaf::Area(pick(rng, &areas)?) },
        16 => Command::TileSwap { a: Leaf::Iare(pick(rng, &iares)?), b: Leaf::Iare(pick(rng, &iares)?) },
        17 => Command::TileResize { owner: TilingOwner::Window(window), path: vec![], index: 0, delta: rng.f32() - 0.5 },
        18..=20 => Command::TabClose { tab: pick(rng, &atabs)? },
        21..=22 => Command::TabClose { tab: pick(rng, &itabs)? },
        23 => Command::ATabNew { area: pick(rng, &areas)? },
        24 => Command::ITabNew { iare: pick(rng, &iares)? },
        25 => Command::TabActivate { tab: pick(rng, any_tabs)? },
        26 => Command::TabPin { tab: pick(rng, any_tabs)?, pinned: rng.bool() },
        27 => Command::TabReorder { tab: pick(rng, any_tabs)?, index: rng.usize(..6) },
        28..=29 => {
            let to = match rng.u32(0..6) {
                0 | 1 => TabTarget::Stack { leaf: Leaf::Area(pick(rng, &areas)?), index: Some(rng.usize(..4)) },
                2 | 3 => TabTarget::Split { leaf: Leaf::Area(pick(rng, &areas)?), edge },
                4 => TabTarget::NewWindow,
                _ => TabTarget::Window { window },
            };
            Command::TabMove { tabs: vec![pick(rng, &atabs)?], to }
        }
        30..=32 => {
            let to = match rng.u32(0..7) {
                0..=2 => TabTarget::Stack { leaf: Leaf::Iare(pick(rng, &iares)?), index: None },
                3 | 4 => TabTarget::Split { leaf: Leaf::Iare(pick(rng, &iares)?), edge },
                5 => TabTarget::NewWindow,
                _ => TabTarget::Window { window },
            };
            let mut tabs = vec![pick(rng, &itabs)?];
            if rng.u32(0..4) == 0 {
                tabs.push(pick(rng, &itabs)?);
            }
            Command::TabMove { tabs, to }
        }
        33 => {
            let (owner, edge) = pick(rng, &panels)?;
            Command::PanelToggle { owner, edge }
        }
        34 => {
            let (owner, edge) = pick(rng, &panels)?;
            if rng.bool() {
                let mode = if rng.bool() { PanelMode::Pushy } else { PanelMode::Flying };
                Command::PanelConfig { owner, edge, open: None, size: Some(rng.f32() * 900.0), mode: Some(mode), collapsible: None }
            } else {
                let rows = rng.bool().then(|| rng.u8(..12));
                Command::PanelStrips { owner, edge, reel_rows: rows, reel_scroll: Some(rng.u16(..8)), back_scroll: Some(rng.f32() * 900.0 - 100.0) }
            }
        }
        35 => {
            let (owner, edge) = pick(rng, &panels)?;
            Command::PanelSwapSide { owner, edge }
        }
        36 => {
            let (owner, from, tab) = pick(rng, &ptabs)?;
            let to_edge = if rng.bool() { from.opposite() } else { edge };
            let strip = if rng.bool() { Strip::Back } else { Strip::Reel };
            Command::TabMove { tabs: vec![tab], to: TabTarget::Panel { owner, edge: to_edge, strip, index: None } }
        }
        37 => Command::SectionMove { section: pick(rng, &sections)?, index: rng.usize(..4) },
        38 => {
            if ws.windows.len() > 1 && rng.bool() {
                Command::WindowClose { window }
            } else {
                Command::FullscreenToggle { internal: rng.bool() }
            }
        }
        _ => Command::FocusSet { area: pick(rng, &areas)?, iare: if rng.bool() { pick(rng, &iares) } else { None } },
    })
}

#[test]
fn ten_thousand_random_commands_keep_the_layout_whole() {
    let catalog = catalog();
    let mut applied = 0usize;
    let mut refused = 0usize;
    for seed in 0..5u64 {
        let mut rng = fastrand::Rng::with_seed(seed);
        let mut ws = Workspace::starter(&catalog);
        ws.check(Some(&catalog)).expect("the starter layout is whole");
        for step in 0..2000 {
            let Some(cmd) = random_command(&ws, &catalog, &mut rng) else { continue };
            let before = ws.clone();
            match ws.apply(&catalog, &cmd) {
                Ok(()) => applied += 1,
                Err(_) => {
                    refused += 1;
                    assert_eq!(ws, before, "a refused command changed the workspace: {cmd:?}");
                }
            }
            if let Err(e) = ws.check(Some(&catalog)) {
                panic!("seed {seed}, step {step}: {e}\nafter {cmd:?}");
            }
            if step % 250 == 0 {
                let yaml = ws.to_yaml().expect("writes YAML");
                let back = Workspace::from_yaml(&yaml).expect("reads YAML");
                assert_eq!(back, ws, "the layout changed on its way through YAML");
            }
        }
    }
    println!("applied {applied} commands, refused {refused}");
    assert!(applied > 5000, "too few commands were accepted for the test to mean much: {applied}");
}

#[test]
fn the_starter_layout_survives_a_restart() {
    let catalog = catalog();
    let ws = Workspace::starter(&catalog);
    assert!(ws.areas.len() >= 3);
    assert!(ws.instances.len() >= 3);
    let yaml = ws.to_yaml().unwrap();
    assert_eq!(Workspace::from_yaml(&yaml).unwrap(), ws);
}

/// Stage E: a layout across two windows comes back intact.
#[test]
fn a_layout_across_two_windows_survives_a_restart() {
    let catalog = catalog();
    let mut ws = Workspace::starter(&catalog);
    let tab = ws.areas.values().flat_map(|a| a.stack.tabs.iter()).find(|t| t.frame.is_some()).map(|t| t.id).unwrap();
    ws.apply(&catalog, &Command::TabMove { tabs: vec![tab], to: TabTarget::NewWindow }).unwrap();
    // An internal tab too: it leaves its app for the second window and stays part of it.
    let view = ws.iares.values().flat_map(|i| i.stack.tabs.iter()).find(|t| t.kind.as_deref() == Some("preview")).map(|t| t.id).unwrap();
    let second = ws.windows[1].id;
    ws.apply(&catalog, &Command::TabMove { tabs: vec![view], to: TabTarget::Window { window: second } }).unwrap();
    ws.apply(&catalog, &Command::WindowPlace { window: second, pos: Some([120.0, 80.0]), size: Some([900.0, 600.0]) }).unwrap();
    assert_eq!(ws.windows.len(), 2);
    ws.check(Some(&catalog)).unwrap();

    let back = Workspace::from_yaml(&ws.to_yaml().unwrap()).unwrap();
    assert_eq!(back, ws);
    back.check(Some(&catalog)).unwrap();
    assert_eq!(back.windows[1].size, Some([900.0, 600.0]));
    assert_eq!(back.windows[1].pos, Some([120.0, 80.0]));
    assert_eq!(back.window_of_area(back.areas.iter().find(|(_, a)| a.stack.get(tab).is_some()).map(|(id, _)| *id).unwrap()), Some(second));
}

#[test]
fn undo_and_redo_restore_the_layout() {
    let catalog = catalog();
    let mut s = Session::new(Workspace::starter(&catalog), catalog);
    let start = s.ws.clone();
    let area = *s.ws.areas.keys().next().unwrap();
    s.run(Command::TileSplit { leaf: Leaf::Area(area), axis: Axis::Horizontal, frac: 0.3, new_first: true }).unwrap();
    let split = s.ws.clone();
    assert_ne!(split, start);
    // Moving the focus is not an undo step.
    s.run(Command::FocusSet { area, iare: None }).unwrap();
    assert!(s.undo());
    assert_eq!(s.ws, start);
    assert!(s.redo());
    assert_eq!(s.ws.areas.len(), split.areas.len());
}
