use crate::blend::{ComplexBlend, TrivialBlend};
use crate::layouts::BindLayouts;
use crate::shaders::{LazyShader, Shaders};
use crate::surface::mask::MaskMode;
use crate::{PosColorVertex, PosUvVertex, PosVertex};
use enum_map::{EnumMap, enum_map};
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};
use wgpu::{BlendState, PrimitiveTopology, vertex_attr_array};

pub const VERTEX_BUFFERS_DESCRIPTION_POS: [Option<wgpu::VertexBufferLayout>; 1] =
    [Some(wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<PosVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &vertex_attr_array![
            0 => Float32x2,
        ],
    })];

pub const VERTEX_BUFFERS_DESCRIPTION_POS_UV: [Option<wgpu::VertexBufferLayout>; 1] =
    [Some(wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<PosUvVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &vertex_attr_array![
            0 => Float32x2,
            1 => Float32x3,
        ],
    })];

pub const VERTEX_BUFFERS_DESCRIPTION_COLOR: [Option<wgpu::VertexBufferLayout>; 1] =
    [Some(wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<PosColorVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &vertex_attr_array![
            0 => Float32x2,
            1 => Float32x4,
        ],
    })];

/// Pipeline sets made from now on build each shape pipeline variant on first use, prewarming
/// only the common ones (set by the frontend for its `lazy_pipelines` optimization).
pub static LAZY_PIPELINES: AtomicBool = AtomicBool::new(false);

#[derive(Debug)]
pub struct ShapePipeline {
    pipelines: EnumMap<MaskMode, OnceLock<wgpu::RenderPipeline>>,
    stencilless: OnceLock<wgpu::RenderPipeline>,
    recipe: ShapeRecipe,
}

/// Everything needed to build one of a `ShapePipeline`'s variants.
#[derive(Debug)]
struct ShapeRecipe {
    name: String,
    device: wgpu::Device,
    format: wgpu::TextureFormat,
    shader: Arc<LazyShader>,
    layout: wgpu::PipelineLayout,
    vertex_buffers_layout: &'static [Option<wgpu::VertexBufferLayout<'static>>],
    msaa_sample_count: u32,
    blend: BlendState,
    primitive_topology: PrimitiveTopology,
}

#[derive(Debug)]
pub struct Pipelines {
    pub color: ShapePipeline,
    pub lines: ShapePipeline,
    /// Renders a bitmap without any blending, and does
    /// not write to the alpha channel. This is used for
    /// drawing a finished Stage3D buffer onto the background.
    pub bitmap_opaque: wgpu::RenderPipeline,
    /// Like `bitmap_opaque`, but with a no-op `DepthStencilState`.
    /// This is used when we're inside a `RenderPass` that is
    /// using a stencil buffer, but we don't want to write to it
    /// or use it in any way.
    pub bitmap_opaque_dummy_stencil: wgpu::RenderPipeline,
    pub bitmap: EnumMap<TrivialBlend, ShapePipeline>,
    pub gradients: ShapePipeline,
    pub complex_blends: EnumMap<ComplexBlend, ShapePipeline>,
    pub alpha_mask: ShapePipeline,
}

impl ShapePipeline {
    pub fn pipeline_for(&self, mask_mode: MaskMode) -> &wgpu::RenderPipeline {
        self.pipelines[mask_mode].get_or_init(|| self.recipe.build_masked(mask_mode))
    }

    pub fn stencilless_pipeline(&self) -> &wgpu::RenderPipeline {
        self.stencilless.get_or_init(|| self.recipe.build_stencilless())
    }
}

