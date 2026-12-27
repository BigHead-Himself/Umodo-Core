//! Songs and other sound: their tags, and how long they are.

use super::{bytes, length, mpeg, open, put, text};
use lofty::config::{ParseOptions, ParsingMode};
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{ItemKey, Tag};
use serde_json::Value as Json;
use umodo_formats::types::info::Act;

pub fn read(path: &str, ext: &str, a: &mut Act) -> Result<(), String> {
    // The assets of a program for 3D figures have this extension too.
    if ext == "dsf" && bytes::<4>(&mut open(path)?).is_none_or(|b| &b != b"DSD ") {
        return Err("this isn't sound".into());
    }
    let how = ParseOptions::new().read_cover_art(false).parsing_mode(ParsingMode::Relaxed);
    let f = Probe::open(path).map_err(|e| e.to_string())?.options(how).guess_file_type().map_err(|e| e.to_string())?;
    let f = f.read().map_err(|e| e.to_string())?;
    // The better one first: an MP3 can have a new and an old one, whose texts are cut off.
    let first = f.primary_tag_type();
    let mut tags: Vec<&Tag> = f.tags().iter().collect();
    tags.sort_by_key(|t| t.tag_type() != first);
    let all = |k: ItemKey| -> Vec<String> {
        tags.iter().map(|t| t.get_strings(k).filter_map(text).collect::<Vec<_>>()).find(|l: &Vec<String>| !l.is_empty()).unwrap_or_default()
    };
    let texts = |a: &mut Act, key: &str, l: Vec<String>| put(a, key, l.into_iter().map(Json::String).collect());
    let number = |k: ItemKey| -> Option<u32> {
        // `3/12`
        all(k).first()?.split(['/', ' ']).next()?.trim().parse().ok().filter(|n| *n > 0)
    };
    texts(a, "title", all(ItemKey::TrackTitle));
    texts(a, "artist", Some(all(ItemKey::TrackArtists)).filter(|l| !l.is_empty()).unwrap_or_else(|| all(ItemKey::TrackArtist)));
    texts(a, "album", all(ItemKey::AlbumTitle));
    texts(a, "album-artist", all(ItemKey::AlbumArtist));
    texts(a, "composer", all(ItemKey::Composer));
    let genres = all(ItemKey::Genre);
    texts(a, "genre", genres.clone());
    let year = [ItemKey::OriginalReleaseDate, ItemKey::RecordingDate, ItemKey::Year, ItemKey::ReleaseDate].into_iter().find_map(|k| {
        let y = all(k).first()?.get(..4)?.parse::<u32>().ok()?;
        (1000..=2999).contains(&y).then_some(y)
    });
    for (key, n) in [("year", year), ("track", number(ItemKey::TrackNumber)), ("disc", number(ItemKey::DiscNumber))] {
        put(a, key, n.map(Json::from).into_iter().collect());
    }
    texts(a, "comment", all(ItemKey::Comment));
    let p = f.properties();
    let known = if f.file_type() == FileType::Mpeg { mpeg::length(&mut open(path)?) } else { None };
    let micros = known.map_or(p.duration().as_micros() as i64, |x| x.0);
    put(a, "length", length(micros).into_iter().collect());
    let some = |n: Option<u32>| n.filter(|n| *n > 0).map(Json::from).into_iter().collect();
    put(a, "bitrate", some(known.map(|x| x.1 as u32).or(p.audio_bitrate()).or(p.overall_bitrate())));
    put(a, "sample-rate", some(p.sample_rate()));
    put(a, "channels", some(p.channels().map(u32::from)));
    // Somebody sings it, it has a name, and it isn't a book or a talk.
    let talk = |g: &String| ["podcast", "audiobook", "audio book", "speech", "spoken", "hörbuch"].iter().any(|t| g.to_lowercase().contains(t));
    if !all(ItemKey::TrackArtist).is_empty() && a.set.0.contains_key("title") && micros < 1_800_000_000 && !genres.iter().any(talk) {
        a.is = Some("song".into());
    }
    Ok(())
}
