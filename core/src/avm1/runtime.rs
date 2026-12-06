use crate::avm1;
use crate::avm1::function::ExecutionReason;
use crate::avm1::globals::create_globals;
use crate::avm1::globals::object::broadcast_internal;
use crate::avm1::object::{ObjectWeak, stage_object};
use crate::avm1::property_map::PropertyMap;
use crate::avm1::scope::Scope;
use crate::avm1::{Activation, ActivationIdentifier, Error, Object, Value, scope};
use crate::context::UpdateContext;
use crate::display_object::{
    DisplayObject, MovieClip, TDisplayObject, TDisplayObjectContainer, TInteractiveObject,
};
use crate::frame_lifecycle::FramePhase;
use crate::string::{AvmAtom, AvmString, StringContext};
use crate::tag_utils::SwfSlice;
use gc_arena::{Collect, Gc, GcWeak, Mutation};
use std::borrow::Cow;
use std::collections::HashMap;
use swf::avm1::read::Reader;
use tracing::instrument;

/// The global environment.
///
/// Because SWFs v6 and v7+ use different case-sensitivity rules, Flash
/// keeps two environments, one case-sensitive, the other not (for an
/// example, see the `global_swf6_7_8` test).
#[derive(Collect)]
#[collect(no_drop)]
struct GlobalEnv<'gc> {
    /// The global scope (pre-allocated so that it can be reused by fresh `Activation`s).
    global_scope: Gc<'gc, Scope<'gc>>,

    /// System built-ins that we use internally to construct new objects.
    prototypes: avm1::globals::SystemPrototypes<'gc>,

    /// The mappings between symbol names and constructors registered
    /// with `Object.registerClass()`. This is either case-sensitive or case-insensitive.
    constructor_registry: PropertyMap<'gc, Object<'gc>>,
}

impl<'gc> GlobalEnv<'gc> {
    fn create(context: &mut StringContext<'gc>) -> Self {
        let (prototypes, globals) = create_globals(context);
        Self {
            global_scope: Gc::new(context.gc(), Scope::from_global_object(globals)),
            prototypes,
            constructor_registry: PropertyMap::new(),
        }
    }
}

/// The deepest function recursion a movie may ask for with ScriptLimits.
///
/// Measured in a release build, one level of AVM1 recursion takes 1.5-1.9 KB of native
/// stack (plain call 1.5, method 1.6, constructor 1.7, getter 1.8, implicit toString 1.8),
/// so 1024 levels need about 2 MB: they fit an 8 MB main thread with room for up to 256
/// nested natives, and a 2 MB test thread just barely. A movie asking for 65535 levels
/// overflowed the stack instead of ending with the recursion error.
const MAX_SAFE_RECURSION_DEPTH: u16 = 1024;

/// A `DefineFunction` body checked for `inexact::SKIP_ARGUMENTS`: a copy of the body, and the
/// constant pool indices it pushes, or `None` if it may use `arguments`.
pub(crate) type ArgumentsScan = (Box<[u8]>, Option<Vec<u16>>);