impl Pipelines {
    pub fn new(
        device: &wgpu::Device,
        shaders: &Shaders,
        format: wgpu::TextureFormat,
        msaa_sample_count: u32,
        bind_layouts: &BindLayouts,
    ) -> Self {
        let colort_bindings = vec![Some(&bind_layouts.globals), Some(&bind_layouts.transforms)];

        let color_pipelines = create_shape_pipeline(
            "Color",
            device,
            format,
            &shaders.color_shader,
            msaa_sample_count,
            &VERTEX_BUFFERS_DESCRIPTION_COLOR,
            &colort_bindings,
            BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            0,
            PrimitiveTopology::TriangleList,
        );

        let lines_pipelines = create_shape_pipeline(
            "Lines",
            device,
            format,
            &shaders.color_shader,
            msaa_sample_count,
            &VERTEX_BUFFERS_DESCRIPTION_COLOR,
            &colort_bindings,
            BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            0,
            PrimitiveTopology::LineStrip,
        );

        let gradient_bindings = vec![
            Some(&bind_layouts.globals),
            Some(&bind_layouts.transforms),
            Some(&bind_layouts.gradient),
        ];

        let gradient_pipeline = create_shape_pipeline(
            "Gradient",
            device,
            format,
            &shaders.gradient_shader,
            msaa_sample_count,
            &VERTEX_BUFFERS_DESCRIPTION_POS_UV,
            &gradient_bindings,
            BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            0,
            PrimitiveTopology::TriangleList,
        );

        let complex_blend_bindings =
            vec![Some(&bind_layouts.globals), None, Some(&bind_layouts.blend)];

        let complex_blend_pipelines = enum_map! {
            blend => create_shape_pipeline(
                &format!("Complex Blend: {blend:?}"),
                device,
                format,
                &shaders.blend_shaders[blend],
                msaa_sample_count,
                &VERTEX_BUFFERS_DESCRIPTION_POS,
                &complex_blend_bindings,
                BlendState::REPLACE,
                0,
                PrimitiveTopology::TriangleList,
            )
        };

        let bitmap_blend_bindings = vec![
            Some(&bind_layouts.globals),
            Some(&bind_layouts.transforms),
            Some(&bind_layouts.bitmap),
        ];

        let bitmap_pipelines = EnumMap::from_fn(|blend: TrivialBlend| {
            create_shape_pipeline(
                &format!("Bitmap ({blend:?})"),
                device,
                format,
                &shaders.bitmap_shader,
                msaa_sample_count,
                &VERTEX_BUFFERS_DESCRIPTION_POS_UV,
                &bitmap_blend_bindings,
                blend.blend_state(),
                0,
                PrimitiveTopology::TriangleList,
            )
        });

        let bitmap_opaque_pipeline_layout_label =
            create_debug_label!("Opaque bitmap pipeline layout");
        let bitmap_opaque_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: bitmap_opaque_pipeline_layout_label.as_deref(),
                bind_group_layouts: &bitmap_blend_bindings,
                immediate_size: 0,
            });

        let bitmap_opaque = device.create_render_pipeline(&create_pipeline_descriptor(
            create_debug_label!("Bitmap opaque copy").as_deref(),
            shaders.bitmap_shader.get(),
            shaders.bitmap_shader.get(),
            &bitmap_opaque_pipeline_layout,
            None,
            &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::COLOR,
            })],
            &VERTEX_BUFFERS_DESCRIPTION_POS_UV,
            msaa_sample_count,
            &[("late_saturate", 1.0)],
            PrimitiveTopology::TriangleList,
        ));

        let bitmap_opaque_dummy_depth = device.create_render_pipeline(&create_pipeline_descriptor(
            create_debug_label!("Bitmap opaque copy").as_deref(),
            shaders.bitmap_shader.get(),
            shaders.bitmap_shader.get(),
            &bitmap_opaque_pipeline_layout,
            Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Stencil8,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState {
                    front: wgpu::StencilFaceState::IGNORE,
                    back: wgpu::StencilFaceState::IGNORE,
                    read_mask: 0,
                    write_mask: 0,
                },
                bias: wgpu::DepthBiasState::default(),
            }),
            &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::COLOR,
            })],
            &VERTEX_BUFFERS_DESCRIPTION_POS_UV,
            msaa_sample_count,
            &[],
            PrimitiveTopology::TriangleList,
        ));

        let alpha_mask_bindings = vec![
            Some(&bind_layouts.globals),
            Some(&bind_layouts.transforms),
            Some(&bind_layouts.alpha_mask),
        ];

        let alpha_mask_pipeline = create_shape_pipeline(
            "Alpha Mask",
            device,
            format,
            &shaders.alpha_mask_shader,
            msaa_sample_count,
            &VERTEX_BUFFERS_DESCRIPTION_POS,
            &alpha_mask_bindings,
            BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            0,
            PrimitiveTopology::TriangleList,
        );

        let pipelines = Self {
            color: color_pipelines,
            lines: lines_pipelines,
            bitmap: bitmap_pipelines,
            bitmap_opaque,
            bitmap_opaque_dummy_stencil: bitmap_opaque_dummy_depth,
            gradients: gradient_pipeline,
            complex_blends: complex_blend_pipelines,
            alpha_mask: alpha_mask_pipeline,
        };
        if LAZY_PIPELINES.load(Ordering::Relaxed) {
            let normal = &pipelines.bitmap[TrivialBlend::Normal];
            for shape in [&pipelines.color, normal, &pipelines.gradients] {
                shape.stencilless_pipeline();
                shape.pipeline_for(MaskMode::NoMask);
            }
        }
        pipelines
    }
}

