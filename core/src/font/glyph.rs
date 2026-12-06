use crate::context::RenderContext;
use crate::drawing::Drawing;
use crate::font::FontAtlasGlyph;
use crate::font::raster::{self, RasterCache};
use ruffle_render::backend::null::NullBitmapSource;
use ruffle_render::backend::{RenderBackend, ShapeHandle};
use ruffle_render::matrix::Matrix;
use ruffle_render::transform::Transform;
use std::cell::{OnceCell, Ref, RefCell, RefMut};
use std::rc::Rc;
use swf::{Point, Twips};

/// A font tag read with `read_define_font_2_ranges`, shared by all of the font's glyphs.
#[derive(Debug)]
pub(crate) struct GlyphTag {
    tag: crate::tag_utils::SwfSlice,
    /// The layout's bounds table, by glyph index; empty if the tag has none.
    bounds: Box<[swf::Rectangle<Twips>]>,
}

impl GlyphTag {
    pub(crate) fn new(
        tag: crate::tag_utils::SwfSlice,
        bounds: Box<[swf::Rectangle<Twips>]>,
    ) -> Rc<Self> {
        Rc::new(Self { tag, bounds })
    }
}

#[derive(Debug, Clone)]
/// An outline glyph from a font tag. Only the tag's compact form is kept: the parsed outline is
/// built again where needed (registering it, hit tests, sharp text at a new size), which is
/// rare, instead of holding every glyph's records for good. What a drawn or hit-tested glyph
/// works out is kept in `hot`, made on first use: most glyphs of a font are never shown.
struct SwfGlyph {
    source: SwfGlyphSource,
    hot: OnceCell<Box<RefCell<SwfGlyphHot>>>,
}

#[derive(Debug, Clone, Default)]
struct SwfGlyphHot {
    /// Its shape's bounds, once worked out.
    bounds: Option<swf::Rectangle<Twips>>,
    // Handle to registered shape, loaded lazily on first render of this glyph.
    handle: Option<ShapeHandle>,
    // Its sharp-text bitmaps (see `raster`), made on first sharp draw.
    raster: Option<Box<RasterCache>>,
}

#[derive(Debug, Clone)]
enum SwfGlyphSource {
    Glyph(Box<swf::Glyph>),
    /// The glyph's shape at `start..end` of its font tag (shared by the font's glyphs), when
    /// the tag was read with `read_define_font_2_ranges`; `index` is its place in the font
    /// (for the tag's bounds table). Offsets instead of a `SwfSlice` each: ~25k glyphs live
    /// at Town.
    Bytes {
        tag: Rc<GlyphTag>,
        start: u32,
        end: u32,
        index: u16,
    },
}

impl SwfGlyphSource {
    /// The glyph's outline.
    fn records(&self) -> std::borrow::Cow<'_, [swf::ShapeRecord]> {
        match self {
            Self::Bytes { tag, start, end, .. } => {
                let bytes = tag.tag.data().get(*start as usize..*end as usize).unwrap_or_default();
                swf::read::Reader::new(bytes, tag.tag.swf_version())
                    .read_glyph_shape()
                    .unwrap_or_default()
                    .into()
            }
            Self::Glyph(glyph) => glyph.records(),
        }
    }
}

impl SwfGlyph {
    fn shape(&self) -> swf::Shape {
        let glyph = match &self.source {
            SwfGlyphSource::Glyph(glyph) => (**glyph).clone(),
            SwfGlyphSource::Bytes { tag, index, .. } => swf::Glyph {
                shape_records: self.source.records().into_owned(),
                raw_shape: None,
                code: 0,
                advance: 0,
                bounds: tag.bounds.get(*index as usize).copied(),
            },
        };
        ruffle_render::shape_utils::swf_glyph_to_shape(glyph)
    }

    fn hot(&self) -> RefMut<'_, SwfGlyphHot> {
        self.hot.get_or_init(Default::default).borrow_mut()
    }

    fn bounds(&self) -> swf::Rectangle<Twips> {
        let mut hot = self.hot();
        match hot.bounds {
            Some(bounds) => bounds,
            None => *hot.bounds.insert(self.shape().shape_bounds),
        }
    }
}

#[derive(Clone, Debug)]
pub enum GlyphRenderData {
    Shape(ShapeHandle),
    AtlasGlyph(FontAtlasGlyph),
}

