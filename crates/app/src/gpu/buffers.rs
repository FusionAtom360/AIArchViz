//! A run of vertices kept in as many GPU buffers as it takes: a device
//! refuses one over its `max_buffer_size` (256 MiB by default), which a
//! scene of large models passes.

use eframe::egui_wgpu::{RenderState, wgpu};

use super::{VERTEX_SIZE, Vertex, bytes};

pub(super) struct Buffers {
    /// Vertices a buffer holds, but the last. A multiple of 6, so that no
    /// triangle or line is split between two.
    per: usize,
    /// Each buffer with its size in bytes.
    chunks: Vec<(wgpu::Buffer, u64)>,
    len: usize,
}

impl Buffers {
    pub(super) fn new(device: &wgpu::Device) -> Buffers {
        let per = device.limits().max_buffer_size / VERTEX_SIZE / 6 * 6;
        Buffers {
            per: usize::try_from(per).unwrap_or(usize::MAX).max(6),
            chunks: Vec::new(),
            len: 0,
        }
    }

    pub(super) fn len(&self) -> usize {
        self.len
    }

    /// Replaces the run, keeping the buffers that are large enough and
    /// freeing those it no longer needs.
    pub(super) fn upload(&mut self, rs: &RenderState, vertices: &[Vertex]) {
        self.len = vertices.len();
        self.chunks.truncate(vertices.len().div_ceil(self.per));
        for (i, chunk) in vertices.chunks(self.per).enumerate() {
            let needed = chunk.len() as u64 * VERTEX_SIZE;
            if self.chunks.get(i).is_none_or(|(_, cap)| *cap < needed) {
                let size = needed
                    .next_power_of_two()
                    .min(self.per as u64 * VERTEX_SIZE);
                let buffer = rs.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("viewer vertices"),
                    size,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                match self.chunks.get_mut(i) {
                    Some(old) => *old = (buffer, size),
                    None => self.chunks.push((buffer, size)),
                }
            }
            if let Some((buffer, _)) = self.chunks.get(i) {
                rs.queue.write_buffer(buffer, 0, &bytes(chunk));
            }
        }
    }

    /// Rewrites the run from index `first`, up to its end.
    pub(super) fn patch(&self, rs: &RenderState, mut first: usize, mut vertices: &[Vertex]) {
        while !vertices.is_empty() && first < self.len {
            let at = first % self.per;
            let n = (self.per - at).min(vertices.len()).min(self.len - first);
            if let Some((buffer, _)) = self.chunks.get(first / self.per) {
                let (head, tail) = vertices.split_at(n);
                rs.queue
                    .write_buffer(buffer, at as u64 * VERTEX_SIZE, &bytes(head));
                vertices = tail;
                first += n;
            } else {
                break;
            }
        }
    }

    /// Draws the run with the pipeline already set.
    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        for (i, (buffer, _)) in self.chunks.iter().enumerate() {
            let n = (self.len - i * self.per).min(self.per);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..n as u32, 0..1);
        }
    }
}
