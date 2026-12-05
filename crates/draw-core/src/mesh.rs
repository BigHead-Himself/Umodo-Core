//! Triangles with a colour per corner, the form every look is turned into: the hand-over contract's `Mesh`
//! (umodo-sdk: position, texture coordinate, colour; 20 bytes a corner), so the core paints a drawdoo, a theme's
//! button or an app's drawing the same way. Colours are premultiplied sRGB, as egui's.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    /// Premultiplied sRGB, 0 to 255.
    pub color: [u8; 4],
}

/// What a mesh is textured with: nothing (the colours alone; egui's white texel at uv 0, 0), a picture of the
/// drawing (`Drawing::textures`), or a field the tessellator computed (`Out::fields`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tex {
    None,
    Picture(u32),
    Field(u32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    pub tex: Tex,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn new(tex: Tex) -> Mesh {
        Mesh { tex, vertices: Vec::new(), indices: Vec::new() }
    }
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
    pub fn tris(&self) -> usize {
        self.indices.len() / 3
    }
    /// Adds a corner, returns its index.
    #[inline]
    pub fn v(&mut self, pos: [f32; 2], color: [u8; 4]) -> u32 {
        self.vertices.push(Vertex { pos, uv: [0.0, 0.0], color });
        (self.vertices.len() - 1) as u32
    }
    #[inline]
    pub fn vt(&mut self, pos: [f32; 2], uv: [f32; 2], color: [u8; 4]) -> u32 {
        self.vertices.push(Vertex { pos, uv, color });
        (self.vertices.len() - 1) as u32
    }
    #[inline]
    pub fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend_from_slice(&[a, b, c]);
    }
    /// Two triangles: a b on one side, c d on the other (a-c and b-d are across).
    #[inline]
    pub fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.indices.extend_from_slice(&[a, b, d, a, d, c]);
    }
    /// Appends another mesh with the same texture.
    pub fn append(&mut self, o: &Mesh) {
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&o.vertices);
        self.indices.extend(o.indices.iter().map(|i| i + base));
    }
    /// The bytes of the hand-over contract (umodo-sdk `Mesh`): vertices 20 bytes each, indices 4.
    pub fn bytes(&self) -> usize {
        self.vertices.len() * 20 + self.indices.len() * 4
    }
    pub fn translate(&mut self, dx: f32, dy: f32) {
        for v in &mut self.vertices {
            v.pos[0] += dx;
            v.pos[1] += dy;
        }
    }
}

/// A premultiplied colour (0 to 1) as bytes.
#[inline]
pub fn rgba8(c: [f32; 4]) -> [u8; 4] {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    [q(c[0]), q(c[1]), q(c[2]), q(c[3])]
}

/// Multiplies a premultiplied colour by an opacity.
#[inline]
pub fn fade(c: [f32; 4], k: f32) -> [f32; 4] {
    [c[0] * k, c[1] * k, c[2] * k, c[3] * k]
}

/// `top` over `under`, both premultiplied.
#[inline]
pub fn over(top: [f32; 4], under: [f32; 4]) -> [f32; 4] {
    let k = 1.0 - top[3];
    [top[0] + under[0] * k, top[1] + under[1] * k, top[2] + under[2] * k, top[3] + under[3] * k]
}