impl GlyphRenderData {
    pub fn from_shape(shape_handle: ShapeHandle) -> Self {
        Self::Shape(shape_handle)
    }

    pub fn from_atlas(atlas_glyph: FontAtlasGlyph) -> Self {
        Self::AtlasGlyph(atlas_glyph)
    }
}

#[derive(Debug, Clone)]
enum GlyphShape {
    Swf(SwfGlyph),
    Drawing(Box<Drawing>),
    AtlasGlyph(FontAtlasGlyph),
    None,
}

impl GlyphShape {
    pub fn hit_test(&self, point: Point<Twips>, local_matrix: &Matrix) -> bool {
        match self {
            GlyphShape::Swf(glyph) => {
                glyph.bounds().contains(point)
                    && ruffle_render::shape_utils::shape_hit_test(
                        &glyph.shape(),
                        point,
                        local_matrix,
                    )
            }
            GlyphShape::Drawing(drawing) => drawing.hit_test(point, local_matrix),
            GlyphShape::AtlasGlyph(_) => {
                // TODO Implement this.
                true
            }
            GlyphShape::None => false,
        }
    }

    pub fn register(&self, renderer: &mut dyn RenderBackend) -> Option<GlyphRenderData> {
        match self {
            GlyphShape::Swf(glyph) => {
                let mut hot = glyph.hot();
                if hot.handle.is_none() {
                    let shape = glyph.shape();
                    hot.handle = Some(renderer.register_shape((&shape).into(), &NullBitmapSource));
                }
                hot.handle.clone().map(GlyphRenderData::from_shape)
            }
            GlyphShape::Drawing(drawing) => drawing
                .register_or_replace(renderer)
                .map(GlyphRenderData::from_shape),
            GlyphShape::AtlasGlyph(atlas_glyph) => atlas_glyph
                .atlas_handle(renderer)
                .as_ref()
                .map(|_| GlyphRenderData::from_atlas(atlas_glyph.clone())),
            GlyphShape::None => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Glyph {
    shape: GlyphShape,
    advance: Twips,

    // The character this glyph represents.
    character: char,
}

impl Glyph {
    /// Returns an empty glyph with zero advance.
    pub fn empty(character: char) -> Self {
        Self {
            shape: GlyphShape::None,
            advance: Twips::ZERO,
            character,
        }
    }

    pub fn whitespace(character: char, advance: Twips) -> Self {
        Self {
            shape: GlyphShape::None,
            advance,
            character,
        }
    }

    pub fn from_drawing(character: char, advance: Twips, drawing: Drawing) -> Self {
        Self {
            shape: GlyphShape::Drawing(Box::new(drawing)),
            advance,
            character,
        }
    }

    pub fn from_swf(character: char, swf_glyph: swf::Glyph) -> Self {
        Self::from_swf_in(character, swf_glyph, None)
    }

    /// Like `from_swf`, for a glyph read with `read_define_font_2_ranges` from the tag `tag`.
    pub(crate) fn from_swf_in(
        character: char,
        mut swf_glyph: swf::Glyph,
        tag: Option<(&Rc<GlyphTag>, u16)>,
    ) -> Self {
        let range = match (tag, swf_glyph.raw_shape.as_ref().and_then(|r| r.range)) {
            (Some(tag), Some((start, end)))
                if tag.0.tag.data().get(start as usize..end as usize).is_some() =>
            {
                swf_glyph.raw_shape = None;
                Some((tag, start, end))
            }
            _ => None,
        };
        Self {
            advance: Twips::new(swf_glyph.advance.into()),
            shape: GlyphShape::Swf(SwfGlyph {
                source: match range {
                    Some(((tag, index), start, end)) => SwfGlyphSource::Bytes {
                        tag: tag.clone(),
                        start,
                        end,
                        index,
                    },
                    None => SwfGlyphSource::Glyph(Box::new(swf_glyph)),
                },
                hot: OnceCell::new(),
            }),
            character,
        }
    }

    pub fn from_atlas(character: char, atlas_glyph: FontAtlasGlyph, advance: Twips) -> Self {
        Self {
            shape: GlyphShape::AtlasGlyph(atlas_glyph),
            advance,
            character,
        }
    }

    pub fn glyph_render_data(&self, renderer: &mut dyn RenderBackend) -> Option<GlyphRenderData> {
        self.shape.register(renderer)
    }

    pub fn hit_test(&self, point: Point<Twips>, local_matrix: &Matrix) -> bool {
        self.shape.hit_test(point, local_matrix)
    }

    pub fn advance(&self) -> Twips {
        self.advance
    }

    pub fn character(&self) -> char {
        self.character
    }

    pub fn as_ref(&self) -> GlyphRef<'_> {
        GlyphRef::Direct(self)
    }

    pub fn rendered_at_baseline(&self) -> bool {
        match self.shape {
            GlyphShape::Swf(_) => true,
            GlyphShape::Drawing(_) => true,
            GlyphShape::AtlasGlyph(_) => false,
            GlyphShape::None => false,
        }
    }

    pub fn renderable<'gc>(&self, context: &mut RenderContext<'_, 'gc>) -> bool {
        if let GlyphShape::Swf(glyph) = &self.shape {
            // An outline with no area (e.g. a space) draws nothing; its advance is kept separately.
            let b = glyph.bounds();
            if b.x_max <= b.x_min || b.y_max <= b.y_min {
                return false;
            }
        }
        self.glyph_render_data(context.renderer).is_some()
    }

    pub fn render<'gc>(&self, context: &mut RenderContext<'_, 'gc>) {
        use ruffle_render::commands::CommandHandler;

        if self.render_sharp(context) {
            return;
        }

        let Some(render_data) = self.glyph_render_data(context.renderer) else {
            return;
        };

        match render_data {
            GlyphRenderData::Shape(shape_handle) => {
                context
                    .commands
                    .render_shape(shape_handle, context.transform_stack.transform());
            }
            GlyphRenderData::AtlasGlyph(atlas_glyph) => {
                let handle = atlas_glyph.atlas_handle(context.renderer);
                let Some(handle) = handle else {
                    return;
                };

                context.transform_stack.push(&Transform {
                    matrix: Matrix::translate(atlas_glyph.tx(), atlas_glyph.ty()),
                    ..Default::default()
                });

                context.commands.render_bitmap(
                    handle,
                    context.transform_stack.transform(),
                    true,
                    ruffle_render::bitmap::PixelSnapping::Auto,
                    atlas_glyph.atlas_region(),
                );

                context.transform_stack.pop();
            }
        }
    }
}

