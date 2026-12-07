//! Represents AVM1 scope chain resolution.

use crate::avm1::activation::Activation;
use crate::avm1::callable_value::CallableValue;
use crate::avm1::error::Error;
use crate::avm1::globals::array::ArrayClass;
use crate::avm1::object::stage_object::resolve_path_property;
use crate::avm1::object::super_object::SuperObject;
use crate::avm1::property::Attribute;
use crate::avm1::{ArrayBuilder, Object, Value};
use crate::display_object::TDisplayObject;
use crate::string::{AvmString, HasStringContext as _, StringContext, WStr};
use gc_arena::barrier::unlock;
use gc_arena::lock::Lock;
use gc_arena::{Collect, Gc, Mutation};
use ruffle_macros::istr;
use std::cell::Cell;

/// Indicates what kind of scope a scope is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScopeClass {
    /// Scope represents global scope.
    Global,

    /// Target represents timeline scope. All timeline actions execute with
    /// the current clip object in lieu of a local scope, and the timeline scope
    /// can be changed via `tellTarget`.
    Target,

    /// Scope represents local scope and is inherited when a closure is defined.
    Local,

    /// Scope represents an object added to the scope chain with `with`.
    /// It is not inherited when closures are defined.
    With,
}

/// One scope of a chain, in the GC heap. A running frame holds a [`ScopeRef`], whose innermost
/// scope may be on the stack instead.
///
/// Not `Clone`: a copy of a local scope that has no object yet would get one of its own (see
/// `fork_with_target`).
#[derive(Collect)]
#[collect(no_drop)]
pub struct Scope<'gc> {
    parent: Option<Gc<'gc, Scope<'gc>>>,
    #[collect(require_static)]
    class: ScopeClass,
    /// The scope's object. A function's local scope gets one only when something is stored in
    /// it or it is asked for: most calls keep their locals in registers and never need it, and
    /// an empty object without a prototype resolves nothing, so it is not observable.
    values: Lock<Option<Object<'gc>>>,
}

impl<'gc> Scope<'gc> {
    /// Construct a global scope (one without a parent).
    pub fn from_global_object(globals: Object<'gc>) -> Self {
        Scope {
            parent: None,
            class: ScopeClass::Global,
            values: Lock::new(Some(globals)),
        }
    }

    /// The same scope chain for use with `tellTarget` code, with the timeline scope replaced
    /// by another given object.
    fn fork_with_target(
        this: Gc<'gc, Self>,
        clip: Object<'gc>,
        mc: &Mutation<'gc>,
    ) -> Gc<'gc, Self> {
        let is_target = this.class == ScopeClass::Target;
        let scope = Scope {
            parent: if is_target {
                this.parent
            } else {
                this.parent.map(|p| Self::fork_with_target(p, clip, mc))
            },
            class: this.class,
            // Both chains share their objects, so a local scope's must exist by now.
            values: Lock::new(Some(if is_target {
                clip
            } else {
                Self::locals_cell(this, mc)
            })),
        };
        Gc::new(mc, scope)
    }

    /// Construct a with scope to be used as the scope during a with block.
    ///
    /// A with block adds an object to the top of the scope chain, so unqualified
    /// references will try to resolve on that object first.
    pub fn new_with_scope(parent_scope: Gc<'gc, Self>, with_object: Object<'gc>) -> Self {
        Scope {
            parent: Some(parent_scope),
            class: ScopeClass::With,
            values: Lock::new(Some(with_object)),
        }
    }

    /// Construct an arbitrary scope.
    pub fn new(parent: Gc<'gc, Self>, class: ScopeClass, with_object: Object<'gc>) -> Self {
        Scope {
            parent: Some(parent),
            class,
            values: Lock::new(Some(with_object)),
        }
    }

    /// The scope's object, created now if a local scope has none yet.
    pub fn locals_cell(this: Gc<'gc, Self>, mc: &Mutation<'gc>) -> Object<'gc> {
        if let Some(values) = this.values.get() {
            return values;
        }
        let values = Object::new_without_proto(mc);
        unlock!(Gc::write(mc, this), Scope, values).set(Some(values));
        values
    }
}

