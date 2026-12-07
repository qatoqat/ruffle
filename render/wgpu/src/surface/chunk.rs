use crate::blend::{ComplexBlend, TrivialBlend};
use crate::pipelines::Pipelines;
use crate::surface::area::Area;
use crate::surface::buffers::{ChunkBufferBuilder, ChunkBuffers, DrawOffsets};
use crate::surface::mask::MaskState;
use crate::surface::target::PoolOrArcTexture;
use ruffle_render::pixel_bender::PixelBenderShaderHandle;

pub enum Chunk {
    Draw {
        chunk: Vec<DrawCommand>,
        needs_stencil: bool,
        chunk_buffer_builder: ChunkBufferBuilder,
    },
    Blend {
        texture: PoolOrArcTexture,
        /// Where in the target the texture goes.
        area: Area,
        blend_mode: ChunkBlendMode,
        needs_stencil: bool,
    },
}

#[derive(Debug)]
pub enum ChunkBlendMode {
    Complex(ComplexBlend),
    Shader(PixelBenderShaderHandle),
}

#[derive(Debug)]
pub enum DrawCommand {
    RenderTexture {
        // If this is from a texture pool, we need to keep a copy to make sure it isn't freed before we use it.
        // We don't actually _need_ that texture though, thus the _
        _texture: Option<PoolOrArcTexture>,
        binds: wgpu::BindGroup,
        blend_mode: TrivialBlend,
        render_stage3d: bool,
        draw_offsets: DrawOffsets,
    },
    RenderAlphaMask {
        maskee: PoolOrArcTexture,
        mask: PoolOrArcTexture,
        binds: wgpu::BindGroup,
        draw_offsets: DrawOffsets,
    },
    DrawColor {
        draw_offsets: DrawOffsets,
    },
    RenderGradient {
        bind_group: wgpu::BindGroup,
        draw_offsets: DrawOffsets,
    },
    DrawLine {
        draw_offsets: DrawOffsets,
    },
    SetMask(MaskState),
}

impl DrawCommand {
    pub fn name(&self) -> &'static str {
        match self {
            DrawCommand::RenderTexture { .. } => "render texture",
            DrawCommand::DrawColor { .. } => "draw color",
            DrawCommand::DrawLine { .. } => "draw line",
            DrawCommand::SetMask(_) => "set mask state",
            DrawCommand::RenderAlphaMask { .. } => "render alpha mask",
            DrawCommand::RenderGradient { .. } => "draw gradient",
        }
    }

    pub fn try_merge(&mut self, other: &DrawCommand) -> bool {
        match (self, other) {
            (
                DrawCommand::DrawColor {
                    draw_offsets: self_offsets,
                },
                DrawCommand::DrawColor {
                    draw_offsets: other_offsets,
                },
            ) => self_offsets.try_merge(other_offsets),
            (
                DrawCommand::DrawLine {
                    draw_offsets: self_offsets,
                },
                DrawCommand::DrawLine {
                    draw_offsets: other_offsets,
                },
            ) => self_offsets.try_merge(other_offsets),
            (
                DrawCommand::RenderGradient {
                    bind_group: self_bind_group,
                    draw_offsets: self_offsets,
                },
                DrawCommand::RenderGradient {
                    bind_group: other_bind_group,
                    draw_offsets: other_offsets,
                },
            ) if self_bind_group == other_bind_group => self_offsets.try_merge(other_offsets),
            (
                DrawCommand::RenderTexture {
                    _texture: self_texture,
                    binds: self_binds,
                    blend_mode: self_blend,
                    render_stage3d: self_stage3d,
                    draw_offsets: self_offsets,
                },
                DrawCommand::RenderTexture {
                    _texture: other_texture,
                    binds: other_binds,
                    blend_mode: other_blend,
                    render_stage3d: other_stage3d,
                    draw_offsets: other_offsets,
                },
            ) if self_texture == other_texture
                && self_binds == other_binds
                && self_blend == other_blend
                && self_stage3d == other_stage3d =>
            {
                self_offsets.try_merge(other_offsets)
            }
            (
                DrawCommand::RenderAlphaMask {
                    maskee: self_maskee,
                    mask: self_mask,
                    binds: self_binds,
                    draw_offsets: self_offsets,
                },
                DrawCommand::RenderAlphaMask {
                    maskee: other_maskee,
                    mask: other_mask,
                    binds: other_binds,
                    draw_offsets: other_offsets,
                },
            ) if self_maskee == other_maskee
                && self_mask == other_mask
                && self_binds == other_binds =>
            {
                self_offsets.try_merge(other_offsets)
            }
            (DrawCommand::SetMask(self_mask), DrawCommand::SetMask(new_mask)) => {
                *self_mask = *new_mask;
                true
            }
            _ => false,
        }
    }
}