#[derive(Collect)]
#[collect(no_drop)]
pub struct Avm1<'gc> {
    /// The Flash Player version we're emulating.
    player_version: u8,

    /// Whether a clip was queued for delayed removal (it has an unload handler) since the last
    /// sweep for them, which otherwise walks the whole display list every frame.
    #[collect(require_static)]
    has_pending_removals: bool,

    /// The constant pool to use for new activations from code sources that
    /// don't close over the constant pool they were defined with.
    constant_pool: Avm1ConstantPool<'gc>,

    /// The global environment, dependent on the ambient SWF version.
    env_case_sensitive: GlobalEnv<'gc>,
    env_case_insensitive: GlobalEnv<'gc>,

    /// DisplayObject property map.
    display_properties: stage_object::DisplayPropertyMap<'gc>,

    /// The operand stack (shared across functions).
    stack: Vec<Value<'gc>>,

    /// The register slots (also shared across functions).
    /// `ActionDefineFunction2` defined functions do not use these slots.
    registers: [Value<'gc>; 4],

    /// If a serious error has occurred, or a user has requested it, the AVM may be halted.
    /// This will completely prevent any further actions from being executed.
    halted: bool,

    /// The maximum amount of functions that can be called before a `Error::FunctionRecursionLimit`
    /// is raised. This defaults to 256 but can be changed per movie.
    max_recursion_depth: u16,

    /// How many native functions are running, one inside another (see `function::run_native`).
    pub(crate) native_depth: u16,

    /// Whether a Mouse listener has been registered.
    /// Used to prevent scrolling on web.
    has_mouse_listener: bool,

    /// The list of all movie clips in execution order.
    clip_exec_list: Option<MovieClip<'gc>>,

    /// If getBounds / getRect is called on a MovieClip with invalid bounds and the
    /// target space is identical to the origin space, but the target is not the
    /// MovieClip itself, the call can return either the default invalid rectangle
    /// (all corners have 0x7ffffff twips) or a special invalid bounds rectangle (all
    /// corners have 0x8000000 twips).
    ///
    /// This boolean is used in this situation. If it's true, the special invalid
    /// bounds rectangle is returned instead of the default invalid rectangle.
    ///
    /// This boolean is set to true if getBounds or getRect is called on a MovieClip
    /// with activation SWF version >= 8 or root movie SWF version >= 8. It is an
    /// internal state changing irreversibly. This means that the getBounds result
    /// of a MovieClip can change by calling getBounds on a different MovieClip.
    ///
    /// More examples of this are in the movieclip_invalid_get_bounds_X tests.
    use_new_invalid_bounds_value: bool,

    /// The prototype objects that the lazily defined properties of a native
    /// class have already been defined on, see
    /// `avm1::property_decl::define_lazy_proto_properties`.
    lazy_initialized_prototypes: Vec<ObjectWeak<'gc>>,

    /// `DefineFunction` bodies (by address and length) checked for `inexact::SKIP_ARGUMENTS`: a
    /// copy of the body, and the constant pool indices it pushes, or `None` if it may use
    /// `arguments`.
    #[collect(require_static)]
    pub(crate) arguments_scans: HashMap<(usize, usize), ArgumentsScan>,

    /// `ConstantPool` actions already turned into interned strings, by the address of their
    /// first string and their string count: frame scripts and clip events run theirs every
    /// time. A hit is checked against the cached strings and encoding, so a different pool at a
    /// reused address is rebuilt.
    pub(crate) constant_pools: HashMap<(u64, usize), CachedConstantPool<'gc>>,

    /// Counts `ConstantPool` actions run, to age `constant_pools` entries.
    pub(crate) constant_pool_tick: u32,
}

/// The strings of a `ConstantPool` action, interned. Pools are immutable, so pools with the same
/// strings (the same class or script compiled into several movies) share one.
pub type Avm1ConstantPool<'gc> = Gc<'gc, Box<[AvmAtom<'gc>]>>;

#[derive(Collect)]
#[collect(no_drop)]
pub(crate) struct CachedConstantPool<'gc> {
    #[collect(require_static)]
    pub encoding: &'static swf::Encoding,
    /// Every pool still alive (held by a function or a running script) is found here, so a pool
    /// with the same strings is shared rather than built again.
    pub pool: GcWeak<'gc, Box<[AvmAtom<'gc>]>>,
    /// Kept alive by the cache only while recently used, so scripts that run again and again
    /// (frame scripts, clip events) don't rebuild theirs after every collection.
    pub recent: Option<Avm1ConstantPool<'gc>>,
    /// `constant_pool_tick` when last used.
    pub used: u32,
}

