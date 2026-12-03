use crate::blend::ComplexBlend;
use crate::surface::buffers::transforms_per_draw;
use enum_map::{EnumMap, enum_map};
use ruffle_render::shader_source::SHADER_FILTER_COMMON;
use std::sync::{Arc, OnceLock};

/// A shader module compiled on first use (most blend modes and filters never are).
#[derive(Debug)]
pub struct LazyShader {
    module: OnceLock<wgpu::ShaderModule>,
    device: wgpu::Device,
    name: &'static str,
    source: &'static str,
    max_transforms: Option<u64>,
}

impl LazyShader {
    fn new(device: &wgpu::Device, name: &'static str, source: &'static str, max_transforms: Option<u64>) -> Arc<Self> {
        let device = device.clone();
        let module = OnceLock::new();
        Arc::new(Self { module, device, name, source, max_transforms })
    }

    pub fn get(&self) -> &wgpu::ShaderModule {
        self.module.get_or_init(|| match self.max_transforms {
            Some(m) => make_shader(&self.device, self.name, self.source, m),
            None => make_filter_shader(&self.device, self.name, self.source),
        })
    }
}

#[derive(Debug)]
pub struct Shaders {
    pub color_shader: Arc<LazyShader>,
    /// This has a pipeline-overridable `bool` constant, `late_saturate`,
    /// with a default of `false`. It switches to performing saturation
    /// after re-multiplying the alpha, rather than before. This is used
    /// for the Stage3D `bitmap_opaque` pipeline, which needs to be able to
    /// avoid changing initially-in-range rgb values (regadless of whether
    /// dividing by the alpha value would produce an out-of-range value).
    pub bitmap_shader: Arc<LazyShader>,
    pub gradient_shader: Arc<LazyShader>,
    pub copy_shader: Arc<LazyShader>,
    pub alpha_mask_shader: Arc<LazyShader>,
    pub blend_shaders: EnumMap<ComplexBlend, Arc<LazyShader>>,
    pub color_matrix_filter: Arc<LazyShader>,
    pub blur_filter: Arc<LazyShader>,
    pub glow_filter: Arc<LazyShader>,
    pub bevel_filter: Arc<LazyShader>,
    pub displacement_map_filter: Arc<LazyShader>,
}

impl Shaders {
    pub fn new(device: &wgpu::Device) -> Self {
        let max_transforms = transforms_per_draw(&device.limits());
        let color_shader = LazyShader::new(device, "color.wgsl", include_str!("../shaders/color.wgsl"), Some(max_transforms));
        let bitmap_shader = LazyShader::new(device, "bitmap.wgsl", include_str!("../shaders/bitmap.wgsl"), Some(max_transforms));
        let copy_shader = LazyShader::new(device, "copy.wgsl", include_str!("../shaders/copy.wgsl"), Some(max_transforms));
        let color_matrix_filter = LazyShader::new(device, "filter/color_matrix.wgsl", include_str!("../shaders/filter/color_matrix.wgsl"), None);
        let blur_filter = LazyShader::new(device, "filter/blur.wgsl", include_str!("../shaders/filter/blur.wgsl"), None);
        let glow_filter = LazyShader::new(device, "filter/glow.wgsl", include_str!("../shaders/filter/glow.wgsl"), None);
        let bevel_filter = LazyShader::new(device, "filter/bevel.wgsl", include_str!("../shaders/filter/bevel.wgsl"), None);
        let displacement_map_filter = LazyShader::new(device, "filter/displacement_map.wgsl", include_str!("../shaders/filter/displacement_map.wgsl"), None);
        let gradient_shader = LazyShader::new(device, "gradient.wgsl", include_str!("../shaders/gradient.wgsl"), Some(max_transforms));
        let alpha_mask_shader = LazyShader::new(device, "alpha_mask.wgsl", include_str!("../shaders/alpha_mask.wgsl"), Some(max_transforms));

        let blend_shaders = enum_map! {
            ComplexBlend::Multiply => LazyShader::new(device, "blend/multiply.wgsl", include_str!("../shaders/blend/multiply.wgsl"), Some(max_transforms)),
            ComplexBlend::Lighten => LazyShader::new(device, "blend/lighten.wgsl", include_str!("../shaders/blend/lighten.wgsl"), Some(max_transforms)),
            ComplexBlend::Darken => LazyShader::new(device, "blend/darken.wgsl", include_str!("../shaders/blend/darken.wgsl"), Some(max_transforms)),
            ComplexBlend::Difference => LazyShader::new(device, "blend/difference.wgsl", include_str!("../shaders/blend/difference.wgsl"), Some(max_transforms)),
            ComplexBlend::Invert => LazyShader::new(device, "blend/invert.wgsl", include_str!("../shaders/blend/invert.wgsl"), Some(max_transforms)),
            ComplexBlend::Alpha => LazyShader::new(device, "blend/alpha.wgsl", include_str!("../shaders/blend/alpha.wgsl"), Some(max_transforms)),
            ComplexBlend::Erase => LazyShader::new(device, "blend/erase.wgsl", include_str!("../shaders/blend/erase.wgsl"), Some(max_transforms)),
            ComplexBlend::Overlay => LazyShader::new(device, "blend/overlay.wgsl", include_str!("../shaders/blend/overlay.wgsl"), Some(max_transforms)),
            ComplexBlend::HardLight => LazyShader::new(device, "blend/hardlight.wgsl", include_str!("../shaders/blend/hardlight.wgsl"), Some(max_transforms)),
        };

        for eager in [&color_shader, &bitmap_shader, &copy_shader, &gradient_shader, &alpha_mask_shader] {
            eager.get();
        }
        Self {
            color_shader,
            bitmap_shader,
            gradient_shader,
            copy_shader,
            alpha_mask_shader,
            blend_shaders,
            color_matrix_filter,
            blur_filter,
            glow_filter,
            bevel_filter,
            displacement_map_filter,
        }
    }
}

fn make_shader(
    device: &wgpu::Device,
    name: &str,
    source: &str,
    max_transforms: u64,
) -> wgpu::ShaderModule {
    let common = include_str!("../shaders/common.wgsl");
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: create_debug_label!("Shader {name}").as_deref(),
        source: wgpu::ShaderSource::Wgsl(
            format!("{common}\nconst max_transforms = {max_transforms};\n{source}").into(),
        ),
    })
}
fn make_filter_shader(device: &wgpu::Device, name: &str, source: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: create_debug_label!("Shader {name}").as_deref(),
        source: wgpu::ShaderSource::Wgsl(format!("{SHADER_FILTER_COMMON}\n{source}").into()),
    })
}