impl Glyph {
    /// With sharp text on, draws an outline glyph shown upright and unskewed as a bitmap
    /// rasterized for its exact size and pixel position (see `raster`); false if it isn't.
    fn render_sharp<'gc>(&self, context: &mut RenderContext<'_, 'gc>) -> bool {
        use ruffle_render::bitmap::PixelSnapping;
        use ruffle_render::commands::CommandHandler;

        let GlyphShape::Swf(glyph) = &self.shape else {
            return false;
        };
        if !raster::enabled() || context.is_offscreen {
            return false;
        }
        let transform = context.transform_stack.transform();
        let m = transform.matrix;
        if m.b.abs() > 1e-4 || m.c.abs() > 1e-4 || m.a <= 0.0 || m.d <= 0.0 {
            return false;
        }
        // The glyph's origin in device pixels.
        let (ox, oy) = (m.tx.get() as f32 / 20.0, m.ty.get() as f32 / 20.0);
        let (ix, iy) = (ox.floor(), oy.round());
        let mut hot = glyph.hot();
        let source = &glyph.source;
        let cache = hot.raster.get_or_insert_default();
        let records = || source.records();
        let Some(raster) = cache.get(records, m.a, m.d, ox - ix, oy - iy, context.renderer)
        else {
            return false;
        };
        let at = |base: f32, offset: i32| Twips::from_pixels((base as i32 + offset) as f64);
        context.commands.render_bitmap(
            raster.handle.clone(),
            Transform {
                matrix: Matrix {
                    tx: at(ix, raster.left),
                    ty: at(iy, raster.top),
                    ..Matrix::IDENTITY
                },
                ..transform
            },
            false,
            PixelSnapping::Never,
            raster.region,
        );
        true
    }
}

pub enum GlyphRef<'a> {
    Direct(&'a Glyph),
    Ref(Ref<'a, Glyph>),
}

impl<'a> std::ops::Deref for GlyphRef<'a> {
    type Target = Glyph;

    fn deref(&self) -> &Self::Target {
        match self {
            GlyphRef::Direct(r) => r,
            GlyphRef::Ref(r) => r.deref(),
        }
    }
}
