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

/// An outline glyph from a font tag, borrowed from its `Glyph`. Only the tag's compact form is
/// kept: the parsed outline is built again where needed (registering it, hit tests, sharp text at
/// a new size), which is rare, instead of holding every glyph's records for good. What a drawn or
/// hit-tested glyph works out is kept in `hot`, made on first use: most glyphs of a font are
/// never shown.
struct SwfGlyph<'a> {
    source: SwfGlyphSource<'a>,
    hot: &'a OnceCell<Box<RefCell<SwfGlyphHot>>>,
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

#[derive(Clone, Copy)]
enum SwfGlyphSource<'a> {
    Glyph(&'a swf::Glyph),
    /// The glyph's shape at `start..start + len` of its font tag (shared by the font's glyphs);
    /// `index` is its place in the font (for the tag's bounds table).
    Bytes {
        tag: &'a GlyphTag,
        start: u32,
        len: u16,
        index: u16,
    },
}

impl SwfGlyphSource<'_> {
    /// The glyph's outline.
    fn records(&self) -> std::borrow::Cow<'_, [swf::ShapeRecord]> {
        match *self {
            Self::Bytes {
                tag, start, len, ..
            } => {
                let (start, end) = (start as usize, start as usize + len as usize);
                let bytes = tag.tag.data().get(start..end).unwrap_or_default();
                swf::read::Reader::new(bytes, tag.tag.swf_version())
                    .read_glyph_shape()
                    .unwrap_or_default()
                    .into()
            }
            Self::Glyph(glyph) => glyph.records(),
        }
    }
}

