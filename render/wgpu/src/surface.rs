mod area;
pub mod buffers;
mod chunk;
mod commands;
pub mod kept;
pub mod mask;
pub mod target;

use crate::backend::RenderTargetMode;
use crate::blend::ComplexBlend;
use crate::buffer_pool::TexturePool;
use crate::filters::FilterSource;
use crate::pixel_bender::{ShaderMode, run_pixelbender_shader_impl};
use crate::surface::buffers::ChunkBuffers;
pub use crate::surface::commands::LayerRef;
use crate::surface::commands::chunk_blends;
use crate::utils::run_copy_pipeline;
use crate::utils::supported_sample_count;
use crate::{Descriptors, Pipelines};
use chunk::{Chunk, CommandRenderer};
use ruffle_render::commands::CommandList;
use ruffle_render::pixel_bender_support::{ImageInputTexture, PixelBenderShaderArgument};
use ruffle_render::quality::StageQuality;
use std::sync::Arc;
use target::CommandTarget;
use tracing::instrument;
use wgpu_profiler::Scope;

use crate::surface::mask::MaskState;
use chunk::ChunkBlendMode;

#[derive(Debug)]
pub struct Surface {
    size: wgpu::Extent3d,
    quality: StageQuality,
    sample_count: u32,
    pipelines: Arc<Pipelines>,
    format: wgpu::TextureFormat,
}

impl Surface {
    pub fn new(
        descriptors: &Descriptors,
        quality: StageQuality,
        width: u32,
        height: u32,
        frame_buffer_format: wgpu::TextureFormat,
    ) -> Self {
        Self::new_capped(descriptors, quality, width, height, frame_buffer_format, u32::MAX)
    }

    /// Like `new`, with at most `max_samples` samples per pixel.
    pub fn new_capped(
        descriptors: &Descriptors,
        quality: StageQuality,
        width: u32,
        height: u32,
        frame_buffer_format: wgpu::TextureFormat,
        max_samples: u32,
    ) -> Self {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };

