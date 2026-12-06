use crate::avm1::Object as Avm1Object;
use crate::avm2::{
    Activation as Avm2Activation, Avm2, ClassObject as Avm2ClassObject,
    StageObject as Avm2StageObject,
};
use crate::context::{RenderContext, UpdateContext};
use crate::display_object::{BoundsMode, DisplayObjectBase, HitTestOptions, TDisplayObject};
use crate::drawing::Drawing;
use crate::library::MovieLibrarySource;
use crate::tag_utils::{SwfMovie, SwfSlice};
use crate::tessellation_cache::TessellationCache;
use crate::vminterface::Instantiator;
use core::fmt;
use gc_arena::barrier::unlock;
use gc_arena::lock::Lock;
use gc_arena::{Collect, Gc, Mutation};
use ruffle_common::utils::HasPrefixField;
use ruffle_render::backend::ShapeHandle;
use ruffle_render::commands::CommandHandler;
use std::cell::{Cell, OnceCell, RefCell, RefMut};
use std::rc::Rc;
use swf::{CharacterId, Point, Rectangle, Twips};

#[derive(Clone, Collect, Copy)]
#[collect(no_drop)]
pub struct Graphic<'gc>(Gc<'gc, GraphicData<'gc>>);

impl fmt::Debug for Graphic<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Graphic")
            .field("ptr", &Gc::as_ptr(self.0))
            .finish()
    }
}

#[derive(Clone, Collect, HasPrefixField)]
#[collect(no_drop)]
#[repr(C, align(8))]
pub struct GraphicData<'gc> {
    base: DisplayObjectBase<'gc>,
    shared: Lock<Gc<'gc, GraphicShared<'gc>>>,
    avm2_object: Lock<Option<Avm2StageObject<'gc>>>,
    /// This is lazily allocated on demand, to make `GraphicData` smaller in the common case.
    #[collect(require_static)]
    drawing: OnceCell<Box<RefCell<Drawing>>>,
}

impl<'gc> Graphic<'gc> {
    /// An instance of a shape character placed on the display list.
    pub fn from_shared(mc: &Mutation<'gc>, shared: Gc<'gc, GraphicShared<'gc>>) -> Self {
        Graphic(Gc::new(
            mc,
            GraphicData {
                base: Default::default(),
                shared: Lock::new(shared),
                avm2_object: Lock::new(None),
                drawing: OnceCell::new(),
            },
        ))
    }

    /// Construct an empty `Graphic`.
    pub fn empty(context: &mut UpdateContext<'gc>) -> Self {
        let shared = GraphicShared {
            id: 0,
            data: Rc::new(ShapeData::new(empty_shape())),
            movie: *context.root_swf,
            class: Lock::new(None),
        };
        Self::from_shared(context.gc(), Gc::new(context.gc(), shared))
    }

