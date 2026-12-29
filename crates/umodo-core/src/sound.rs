//! Short sounds: what a theme or somebody has as `assets/sounds/<name>.wav`, and otherwise a few soft bells of our own.

use crate::core::Core;
use std::f32::consts::TAU;
use std::sync::Arc;

const RATE: u32 = 44_100;

/// The names of our own ones, and what they are for.
pub const OWN: &[(&str, &str)] = &[("done", "Something that took a while is over."), ("start", "Something begins now."), ("message", "There is something to read."), ("wrong", "Something didn't work.")];

/// Notes: how high, when it begins, how long until it can't be heard, and how loud.
fn notes(l: &[(f32, f32, f32, f32)]) -> Arc<[u8]> {
    let long = l.iter().map(|n| n.1 + n.2).fold(0.0, f32::max);
    let count = (long * RATE as f32) as usize;
    let mut out: Vec<u8> = vec![];
    out.extend(b"RIFF");
    out.extend((36 + count as u32 * 2).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    // Plain numbers, one channel, two bytes each.
    out.extend([1, 0, 1, 0]);
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend((count as u32 * 2).to_le_bytes());
    for i in 0..count {
        let t = i as f32 / RATE as f32;
        let v: f32 = l.iter().filter(|n| t >= n.1 && t < n.1 + n.2).map(|(high, at, long, loud)| {
            let t = t - at;
            // The higher partials of a bell are quieter and die away sooner.
            let tone: f32 = [(1.0, 1.0, 1.0), (2.0, 0.35, 1.8), (3.01, 0.12, 3.0), (4.2, 0.05, 4.5)].iter().map(|(m, a, fades)| a * (TAU * high * m * t).sin() * (-5.0 * fades * t / long).exp()).sum();
            // It comes and goes without a click.
            tone * loud * (t / 0.006).min(1.0) * ((long - t) / 0.03).min(1.0)
        }).sum();
        out.extend((((v * 0.22).clamp(-1.0, 1.0) * 32_767.0).round() as i16).to_le_bytes());
    }
    out.into()
}

/// One of our own.
pub fn own(name: &str) -> Option<Arc<[u8]>> {
    Some(match name {
        "done" => notes(&[(659.3, 0.0, 0.9, 0.9), (880.0, 0.16, 1.3, 1.0)]),
        "start" => notes(&[(587.3, 0.0, 0.35, 0.7), (784.0, 0.1, 0.6, 0.8)]),
        "message" => notes(&[(784.0, 0.0, 0.8, 0.8)]),
        "wrong" => notes(&[(330.0, 0.0, 0.5, 0.9), (277.2, 0.14, 0.8, 0.9)]),
        _ => return None,
    })
}

impl Core {
    /// Plays a sound by its name, unless sounds are switched off.
    pub fn sound(&self, name: &str) -> Result<(), String> {
        let file = self.home.all("sounds").into_iter().map(|(f, _)| f.join(format!("{name}.wav"))).find(|p| p.is_file()).and_then(|p| std::fs::read(p).ok());
        let wav = file.map(Arc::from).or_else(|| own(name)).ok_or_else(|| format!("There is no sound \"{name}\""))?;
        if self.settings.is_on("umodo", "sounds") {
            self.sys.sound(wav);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn they_begin_and_end_quietly() {
        for (n, _) in super::OWN {
            let w = super::own(n).unwrap();
            assert_eq!(&w[..4], b"RIFF");
            assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize, w.len() - 8);
            let l: Vec<i16> = w[44..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            let most = |l: &[i16]| l.iter().map(|v| v.unsigned_abs()).max().unwrap();
            assert!(most(&l) > 4_000 && most(&l) < 20_000, "{n}: {}", most(&l));
            assert!(most(&l[..20]) < 1_500 && most(&l[l.len() - 20..]) < 400, "{n} clicks");
        }
        assert!(super::own("nothing").is_none());
    }
}
