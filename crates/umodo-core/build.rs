//! Puts everything in `assets/` into the program, as a table of paths and contents.

use std::fmt::Write;
use std::path::Path;

fn walk(root: &Path, at: &Path, out: &mut Vec<String>) {
    let mut l: Vec<_> = std::fs::read_dir(at).unwrap().flatten().map(|e| e.path()).collect();
    l.sort();
    for p in l {
        if p.is_dir() {
            walk(root, &p, out);
        } else {
            out.push(p.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/"));
        }
    }
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut files = vec![];
    walk(&root, &root, &mut files);
    let mut s = String::from("pub const SHIPPED: &[(&str, &[u8])] = &[\n");
    for f in files {
        writeln!(s, "    ({f:?}, include_bytes!({:?})),", root.join(&f).to_str().unwrap()).unwrap();
    }
    s += "];\n";
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("shipped.rs"), s).unwrap();
    println!("cargo::rerun-if-changed=assets");
}