    pub fn drawing_mut(&self) -> RefMut<'_, Drawing> {
        self.base().invalidate_parent_bounds();
        self.0.drawing.get_or_init(Default::default).borrow_mut()
    }

    fn set_shared(self, mc: &Mutation<'gc>, shared: Gc<'gc, GraphicShared<'gc>>) {
        unlock!(Gc::write(mc, self.0), GraphicData, shared).set(shared);
    }

    /// Returns the best shape handle for the current scale, tessellating if necessary.
    ///
    /// Shapes are not tessellated when they are defined: the first draw tessellates
    /// at the scale it is drawn at.
    fn get_or_retessellate_handle(
        self,
        context: &mut RenderContext<'_, 'gc>,
        current_scale: f32,
    ) -> Option<ShapeHandle> {
        // Since graphics are created from a shared shape, we may be able to reuse a
        // cached tessellation from another instance at a similar scale.
        let shared = self.0.shared.get();
        let data = &shared.data;
        let frame = context.library.frame();

        let near = |data: &ShapeData| {
            data.with_state(|s| {
                s.last_drawn = frame;
                s.cache
                    .as_mut()
                    .and_then(|cache| cache.find_near_and_touch(current_scale))
            })
        };
        if let Some(handle) = near(data) {
            // Found a cached handle at a similar scale; reuse it.
            return Some(handle);
        }

        if crate::inexact::on(crate::inexact::BACKGROUND_TESSELLATION) {
            if !context.is_offscreen {
                LAST_SCALE.with(|l| l.set(current_scale));
            }
            // A mesh asked for when the shape was placed may be in; else it's made here, as
            // a shape is never left out of a frame (that showed as flicker).
            crate::background_tessellation::drain(context.renderer, context.library);
            if let Some(handle) = near(data) {
                return Some(handle);
            }
            if data.known_empty() {
                return None;
            }
            // Its job not started yet is taken back (made here instead); one in flight at a
            // near scale is waited for, which is sooner than making it again.
            if crate::background_tessellation::claim(data, current_scale) {
                crate::background_tessellation::drain(context.renderer, context.library);
                if let Some(handle) = near(data) {
                    return Some(handle);
                }
                if data.known_empty() {
                    return None;
                }
            }
        }
        let start = std::time::Instant::now();

        // Tessellate at the current scale
        let (shape, fresh) = data.shape(context.library.frame());
        if fresh {
            context.library.note_parsed(data);
        }
        let library = context
            .library
            .library_for_movie(shared.movie)
            .expect("Graphic's movie has a library");
        let new_handle = context.renderer.register_shape_with_scale(
            shape.as_ref().into(),
            &MovieLibrarySource { library },
            current_scale,
        );

        tracing::debug!(
            "Graphic id={} retessellated: new_scale={:.2}, movie={} shared={}",
            shared.id,
            current_scale,
            shared.movie.url(),
            Rc::strong_count(data)
        );
        if data.insert_tessellation(current_scale, new_handle.clone()) {
            context.library.note_tessellated(data);
        }
        if crate::inexact::on(crate::inexact::BACKGROUND_TESSELLATION) {
            crate::background_tessellation::note_main(start.elapsed().as_nanos() as u64);
        }

        Some(new_handle)
    }
}

thread_local! {
    /// The scale shapes were last drawn at, a guess for ones about to be shown.
    static LAST_SCALE: Cell<f32> = const { Cell::new(1.0) };
}

impl<'gc> Graphic<'gc> {
    /// Asks a worker for this shape's mesh as it's placed, before it's drawn (see
    /// `background_tessellation`).
    fn prefetch(self, context: &UpdateContext<'gc>) {
        if !crate::inexact::on(crate::inexact::BACKGROUND_TESSELLATION) {
            return;
        }
        let shared = self.0.shared.get();
        let data = &shared.data;
        if !data.wants_prefetch() {
            return;
        }
        // Where it was placed: the scale of the last shape drawn, used before, was more
        // than 2x off for nearly all shapes a room shows (an item icon's, say), and the
        // main thread made them again.
        let scale = self
            .placed_scale(context)
            .unwrap_or_else(|| LAST_SCALE.with(|l| l.get()));
        if crate::background_tessellation::request(data, shared.id, scale) {
            data.set_pending(true);
        }
    }
}

impl<'gc> Graphic<'gc> {
    /// The scale this shape would be drawn at where it was placed (as `render_self` works
    /// it out), if it is on the stage: its own and its parents' matrices, the stage's and the
    /// view's.
    fn placed_scale(self, context: &UpdateContext<'gc>) -> Option<f32> {
        let mut matrix = self.base().matrix();
        let mut node = self.parent();
        while let Some(object) = node {
            matrix = object.base().matrix() * matrix;
            if object.as_stage().is_some() {
                let matrix = context.stage.view_matrix() * matrix;
                let scale_x = f32::abs(matrix.a + matrix.c);
                let scale_y = f32::abs(matrix.b + matrix.d);
                let scale = ((scale_x * scale_x + scale_y * scale_y) / 2.0).sqrt();
                return (scale.is_finite() && scale > 0.0).then_some(scale);
            }
            node = object.parent();
        }
        None
    }
}

