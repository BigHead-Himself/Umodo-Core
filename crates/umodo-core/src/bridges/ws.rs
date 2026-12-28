//! As much of WebSocket as add-ons of Adobe's programs need: text both ways, on this computer.

use super::{begin, gone, hear};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Result, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut m = data.to_vec();
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend((data.len() as u64 * 8).to_be_bytes());
    for c in m.chunks(64) {
        let mut w = [0u32; 80];
        for (i, b) in c.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, w) in w.iter().enumerate() {
            let (f, k) = match i / 20 { 0 => ((b & c) | (!b & d), 0x5A827999), 1 => (b ^ c ^ d, 0x6ED9EBA1), 2 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC), _ => (b ^ c ^ d, 0xCA62C1D6) };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*w);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, t);
        }
        for (h, x) in h.iter_mut().zip([a, b, c, d, e]) {
            *h = h.wrapping_add(x);
        }
    }
    let mut out = [0; 20];
    for (i, x) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

fn base64(b: &[u8]) -> String {
    const L: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    b.chunks(3).map(|c| {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        (0..4).map(|i| if i <= c.len() { L[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }).collect::<String>()
    }).collect()
}

/// What is written goes out as frames of text, a line each.
struct Out(TcpStream, Vec<u8>);

impl Write for Out {
    fn write(&mut self, b: &[u8]) -> Result<usize> {
        self.1.extend(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> Result<()> {
        let b = std::mem::take(&mut self.1);
        send(&mut self.0, 1, b.strip_suffix(b"\n").unwrap_or(&b))
    }
}

fn send(s: &mut TcpStream, op: u8, b: &[u8]) -> Result<()> {
    let mut h = vec![0x80 | op];
    match b.len() {
        n if n < 126 => h.push(n as u8),
        n if n < 65536 => {
            h.push(126);
            h.extend((n as u16).to_be_bytes());
        }
        n => {
            h.push(127);
            h.extend((n as u64).to_be_bytes());
        }
    }
    h.extend(b);
    s.write_all(&h)
}

pub fn meet(mut s: TcpStream, word: &str) -> Result<()> {
    let mut r = BufReader::new(s.try_clone()?);
    let mut key = String::new();
    loop {
        let mut l = String::new();
        if r.read_line(&mut l)? == 0 || l.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') && k.eq_ignore_ascii_case("sec-websocket-key") {
            key = v.trim().into();
        }
    }
    let accept = base64(&sha1(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes()));
    write!(s, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n")?;
    let mut name = String::new();
    let mut id = 0;
    let mut text: Vec<u8> = vec![];
    loop {
        let mut h = [0u8; 2];
        if r.read_exact(&mut h).is_err() {
            break;
        }
        let mut n = (h[1] & 127) as u64;
        if n == 126 {
            let mut b = [0; 2];
            r.read_exact(&mut b)?;
            n = u16::from_be_bytes(b) as u64;
        } else if n == 127 {
            let mut b = [0; 8];
            r.read_exact(&mut b)?;
            n = u64::from_be_bytes(b);
        }
        if n > 64 << 20 {
            break;
        }
        let mut mask = [0u8; 4];
        if h[1] & 128 != 0 {
            r.read_exact(&mut mask)?;
        }
        let mut b = vec![0; n as usize];
        r.read_exact(&mut b)?;
        b.iter_mut().enumerate().for_each(|(i, b)| *b ^= mask[i % 4]);
        match h[0] & 15 {
            8 => break,
            9 => send(&mut s, 10, &b)?,
            0..=2 => {
                text.extend(b);
                if h[0] & 128 == 0 {
                    continue;
                }
                let l = String::from_utf8_lossy(&std::mem::take(&mut text)).into_owned();
                if name.is_empty() {
                    let v: Value = serde_json::from_str(&l).unwrap_or_default();
                    if v["word"] != word {
                        break;
                    }
                    name = v["bridge"].as_str().unwrap_or("").to_string();
                    s.set_read_timeout(None)?;
                    id = begin(&name, Arc::new(Mutex::new(Box::new(Out(s.try_clone()?, vec![])))), v["hello"].clone());
                } else {
                    hear(&name, &l);
                }
            }
            _ => {}
        }
    }
    if !name.is_empty() {
        gone(&name, id);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_key_is_answered_as_the_standard_says() {
        assert_eq!(super::base64(&super::sha1(b"dGhlIHNhbXBsZSBub25jZQ==258EAFA5-E914-47DA-95CA-C5AB0DC85B11")), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }
}