impl<'gc> Avm1<'gc> {
    pub fn new(context: &mut StringContext<'gc>, player_version: u8) -> Self {
        let gc_context = context.gc();

        Self {
            player_version,
            has_pending_removals: false,
            arguments_scans: HashMap::new(),
            constant_pools: HashMap::new(),
            constant_pool_tick: 0,
            constant_pool: Gc::new(gc_context, Box::new([])),
            env_case_insensitive: GlobalEnv::create(context),
            env_case_sensitive: GlobalEnv::create(context),
            display_properties: stage_object::DisplayPropertyMap::new(context),
            stack: vec![],
            registers: [Value::Undefined; 4],
            halted: false,
            max_recursion_depth: 255,
            native_depth: 0,
            has_mouse_listener: false,
            clip_exec_list: None,

            use_new_invalid_bounds_value: false,
            lazy_initialized_prototypes: Vec::new(),
        }
    }

    /// A clip was queued for delayed removal (see `remove_pending`).
    pub fn note_pending_removal(&mut self) {
        self.has_pending_removals = true;
    }

    pub fn load_player_globals(context: &mut UpdateContext<'gc>) {
        avm1::globals::load_playerglobal(context);
    }

    /// Add a stack frame that executes code in timeline scope
    ///
    /// This creates a new frame stack.
    pub fn run_stack_frame_for_action(
        active_clip: DisplayObject<'gc>,
        name: &str,
        code: SwfSlice,
        context: &mut UpdateContext<'gc>,
    ) {
        if context.avm1.halted {
            // We've been told to ignore all future execution.
            return;
        }

        let clip_obj = active_clip.object1_or_bare(context.gc());
        let child_scope = Gc::new(
            context.gc(),
            Scope::new(
                context.avm1.global_scope(active_clip.swf_version()),
                scope::ScopeClass::Target,
                clip_obj,
            ),
        );
        let constant_pool = context.avm1.constant_pool;
        let mut child_activation = Activation::from_action(
            context,
            ActivationIdentifier::root(name),
            active_clip.swf_version(),
            child_scope,
            constant_pool,
            active_clip,
            clip_obj.into(),
            None,
            &[],
        );
        if let Err(e) = child_activation.run_actions(code) {
            Self::handle_error(&mut child_activation, e);
        }
    }

    /// Add a stack frame that executes code in globals scope
    ///
    /// This creates a new frame stack.
    pub fn run_stack_frame_for_globals(code: SwfSlice, context: &mut UpdateContext<'gc>) {
        if context.avm1.halted {
            // We've been told to ignore all future execution.
            return;
        }

        let constant_pool = context.avm1.constant_pool;
        // Initialize the playerglobal SWF in both case-sensitive and case-insensitive environments.
        for swf_version in [6, 8] {
            let mut child_activation = Activation::from_action(
                context,
                ActivationIdentifier::root("playerglobal"),
                swf_version,
                context.avm1.global_scope(swf_version),
                constant_pool,
                context.stage.as_displayobject(),
                Value::Null,
                None,
                &[],
            );
            if let Err(e) = child_activation.run_actions(code.clone()) {
                Self::handle_error(&mut child_activation, e);
            }
        }
    }