pub struct CommandRenderer<'encoder> {
    pipelines: &'encoder Pipelines,
    mask_state: &'encoder mut MaskState,
    needs_stencil: bool,
    chunk_buffers: &'encoder ChunkBuffers,
    current_pipeline: Option<&'encoder wgpu::RenderPipeline>,
    current_index_buffer: Option<&'encoder wgpu::Buffer>,
    /// The vertex buffer set last and from which offset, and the stencil reference: setting the same again only adds
    /// work to the pass.
    current_vertices: Option<(&'encoder wgpu::Buffer, wgpu::BufferAddress)>,
    current_stencil: Option<u32>,
    /// WebGL has no base vertex.
    #[cfg(target_family = "wasm")]
    webgl: bool,
}

impl<'encoder> CommandRenderer<'encoder> {
    pub fn new(
        pipelines: &'encoder Pipelines,
        chunk_buffers: &'encoder ChunkBuffers,
        mask_state: &'encoder mut MaskState,
        needs_stencil: bool,
        #[cfg(target_family = "wasm")] webgl: bool,
    ) -> Self {
        Self {
            pipelines,
            mask_state,
            needs_stencil,
            chunk_buffers,
            current_pipeline: None,
            current_index_buffer: None,
            current_vertices: None,
            current_stencil: None,
            #[cfg(target_family = "wasm")]
            webgl,
        }
    }

    pub fn execute(
        &mut self,
        render_pass: &mut wgpu::RenderPass<'encoder>,
        command: &'encoder DrawCommand,
    ) {
        if self.needs_stencil
            && !matches!(command, DrawCommand::SetMask(_))
            && let Some(reference) = self.mask_state.stencil_reference()
            && self.current_stencil != Some(reference)
        {
            render_pass.set_stencil_reference(reference);
            self.current_stencil = Some(reference);
        }

        match command {
            DrawCommand::RenderTexture {
                _texture,
                binds,
                blend_mode,
                draw_offsets,
                render_stage3d,
            } => self.render_texture(
                render_pass,
                binds,
                *blend_mode,
                *render_stage3d,
                draw_offsets,
            ),
            DrawCommand::DrawColor { draw_offsets } => self.draw_color(render_pass, draw_offsets),
            DrawCommand::DrawLine { draw_offsets } => self.draw_lines(render_pass, draw_offsets),
            DrawCommand::SetMask(mask_state) => self.set_mask_state(*mask_state),
            DrawCommand::RenderAlphaMask {
                maskee,
                mask,
                binds,
                draw_offsets,
            } => self.render_alpha_mask(render_pass, maskee, mask, binds, draw_offsets),
            DrawCommand::RenderGradient {
                bind_group,
                draw_offsets,
            } => self.draw_gradient(render_pass, bind_group, draw_offsets),
        }
    }

    pub fn set_pipeline(
        &mut self,
        render_pass: &mut wgpu::RenderPass<'encoder>,
        pipeline: &'encoder wgpu::RenderPipeline,
    ) {
        if self.current_pipeline != Some(pipeline) {
            render_pass.set_pipeline(pipeline);
            self.current_pipeline = Some(pipeline);
        }
    }

