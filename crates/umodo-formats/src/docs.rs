//! The pages in `formats/`: made from the types, so that they never say something else than the code does.

use crate::registry::{Role, TYPES, Type};
use serde_json::{Map, Value};
use std::fmt::Write;
use std::path::Path;

/// Every generated file, by its path below `formats/`.
pub fn all(formats: &Path) -> Vec<(String, String)> {
    let mut out = vec![];
    for t in TYPES {
        let name = |part: &str| format!("schemas/{}-{}{part}.schema.json", t.name, t.version);
        out.push((name(if t.lines { ".head" } else { "" }), crate::json::print(t.schema)));
        if let Some(l) = t.line_schema {
            out.push((name(".line"), crate::json::print(l)));
        }
        out.push((format!("{}.md", t.name), page(t, formats)));
    }
    if let Ok(readme) = crate::disk::read(&formats.join("README.md"))
        && let (Some(a), Some(b)) = (readme.find("-->\n"), readme.find("<!-- end -->"))
    {
        out.push(("README.md".into(), format!("{}{}{}", &readme[..a + 4], table(), &readme[b..])));
    }
    out
}

fn files(t: &Type) -> String {
    match (t.ext, t.file, t.role) {
        (Some(e), _, Role::Item) => format!("`name.{e}`"),
        (Some("ulink"), _, Role::Companion) => "`name.ext.ulink`".into(),
        (Some("ican"), _, Role::Companion) => "`_space/idex/_.ican`".into(),
        (Some("udoo"), _, Role::Companion) => "`code.py.udoo`".into(),
        (Some(e), _, Role::Companion) => format!("`name.ext.{e}`, `_.{e}`"),
        (Some(e), ..) => format!("`name.{e}`, `name.ext.{e}`, `_.{e}`"),
        (None, Some(f), _) => format!("`{f}`"),
        _ => "sent between programs".into(),
    }
}

/// The table of all types, for `formats/README.md`.
pub fn table() -> String {
    let mut s = String::from("| Type | Files | What it is |\n| --- | --- | --- |\n");
    for t in TYPES {
        let _ = writeln!(s, "| [{}]({}.md) | {}{} | {} |", t.name, t.name, files(t), if t.lines { " (lines)" } else { "" }, t.about);
    }
    s
}

