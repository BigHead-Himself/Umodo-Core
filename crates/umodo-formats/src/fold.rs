//! Text as the search compares it: capitals and accents don't count, so `cafe` finds `Café` and `CAFÉ`.
//!
//! Only accents on Latin and Greek letters are dropped. In other scripts the marks make another letter: й isn't и,
//! が isn't か. Letters with a stroke or joined letters count as the ones people type for them (ø o, ł l, ß ss, æ ae).

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::{compose, decompose_canonical};

/// How text is compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Exact {
    /// Capitals count.
    pub case: bool,
    /// Accents count.
    pub accents: bool,
}

/// The folded text: lower case, without accents.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    fold_into(s, Exact::default(), &mut out);
    out
}

pub fn fold_as(s: &str, how: Exact) -> String {
    let mut out = String::with_capacity(s.len());
    fold_into(s, how, &mut out);
    out
}

/// Appends the folded text of `s` to `out`.
pub fn fold_into(s: &str, how: Exact, out: &mut String) {
    if s.is_ascii() {
        if how.case {
            out.push_str(s);
        } else {
            out.extend(s.bytes().map(|b| b.to_ascii_lowercase() as char));
        }
        return;
    }
    // Names from a Mac may have the accent as a sign of its own behind the letter: put them together first, so that
    // both spellings of the same name are the same.
    if s.chars().any(is_mark) {
        for c in s.nfc() {
            put(c, how, out);
        }
    } else {
        for c in s.chars() {
            put(c, how, out);
        }
    }
}

fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{3099}' | '\u{309a}')
}

fn put(c: char, how: Exact, out: &mut String) {
    if c.is_ascii() {
        out.push(if how.case { c } else { c.to_ascii_lowercase() });
        return;
    }
    // Wide letters and digits of East Asian keyboards: Ａ１ is A1.
    if matches!(c, '０'..='９' | 'Ａ'..='Ｚ' | 'ａ'..='ｚ') {
        let a = char::from_u32(c as u32 - 0xFEE0).unwrap();
        out.push(if how.case { a } else { a.to_ascii_lowercase() });
        return;
    }
    if how.case {
        return if how.accents { out.push(c) } else { plain(c, out) };
    }
    // Lower case can be more than one letter (İ), so go through each.
    for l in c.to_lowercase() {
        if how.accents {
            // İ gives i and a dot of its own; the dot is no accent anyone typed.
            if !(l == '\u{307}' && c == 'İ') {
                out.push(l);
            }
        } else {
            plain(l, out);
        }
    }
}

/// The letter without its accent.
fn plain(c: char, out: &mut String) {
    // Most letters that aren't Latin or Greek (日, й) stay as they are, without looking further.
    if !matches!(c as u32, 0xC0..=0x24F | 0x300..=0x3FF | 0x1E00..=0x1FFF) {
        out.push(c);
        return;
    }
    if is_mark(c) {
        return;
    }
    let mut base: Option<char> = None;
    decompose_canonical(c, |d| {
        if !is_mark(d) {
            match base {
                None => base = Some(d),
                Some(b) => base = Some(compose(b, d).unwrap_or(b)),
            }
        }
    });
    let c = base.unwrap_or(c);
    let word = match c {
        'ø' => "o",
        'Ø' => "O",
        'ł' => "l",
        'Ł' => "L",
        'đ' | 'ð' => "d",
        'Đ' | 'Ð' => "D",
        'ħ' => "h",
        'Ħ' => "H",
        'ı' => "i",
        'ŧ' => "t",
        'Ŧ' => "T",
        'æ' => "ae",
        'Æ' => "AE",
        'œ' => "oe",
        'Œ' => "OE",
        'ß' | 'ẞ' => "ss",
        'þ' => "th",
        'Þ' => "TH",
        // The two shapes of the small Greek s.
        'ς' => "σ",
        _ => "",
    };
    if word.is_empty() { out.push(c) } else { out.push_str(word) }
}

/// Is there a border between words before the byte `i` of `s`? (For matching whole words.)
pub fn word_starts(s: &str, i: usize) -> bool {
    let after = s[i..].chars().next();
    let before = s[..i].chars().next_back();
    !(before.is_some_and(char::is_alphanumeric) && after.is_some_and(char::is_alphanumeric))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capitals_and_accents_do_not_count() {
        for (a, b) in [
            ("Café", "cafe"),
            ("CAFÉ", "cafe"),
            ("Cafe\u{301}", "cafe"),
            ("Łódź", "lodz"),
            ("Øresund", "oresund"),
            ("Straße", "strasse"),
            ("STRASSE", "strasse"),
            ("Ångström", "angstrom"),
            ("İstanbul", "istanbul"),
            ("ısı", "isi"),
            ("Æon", "aeon"),
            ("Việt Nam", "viet nam"),
            ("ΑΘΉΝΑ", "αθηνα"),
            ("Ὀδυσσεύς", "οδυσσευσ"),
            ("Ａ１ｂ", "a1b"),
            ("naïve résumé.PDF", "naive resume.pdf"),
        ] {
            assert_eq!(fold(a), b, "{a}");
        }
    }

    #[test]
    fn other_scripts_keep_their_letters() {
        assert_eq!(fold("Йод"), "йод");
        assert_eq!(fold("И\u{306}од"), "йод"); // from a Mac, in two signs
        assert_ne!(fold("йод"), fold("иод"));
        assert_eq!(fold("か\u{3099}"), "が");
        assert_eq!(fold("日本語"), "日本語");
        assert_eq!(fold("한글"), "한글");
    }

    #[test]
    fn what_counts_can_be_chosen() {
        let case = Exact { case: true, accents: false };
        let accents = Exact { case: false, accents: true };
        assert_eq!(fold_as("Café", case), "Cafe");
        assert_eq!(fold_as("CAFÉ", accents), "café");
        assert_eq!(fold_as("Cafe\u{301}", Exact { case: true, accents: true }), "Café");
    }

    #[test]
    fn folding_twice_is_folding_once() {
        for c in (0x20..0x3000u32).chain(0xAC00..0xAC80).chain(0xFF00..0xFF60).filter_map(char::from_u32) {
            let s = format!("a{c}b");
            let f = fold(&s);
            assert_eq!(fold(&f), f, "{c} U+{:04X}", c as u32);
        }
    }

    #[test]
    fn borders_of_words() {
        let s = "my-file name2.txt";
        assert!(word_starts(s, 0) && word_starts(s, 3) && word_starts(s, 2) && !word_starts(s, 4) && word_starts(s, s.len()));
    }
}