impl<'gc> TDisplayObject<'gc> for Graphic<'gc> {
    fn base(self) -> Gc<'gc, DisplayObjectBase<'gc>> {
        HasPrefixField::as_prefix_gc(self.0)
    }

    fn id(self) -> CharacterId {
        self.0.shared.get().id
    }

    fn self_bounds(self, mode: BoundsMode) -> Rectangle<Twips> {
        let include_strokes = mode.includes_strokes();

        if let Some(drawing) = self.0.drawing.get() {
            drawing.borrow().self_bounds(include_strokes)
        } else if include_strokes {
            self.0.shared.get().data.shape_bounds()
        } else {
            self.0.shared.get().data.edge_bounds()
        }
    }

    fn construct_frame(self, context: &mut UpdateContext<'gc>) {
        if self.movie().is_action_script_3() && self.object2().is_none() {
            let class_object = self
                .0
                .shared
                .get()
                .class
                .get()
                .unwrap_or_else(|| context.avm2.classes().shape);

            let mut activation = Avm2Activation::from_nothing(context);

            match Avm2StageObject::for_display_object_childless(
                &mut activation,
                self.into(),
                class_object,
            ) {
                Ok(object) => self.set_object2(activation.context, object),
                Err(err) => {
                    Avm2::uncaught_error(
                        &mut activation,
                        Some(self.into()),
                        err,
                        "Error running AVM2 construction for shape",
                    );
                }
            }

            self.on_construction_complete(context);
        }
    }

    fn replace_with(self, context: &mut UpdateContext<'gc>, id: CharacterId) {
        // Static assets like Graphics can replace themselves via a PlaceObject tag with PlaceObjectAction::Replace.
        // This does not create a new instance, but instead swaps out the underlying static data to point to the new art.
        let mc = context.gc();
        if let Some(new_graphic) = context
            .library
            .library_for_movie_mut(self.movie())
            .get_graphic(id, mc)
        {
            self.set_shared(context.gc(), new_graphic);
            self.prefetch(context);
        } else {
            tracing::warn!("PlaceObject: expected Graphic at character ID {}", id);
        }
        self.invalidate_cached_bitmap();
    }

    fn render_self(self, context: &mut RenderContext<'_, 'gc>) {
        if self.culled(context) {
            // Off-screen; culled
            return;
        }

        if let Some(drawing) = self.0.drawing.get() {
            drawing.borrow().render(context);
        } else if !{
            let data = &self.0.shared.get().data;
            data.is_empty(context.library, data)
        } {
            let transform = context.transform_stack.transform();

            // Calculate the current scale from the transform, to determine if
            // we can reuse a cached tessellation or need to retessellate.
            let matrix = &transform.matrix;
            let scale_x = f32::abs(matrix.a + matrix.c);
            let scale_y = f32::abs(matrix.b + matrix.d);
            let current_scale = ((scale_x * scale_x + scale_y * scale_y) / 2.0).sqrt();

            if let Some(handle) = self.get_or_retessellate_handle(context, current_scale) {
                context.commands.render_shape(handle, transform)
            }
        }
    }

    fn hit_test_shape(
        self,
        context: &mut UpdateContext<'gc>,
        point: Point<Twips>,
        options: HitTestOptions,
    ) -> bool {
        // Transform point to local coordinates and test.
        if (!options.contains(HitTestOptions::SKIP_INVISIBLE) || self.visible())
            && self.world_bounds(BoundsMode::Engine).contains(point)
        {
            let Some(local_matrix) = self.global_to_local_matrix() else {
                return false;
            };
            let point = local_matrix * point;
            if let Some(drawing) = self.0.drawing.get() {
                if drawing.borrow().hit_test(point, &local_matrix) {
                    return true;
                }
            } else {
                let data = &self.0.shared.get().data;
                let (shape, fresh) = data.shape(context.library.frame());
                if fresh {
                    context.library.note_parsed(data);
                }
                return ruffle_render::shape_utils::shape_hit_test(&shape, point, &local_matrix);
            }
        }

        false
    }

    fn post_instantiation(
        self,
        context: &mut UpdateContext<'gc>,
        _init_object: Option<Avm1Object<'gc>>,
        _instantiated_by: Instantiator,
        _run_frame: bool,
    ) {
        self.prefetch(context);
        if self.movie().is_action_script_3() {
            self.set_default_instance_name(context);
        }
    }

    fn movie(self) -> SwfMovie<'gc> {
        self.0.shared.get().movie
    }

    fn object1(self) -> Option<Avm1Object<'gc>> {
        None
    }

    fn object2(self) -> Option<Avm2StageObject<'gc>> {
        self.0.avm2_object.get()
    }

    fn set_object2(self, context: &mut UpdateContext<'gc>, to: Avm2StageObject<'gc>) {
        let mc = context.gc();
        unlock!(Gc::write(mc, self.0), GraphicData, avm2_object).set(Some(to));
    }

    fn as_drawing(&self) -> Option<RefMut<'_, Drawing>> {
        Some(self.drawing_mut())
    }
}