    /// Add a stack frame that executes code in initializer scope.
    ///
    /// This creates a new frame stack.
    pub fn run_with_stack_frame_for_display_object<'a, F, R>(
        active_clip: DisplayObject<'gc>,
        action_context: &mut UpdateContext<'gc>,
        function: F,
    ) -> R
    where
        for<'b> F: FnOnce(&mut Activation<'b, 'gc>) -> R,
    {
        let clip_obj = active_clip
            .object1()
            .expect("No script object for display object");
        let child_scope = Gc::new(
            action_context.gc(),
            Scope::new(
                action_context.avm1.global_scope(active_clip.swf_version()),
                scope::ScopeClass::Target,
                clip_obj,
            ),
        );
        let constant_pool = action_context.avm1.constant_pool;
        let mut activation = Activation::from_action(
            action_context,
            ActivationIdentifier::root("[Display Object]"),
            active_clip.swf_version(),
            child_scope,
            constant_pool,
            active_clip,
            clip_obj.into(),
            None,
            &[],
        );
        function(&mut activation)
    }

    /// Add a stack frame that executes code in initializer scope.
    ///
    /// This creates a new frame stack.
    pub fn run_stack_frame_for_init_action(
        active_clip: DisplayObject<'gc>,
        code: SwfSlice,
        context: &mut UpdateContext<'gc>,
    ) {
        if context.avm1.halted {
            // We've been told to ignore all future execution.
            return;
        }

        let clip_obj = active_clip.object1_or_bare(context.gc());
        let child_scope = Gc::new(
            context.gc(),
            Scope::new(
                context.avm1.global_scope(active_clip.swf_version()),
                scope::ScopeClass::Target,
                clip_obj,
            ),
        );
        context.avm1.push(Value::Undefined);
        let constant_pool = context.avm1.constant_pool;
        let mut child_activation = Activation::from_action(
            context,
            ActivationIdentifier::root("[Init]"),
            active_clip.swf_version(),
            child_scope,
            constant_pool,
            active_clip,
            clip_obj.into(),
            None,
            &[],
        );
        if let Err(e) = child_activation.run_actions(code) {
            Self::handle_error(&mut child_activation, e);
        }
    }

    /// Run code the host calls into (an event handler, a load callback, a timer) in a new
    /// frame stack on `clip`, like the top of an action list.
    ///
    /// Returns `None` without running `f` if the AVM is halted. An error from `f` goes through
    /// `handle_error`, so an uncaught exception is reported and a halting error (such as a
    /// timeout) halts the AVM, as it does in a frame script; `None` is returned then too.
    // `#[inline]` on these three: each instantiation (one per host call site) is compiled with
    // its caller, where the hand-written code was before. Without it they all land in this
    // module's codegen unit, which regrouped ruffle_core's codegen units and left
    // `Activation::run_actions` (the interpreter loop) with worse register allocation: 1-4%
    // more instructions on most AVM1 benchmarks. That loop is sensitive to such regrouping
    // from any module, so check instruction counts when changing code around here.
    #[inline]
    pub fn run_root<R>(
        context: &mut UpdateContext<'gc>,
        clip: DisplayObject<'gc>,
        name: &str,
        f: impl for<'b> FnOnce(&mut Activation<'b, 'gc>) -> Result<R, Error<'gc>>,
    ) -> Option<R> {
        if context.avm1.halted {
            // We've been told to ignore all future execution.
            return None;
        }

        let mut activation =
            Activation::from_nothing(context, ActivationIdentifier::root(name), clip);
        Self::run_in(&mut activation, f)
    }

    /// `run_root` for host code that already holds a root activation (such as the
    /// construction of a placed clip): runs `f` in it with the same halted check and error
    /// handling.
    #[inline]
    pub fn run_in<R>(
        activation: &mut Activation<'_, 'gc>,
        f: impl FnOnce(&mut Activation<'_, 'gc>) -> Result<R, Error<'gc>>,
    ) -> Option<R> {
        if activation.context.avm1.halted {
            return None;
        }

        match f(activation) {
            Ok(value) => Some(value),
            Err(e) => {
                Self::handle_error(activation, e);
                None
            }
        }
    }

    /// `run_root` on the root movie in layer 0, for callbacks with no clip of their own (load
    /// and socket events). Returns `None` without running `f` if there is no root movie.
    #[inline]
    pub fn run_root_stub<R>(
        context: &mut UpdateContext<'gc>,
        name: &str,
        f: impl for<'b> FnOnce(&mut Activation<'b, 'gc>) -> Result<R, Error<'gc>>,
    ) -> Option<R> {
        let root = context.stage.root_clip()?;
        Self::run_root(context, root, name, f)
    }

    /// Read a boolean property the player itself consults on `object` (a clip's `enabled`,
    /// `useHandCursor`, `tabChildren`...), with `clip` as the base clip. `None` if the property
    /// is undefined or reading it failed; otherwise the value coerced to a boolean (these
    /// properties may hold any value).
    ///
    /// A getter or `__resolve` handler is script code and runs as a host call (`run_root`): a
    /// halting error in it halts the AVM. Once the AVM is halted no script runs, but the
    /// property is still read where that needs no script: a value stored on the object or its
    /// prototypes, or a built-in display property. So `clip.enabled = false` keeps disabling
    /// the clip after a script timeout, as it did before the halt.
    pub fn get_boolean_property(
        context: &mut UpdateContext<'gc>,
        clip: DisplayObject<'gc>,
        object: Object<'gc>,
        name: AvmString<'gc>,
    ) -> Option<bool> {
        let read = |activation: &mut Activation<'_, 'gc>, value: Value<'gc>| {
            (value != Value::Undefined).then(|| value.as_bool(activation.swf_version()))
        };
        if context.avm1.halted {
            let mut activation = Activation::from_nothing(
                context,
                ActivationIdentifier::root("[AVM1 Boolean Property]"),
                clip,
            );
            // `get_stored` runs no getter and no `__resolve`.
            let value = object.get_stored(name, &mut activation).ok()?;
            return read(&mut activation, value);
        }
        Self::run_root(context, clip, "[AVM1 Boolean Property]", |activation| {
            let value = object.get(name, activation)?;
            Ok(read(activation, value))
        })
        .flatten()
    }

    /// Add a stack frame that executes code in timeline scope for an object
    /// method, such as an event handler.
    ///
    /// This creates a new frame stack.
    pub fn run_stack_frame_for_method(
        active_clip: DisplayObject<'gc>,
        obj: Object<'gc>,
        name: AvmString<'gc>,
        args: &[Value<'gc>],
        context: &mut UpdateContext<'gc>,
    ) {
        Self::run_root(context, active_clip, &name.to_utf8_lossy(), |activation| {
            obj.call_method(name, args, activation, ExecutionReason::Special)
        });
    }

    /// Broadcast `method` to the listeners of the global `broadcaster_name` object (`Key`,
    /// `Mouse`, `Stage`, `Selection`...), as a host call.
    ///
    /// Nothing is broadcast once the AVM is halted, like every other host call. That is what
    /// Flash Player does when the user answers "abort" to the slow-script dialog (and what our
    /// halt stands for): all ActionScript in the movie stops, listeners included; the timeline
    /// keeps playing but no handler, listener or frame script runs again. A listener is only
    /// script, so there is nothing left to do without it. A `Mouse` broadcast after the halt
    /// clears `has_mouse_listener`, so the web page gets the mouse wheel back.
    pub fn notify_system_listeners(
        active_clip: DisplayObject<'gc>,
        broadcaster_name: AvmString<'gc>,
        method: AvmString<'gc>,
        args: &[Value<'gc>],
        context: &mut UpdateContext<'gc>,
    ) {
        // A script may have replaced the broadcaster with a throwing getter; that error, like
        // one from a listener, goes through `handle_error`.
        let has_listener =
            Self::run_root(context, active_clip, "[System Listeners]", |activation| {
                let broadcaster = activation
                    .global_object()
                    .get(broadcaster_name, activation)?
                    .coerce_to_object_or_bare(activation)?;
                broadcast_internal(broadcaster, args, method, activation)
            });

        if &broadcaster_name == b"Mouse" {
            if context.avm1.halted {
                // No listener will ever run again: let the page have the mouse wheel.
                context.avm1.has_mouse_listener = false;
            } else if let Some(has_listener) = has_listener {
                context.avm1.has_mouse_listener = has_listener;
            }
        }
    }

    /// Returns true if the `Mouse` object has a listener registered.
    /// Used to prevent mouse wheel scrolling on web.
    pub fn has_mouse_listener(&self) -> bool {
        self.has_mouse_listener
    }

    /// Halts the AVM, preventing execution of any further actions.
    ///
    /// If the AVM is currently evaluating an action, it will continue until it realizes that it has
    /// been halted. If an immediate stop is required, an Error must be raised inside of the execution.
    ///
    /// This is most often used when serious errors or infinite loops are encountered.
    pub fn halt(&mut self) {
        if !self.halted {
            self.halted = true;
            tracing::error!("No more actions will be executed in this movie.")
        }
    }

    pub fn stack_len(&self) -> usize {
        self.stack.len()
    }

    pub fn truncate_stack(&mut self, len: usize) {
        self.stack.truncate(len);
    }

    /// Resets the operand stack and the global registers.
    ///
    /// AVM1 bytecode may leave the stack unbalanced, or access global registers
    /// without initializing them, so this method should be called after executing
    /// bytecode to clear any left-overs.
    pub fn clear(&mut self) {
        self.stack.clear();
        self.registers = [Value::Undefined; 4];
    }

    #[inline]
    pub fn push(&mut self, value: Value<'gc>) {
        self.stack.push(value);
    }

    #[inline]
    pub fn pop(&mut self) -> Value<'gc> {
        self.stack.pop().unwrap_or_else(stack_underflow)
    }

    #[inline(always)]
    pub fn is_case_sensitive(swf_version: u8) -> bool {
        swf_version >= 7
    }

    /// Obtain a reference to the global scope.
    pub fn global_scope(&self, swf_version: u8) -> Gc<'gc, Scope<'gc>> {
        if Self::is_case_sensitive(swf_version) {
            self.env_case_sensitive.global_scope
        } else {
            self.env_case_insensitive.global_scope
        }
    }

    /// Obtain system built-in prototypes for this instance.
    pub fn prototypes(&self, swf_version: u8) -> &avm1::globals::SystemPrototypes<'gc> {
        if Self::is_case_sensitive(swf_version) {
            &self.env_case_sensitive.prototypes
        } else {
            &self.env_case_insensitive.prototypes
        }
    }

    /// Obtains the constant pool to use for new activations from code sources that
    /// don't close over the constant pool they were defined with.
    pub fn constant_pool(&self) -> Avm1ConstantPool<'gc> {
        self.constant_pool
    }

    /// Sets the constant pool to use for new activations from code sources that
    /// don't close over the constant pool they were defined with.
    pub fn set_constant_pool(&mut self, constant_pool: Avm1ConstantPool<'gc>) {
        self.constant_pool = constant_pool;
    }

    /// DisplayObject property map.
    pub fn display_properties(&self) -> &stage_object::DisplayPropertyMap<'gc> {
        &self.display_properties
    }

    pub fn max_recursion_depth(&self) -> u16 {
        self.max_recursion_depth
    }

    /// Set the function recursion limit (from a ScriptLimits tag), clamped to
    /// `MAX_SAFE_RECURSION_DEPTH`.
    pub fn set_max_recursion_depth(&mut self, max_recursion_depth: u16) {
        self.max_recursion_depth = max_recursion_depth.min(MAX_SAFE_RECURSION_DEPTH)
    }

    /// The Flash Player version we're emulating.
    pub fn player_version(&self) -> u8 {
        self.player_version
    }

    pub fn get_register(&self, id: usize) -> Option<&Value<'gc>> {
        self.registers.get(id)
    }

    pub fn get_register_mut(&mut self, id: usize) -> Option<&mut Value<'gc>> {
        self.registers.get_mut(id)
    }

    /// Find all display objects with negative depth recursively
    ///
    /// If an object is pending removal due to being removed by a removeObject tag on the previous frame,
    /// while it had an unload event listener attached, avm1 requires that the object is kept around for one extra frame.
    ///
    /// This will be called at the start of each frame, to gather the objects for removal
    fn find_display_objects_pending_removal(
        obj: DisplayObject<'gc>,
        out: &mut Vec<DisplayObject<'gc>>,
    ) {
        if let Some(parent) = obj.as_container() {
            for child in parent.iter_render_list() {
                if child.avm1_pending_removal() {
                    out.push(child);
                }

                Self::find_display_objects_pending_removal(child, out);
            }
        }
    }

    /// Remove all display objects pending removal
    /// See [`find_display_objects_pending_removal`] for details
    fn remove_pending(context: &mut UpdateContext<'gc>) {
        // Nothing was queued for delayed removal since the last sweep: no need to walk every
        // display object to find out.
        if !std::mem::take(&mut context.avm1.has_pending_removals) {
            return;
        }
        // Storage for objects to remove
        // Have to do this in two passes to avoid borrow-mut while already borrowed
        let mut out = Vec::new();

        // Find objects to remove
        for level in context.stage.iter_render_list() {
            Self::find_display_objects_pending_removal(level, &mut out);
        }

        for &child in &out {
            // Get the parent of this object
            if let Some(parent_container) = child.parent().and_then(|p| p.as_container()) {
                // Remove it
                parent_container.remove_child_directly(context, child);

                // Update pending removal state
                parent_container
                    .raw_container_mut(context.gc())
                    .update_pending_removals();
            } else {
                // Still pending: look again next frame.
                context.avm1.has_pending_removals = true;
                // TODO Investigate it. This situation seems impossible, yet it happens.
                tracing::warn!(
                    "AVM1 object pending removal doesn't have a parent, object={:?}, pending removal={:?}",
                    child,
                    out
                );
            }
        }
    }

    // Run a single frame.
    #[instrument(level = "debug", skip_all)]
    pub fn run_frame(context: &mut UpdateContext<'gc>) {
        // Remove pending objects
        Self::remove_pending(context);

        // In AVM1, we only ever execute the idle phase, and all the work that
        // would ordinarily be phased is instead run all at once in whatever order
        // the SWF requests it.
        *context.frame_phase = FramePhase::Idle;

        // AVM1 execution order is determined by the global execution list, based on instantiation order.
        let mut prev: Option<MovieClip<'gc>> = None;
        let mut next = context.avm1.clip_exec_list;
        while let Some(clip) = next {
            next = clip.next_avm1_clip();
            if clip.avm1_removed() {
                // Clean up removed clips from this frame or a previous frame.
                if let Some(prev) = prev {
                    prev.set_next_avm1_clip(context.gc(), next);
                } else {
                    context.avm1.clip_exec_list = next;
                }
                clip.set_next_avm1_clip(context.gc(), None);
            } else {
                clip.run_frame_avm1(context);
                prev = Some(clip);
            }
        }

        // Fire "onLoadInit" events and remove completed movie loaders.
        context
            .load_manager
            .movie_clip_on_load(context.action_queue, &context.strings);

        *context.frame_phase = FramePhase::Idle;

        // Looks like the stack is cleared between frames.
        context.avm1.clear();
    }

    /// Adds a movie clip to the execution list.
    ///
    /// This should be called whenever a movie clip is created, and controls the order of
    /// execution for AVM1 movies.
    pub fn add_to_exec_list(&mut self, gc_context: &Mutation<'gc>, clip: MovieClip<'gc>) {
        // Adding while iterating is safe, as this does not modify any active nodes.
        if clip.next_avm1_clip().is_none() {
            clip.set_next_avm1_clip(gc_context, self.clip_exec_list);
            self.clip_exec_list = Some(clip);
        }
    }

    pub fn get_registered_constructor(
        &self,
        swf_version: u8,
        symbol: AvmString<'gc>,
    ) -> Option<Object<'gc>> {
        let is_case_sensitive = Self::is_case_sensitive(swf_version);
        let registry = if is_case_sensitive {
            &self.env_case_sensitive.constructor_registry
        } else {
            &self.env_case_insensitive.constructor_registry
        };
        registry.get(symbol, is_case_sensitive).copied()
    }

    /// Finds the class name associated with a given constructor function.
    /// This is specifically required for AMF0 TypedObject serialization.
    pub fn get_class_name_by_constructor(
        &self,
        swf_version: u8,
        constructor: Object<'gc>,
    ) -> Option<AvmString<'gc>> {
        let is_case_sensitive = Self::is_case_sensitive(swf_version);
        let registry = if is_case_sensitive {
            &self.env_case_sensitive.constructor_registry
        } else {
            &self.env_case_insensitive.constructor_registry
        };
        // Iterate through the PropertyMap to find the matching constructor reference.
        // If multiple aliases point to the same constructor, this will grab the one
        // based on the PropertyMap's iteration order.
        for (alias, registered_constructor) in registry.iter() {
            // We compare by pointer identity because `Object.registerClass` associates
            // a string with a specific Function object reference in memory. We need to
            // verify it is the exact same object, not just an object with equal values.
            if Object::ptr_eq(*registered_constructor, constructor) {
                return Some(alias);
            }
        }
        None
    }

    pub fn register_constructor(
        &mut self,
        swf_version: u8,
        symbol: AvmString<'gc>,
        constructor: Option<Object<'gc>>,
    ) {
        let is_case_sensitive = Self::is_case_sensitive(swf_version);
        let registry = if is_case_sensitive {
            &mut self.env_case_sensitive.constructor_registry
        } else {
            &mut self.env_case_insensitive.constructor_registry
        };
        if let Some(constructor) = constructor {
            if !is_case_sensitive {
                // In case-insensitive mode, PropertyMap updates the value but preserves
                // the original casing of the key. Flash Player overwrites both.
                // We must remove it first to ensure the new casing is stored.
                // This is necessary for AMF0 serialization of TypedObjects.
                registry.remove(symbol, is_case_sensitive);
            }
            registry.insert(symbol, constructor, is_case_sensitive);
        } else {
            registry.remove(symbol, is_case_sensitive);
        }
    }

    /// Returns use_new_invalid_bounds_value.
    pub fn get_use_new_invalid_bounds_value(&self) -> bool {
        self.use_new_invalid_bounds_value
    }

    /// Sets use_new_invalid_bounds_value to true.
    pub fn activate_use_new_invalid_bounds_value(&mut self) {
        self.use_new_invalid_bounds_value = true;
    }

    /// Marks `proto` as having got the lazily defined properties of a native
    /// class, returning whether it didn't have them yet.
    pub fn mark_lazy_proto_initialized(&mut self, mc: &Mutation<'gc>, proto: Object<'gc>) -> bool {
        let initialized = &mut self.lazy_initialized_prototypes;
        initialized.retain(|p| p.upgrade(mc).is_some());
        if initialized
            .iter()
            .any(|p| p.upgrade(mc).is_some_and(|p| Object::ptr_eq(p, proto)))
        {
            return false;
        }
        initialized.push(proto.as_weak());
        true
    }

    pub fn handle_error(activation: &mut Activation<'_, 'gc>, error: Error<'gc>) {
        match &error {
            Error::ThrownValue(value) => {
                tracing::warn!("Uncaught AVM1 error: {value:?}");

                let string = if let Ok(message) = value.coerce_to_string(activation) {
                    Cow::Owned(message.to_utf8_lossy().to_string())
                } else {
                    // The only Value variant that can throw an error when being stringified
                    // is Object, so just print "[type Object]".
                    Cow::Borrowed("[type Object]")
                };

                activation
                    .context
                    .avm_warning(&format!("Uncaught exception, {string}"));
            }
            Error::InvalidBytecode(swf_error) => {
                tracing::error!("{}: {}", error, swf_error);
            }
            _ => {
                tracing::error!("{}", error);
            }
        }
        if error.halts() {
            activation.context.avm1.halt();
        }
    }
}

/// Utility function used by `Avm1::action_wait_for_frame` and
/// `Avm1::action_wait_for_frame_2`.
pub fn skip_actions(reader: &mut Reader<'_>, num_actions_to_skip: u8) {
    for _ in 0..num_actions_to_skip {
        if let Err(e) = reader.read_action() {
            tracing::warn!("Couldn't skip action: {}", e);
        }
    }
}

// Flash's own compiler leaves stray Pops (class preambles pop after both branches
// of `_global.x || (_global.x = ...)`), and Flash quietly pops undefined: content
// does this thousands of times, so it is not worth a warning.
#[cold]
#[inline(never)]
fn stack_underflow<'gc>() -> Value<'gc> {
    tracing::debug!("Avm1::pop: Stack underflow");
    Value::Undefined
}