        let sample_count = supported_sample_count(
            &descriptors.adapter,
            quality.sample_count().min(max_samples.max(1)),
            frame_buffer_format,
        );
        let pipelines = descriptors.pipelines(sample_count, frame_buffer_format);
        Self {
            size,
            quality,
            sample_count,
            pipelines,
            format: frame_buffer_format,
        }
    }

    #[expect(clippy::too_many_arguments)]
    #[instrument(level = "debug", skip_all)]
    pub fn draw_commands_and_copy_to<'encoder, 'global: 'encoder>(
        &self,
        frame_view: &wgpu::TextureView,
        render_target_mode: RenderTargetMode,
        descriptors: &'global Descriptors,
        staging_belt: &'global mut wgpu::util::StagingBelt,
        chunk_buffers: &'global mut ChunkBuffers,
        draw_encoder: &'encoder mut Scope<'global, wgpu::CommandEncoder>,
        commands: CommandList,
        layer: LayerRef<'encoder>,
        texture_pool: &'global mut TexturePool,
    ) {
        let (_target, resolved) = self.draw_commands_into(
            render_target_mode,
            descriptors,
            commands,
            staging_belt,
            chunk_buffers,
            draw_encoder,
            layer,
            texture_pool,
            Some(frame_view),
            &[],
        );
        // The last pass resolved its samples straight into the frame: no copy needed.
        if resolved {
            return;
        }
        let target = _target;

        run_copy_pipeline(
            descriptors,
            self.format,
            frame_view,
            target.color_view(),
            1,
            draw_encoder,
        );
    }

    #[expect(clippy::too_many_arguments)]
    #[instrument(level = "debug", skip_all)]
    pub fn draw_commands<'encoder, 'global: 'encoder>(
        &self,
        render_target_mode: RenderTargetMode,
        descriptors: &'encoder Descriptors,
        commands: CommandList,
        staging_belt: &'encoder mut wgpu::util::StagingBelt,
        chunk_buffers: &'encoder mut ChunkBuffers,
        draw_encoder: &'encoder mut Scope<'global, wgpu::CommandEncoder>,
        nearest_layer: LayerRef<'encoder>,
        texture_pool: &'encoder mut TexturePool,
    ) -> CommandTarget {
        self.draw_commands_into(
            render_target_mode,
            descriptors,
            commands,
            staging_belt,
            chunk_buffers,
            draw_encoder,
            nearest_layer,
            texture_pool,
            None,
            &[],
        )
        .0
    }

    /// Draws into a `RenderTargetMode::Persistent` target, only inside the rects of `damage` (x,
    /// y, width, height; disjoint) if any: the rest keeps the last frame's pixels.
    #[expect(clippy::too_many_arguments)]
    pub fn draw_commands_persistent<'encoder, 'global: 'encoder>(
        &self,
        render_target_mode: RenderTargetMode,
        descriptors: &'encoder Descriptors,
        commands: CommandList,
        staging_belt: &'encoder mut wgpu::util::StagingBelt,
        chunk_buffers: &'encoder mut ChunkBuffers,
        draw_encoder: &'encoder mut Scope<'global, wgpu::CommandEncoder>,
        texture_pool: &'encoder mut TexturePool,
        damage: &[[u32; 4]],
    ) {
        self.draw_commands_into(
            render_target_mode,
            descriptors,
            commands,
            staging_belt,
            chunk_buffers,
            draw_encoder,
            LayerRef::None,
            texture_pool,
            None,
            damage,
        );
    }

    /// `draw_commands`, resolving the last pass's samples into `frame` when it is a draw pass of
    /// a multisampled target (then true): the frame needs no copy from this target.
    #[expect(clippy::too_many_arguments)]
    fn draw_commands_into<'encoder, 'global: 'encoder>(
        &self,
        render_target_mode: RenderTargetMode,
        descriptors: &'encoder Descriptors,
        commands: CommandList,
        staging_belt: &'encoder mut wgpu::util::StagingBelt,
        chunk_buffers: &'encoder mut ChunkBuffers,
        draw_encoder: &'encoder mut Scope<'global, wgpu::CommandEncoder>,
        nearest_layer: LayerRef<'encoder>,
        texture_pool: &'encoder mut TexturePool,
        frame: Option<&wgpu::TextureView>,
        damage: &[[u32; 4]],
    ) -> (CommandTarget, bool) {
        let mut resolved_into_frame = false;
        let opaque = render_target_mode.is_opaque();
        let rects: Vec<Option<[u32; 4]>> = if damage.is_empty() {
            vec![None]
        } else {
            damage.iter().copied().map(Some).collect()
        };
        let target = CommandTarget::new(
            descriptors,
            texture_pool,
            self.size,
            self.format,
            self.sample_count,
            render_target_mode,
            draw_encoder,
        );

        let mut mask_state = MaskState::empty();
        let chunks = chunk_blends(
            commands,
            descriptors,
            staging_belt,
            chunk_buffers,
            draw_encoder,
            self.quality,
            self.sample_count,
            target.width(),
            target.height(),
            opaque,
            match nearest_layer {
                LayerRef::Current => LayerRef::Parent(&target),
                layer => layer,
            },
            texture_pool,
        );

        let mut chunks = chunks.into_iter().peekable();
        while let Some(chunk) = chunks.next() {
            // Draws followed by more draws leave their samples unresolved (see
            // `color_attachments_resolving`); blends read the resolved texture.
            let resolve = !matches!(chunks.peek(), Some(Chunk::Draw { .. }));
            match chunk {
                Chunk::Draw {
                    chunk,
                    needs_stencil,
                    chunk_buffer_builder,
                } => {
                    chunk_buffer_builder.copy_to(
                        staging_belt,
                        &descriptors.device,
                        draw_encoder,
                        chunk_buffers,
                    );
                    // Each rect's replay starts from the same mask state.
                    let mut states = vec![mask_state; rects.len()];
                    let mut render_pass = draw_encoder.scoped_render_pass(
                        format!(
                            "Chunked draw calls {}",
                            if needs_stencil {
                                "(with stencil)"
                            } else {
                                "(Stencilless)"
                            }
                        ),
                        wgpu::RenderPassDescriptor {
                            color_attachments: &[match frame {
                                Some(frame)
                                    if chunks.peek().is_none() && target.has_resolve_buffer() =>
                                {
                                    resolved_into_frame = true;
                                    target.color_attachments_resolving_to(frame)
                                }
                                _ => target.color_attachments_resolving(resolve),
                            }],
                            depth_stencil_attachment: if needs_stencil {
                                target.stencil_attachment(descriptors, texture_pool)
                            } else {
                                None
                            },
                            ..Default::default()
                        },
                    );
                    render_pass.set_bind_group(0, target.globals().bind_group(), &[]);
                    render_pass.set_bind_group(1, &chunk_buffers.bind_group, &[]);
                    // Partial redraw: the chunk again in each (disjoint) damaged rect.
                    for (rect, state) in rects.iter().zip(states.iter_mut()) {
                        if let Some([x, y, w, h]) = *rect {
                            render_pass.set_scissor_rect(x, y, w, h);
                        }
                        let mut renderer = CommandRenderer::new(
                            &self.pipelines,
                            chunk_buffers,
                            state,
                            needs_stencil,
                            #[cfg(target_family = "wasm")]
                            (descriptors.backend == wgpu::Backend::Gl),
                        );

                        // A profiler scope per draw costs queries and channel messages for each
                        // one; only worth it when they are timed or labelled.
                        if cfg!(feature = "profile-with-tracy")
                            || cfg!(feature = "render_debug_labels")
                        {
                            for command in &chunk {
                                renderer.execute(&mut render_pass.scope(command.name()), command);
                            }
                        } else {
                            for command in &chunk {
                                renderer.execute(&mut render_pass, command);
                            }
                        }
                    }
                    // wgpu's GL backend resolves samples only inside the last scissor rect.
                    if !damage.is_empty() {
                        render_pass.set_scissor_rect(0, 0, target.width(), target.height());
                    }
                    drop(render_pass);
                    mask_state = *states.last().expect("a rect at least");
                    commands::recycle_draws(chunk);
                }
                Chunk::Blend {
                    texture,
                    area: _,
                    blend_mode: ChunkBlendMode::Shader(shader),
                    needs_stencil,
                } => {
                    assert!(!needs_stencil, "Shader blend mode not implemented in masks");
                    let parent_blend_buffer =
                        target.update_blend_buffer(descriptors, texture_pool, draw_encoder);
                    run_pixelbender_shader_impl(
                        descriptors,
                        shader,
                        ShaderMode::Filter,
                        &[
                            PixelBenderShaderArgument::ImageInput {
                                index: 0,
                                channels: 0xFF,
                                name: "background".to_string(),
                                texture: Some(ImageInputTexture::TextureRef(
                                    parent_blend_buffer.texture(),
                                )),
                            },
                            PixelBenderShaderArgument::ImageInput {
                                index: 1,
                                channels: 0xff,
                                name: "foreground".to_string(),
                                texture: Some(ImageInputTexture::TextureRef(texture.texture())),
                            },
                        ],
                        parent_blend_buffer.texture(),
                        draw_encoder,
                        target.color_attachments(),
                        target.sample_count(),
                        &FilterSource::for_entire_texture(texture.texture()),
                    )
                    .expect("Failed to run PixelBender blend mode");
                }
                Chunk::Blend {
                    texture,
                    area,
                    blend_mode: ChunkBlendMode::Complex(blend_mode),
                    needs_stencil,
                } => {
                    let parent = match blend_mode {
                        ComplexBlend::Alpha | ComplexBlend::Erase => {
                            match nearest_layer {
                                LayerRef::None => {
                                    // An Alpha or Erase with no Layer above it should be ignored
                                    continue;
                                }
                                LayerRef::Current => &target,
                                LayerRef::Parent(layer) => layer,
                            }
                        }
                        _ => &target,
                    };

                    let parent_blend_buffer =
                        parent.copy_area(area, descriptors, texture_pool, draw_encoder);

                    let blend_bind_group =
                        descriptors
                            .device
                            .create_bind_group(&wgpu::BindGroupDescriptor {
                                label: create_debug_label!(
                                    "Complex blend binds {:?} {}",
                                    blend_mode,
                                    if needs_stencil {
                                        "(with stencil)"
                                    } else {
                                        "(Stencilless)"
                                    }
                                )
                                .as_deref(),
                                layout: &descriptors.bind_layouts.blend,
                                entries: &[
                                    wgpu::BindGroupEntry {
                                        binding: 0,
                                        resource: wgpu::BindingResource::TextureView(
                                            parent_blend_buffer.view(),
                                        ),
                                    },
                                    wgpu::BindGroupEntry {
                                        binding: 1,
                                        resource: wgpu::BindingResource::TextureView(
                                            texture.view(),
                                        ),
                                    },
                                    wgpu::BindGroupEntry {
                                        binding: 2,
                                        resource: wgpu::BindingResource::Sampler(
                                            descriptors.bitmap_samplers.get_sampler(false, false),
                                        ),
                                    },
                                ],
                            });

                    let mut render_pass =
                        draw_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: create_debug_label!(
                                "Complex blend {:?} {}",
                                blend_mode,
                                if needs_stencil {
                                    "(with stencil)"
                                } else {
                                    "(Stencilless)"
                                }
                            )
                            .as_deref(),
                            color_attachments: &[target.color_attachments()],
                            depth_stencil_attachment: if needs_stencil {
                                target.stencil_attachment(descriptors, texture_pool)
                            } else {
                                None
                            },
                            ..Default::default()
                        });
                    render_pass.set_bind_group(0, target.globals().bind_group(), &[]);

                    if needs_stencil {
                        mask_state.apply_stencil_reference(&mut render_pass);
                        render_pass.set_pipeline(
                            self.pipelines.complex_blends[blend_mode].pipeline_for(mask_state.mode),
                        );
                    } else {
                        render_pass.set_pipeline(
                            self.pipelines.complex_blends[blend_mode].stencilless_pipeline(),
                        );
                    }

                    render_pass.set_bind_group(2, &blend_bind_group, &[]);
                    // The quad fills the viewport.
                    render_pass.set_viewport(
                        area.x as f32,
                        area.y as f32,
                        area.width as f32,
                        area.height as f32,
                        0.0,
                        1.0,
                    );

                    render_pass.set_vertex_buffer(
                        0,
                        descriptors
                            .quad
                            .vertex_buffer
                            .slice(descriptors.quad.vertices_pos.clone()),
                    );
                    render_pass.set_index_buffer(
                        descriptors.quad.index_buffer.slice(..),
                        wgpu::IndexFormat::Uint32,
                    );

                    for rect in rects.iter() {
                        if let Some([x, y, w, h]) = *rect {
                            render_pass.set_scissor_rect(x, y, w, h);
                        }
                        render_pass.draw_indexed(descriptors.quad.indices_quad.clone(), 0, 0..1);
                    }
                }
            }
        }

        // If nothing happened, ensure it's cleared so we don't operate on garbage data
        target.ensure_cleared(draw_encoder);

        (target, resolved_into_frame)
    }

    pub fn quality(&self) -> StageQuality {
        self.quality
    }

    pub fn sample_count(&self) -> u32 {
        self.sample_count
    }

    pub fn size(&self) -> wgpu::Extent3d {
        self.size
    }
}