/// A shape character, shared by all its instances: what a movie's library keeps for each
/// DefineShape (instances are made from it when placed). Movies define many shapes and show
/// few, so the parsed shape and the tessellations are boxed and made only when drawn.
#[derive(Collect)]
#[collect(no_drop)]
pub struct GraphicShared<'gc> {
    movie: SwfMovie<'gc>,
    id: CharacterId,

    /// The AVM2 class the SWF's SymbolClass gives this character.
    class: Lock<Option<Avm2ClassObject<'gc>>>,

    /// The parsed shape and its meshes, shared with the same shape in other copies of the movie
    /// (see `Library::shape_data`).
    #[collect(require_static)]
    data: Rc<ShapeData>,
}

/// A shape's parsed form and meshes. A movie loaded many times (a client loads its avatar and
/// item movies once per player shown) defines the same shapes in each copy; those copies share
/// one of these, so each shape is parsed and tessellated once.
///
/// Kept small: a client holds one per distinct DefineShape of every movie it loaded (tens of
/// thousands in a crowded room), and only a few are ever shown. Whatever drawing and hit
/// testing need is boxed in `state`, made on first use.
pub struct ShapeData {
    shape_bounds: Rectangle<Twips>,

    /// The bytes of the movie the tag is in (`start..end`); `None` for a shape kept parsed in
    /// `state` for good.
    source: Option<Rc<SwfSlice>>,
    start: u32,
    end: u32,

    state: Cell<Option<Box<ShapeState>>>,

    /// The edge bounds as insets from `shape_bounds` (x_min, y_min, x_max, y_max), when
    /// `insets_exact`; else they are read from the tag (or the kept parse) when asked for.
    edge_insets: [u8; 4],
    insets_exact: bool,

    /// The DefineShape version (1-4).
    version: u8,
}

// One per distinct DefineShape of every movie loaded: keep it at 48 B (64 with the Rc header).
#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<ShapeData>() == 48);

/// The parts of a `ShapeData` that only shapes being drawn or hit tested need.
#[derive(Default)]
struct ShapeState {
    /// Parsed from the tag when drawn at a new scale or hit tested, and dropped again once
    /// unused for a while (see `release_idle_parse`): most shapes in a library are never shown,
    /// and a shown one only needs its outline until it is tessellated.
    shape: Option<Rc<swf::Shape>>,

    cache: Option<TessellationCache>,

    /// Whether the shape has no edges, known once it has been parsed.
    empty: Option<bool>,

    /// The frame (`Library::frame`) the parsed shape was last used on.
    last_parsed: u32,

    /// The frame (`Library::frame`) this shape was last drawn on.
    last_drawn: u32,

    /// Being tessellated on a worker thread (see `background_tessellation`).
    pending: bool,

    /// Tessellated on the main thread only (it fills with bitmaps, say).
    main_thread_only: bool,
}

impl fmt::Debug for GraphicShared<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GraphicShared")
            .field("id", &self.id)
            .finish()
    }
}

impl<'gc> GraphicShared<'gc> {
    /// The character for a DefineShape tag. Given the tag's body and version, the parsed shape
    /// is dropped and read again from the tag when first needed.
    pub fn from_swf_tag(
        mc: &Mutation<'gc>,
        id: CharacterId,
        data: Rc<ShapeData>,
        movie: SwfMovie<'gc>,
    ) -> Gc<'gc, Self> {
        let shared = GraphicShared {
            id,
            data,
            movie,
            class: Lock::new(None),
        };
        Gc::new(mc, shared)
    }

    pub fn set_avm2_class(this: Gc<'gc, Self>, mc: &Mutation<'gc>, class: Avm2ClassObject<'gc>) {
        unlock!(Gc::write(mc, this), GraphicShared, class).set(Some(class));
    }
}

impl ShapeData {
    /// A shape kept parsed for good (it has no tag to be read again from).
    pub fn new(shape: swf::Shape) -> Self {
        let mut data = Self::with_bounds(None, 0, 0, 0, &shape);
        let state = ShapeState {
            empty: Some(shape.shape.is_empty()),
            shape: Some(Rc::new(shape)),
            ..Default::default()
        };
        data.state = Cell::new(Some(Box::new(state)));
        data
    }

    /// A shape read from `source[start..end]` (a DefineShape tag of `version`) when first
    /// needed; `header` is the tag's header (bounds).
    pub fn tagged(
        source: Rc<SwfSlice>,
        start: u32,
        end: u32,
        version: u8,
        header: &swf::Shape,
    ) -> Self {
        Self::with_bounds(Some(source), start, end, version, header)
    }

