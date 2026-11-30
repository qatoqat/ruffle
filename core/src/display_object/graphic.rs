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
    class: Lock<Option<Avm2ClassObject<'gc>>>,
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
                class: Lock::new(shared.class.get()),
                avm2_object: Lock::new(None),
                drawing: OnceCell::new(),
            },
        ))
    }

    /// Construct an empty `Graphic`.
    pub fn empty(context: &mut UpdateContext<'gc>) -> Self {
        let shared = GraphicShared {
            id: 0,
            shape_bounds: Default::default(),
            edge_bounds: Default::default(),
            data: Rc::new(ShapeData::new(None, Some(empty_shape()))),
            movie: *context.root_swf,
            class: Lock::new(None),
        };
        Self::from_shared(context.gc(), Gc::new(context.gc(), shared))
    }

    pub fn drawing_mut(&self) -> RefMut<'_, Drawing> {
        self.base().invalidate_bounds();
        self.0.drawing.get_or_init(Default::default).borrow_mut()
    }

    pub fn set_avm2_class(self, mc: &Mutation<'gc>, class: Avm2ClassObject<'gc>) {
        unlock!(Gc::write(mc, self.0), GraphicData, class).set(Some(class));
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
        data.last_drawn.set(context.library.frame());

        let near = |data: &ShapeData| {
            data.scaled_handle
                .borrow_mut()
                .as_mut()
                .and_then(|cache| cache.find_near_and_touch(current_scale))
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
            if data.empty.get() == Some(true) {
                return None;
            }
        }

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

        let first = data.scaled_handle.borrow().is_none();
        if first {
            context.library.note_tessellated(data);
        }
        {
            let mut cache = data.scaled_handle.borrow_mut();
            let cache = cache.get_or_insert_with(|| Box::new(TessellationCache::new()));
            tracing::debug!(
                "Graphic id={} retessellated: new_scale={:.2}, cache_size={} movie={} shared={}",
                shared.id,
                current_scale,
                cache.len(),
                shared.movie.url(),
                Rc::strong_count(data)
            );
            cache.insert(current_scale, new_handle.clone());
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
    fn prefetch(self) {
        if !crate::inexact::on(crate::inexact::BACKGROUND_TESSELLATION) {
            return;
        }
        let shared = self.0.shared.get();
        let data = &shared.data;
        if data.pending.get()
            || data.main_thread_only.get()
            || data.empty.get() == Some(true)
            || data.scaled_handle.borrow().is_some()
        {
            return;
        }
        let scale = LAST_SCALE.with(|l| l.get());
        if crate::background_tessellation::request(data, shared.id, scale) {
            data.pending.set(true);
        }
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
            self.0.shared.get().shape_bounds
        } else {
            self.0.shared.get().edge_bounds
        }
    }

    fn construct_frame(self, context: &mut UpdateContext<'gc>) {
        if self.movie().is_action_script_3() && self.object2().is_none() {
            let class_object = self
                .0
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
        if let Some(new_graphic) = context
            .library
            .library_for_movie_mut(self.movie())
            .get_graphic(id)
        {
            self.set_shared(context.gc(), new_graphic);
            self.prefetch();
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
        self.prefetch();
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

    #[collect(require_static)]
    shape_bounds: Rectangle<Twips>,

    #[collect(require_static)]
    edge_bounds: Rectangle<Twips>,

    /// The parsed shape and its meshes, shared with the same shape in other copies of the movie
    /// (see `Library::shape_data`).
    #[collect(require_static)]
    data: Rc<ShapeData>,
}

/// A shape's parsed form and meshes. A movie loaded many times (a client loads its avatar and
/// item movies once per player shown) defines the same shapes in each copy; those copies share
/// one of these, so each shape is parsed and tessellated once.
pub struct ShapeData {
    /// Parsed from `tag` when drawn at a new scale or hit tested, and dropped again once unused
    /// for a while (see `release_idle_parse`): most shapes in a library are never shown, and a
    /// shown one only needs its outline until it is tessellated.
    shape: RefCell<Option<Rc<swf::Shape>>>,

    /// Whether the shape has no edges, known once it has been parsed.
    empty: Cell<Option<bool>>,

    /// The frame (`Library::frame`) the parsed shape was last used on.
    last_parsed: Cell<u32>,

    tag: Option<(SwfSlice, u8)>,

    scaled_handle: RefCell<Option<Box<TessellationCache>>>,

    /// The frame (`Library::frame`) this shape was last drawn on.
    last_drawn: Cell<u32>,

    /// Being tessellated on a worker thread (see `background_tessellation`).
    pending: Cell<bool>,

    /// Tessellated on the main thread only (it fills with bitmaps, say).
    main_thread_only: Cell<bool>,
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
        swf_shape: swf::Shape,
        data: Rc<ShapeData>,
        movie: SwfMovie<'gc>,
    ) -> Gc<'gc, Self> {
        let shared = GraphicShared {
            id: swf_shape.id,
            shape_bounds: swf_shape.shape_bounds,
            edge_bounds: swf_shape.edge_bounds,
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
    /// With `tag`, `parsed` may be left out (it is parsed from the tag when first needed).
    pub fn new(tag: Option<(SwfSlice, u8)>, parsed: Option<swf::Shape>) -> Self {
        Self {
            empty: Cell::new(parsed.as_ref().map(|s| s.shape.is_empty())),
            shape: RefCell::new(parsed.map(Rc::new)),
            last_parsed: Cell::new(0),
            tag,
            scaled_handle: RefCell::new(None),
            last_drawn: Cell::new(0),
            pending: Cell::new(false),
            main_thread_only: Cell::new(false),
        }
    }

    pub fn set_pending(&self, pending: bool) {
        self.pending.set(pending);
    }

    pub fn set_empty(&self) {
        self.empty.set(Some(true));
    }

    pub fn set_main_thread_only(&self) {
        self.main_thread_only.set(true);
    }

    /// Adds a mesh at `scale`; true if it's the shape's first.
    pub fn insert_tessellation(&self, scale: f32, handle: ShapeHandle) -> bool {
        self.empty.set(Some(false));
        let mut cache = self.scaled_handle.borrow_mut();
        let first = cache.is_none();
        cache
            .get_or_insert_with(|| Box::new(TessellationCache::new()))
            .insert(scale, handle);
        first
    }

    /// The tag this was read from, if it can be read again.
    pub fn tag(&self) -> Option<&(SwfSlice, u8)> {
        self.tag.as_ref()
    }

    /// Drops this shape's tessellations (its meshes) if it hasn't been drawn for `idle` frames:
    /// a library outlives the clips that drew it, often for good (a client's closure holding
    /// its room), and the next draw tessellates again.
    /// Returns whether it did.
    /// Whether this shape hasn't been drawn for `idle` frames, `now` being the current one.
    pub fn idle(&self, now: u32, idle: u32) -> bool {
        now.wrapping_sub(self.last_drawn.get()) > idle
    }

    pub fn release_idle_tessellation(&self, now: u32, idle: u32) -> bool {
        let idle = self.idle(now, idle);
        if idle {
            self.scaled_handle.take();
        }
        idle
    }

    /// The parsed shape, used on frame `now`; true with it if it was parsed just now (and can be
    /// dropped again: see `Library::note_parsed`).
    fn shape(&self, now: u32) -> (Rc<swf::Shape>, bool) {
        self.last_parsed.set(now);
        if let Some(shape) = self.shape.borrow().as_ref() {
            return (shape.clone(), false);
        }
        let (tag, version) = self.tag.as_ref().expect("unparsed shapes keep their tag");
        // Only its header was read when the shape was defined.
        let shape = Rc::new(
            tag.read_from(0)
                .read_define_shape(*version)
                .unwrap_or_else(|_| empty_shape()),
        );
        self.empty.set(Some(shape.shape.is_empty()));
        *self.shape.borrow_mut() = Some(shape.clone());
        (shape, true)
    }

    /// Whether the shape has no edges (parsing it to find out the first time).
    fn is_empty(&self, library: &mut crate::library::Library<'_>, this: &Rc<Self>) -> bool {
        if let Some(empty) = self.empty.get() {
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
        if self.tag.is_none() {
            return true;
        }
        let idle = now.wrapping_sub(self.last_parsed.get()) > idle;
        if idle {
            self.shape.take();
        }
        idle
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
