//! `cargo run -p umodo-formats --example formats -- check <files>`: what is wrong in files of Umodo's.
//! `… tidy <files>`: writes them the way Umodo does.
//! `… docs <folder>`: writes the schemas and the pages about each format into `formats/`.

use std::path::Path;
use umodo_formats::registry::{self, TYPES};
use umodo_formats::{disk, docs};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (what, rest) = args.split_first().map(|(a, b)| (a.as_str(), b)).unwrap_or(("", &[]));
    let mut bad = 0;
    match what {
        "check" | "tidy" => {
            for f in rest {
                let p = Path::new(f);
                let text = match disk::read(p) {
                    Ok(t) => t,
                    Err(e) => {
                        println!("{e}");
                        bad += 1;
                        continue;
                    }
                };
                let r = registry::check(&text, Some(f));
                for x in &r.problems {
                    println!("{f}: {x}");
                }
                bad += usize::from(!r.good());
                if what == "tidy" && r.good() {
                    let t = registry::tidy(&text, Some(f)).unwrap();
                    if t != text {
                        disk::write(p, &t).unwrap();
                        println!("{f}: tidied");
                    }
                }
            }
        }
        "docs" => {
            let folder = Path::new(rest.first().map_or("formats", |s| s));
            for (name, text) in docs::all(folder) {
                let p = folder.join(name);
                if disk::read(&p).ok().as_deref() != Some(&text) {
                    disk::write(&p, &text).unwrap();
                    println!("wrote {}", p.display());
                }
            }
        }
        _ => println!("{} types: {}", TYPES.len(), TYPES.iter().map(|t| t.name).collect::<Vec<_>>().join(", ")),
    }
    std::process::exit((bad > 0) as i32);
}
