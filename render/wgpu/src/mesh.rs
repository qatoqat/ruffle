use crate::backend::WgpuRenderBackend;
use crate::gradients::{GradientPage, PlacedGradient};
use crate::target::RenderTarget;
use crate::{PosColorVertex, PosUvVertex, as_texture};
use std::any::Any;
use std::ops::Range;
use std::sync::Arc;

use crate::buffer_builder::BufferBuilder;
use ruffle_render::backend::{ShapeHandle, ShapeHandleImpl};
use ruffle_render::bitmap::BitmapSource;
use ruffle_render::tessellator::{Bitmap, Draw as LyonDraw, DrawType as TessDrawType};

#[derive(Debug)]
pub struct Mesh {
    pub draws: Vec<Draw>,
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    /// Unique to this mesh (`crate::next_stamp`), for partial redraw.
    pub stamp: u64,
    /// The vertices' bounds (x min, y min, x max, y max), if any.
    pub bounds: Option<[f32; 4]>,
    /// Parts known to hide what is behind them (see `ruffle_render::solid`).
    pub solid: Vec<[f32; 4]>,
}

impl ShapeHandleImpl for Mesh {}

pub fn as_mesh(handle: &ShapeHandle) -> &Mesh {
    <dyn Any>::downcast_ref(&*handle.0).expect("Shape handle must be a WGPU ShapeData")
}

#[derive(Debug)]
pub struct PendingDraw {
    pub draw_type: DrawType,
    pub vertices: Range<wgpu::BufferAddress>,
    pub num_indices: u32,
    pub num_mask_indices: u32,
    pub index_offset: u32,
}

impl PendingDraw {
    /// The size of one of this draw's vertices.
    pub fn vertex_stride(&self) -> u64 {
        match self.draw_type {
            DrawType::Color => size_of::<PosColorVertex>() as u64,
            DrawType::Gradient { .. } | DrawType::Bitmap { .. } => size_of::<PosUvVertex>() as u64,
        }
    }

    pub fn finish(self) -> Draw {
        let base_vertex = (self.vertices.start / self.vertex_stride()) as i32;
        Draw {
            draw_type: self.draw_type,
            base_vertex,
            vertices: self.vertices,
            indices: self.index_offset..(self.index_offset + self.num_indices),
            mask_indices: self.index_offset..(self.index_offset + self.num_mask_indices),
        }
    }
}

#[derive(Debug)]
pub struct Draw {
    pub draw_type: DrawType,
    pub vertices: Range<wgpu::BufferAddress>,
    /// `vertices.start` in vertices: where they are in the buffer bound from offset 0.
    pub base_vertex: i32,
    pub indices: Range<u32>,
    pub mask_indices: Range<u32>,
}

impl PendingDraw {
    #[expect(clippy::too_many_arguments)]
    pub fn new<T: RenderTarget>(
        backend: &mut WgpuRenderBackend<T>,
        source: &dyn BitmapSource,
        draw: LyonDraw,
        gradients: &[PlacedGradient],
        vertex_buffer: &mut BufferBuilder,
        index_buffer: &mut BufferBuilder,
        indices_so_far: &mut u32,
    ) -> Option<Self> {
        let vertices = match &draw.draw_type {
            TessDrawType::Color => {
                let vertices: Vec<_> = draw
                    .vertices
                    .into_iter()
                    .map(PosColorVertex::from)
                    .collect();
                vertex_buffer
                    .add_strided(&vertices)
                    .expect("Mesh vertex buffer was too large!")
            }
            TessDrawType::Gradient { matrix, gradient } => {
                let place = gradients[*gradient].place;
                let vertices: Vec<_> = draw
                    .vertices
                    .into_iter()
                    .map(|v| PosUvVertex::for_gradient(v, matrix, place))
                    .collect();
                vertex_buffer
                    .add_strided(&vertices)
                    .expect("Mesh vertex buffer was too large!")
            }
            TessDrawType::Bitmap(bitmap) => {
                let vertices: Vec<_> = draw
                    .vertices
                    .into_iter()
                    .map(|v| PosUvVertex::from_tessellator(v, &bitmap.matrix))
                    .collect();
                vertex_buffer
                    .add_strided(&vertices)
                    .expect("Mesh vertex buffer was too large!")
            }
        };

        index_buffer
            .add(&draw.indices)
            .expect("Mesh index buffer was too large!");

        let index_count = draw.indices.len() as u32;
        let index_offset = *indices_so_far;
        *indices_so_far += index_count;
        let draw_type = match draw.draw_type {
            TessDrawType::Color => DrawType::Color,
            TessDrawType::Gradient {
                matrix: _,
                gradient,
            } => DrawType::Gradient {
                page: gradients[gradient].page.clone(),
            },
            TessDrawType::Bitmap(bitmap) => DrawType::bitmap(bitmap, source, backend)?,
        };
        Some(PendingDraw {
            draw_type,
            vertices,
            index_offset,
            num_indices: index_count,
            num_mask_indices: draw.mask_index_count,
        })
    }
}

#[derive(Debug)]
pub enum DrawType {
    Color,
    Gradient { page: Arc<GradientPage> },
    Bitmap { binds: BitmapBinds },
}

impl DrawType {
    fn bitmap<T: RenderTarget>(
        bitmap: Bitmap,
        source: &dyn BitmapSource,
        backend: &mut WgpuRenderBackend<T>,
    ) -> Option<Self> {
        let handle = source.bitmap_handle(bitmap.bitmap_id, backend)?;
        let texture = as_texture(&handle);
        let binds = texture.bind_group(
            bitmap.is_repeating,
            bitmap.is_smoothed,
            &backend.descriptors.device,
            &backend.descriptors.bind_layouts.bitmap,
            handle.clone(),
            &backend.descriptors.bitmap_samplers,
        );

        Some(DrawType::Bitmap {
            binds: binds.clone(),
        })
    }
}

#[derive(Debug, Clone)]
pub struct BitmapBinds {
    pub bind_group: wgpu::BindGroup,
}

impl BitmapBinds {
    pub fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        texture_view: wgpu::TextureView,
        label: Option<String>,
    ) -> Self {
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&texture_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
            label: label.as_deref(),
        });
        Self { bind_group }
    }
}