/// The innermost scope of a running function or timeline script, on the stack of the Rust
/// function that runs it. Most end without anything having kept their scope, so nothing is
/// allocated for it.
///
/// Whatever does keep it (a closure, a `with` block, a `tellTarget`) needs a `Gc<Scope>`, which
/// [`ScopeRef::to_heap`] makes on first use. From then on that one is the scope, for the frame
/// and for every closure alike.
pub struct InlineScope<'a, 'gc> {
    parent: Gc<'gc, Scope<'gc>>,
    class: ScopeClass,
    specials: Option<&'a Specials<'a, 'gc>>,
    state: Cell<InlineState<'gc>>,
}

#[derive(Clone, Copy)]
enum InlineState<'gc> {
    /// Like `Inline`, but the function's [`Specials`] are not in the object: the scope has them
    /// as if they were its object's first properties.
    Pending(Option<Object<'gc>>),
    /// Only here, with the scope's object if it has one yet (see [`Scope`]).
    Inline(Option<Object<'gc>>),
    /// Moved to the heap.
    Heap(Gc<'gc, Scope<'gc>>),
}

/// The `arguments` and `super` a function gets as named locals.
///
/// Few functions use them, so each is made when it is first read by name. They become
/// properties of the scope's object (in front, as they are there before the parameters) only
/// when something else may see that object, or a local of one of these names is written.
pub struct Specials<'a, 'gc> {
    arguments: Option<Arguments<'a, 'gc>>,
    zuper: Option<SuperObject<'gc>>,
    made_arguments: Cell<Option<Object<'gc>>>,
    made_super: Cell<Option<Object<'gc>>>,
}

/// What a function's `arguments` is made from.
pub struct Arguments<'a, 'gc> {
    /// With the `Array` class of the time of the call.
    pub class: ArrayClass<'gc>,
    pub args: &'a [Value<'gc>],
    pub callee: Object<'gc>,
    pub caller: Option<Object<'gc>>,
}

impl<'gc> Arguments<'_, 'gc> {
    pub fn make(&self, context: &StringContext<'gc>) -> Object<'gc> {
        let mc = context.gc();
        let arguments = ArrayBuilder::of_class(context, self.class).with(self.args.iter().copied());
        let caller = self.caller.map_or(Value::Null, Value::from);
        arguments.define_value(
            mc,
            istr!(context, "callee"),
            self.callee.into(),
            Attribute::DONT_ENUM,
        );
        arguments.define_value(mc, istr!(context, "caller"), caller, Attribute::DONT_ENUM);
        arguments
    }
}

impl<'a, 'gc> Specials<'a, 'gc> {
    pub fn new(arguments: Option<Arguments<'a, 'gc>>, zuper: Option<SuperObject<'gc>>) -> Self {
        Self {
            arguments,
            zuper,
            made_arguments: Cell::new(None),
            made_super: Cell::new(None),
        }
    }

    fn arguments(&self, context: &StringContext<'gc>) -> Option<Object<'gc>> {
        let arguments = self.arguments.as_ref()?;
        Some(get_or_make(&self.made_arguments, || {
            arguments.make(context)
        }))
    }

    fn zuper(&self, context: &StringContext<'gc>) -> Option<Object<'gc>> {
        let zuper = self.zuper?;
        Some(get_or_make(&self.made_super, || zuper.into_object(context)))
    }
}

fn get_or_make<'gc>(
    made: &Cell<Option<Object<'gc>>>,
    make: impl FnOnce() -> Object<'gc>,
) -> Object<'gc> {
    let object = made.get().unwrap_or_else(make);
    made.set(Some(object));
    object
}

impl<'a, 'gc> InlineScope<'a, 'gc> {
    /// The local scope of a function called in `parent`.
    pub fn local(parent: Gc<'gc, Scope<'gc>>, specials: Option<&'a Specials<'a, 'gc>>) -> Self {
        let state = match specials {
            Some(_) => InlineState::Pending(None),
            None => InlineState::Inline(None),
        };
        Self {
            parent,
            class: ScopeClass::Local,
            specials,
            state: Cell::new(state),
        }
    }

    /// The timeline scope of `clip`.
    pub fn target(parent: Gc<'gc, Scope<'gc>>, clip: Object<'gc>) -> Self {
        Self {
            parent,
            class: ScopeClass::Target,
            specials: None,
            state: Cell::new(InlineState::Inline(Some(clip))),
        }
    }