    pub fn draw(
        &mut self,
        render_pass: &mut wgpu::RenderPass<'encoder>,
        draw_offsets: &'encoder DrawOffsets,
    ) {
        let buffer = draw_offsets
            .vertex_buffer
            .as_ref()
            .unwrap_or(&self.chunk_buffers.vertex_buffer);
        // Bound whole: draws differ only in their base vertex, so meshes sharing a buffer need
        // no rebinding (each one adds a command to the pass and to its replay).
        let (offset, base_vertex) = (0, draw_offsets.base_vertex);
        // Without a base vertex, bound from where the draw's vertices start.
        #[cfg(target_family = "wasm")]
        let (offset, base_vertex) = if self.webgl {
            (draw_offsets.vertices.start, 0)
        } else {
            (offset, base_vertex)
        };
        if self.current_vertices != Some((buffer, offset)) {
            render_pass.set_vertex_buffer(0, buffer.slice(offset..));
            self.current_vertices = Some((buffer, offset));
        }

        if self.current_index_buffer != Some(&draw_offsets.index_buffer) {
            render_pass.set_index_buffer(
                draw_offsets.index_buffer.slice(..),
                wgpu::IndexFormat::Uint32,
            );
            self.current_index_buffer = Some(&draw_offsets.index_buffer);
        }

        render_pass.draw_indexed(
            draw_offsets.indices.clone(),
            base_vertex,
            draw_offsets.instances.clone(),
        );
    }

    pub fn render_texture(
        &mut self,
        render_pass: &mut wgpu::RenderPass<'encoder>,
        bind_group: &'encoder wgpu::BindGroup,
        blend_mode: TrivialBlend,
        render_stage3d: bool,
        draw_offsets: &'encoder DrawOffsets,
    ) {
        match (self.needs_stencil, render_stage3d) {
            (true, true) => {
                self.set_pipeline(render_pass, &self.pipelines.bitmap_opaque_dummy_stencil);
            }
            (true, false) => {
                self.set_pipeline(
                    render_pass,
                    self.pipelines.bitmap[blend_mode].pipeline_for(self.mask_state.mode),
                );
            }
            (false, true) => {
                self.set_pipeline(render_pass, &self.pipelines.bitmap_opaque);
            }
            (false, false) => {
                self.set_pipeline(
                    render_pass,
                    self.pipelines.bitmap[blend_mode].stencilless_pipeline(),
                );
            }
        }

        render_pass.set_bind_group(2, bind_group, &[]);

        self.draw(render_pass, draw_offsets);
    }

    pub fn draw_gradient(
        &mut self,
        render_pass: &mut wgpu::RenderPass<'encoder>,
        bind_group: &'encoder wgpu::BindGroup,
        draw_offsets: &'encoder DrawOffsets,
    ) {
        self.set_pipeline(
            render_pass,
            if self.needs_stencil {
                self.pipelines.gradients.pipeline_for(self.mask_state.mode)
            } else {
                self.pipelines.gradients.stencilless_pipeline()
            },
        );

        render_pass.set_bind_group(2, bind_group, &[]);

        self.draw(render_pass, draw_offsets);
    }

    pub fn render_alpha_mask(
        &mut self,
        render_pass: &mut wgpu::RenderPass<'encoder>,
        _maskee: &PoolOrArcTexture,
        _mask: &PoolOrArcTexture,
        bind_group: &'encoder wgpu::BindGroup,
        draw_offsets: &'encoder DrawOffsets,
    ) {
        self.set_pipeline(
            render_pass,
            if self.needs_stencil {
                self.pipelines.alpha_mask.pipeline_for(self.mask_state.mode)
            } else {
                self.pipelines.alpha_mask.stencilless_pipeline()
            },
        );

        render_pass.set_bind_group(2, bind_group, &[]);

        self.draw(render_pass, draw_offsets);
    }

    pub fn draw_color(
        &mut self,
        render_pass: &mut wgpu::RenderPass<'encoder>,
        draw_offsets: &'encoder DrawOffsets,
    ) {
        self.set_pipeline(
            render_pass,
            if self.needs_stencil {
                self.pipelines.color.pipeline_for(self.mask_state.mode)
            } else {
                self.pipelines.color.stencilless_pipeline()
            },
        );

        self.draw(render_pass, draw_offsets);
    }

    pub fn draw_lines(
        &mut self,
        render_pass: &mut wgpu::RenderPass<'encoder>,
        draw_offsets: &'encoder DrawOffsets,
    ) {
        self.set_pipeline(
            render_pass,
            if self.needs_stencil {
                self.pipelines.lines.pipeline_for(self.mask_state.mode)
            } else {
                self.pipelines.lines.stencilless_pipeline()
            },
        );

        self.draw(render_pass, draw_offsets);
    }

    pub fn set_mask_state(&mut self, mask_state: MaskState) {
        *self.mask_state = mask_state;
    }
}