fn page(t: &Type, formats: &Path) -> String {
    let mut s = format!("# {} (`{}/{}`)\n\n{}\n\n", t.title, t.name, t.version, t.about);
    let _ = writeln!(
        s,
        "- Files: {}\n- Used by: {}\n- Kind: {}",
        files(t),
        t.app,
        if t.lines { "one JSON object per line (JSONL); the first line describes the file" } else { "one JSON object" }
    );
    let schemas = if t.lines {
        format!("[first line](schemas/{0}-{1}.head.schema.json), [other lines](schemas/{0}-{1}.line.schema.json)", t.name, t.version)
    } else {
        format!("[schema](schemas/{}-{}.schema.json)", t.name, t.version)
    };
    let _ = writeln!(s, "- JSON Schema: {schemas}\n- What all files share, and how values, times, colors and addresses are written: [README](README.md)\n");
    let mut examples: Vec<_> = std::fs::read_dir(formats.join("examples"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| crate::disk::read(p).ok().and_then(|x| crate::registry::by_text(&x)).is_some_and(|x| x.name == t.name))
        .collect();
    examples.sort();
    for (i, p) in examples.iter().enumerate() {
        let name = p.file_name().unwrap().to_string_lossy();
        let text = crate::disk::read(p).unwrap_or_default();
        let _ = writeln!(s, "{}[`{name}`](examples/{})\n\n```json\n{}```\n", if i == 0 { "## Examples\n\n" } else { "" }, name.replace(' ', "%20"), text);
    }
    if t.lines {
        s.push_str("## Keys of the first line\n\n");
        keys(&mut s, t.schema);
        s.push_str("## Keys of the other lines\n\n");
        keys(&mut s, t.line_schema.unwrap());
    } else {
        s.push_str("## Keys\n\n");
        keys(&mut s, t.schema);
    }
    if t.name == "look" {
        s.push_str("## Names of colors\n\nThose that a file doesn't set follow from the ones that it does: a file with only `bg`, `text`, `accent` and `accent-2` is a whole theme.\n\n");
        s.push_str("| Name | What is drawn with it |\n| --- | --- |\n");
        for (name, about) in crate::types::look::COLORS {
            let _ = writeln!(s, "| `{name}` | {about} |");
        }
    }
    s.trim_end().to_string() + "\n"
}

/// Keys that every file has are described once, in the README.
const SHARED: &[&str] = &["umodo", "title", "about", "needs", "icon", "tags", "infos", "share"];

fn keys(s: &mut String, schema: &Value) {
    section(s, schema, true);
    if let Some(Value::Object(defs)) = schema.get("$defs") {
        for (name, d) in defs {
            // Those that every format can use have a page of their own to be read once.
            if ["Infos", "Share"].contains(&name.as_str()) {
                continue;
            }
            let _ = writeln!(s, "### {name}\n");
            section(s, d, false);
        }
    }
}

fn text(v: &Value) -> String {
    v.get("description").and_then(Value::as_str).unwrap_or("").replace('\n', " ").replace('|', "\\|")
}

fn section(s: &mut String, d: &Value, top: bool) {
    if !top && !text(d).is_empty() {
        let _ = writeln!(s, "{}\n", text(d));
    }
    let need: Vec<&str> = d.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    if let Some(Value::Object(p)) = d.get("properties") {
        rows(s, p, &need, top);
    }
    for word in ["anyOf", "oneOf"] {
        let Some(Value::Array(l)) = d.get(word) else { continue };
        // A choice of words.
        if l.iter().all(|x| x.get("const").is_some() || x.get("enum").is_some()) {
            for x in l {
                match (x.get("const"), x.get("enum")) {
                    (Some(c), _) => {
                        let _ = writeln!(s, "- `{}`{}{}", c.as_str().unwrap_or("?"), if text(x).is_empty() { "" } else { ": " }, text(x));
                    }
                    (_, Some(Value::Array(e))) => e.iter().for_each(|c| {
                        let _ = writeln!(s, "- `{}`", c.as_str().unwrap_or("?"));
                    }),
                    _ => {}
                }
            }
            s.push('\n');
            continue;
        }
        let _ = writeln!(s, "One of: {}.\n", l.iter().map(kind).collect::<Vec<_>>().join(", "));
        for x in l.iter().filter(|x| x.get("properties").is_some()) {
            let need: Vec<&str> = x.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
            rows(s, x["properties"].as_object().unwrap(), &need, false);
        }
    }
    if let Some(Value::Array(e)) = d.get("enum") {
        let _ = writeln!(s, "One of: {}.\n", e.iter().filter_map(Value::as_str).map(|w| format!("`{w}`")).collect::<Vec<_>>().join(", "));
    }
}

fn rows(s: &mut String, p: &Map<String, Value>, need: &[&str], top: bool) {
    let head = top && p.contains_key("umodo");
    let all: Vec<_> = p.iter().filter(|(k, v)| !(head && SHARED.contains(&k.as_str()) || crate::schema::never(v))).collect();
    if all.is_empty() {
        return;
    }
    s.push_str("| Key | Value | Meaning |\n| --- | --- | --- |\n");
    for (k, v) in all {
        let _ = writeln!(s, "| `{k}`{} | {} | {} |", if need.contains(&k.as_str()) { " (needed)" } else { "" }, kind(v), text(v));
    }
    s.push('\n');
}

/// What a value is, in a few words.
fn kind(v: &Value) -> String {
    if let Some(r) = v.get("$ref").and_then(Value::as_str) {
        let n = r.rsplit('/').next().unwrap_or(r);
        return format!("[{n}](#{})", n.to_lowercase());
    }
    if let Some(c) = v.get("const") {
        return format!("`{}`", crate::json::line(c));
    }
    for word in ["anyOf", "oneOf"] {
        if let Some(Value::Array(l)) = v.get(word) {
            return l.iter().map(kind).collect::<Vec<_>>().join(" or ");
        }
    }
    match v.get("type").and_then(Value::as_str) {
        Some("array") => match (v.get("prefixItems").or(v.get("items")), v.get("minItems"), v.get("maxItems")) {
            (Some(i), Some(a), Some(b)) if a == b => format!("{a} × {}", if i.is_array() { "value".into() } else { kind(i) }),
            (Some(i), ..) if !i.is_boolean() => format!("list of {}", kind(i)),
            _ => "list".into(),
        },
        Some("object") => match v.get("additionalProperties") {
            Some(a) if a.is_object() => format!("names with {}", kind(a)),
            _ => "object".into(),
        },
        Some("string") => "text".into(),
        Some("boolean") => "yes or no".into(),
        Some("integer") => "whole number".into(),
        Some(t) => t.into(),
        None => "any".into(),
    }
}
