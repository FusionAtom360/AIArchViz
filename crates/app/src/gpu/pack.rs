//! Vertices as the pipelines read them (T-674): the position as three floats,
//! then the normal and the color in a byte a part, which is all they need and
//! halves what a scene of large models takes.

use super::Vertex;

/// Bytes a vertex takes.
pub(super) const SIZE: usize = 20;

/// The vertices a thread packs at least: fewer are not worth one.
const SHARE: usize = 100_000;

fn pack(to: &mut [u8], vertices: &[Vertex]) {
    for (to, v) in to.as_chunks_mut::<SIZE>().0.iter_mut().zip(vertices) {
        for (to, f) in to.as_chunks_mut::<4>().0.iter_mut().zip(v.pos) {
            *to = f.to_le_bytes();
        }
        for (to, f) in to[12..15].iter_mut().zip(v.normal) {
            *to = (f.clamp(-1.0, 1.0) * 127.0).round() as i8 as u8;
        }
        for (to, f) in to[16..].iter_mut().zip(v.color) {
            *to = (f.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
}

pub(super) fn bytes(vertices: &[Vertex]) -> Vec<u8> {
    let mut out = vec![0; vertices.len() * SIZE];
    let share = vertices
        .len()
        .div_ceil(crate::parallel::threads())
        .max(SHARE);
    let parts = out.chunks_mut(share * SIZE).zip(vertices.chunks(share));
    crate::parallel::map(parts.collect(), |(to, from)| pack(to, from));
    out
}
