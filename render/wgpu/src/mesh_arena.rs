//! Shape meshes share a few large vertex and index buffers instead of two buffers each: a room
//! full of dressed avatars tessellates thousands of shapes, and wgpu's per-pass bookkeeping
//! grows with the number of buffers in use (and every draw from another buffer rebinds it).

use std::ops::Range;

/// The size of a shared buffer (a mesh larger than this gets one of its own).
const CHUNK: u64 = 1 << 18;
/// Placements start at a multiple of this at least (writes in multiples of 4).
const ALIGN: u64 = 16;

/// Hands out space in shared buffers of one usage. A buffer lives as long as a mesh placed in
/// it (each holds a handle), so one whose meshes are all gone is freed.
#[derive(Debug)]
pub struct Arena {
    usage: wgpu::BufferUsages,
    label: &'static str,
    current: Option<(wgpu::Buffer, u64)>,
}

impl Arena {
    pub fn new(usage: wgpu::BufferUsages, label: &'static str) -> Self {
        Self {
            usage: usage | wgpu::BufferUsages::COPY_DST,
            label,
            current: None,
        }
    }

    /// Writes `data` into a shared buffer; returns it and where the data starts, a multiple of
    /// `align` (itself a multiple of 4; 0 for the default `ALIGN`).
    pub fn place(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        data: &[u8],
        align: u64,
    ) -> (wgpu::Buffer, u64) {
        let align = if align == 0 { ALIGN } else { align };
        debug_assert!(align.is_multiple_of(4));
        let size = (data.len() as u64).next_multiple_of(4).max(4);
        let fits = self
            .current
            .as_ref()
            .is_some_and(|(buffer, used)| used.next_multiple_of(align) + size <= buffer.size());
        if !fits {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(self.label),
                size: size.max(CHUNK),
                usage: self.usage,
                mapped_at_creation: false,
            });
            self.current = Some((buffer, 0));
        }
        let (buffer, used) = self.current.as_mut().expect("a current buffer");
        let start = used.next_multiple_of(align);
        if data.len() as u64 == size {
            queue.write_buffer(buffer, start, data);
        } else {
            let mut padded = data.to_vec();
            padded.resize(size as usize, 0);
            queue.write_buffer(buffer, start, &padded);
        }
        *used = start + size;
        (buffer.clone(), start)
    }
}

/// `range` moved on by `by`.
pub fn shifted<T: std::ops::Add<Output = T> + Copy>(range: &Range<T>, by: T) -> Range<T> {
    range.start + by..range.end + by
}