    fn with_bounds(
        source: Option<Rc<SwfSlice>>,
        start: u32,
        end: u32,
        version: u8,
        header: &swf::Shape,
    ) -> Self {
        let (shape_bounds, edge_bounds) = (header.shape_bounds, header.edge_bounds);
        let inset = |a: Twips, b: Twips| {
            a.get()
                .checked_sub(b.get())
                .and_then(|d| u8::try_from(d).ok())
        };
        let insets = [
            inset(edge_bounds.x_min, shape_bounds.x_min),
            inset(edge_bounds.y_min, shape_bounds.y_min),
            inset(shape_bounds.x_max, edge_bounds.x_max),
            inset(shape_bounds.y_max, edge_bounds.y_max),
        ];
        let mut edge_insets = [0; 4];
        let mut insets_exact = insets.iter().all(Option::is_some);
        if insets_exact {
            edge_insets = insets.map(|i| i.unwrap_or(0));
            insets_exact = apply_insets(shape_bounds, edge_insets) == edge_bounds;
        }
        Self {
            shape_bounds,
            source,
            start,
            end,
            state: Cell::new(None),
            edge_insets,
            insets_exact,
            version,
        }
    }

    /// Runs `f` on the state, making it first if there is none. `f` must not reach this shape
    /// again (the state is out of it meanwhile).
    fn with_state<R>(&self, f: impl FnOnce(&mut ShapeState) -> R) -> R {
        let mut state = self.state.take().unwrap_or_default();
        let r = f(&mut state);
        self.state.set(Some(state));
        r
    }

    /// Runs `f` on the state if there is one (see `with_state`).
    fn peek<R>(&self, f: impl FnOnce(&mut ShapeState) -> R) -> Option<R> {
        let mut state = self.state.take()?;
        let r = f(&mut state);
        self.state.set(Some(state));
        Some(r)
    }

    pub fn shape_bounds(&self) -> Rectangle<Twips> {
        self.shape_bounds
    }

    pub fn edge_bounds(&self) -> Rectangle<Twips> {
        if self.insets_exact {
            return apply_insets(self.shape_bounds, self.edge_insets);
        }
        if let Some(tag) = self.tag_bytes() {
            let version = self.source.as_ref().map_or(0, |s| s.swf_version());
            if let Ok(header) =
                swf::read::Reader::new(tag, version).read_define_shape_header(self.version)
            {
                return header.edge_bounds;
            }
        } else if let Some(Some(bounds)) =
            self.peek(|s| s.shape.as_ref().map(|shape| shape.edge_bounds))
        {
            return bounds;
        }
        self.shape_bounds
    }

    pub fn set_pending(&self, pending: bool) {
        self.with_state(|s| s.pending = pending);
    }

    pub fn is_pending(&self) -> bool {
        self.peek(|s| s.pending).unwrap_or(false)
    }

    pub fn is_main_thread_only(&self) -> bool {
        self.peek(|s| s.main_thread_only).unwrap_or(false)
    }

    pub fn has_tessellation(&self) -> bool {
        self.peek(|s| s.cache.is_some()).unwrap_or(false)
    }

    pub fn set_empty(&self) {
        self.with_state(|s| s.empty = Some(true));
    }

    pub fn set_main_thread_only(&self) {
        self.with_state(|s| s.main_thread_only = true);
    }

    /// Whether the shape is known to have no edges.
    fn known_empty(&self) -> bool {
        self.peek(|s| s.empty == Some(true)).unwrap_or(false)
    }

    /// Whether a mesh can be asked of a worker for this shape: none made or asked for yet.
    fn wants_prefetch(&self) -> bool {
        self.peek(|s| {
            !(s.pending || s.main_thread_only || s.empty == Some(true) || s.cache.is_some())
        })
        .unwrap_or(true)
    }

    /// Adds a mesh at `scale`; true if it's the shape's first.
    pub fn insert_tessellation(&self, scale: f32, handle: ShapeHandle) -> bool {
        self.with_state(|s| {
            s.empty = Some(false);
            let first = s.cache.is_none();
            s.cache
                .get_or_insert_with(TessellationCache::new)
                .insert(scale, handle);
            first
        })
    }