    /// Make the pending specials the first properties of the scope's object.
    #[cold]
    fn store_specials(&self, context: &StringContext<'gc>) {
        let (InlineState::Pending(locals), Some(specials)) = (self.state.get(), self.specials)
        else {
            return;
        };
        let mc = context.gc();
        let locals = locals.unwrap_or_else(|| Object::new_without_proto(mc));
        let arguments = specials.arguments(context);
        let zuper = specials.zuper(context);
        locals.define_first(
            mc,
            [
                arguments.map(|o| (istr!(context, "arguments"), o.into())),
                zuper.map(|o| (istr!(context, "super"), o.into())),
            ],
        );
        self.state.set(InlineState::Inline(Some(locals)));
    }
}

/// The scope chain of a running frame, by its innermost scope.
///
/// Not `Collect`, so it can't be stored in a GC object: that takes [`ScopeRef::to_heap`].
#[derive(Clone, Copy)]
pub enum ScopeRef<'a, 'gc> {
    Inline(&'a InlineScope<'a, 'gc>),
    Heap(Gc<'gc, Scope<'gc>>),
}

impl<'a, 'gc> From<&'a InlineScope<'a, 'gc>> for ScopeRef<'a, 'gc> {
    fn from(scope: &'a InlineScope<'a, 'gc>) -> Self {
        Self::Inline(scope)
    }
}

impl<'gc> From<Gc<'gc, Scope<'gc>>> for ScopeRef<'_, 'gc> {
    fn from(scope: Gc<'gc, Scope<'gc>>) -> Self {
        Self::Heap(scope)
    }
}

impl<'a, 'gc> ScopeRef<'a, 'gc> {
    /// The scope as a GC object, for something that may outlive the frame.
    pub fn to_heap(self, context: &StringContext<'gc>) -> Gc<'gc, Scope<'gc>> {
        self.store_specials(context);
        let inline = match self {
            Self::Heap(scope) => return scope,
            Self::Inline(inline) => inline,
        };
        match inline.state.get() {
            InlineState::Heap(scope) => scope,
            InlineState::Pending(values) | InlineState::Inline(values) => {
                let scope = Gc::new(
                    context.gc(),
                    Scope {
                        parent: Some(inline.parent),
                        class: inline.class,
                        values: Lock::new(values),
                    },
                );
                inline.state.set(InlineState::Heap(scope));
                scope
            }
        }
    }

    /// The same scope chain for use with `tellTarget` code, with the timeline scope replaced
    /// by another given object.
    pub fn fork_with_target(
        self,
        clip: Object<'gc>,
        context: &StringContext<'gc>,
    ) -> Gc<'gc, Scope<'gc>> {
        Scope::fork_with_target(self.to_heap(context), clip, context.gc())
    }