impl SwfGlyph<'_> {
    fn shape(&self) -> swf::Shape {
        let glyph = match self.source {
            SwfGlyphSource::Glyph(glyph) => glyph.clone(),
            SwfGlyphSource::Bytes { tag, index, .. } => swf::Glyph {
                shape_records: self.source.records().into_owned(),
                raw_shape: None,
                code: 0,
                advance: 0,
                bounds: tag.bounds.get(index as usize).copied(),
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

/// A glyph's advance and character, kept in every `GlyphShape` variant so the character's
/// niche holds the variant tag (`Glyph` is 32 B: ~25k glyphs live at Town).
#[derive(Debug, Clone, Copy)]
struct GlyphMeta {
    advance: Twips,
    character: char,
}

#[derive(Debug, Clone)]
enum GlyphShape {
    /// An outline at `start..start + len` of its font tag, read with
    /// `read_define_font_2_ranges`; offsets instead of a `SwfSlice` each.
    SwfBytes {
        tag: Rc<GlyphTag>,
        start: u32,
        len: u16,
        index: u16,
        meta: GlyphMeta,
    },
    Swf(Box<swf::Glyph>, GlyphMeta),
    Drawing(Box<Drawing>, GlyphMeta),
    AtlasGlyph(FontAtlasGlyph, GlyphMeta),
    None(GlyphMeta),
}

#[derive(Debug, Clone)]
pub struct Glyph {
    shape: GlyphShape,
    /// Worked-out state of an outline glyph (`SwfGlyph::hot`); unused by other kinds.
    hot: OnceCell<Box<RefCell<SwfGlyphHot>>>,
}

impl Glyph {
    fn new(shape: GlyphShape) -> Self {
        Self {
            shape,
            hot: OnceCell::new(),
        }
    }

    fn meta(&self) -> GlyphMeta {
        match &self.shape {
            GlyphShape::SwfBytes { meta, .. }
            | GlyphShape::Swf(_, meta)
            | GlyphShape::Drawing(_, meta)
            | GlyphShape::AtlasGlyph(_, meta)
            | GlyphShape::None(meta) => *meta,
        }
    }

    fn swf(&self) -> Option<SwfGlyph<'_>> {
        let source = match &self.shape {
            GlyphShape::SwfBytes {
                tag,
                start,
                len,
                index,
                ..
            } => SwfGlyphSource::Bytes {
                tag,
                start: *start,
                len: *len,
                index: *index,
            },
            GlyphShape::Swf(glyph, _) => SwfGlyphSource::Glyph(glyph),
            _ => return None,
        };
        Some(SwfGlyph {
            source,
            hot: &self.hot,
        })
    }

    fn shape_hit_test(&self, point: Point<Twips>, local_matrix: &Matrix) -> bool {
        if let Some(glyph) = self.swf() {
            return glyph.bounds().contains(point)
                && ruffle_render::shape_utils::shape_hit_test(
                    &glyph.shape(),
                    point,
                    local_matrix,
                );
        }
        match &self.shape {
            GlyphShape::Drawing(drawing, _) => drawing.hit_test(point, local_matrix),
            GlyphShape::AtlasGlyph(..) => {
                // TODO Implement this.
                true
            }
            _ => false,
        }
    }

    fn register(&self, renderer: &mut dyn RenderBackend) -> Option<GlyphRenderData> {
        if let Some(glyph) = self.swf() {
            let mut hot = glyph.hot();
            if hot.handle.is_none() {
                let shape = glyph.shape();
                hot.handle = Some(renderer.register_shape((&shape).into(), &NullBitmapSource));
            }
            return hot.handle.clone().map(GlyphRenderData::from_shape);
        }
        match &self.shape {
            GlyphShape::Drawing(drawing, _) => drawing
                .register_or_replace(renderer)
                .map(GlyphRenderData::from_shape),
            GlyphShape::AtlasGlyph(atlas_glyph, _) => atlas_glyph
                .atlas_handle(renderer)
                .as_ref()
                .map(|_| GlyphRenderData::from_atlas(atlas_glyph.clone())),
            _ => None,
        }
    }

    /// Returns an empty glyph with zero advance.
    pub fn empty(character: char) -> Self {
        Self::whitespace(character, Twips::ZERO)
    }

    pub fn whitespace(character: char, advance: Twips) -> Self {
        Self::new(GlyphShape::None(GlyphMeta { advance, character }))
    }

    pub fn from_drawing(character: char, advance: Twips, drawing: Drawing) -> Self {
        Self::new(GlyphShape::Drawing(
            Box::new(drawing),
            GlyphMeta { advance, character },
        ))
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
        let meta = GlyphMeta {
            advance: Twips::new(swf_glyph.advance.into()),
            character,
        };
        let range = match (tag, swf_glyph.raw_shape.as_ref().and_then(|r| r.range)) {
            (Some(tag), Some((start, end))) => {
                match tag.0.tag.data().get(start as usize..end as usize) {
                    Some(bytes) => match u16::try_from(end - start) {
                        Ok(len) => Some((tag, start, len)),
                        Err(_) => {
                            // Too long for a `u16` length (never seen): keep it parsed.
                            swf_glyph.shape_records =
                                swf::read::Reader::new(bytes, tag.0.tag.swf_version())
                                    .read_glyph_shape()
                                    .unwrap_or_default();
                            swf_glyph.raw_shape = None;
                            None
                        }
                    },
                    None => None,
                }
            }
            _ => None,
        };
        Self::new(match range {
            Some(((tag, index), start, len)) => GlyphShape::SwfBytes {
                tag: tag.clone(),
                start,
                len,
                index,
                meta,
            },
            None => GlyphShape::Swf(Box::new(swf_glyph), meta),
        })
    }

    pub fn from_atlas(character: char, atlas_glyph: FontAtlasGlyph, advance: Twips) -> Self {
        Self::new(GlyphShape::AtlasGlyph(
            atlas_glyph,
            GlyphMeta { advance, character },
        ))
    }

    pub fn glyph_render_data(&self, renderer: &mut dyn RenderBackend) -> Option<GlyphRenderData> {
        self.register(renderer)
    }

    pub fn hit_test(&self, point: Point<Twips>, local_matrix: &Matrix) -> bool {
        self.shape_hit_test(point, local_matrix)
    }

    pub fn advance(&self) -> Twips {
        self.meta().advance
    }

    pub fn character(&self) -> char {
        self.meta().character
    }

    pub fn as_ref(&self) -> GlyphRef<'_> {
        GlyphRef::Direct(self)
    }

    pub fn rendered_at_baseline(&self) -> bool {
        match self.shape {
            GlyphShape::SwfBytes { .. } | GlyphShape::Swf(..) | GlyphShape::Drawing(..) => true,
            GlyphShape::AtlasGlyph(..) | GlyphShape::None(_) => false,
        }
    }

    pub fn renderable<'gc>(&self, context: &mut RenderContext<'_, 'gc>) -> bool {
        if let Some(glyph) = self.swf() {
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

        let Some(glyph) = self.swf() else {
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
        let source = glyph.source;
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

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn glyph_is_32_bytes() {
        assert_eq!(std::mem::size_of::<super::Glyph>(), 32);
    }
}