    /// The tag this was read from (and its shape version), if it can be read again.
    pub fn tag(&self) -> Option<(SwfSlice, u8)> {
        let source = self.source.as_ref()?;
        Some((
            source.range(self.start as usize..self.end as usize),
            self.version,
        ))
    }

    /// The tag's bytes, if it can be read again.
    fn tag_bytes(&self) -> Option<&[u8]> {
        let source = self.source.as_ref()?;
        Some(&source.entire_data()[self.start as usize..self.end as usize])
    }

    /// Whether this was read from a tag of `version` at `end` with these bytes (its start
    /// being known to the caller).
    pub fn same_tag(&self, end: u32, version: u8, bytes: &[u8]) -> bool {
        self.end == end && self.version == version && self.tag_bytes() == Some(bytes)
    }

    /// Whether this shape hasn't been drawn for `idle` frames, `now` being the current one.
    pub fn idle(&self, now: u32, idle: u32) -> bool {
        let last_drawn = self.peek(|s| s.last_drawn).unwrap_or(0);
        now.wrapping_sub(last_drawn) > idle
    }

    /// Drops this shape's tessellations (its meshes) if it hasn't been drawn for `idle` frames:
    /// a library outlives the clips that drew it, often for good (a client's closure holding
    /// its room), and the next draw tessellates again.
    /// Returns whether it did.
    pub fn release_idle_tessellation(&self, now: u32, idle: u32) -> bool {
        let idle = self.idle(now, idle);
        if idle {
            self.peek(|s| s.cache = None);
        }
        idle
    }

    /// The parsed shape, used on frame `now`; true with it if it was parsed just now (and can be
    /// dropped again: see `Library::note_parsed`).
    fn shape(&self, now: u32) -> (Rc<swf::Shape>, bool) {
        if let Some(shape) = self.with_state(|s| {
            s.last_parsed = now;
            s.shape.clone()
        }) {
            return (shape, false);
        }
        let tag = self.tag_bytes().expect("unparsed shapes keep their tag");
        let swf_version = self.source.as_ref().map_or(0, |s| s.swf_version());
        // Only its header was read when the shape was defined.
        let shape = Rc::new(
            swf::read::Reader::new(tag, swf_version)
                .read_define_shape(self.version)
                .unwrap_or_else(|_| empty_shape()),
        );
        self.with_state(|s| {
            s.empty = Some(shape.shape.is_empty());
            s.shape = Some(shape.clone());
        });
        (shape, true)
    }

    /// Whether the shape has no edges (parsing it to find out the first time).
    fn is_empty(&self, library: &mut crate::library::Library<'_>, this: &Rc<Self>) -> bool {
        if let Some(Some(empty)) = self.peek(|s| s.empty) {
            return empty;
        }
        let (shape, fresh) = self.shape(library.frame());
        if fresh {
            library.note_parsed(this);
        }
        shape.shape.is_empty()
    }

    /// Drops the parsed shape if it can be read again and hasn't been used for `idle` frames.
    /// Returns whether it is gone.
    pub fn release_idle_parse(&self, now: u32, idle: u32) -> bool {
        if self.source.is_none() {
            return true;
        }
        self.peek(|s| {
            let idle = now.wrapping_sub(s.last_parsed) > idle;
            if idle {
                s.shape = None;
            }
            idle
        })
        .unwrap_or(true)
    }
}

/// `bounds` shrunk by `insets` (x_min, y_min, x_max, y_max).
fn apply_insets(bounds: Rectangle<Twips>, insets: [u8; 4]) -> Rectangle<Twips> {
    let add = |t: Twips, d: u8| Twips::new(t.get().wrapping_add(d as i32));
    let sub = |t: Twips, d: u8| Twips::new(t.get().wrapping_sub(d as i32));
    Rectangle {
        x_min: add(bounds.x_min, insets[0]),
        y_min: add(bounds.y_min, insets[1]),
        x_max: sub(bounds.x_max, insets[2]),
        y_max: sub(bounds.y_max, insets[3]),
    }
}

fn empty_shape() -> swf::Shape {
    swf::Shape {
        version: 32,
        id: 0,
        shape_bounds: Default::default(),
        edge_bounds: Default::default(),
        flags: swf::ShapeFlag::empty(),
        styles: swf::ShapeStyles {
            fill_styles: Vec::new(),
            line_styles: Vec::new(),
        },
        shape: Vec::new(),
    }
}