    /// The inline scope, if its function's [`Specials`] are not in its object yet.
    #[inline(always)]
    fn pending(self) -> Option<&'a InlineScope<'a, 'gc>> {
        match self {
            Self::Inline(inline) if matches!(inline.state.get(), InlineState::Pending(_)) => {
                Some(inline)
            }
            _ => None,
        }
    }

    /// Put the function's [`Specials`] in the scope's object, if they are not there yet.
    #[inline]
    fn store_specials(self, context: &StringContext<'gc>) {
        if let Some(inline) = self.pending() {
            inline.store_specials(context);
        }
    }

    /// To call before a local `name` is written, deleted or looked up in the object itself:
    /// stores the specials if it is one of them, or if having it (`__proto__`, `__resolve`)
    /// lets a lookup in the object run a script, which gets the object as `this`.
    #[inline]
    pub(crate) fn touch(self, name: &WStr, context: &StringContext<'gc>) {
        const NAMES: [&[u8]; 4] = [b"arguments", b"super", b"__proto__", b"__resolve"];
        if let Some(inline) = self.pending()
            && matches!(name.len(), 5 | 9)
            && NAMES
                .into_iter()
                .any(|n| name.eq_ignore_case(WStr::from_units(n)))
        {
            inline.store_specials(context);
        }
    }

    /// `touch` for the first name of a target path.
    pub(crate) fn touch_path(self, path: &WStr, context: &StringContext<'gc>) {
        if self.pending().is_some() {
            let path = path.trim_start_matches(b':');
            let end = path.find(b":./".as_ref()).unwrap_or(path.len());
            self.touch(&path[..end], context);
        }
    }

    /// To call before a script gets `object`, which may be the scope's.
    #[inline]
    pub(crate) fn escape(self, object: Object<'gc>, context: &StringContext<'gc>) {
        if let Some(inline) = self.pending()
            && self
                .existing()
                .is_some_and(|o| std::ptr::eq(o.as_ptr(), object.as_ptr()))
        {
            inline.store_specials(context);
        }
    }

    /// The value of `name`, if it is a special that is not in the scope's object.
    #[inline]
    fn pending_special(
        self,
        name: AvmString<'gc>,
        activation: &Activation<'_, 'gc>,
    ) -> Option<Object<'gc>> {
        let specials = self.pending()?.specials?;
        let context = activation.strings_ref();
        let case_sensitive = activation.is_case_sensitive();
        match name.len() {
            5 if name.eq_with_case(b"super", case_sensitive) => specials.zuper(context),
            9 if name.eq_with_case(b"arguments", case_sensitive) => specials.arguments(context),
            _ => None,
        }
    }

    /// The scope's object, created now if a local scope has none yet, complete with the
    /// function's `arguments` and `super`.
    pub fn locals_cell(self, context: &StringContext<'gc>) -> Object<'gc> {
        self.store_specials(context);
        self.locals(context.gc())
    }

    /// Like `locals_cell`, but maybe without `arguments` and `super`: not to be handed out, and
    /// only for names that went through `touch`.
    fn locals(self, mc: &Mutation<'gc>) -> Object<'gc> {
        let inline = match self {
            Self::Heap(scope) => return Scope::locals_cell(scope, mc),
            Self::Inline(inline) => inline,
        };
        match inline.state.get() {
            InlineState::Heap(scope) => Scope::locals_cell(scope, mc),
            InlineState::Pending(Some(values)) | InlineState::Inline(Some(values)) => values,
            InlineState::Pending(None) => {
                let values = Object::new_without_proto(mc);
                inline.state.set(InlineState::Pending(Some(values)));
                values
            }
            InlineState::Inline(None) => {
                let values = Object::new_without_proto(mc);
                inline.state.set(InlineState::Inline(Some(values)));
                values
            }
        }
    }

    /// The scope's object if it has one (a local scope may not have one yet, which is the same
    /// as an empty object), maybe without `arguments` and `super`, as in `locals`.
    pub(crate) fn existing(self) -> Option<Object<'gc>> {
        match self {
            Self::Heap(scope) => scope.values.get(),
            Self::Inline(inline) => match inline.state.get() {
                InlineState::Heap(scope) => scope.values.get(),
                InlineState::Pending(values) | InlineState::Inline(values) => values,
            },
        }
    }

    /// Returns the parent scope.
    pub fn parent(self) -> Option<Self> {
        match self {
            Self::Heap(scope) => scope.parent.map(Self::Heap),
            Self::Inline(inline) => Some(Self::Heap(inline.parent)),
        }
    }

    /// Produces first the scope itself, then its ancestors
    pub fn ancestors(self) -> impl Iterator<Item = Self> + use<'a, 'gc> {
        core::iter::successors(Some(self), |scope| scope.parent())
    }

    /// Returns the class.
    pub fn class(self) -> ScopeClass {
        match self {
            Self::Heap(scope) => scope.class,
            Self::Inline(inline) => inline.class,
        }
    }

    /// Resolve a particular value in the scope chain and the object which this value would expect as its `this` parameter if called.
    ///
    /// Because scopes are object chains, the same rules for `Object::get`
    /// still apply here. This function is allowed to yield `None` to indicate
    /// that the result will be calculated on the AVM stack.
    pub fn resolve(
        self,
        name: AvmString<'gc>,
        activation: &mut Activation<'_, 'gc>,
    ) -> Result<CallableValue<'gc>, Error<'gc>> {
        if let Some(special) = self.pending_special(name, activation) {
            // Neither is a function that would get the scope's object as `this`.
            return Ok(CallableValue::UnCallable(special.into()));
        }

        let mut scope = self;
        loop {
            // The current target (`this` if it's a clip, otherwise the caller's target) stands in
            // for a removed clip that no longer takes part in variable resolution.
            let values = match scope.existing() {
                Some(values) => match values.as_display_object() {
                    Some(clip) if clip.avm1_removed() => activation.target_clip_or_root().object1(),
                    _ => Some(values),
                },
                None => None,
            };

            if let Some(values) = values
                && values.has_property(activation, name)
            {
                return values
                    .get(name, activation)
                    .map(|v| CallableValue::Callable(values, v));
            }

            let Some(parent) = scope.parent() else { break };
            scope = parent;
        }

        debug_assert_eq!(scope.class(), ScopeClass::Global);
        // Resolve path properties (`_global`, `_root`, `_levelN`, etc.) when the scope chain has no clip at all (playerglobal).
        let value = resolve_path_property(activation.target_clip_or_root(), name, activation)
            .unwrap_or(Value::Undefined);
        Ok(CallableValue::UnCallable(value))
    }

    /// Update a particular value in the scope chain.
    ///
    /// Traverses the scope chain in search of a value. If it's found, it's overwritten.
    /// The traversal stops at Target scopes, which represents the movie clip timeline
    /// the code is executing in.
    /// If the value is not found, it is defined on this Target scope.
    pub fn set(
        self,
        name: AvmString<'gc>,
        value: Value<'gc>,
        activation: &mut Activation<'_, 'gc>,
    ) -> Result<(), Error<'gc>> {
        self.touch(&name, activation.strings_ref());
        let mut scope = self;
        loop {
            let existing = scope.existing();
            let removed = existing
                .and_then(|o| o.as_display_object())
                .is_some_and(|o| o.avm1_removed());

            // Value found on this object, so overwrite it.
            // Or we've hit the executing movie clip, so create it here.
            if !removed
                && (scope.class() == ScopeClass::Target
                    || existing.is_some_and(|o| o.has_property(activation, name)))
            {
                break;
            }

            // Traverse the scope chain in search of the value.
            let Some(parent) = scope.parent() else {
                // This should only happen for playerglobals; define it on the top level scope.
                debug_assert_eq!(scope.class(), ScopeClass::Global);
                break;
            };
            scope = parent;
        }
        scope.locals(activation.gc()).set(name, value, activation)
    }

    /// Define a named local variable on the scope.
    ///
    /// If the property does not already exist on the local scope, it will be created.
    /// Otherwise, the existing property will be set to `value`. This does not crawl the scope
    /// chain. Any properties with the same name deeper in the scope chain will be shadowed.
    pub fn define_local(
        self,
        name: AvmString<'gc>,
        value: Value<'gc>,
        activation: &mut Activation<'_, 'gc>,
    ) -> Result<(), Error<'gc>> {
        // When defining a local in a with scope, we first need to check if that local already exists on the with target
        // If it does, then the property of the target itself should be modified
        // If it doesn't, then the property should be defined in the first non-with parent scope
        if let (ScopeClass::With, Some(parent)) = (self.class(), self.parent()) {
            let target = self.locals(activation.gc());
            // Does this property already exist on the target?
            if target.has_own_property(activation, name) {
                target.set(name, value, activation)
            } else {
                // Otherwise, carry up the scope chain
                parent.define_local(name, value, activation)
            }
        } else {
            self.touch(&name, activation.strings_ref());
            self.locals(activation.gc()).set(name, value, activation)
        }
    }

    /// Create a local property on the activation.
    ///
    /// This inserts a value as a stored property on the local scope. If the property already
    /// exists, it will be forcefully overwritten. Used internally to initialize objects.
    pub fn force_define_local(
        self,
        name: AvmString<'gc>,
        value: Value<'gc>,
        context: &StringContext<'gc>,
    ) {
        self.touch(&name, context);
        let mc = context.gc();
        self.locals(mc)
            .define_value(mc, name, value, Attribute::empty());
    }

    /// Delete a value from scope.
    pub fn delete(self, activation: &mut Activation<'_, 'gc>, name: AvmString<'gc>) -> bool {
        self.touch(&name, activation.strings_ref());
        for scope in self.ancestors() {
            if let Some(values) = scope.existing()
                && values.has_property(activation, name)
            {
                return values.delete(activation, name);
            }
        }
        false
    }
}
