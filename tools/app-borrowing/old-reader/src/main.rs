//! Reads every drawdoo file with the drawdoo-core of branch `drawdoo`
//! (6eafc03, the version before points on the curve): which files written
//! by the newer Drawdoo can an app that links the older crate still read?

use std::path::{Path, PathBuf};

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, out);
        } else if let Some(n) = p.file_name().and_then(|n| n.to_str()) {
            if n.starts_with("drawdoo-") && n.ends_with(".json") && !n.contains(".ops") {
                out.push(p);
            }
        }
    }
}

fn main() {
    let mut list = Vec::new();
    files(Path::new(r"O:\Mindoos\Drawdoos"), &mut list);
    let (mut ok, mut failed) = (0, 0);
    let (mut new_ok, mut new_total, mut objects) = (0, 0, 0);
    let mut boxes: Vec<(String, usize, [f64; 4])> = Vec::new();
    for f in &list {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        let newer = text.contains("\"round\"");
        if newer {
            new_total += 1;
        }
        match serde_json::from_str::<drawdoo_core::model::Doc>(&text) {
            Ok(d) => {
                ok += 1;
                objects += d.objects.len();
                for (i, o) in d.objects.iter().enumerate() {
                    let s = drawdoo_core::geom::samples(&o.gpts(), o.is_closed_shape(), 0.5);
                    boxes.push((f.file_name().unwrap().to_string_lossy().to_string(), i, drawdoo_core::geom::bounds(&s)));
                }
                if newer {
                    new_ok += 1;
                }
            }
            Err(e) => {
                failed += 1;
                if failed <= 3 {
                    println!("  failed: {}: {e}", f.file_name().unwrap().to_string_lossy());
                }
            }
        }
    }
    if let Some(d) = std::env::args().nth(1) {
        let _ = std::fs::write(d, serde_json::to_string(&boxes).unwrap());
    }
    println!("older drawdoo-core (branch drawdoo): read {ok} of {} files ({objects} objects); failed {failed}", list.len());
    println!("  files with the newer rounded-corner field: {new_total}, of which read: {new_ok} (the field is silently dropped: rounded corners come out sharp)");
}