#[expect(clippy::too_many_arguments)]
fn create_pipeline_descriptor<'a>(
    label: Option<&'a str>,
    vertex_shader: &'a wgpu::ShaderModule,
    fragment_shader: &'a wgpu::ShaderModule,
    pipeline_layout: &'a wgpu::PipelineLayout,
    depth_stencil_state: Option<wgpu::DepthStencilState>,
    color_target_state: &'a [Option<wgpu::ColorTargetState>],
    vertex_buffer_layout: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    msaa_sample_count: u32,
    fragment_constants: &'a [(&str, f64)],
    primitive_topology: PrimitiveTopology,
) -> wgpu::RenderPipelineDescriptor<'a> {
    wgpu::RenderPipelineDescriptor {
        label,
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: vertex_shader,
            entry_point: Some("main_vertex"),
            buffers: vertex_buffer_layout,
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: fragment_shader,
            entry_point: Some("main_fragment"),
            targets: color_target_state,
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: fragment_constants,
                ..Default::default()
            },
        }),
        primitive: wgpu::PrimitiveState {
            topology: primitive_topology,
            // All indexed draws in this backend use `Uint32` indices, and wgpu
            // requires this to be set for indexed drawing with strip topologies.
            strip_index_format: matches!(
                primitive_topology,
                PrimitiveTopology::LineStrip | PrimitiveTopology::TriangleStrip
            )
            .then_some(wgpu::IndexFormat::Uint32),
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            polygon_mode: wgpu::PolygonMode::default(),
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: depth_stencil_state,
        multisample: wgpu::MultisampleState {
            count: msaa_sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    }
}

#[expect(clippy::too_many_arguments)]
fn create_shape_pipeline(
    name: &str,
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    shader: &Arc<LazyShader>,
    msaa_sample_count: u32,
    vertex_buffers_layout: &'static [Option<wgpu::VertexBufferLayout<'static>>],
    bind_group_layouts: &[Option<&wgpu::BindGroupLayout>],
    blend: BlendState,
    immediate_size: u32,
    primitive_topology: PrimitiveTopology,
) -> ShapePipeline {
    let pipeline_layout_label = create_debug_label!("{} shape pipeline layout", name);
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: pipeline_layout_label.as_deref(),
        bind_group_layouts,
        immediate_size,
    });
    let shape = ShapePipeline {
        pipelines: Default::default(),
        stencilless: OnceLock::new(),
        recipe: ShapeRecipe {
            name: name.to_owned(),
            device: device.clone(),
            format,
            shader: shader.clone(),
            layout,
            vertex_buffers_layout,
            msaa_sample_count,
            blend,
            primitive_topology,
        },
    };
    if !LAZY_PIPELINES.load(Ordering::Relaxed) {
        shape.stencilless_pipeline();
        for mask_mode in [
            MaskMode::NoMask,
            MaskMode::DrawMaskStencil,
            MaskMode::DrawMaskedContent,
            MaskMode::ClearMaskStencil,
        ] {
            shape.pipeline_for(mask_mode);
        }
    }
    shape
}

impl ShapeRecipe {
    fn build_stencilless(&self) -> wgpu::RenderPipeline {
        self.device.create_render_pipeline(&create_pipeline_descriptor(
            create_debug_label!("{} stencilless pipeline", self.name).as_deref(),
            self.shader.get(),
            self.shader.get(),
            &self.layout,
            None,
            &[Some(wgpu::ColorTargetState {
                format: self.format,
                blend: Some(self.blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            self.vertex_buffers_layout,
            self.msaa_sample_count,
            &[],
            self.primitive_topology,
        ))
    }

    fn build_masked(&self, mask_mode: MaskMode) -> wgpu::RenderPipeline {
        let (mask_name, compare, pass_op, write_mask) = match mask_mode {
            MaskMode::NoMask => (
                "no mask",
                wgpu::CompareFunction::Always,
                wgpu::StencilOperation::Keep,
                wgpu::ColorWrites::ALL,
            ),
            MaskMode::DrawMaskStencil => (
                "draw mask stencil",
                wgpu::CompareFunction::Equal,
                wgpu::StencilOperation::IncrementClamp,
                wgpu::ColorWrites::empty(),
            ),
            MaskMode::DrawMaskedContent => (
                "draw masked content",
                wgpu::CompareFunction::Equal,
                wgpu::StencilOperation::Keep,
                wgpu::ColorWrites::ALL,
            ),
            MaskMode::ClearMaskStencil => (
                "clear mask stencil",
                wgpu::CompareFunction::Equal,
                wgpu::StencilOperation::DecrementClamp,
                wgpu::ColorWrites::empty(),
            ),
        };
        let stencil_state = wgpu::StencilFaceState {
            compare,
            fail_op: wgpu::StencilOperation::Keep,
            depth_fail_op: wgpu::StencilOperation::Keep,
            pass_op,
        };
        self.device.create_render_pipeline(&create_pipeline_descriptor(
            create_debug_label!("{} pipeline {}", self.name, mask_name).as_deref(),
            self.shader.get(),
            self.shader.get(),
            &self.layout,
            Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Stencil8,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState {
                    front: stencil_state,
                    back: stencil_state,
                    read_mask: !0,
                    write_mask: !0,
                },
                bias: Default::default(),
            }),
            &[Some(wgpu::ColorTargetState {
                format: self.format,
                blend: Some(self.blend),
                write_mask,
            })],
            self.vertex_buffers_layout,
            self.msaa_sample_count,
            &[],
            self.primitive_topology,
        ))
    }
}
