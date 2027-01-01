//! How the lines of a drawdoo look: as they are, as pixels with glitches, or drawn with a pencil.

/// What is drawn instead of smooth lines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Art {
    #[default]
    None,
    /// Glitchy flat-colour pixels (`glitch`).
    Glitch,
    /// Pencil strokes (`scribble`).
    Scribbles,
}

impl Art {
    pub fn word(self) -> &'static str {
        match self {
            Art::None => "none",
            Art::Glitch => "glitch",
            Art::Scribbles => "scribbles",
        }
    }
    pub fn from_word(w: &str) -> Art {
        match w {
            "glitch" | "true" => Art::Glitch,
            "scribbles" => Art::Scribbles,
            _ => Art::None,
        }
    }
}
