//! Where the named places of addresses are on this device: `documents:/Report`, `space:/drawings/a.draw`,
//! `volume:9C33-6BBD/films`.

use std::path::{Path, PathBuf};
use umodo_formats::address::Places;

/// The places that are the same for all files here.
#[derive(Clone, Debug, Default)]
pub struct Here {
    /// The user's Umodo data.
    pub profile: Option<PathBuf>,
    /// Where Umodo is installed.
    pub umodo: Option<PathBuf>,
    /// The disks that are there, by their numbers.
    pub disks: Vec<(String, String)>,
}

/// The places as a file in this folder sees them: it can be in a space.
pub struct Seen<'a>(pub &'a Here, pub &'a Path);

/// Disks have the same number in every system, written in different ways: `9C33-6BBD`, `9c336bbd`.
fn number(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

impl Places for Seen<'_> {
    fn folder(&self, place: &str) -> Option<PathBuf> {
        match place {
            // Spaces were called ideks before.
            "space" => self.1.ancestors().find(|a| a.join("_space").is_dir() || a.join("_idek").is_dir()).map(Path::to_path_buf),
            "profile" => self.0.profile.clone(),
            "umodo" => self.0.umodo.clone(),
            _ => of_user(place),
        }
    }

    fn volume(&self, id: &str) -> Option<PathBuf> {
        let id = number(id);
        // Windows only shows the second half of the number that an NTFS disk has.
        let fits = |d: &str| !d.is_empty() && d == id || id.len() == 8 && d.len() == 16 && d.ends_with(&id);
        self.0.disks.iter().find(|d| fits(&number(&d.0))).map(|d| PathBuf::from(&d.1))
    }
}

/// The user's own folders. Phones have them in the storage that all apps share.
#[cfg(target_os = "android")]
fn of_user(place: &str) -> Option<PathBuf> {
    let shared = Path::new("/storage/emulated/0");
    Some(match place {
        "home" | "shared" => shared.into(),
        "documents" => shared.join("Documents"),
        "downloads" => shared.join("Download"),
        "music" => shared.join("Music"),
        "pictures" => shared.join("Pictures"),
        "videos" => shared.join("Movies"),
        _ => return None,
    })
}

#[cfg(not(target_os = "android"))]
fn of_user(place: &str) -> Option<PathBuf> {
    match place {
        "home" => dirs::home_dir(),
        "desktop" => dirs::desktop_dir(),
        "documents" => dirs::document_dir(),
        "downloads" => dirs::download_dir(),
        "music" => dirs::audio_dir(),
        "pictures" => dirs::picture_dir(),
        "videos" => dirs::video_dir(),
        "shared" => dirs::public_dir(),
        _ => None,
    }
}
