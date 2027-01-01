//! Months that are over are packed with zstd: their files take about a tenth of the room.

use std::io::Read;
use std::path::Path;

/// The text of a month, packed or not.
pub fn read(folder: &Path, month: &str) -> Result<String, String> {
    let plain = folder.join(format!("{month}.jsonl"));
    if plain.exists() {
        return std::fs::read_to_string(&plain).map_err(|e| format!("{}: {e}", plain.display()));
    }
    let p = folder.join(format!("{month}.jsonl.zst"));
    let data = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut out = String::new();
    ruzstd::decoding::StreamingDecoder::new(&data[..]).map_err(|e| format!("{}: {e}", p.display()))?.read_to_string(&mut out).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(out)
}

/// Packs a month, if it isn't yet. The plain file goes only after the packed one could be read again.
pub fn pack(folder: &Path, month: &str) -> Result<(), String> {
    let plain = folder.join(format!("{month}.jsonl"));
    let Ok(text) = std::fs::read(&plain) else { return Ok(()) };
    let p = folder.join(format!("{month}.jsonl.zst"));
    let say = |e: std::io::Error| format!("{}: {e}", p.display());
    let packed = ruzstd::encoding::compress_to_vec(&text[..], ruzstd::encoding::CompressionLevel::Fastest);
    let mut back = vec![];
    ruzstd::decoding::StreamingDecoder::new(&packed[..]).map_err(|e| format!("{}: {e}", p.display()))?.read_to_end(&mut back).map_err(say)?;
    if back != text {
        return Err(format!("{}: it can't be packed", plain.display()));
    }
    let new = p.with_extension("new");
    std::fs::write(&new, packed).and_then(|_| umodo_formats::disk::replace(&new, &p)).and_then(|_| std::fs::remove_file(&plain)).map_err(say)
}
