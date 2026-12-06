//! Represents AVM1 scope chain resolution.

use crate::avm1::activation::Activation;
use crate::avm1::callable_value::CallableValue;
use crate::avm1::error::Error;
use crate::avm1::object::stage_object::resolve_path_property;
use crate::avm1::property::Attribute;
use crate::avm1::{Object, Value};
use crate::display_object::TDisplayObject;
use crate::string::AvmString;
use gc_arena::barrier::unlock;
use gc_arena::lock::Lock;
use gc_arena::{Collect, Gc, Mutation};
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
pub struct InlineScope<'gc> {
    parent: Gc<'gc, Scope<'gc>>,
    class: ScopeClass,
    state: Cell<InlineState<'gc>>,
}

#[derive(Clone, Copy)]
enum InlineState<'gc> {
    /// Only here, with the scope's object if it has one yet (see [`Scope`]).
    Inline(Option<Object<'gc>>),
    /// Moved to the heap.
    Heap(Gc<'gc, Scope<'gc>>),
}

impl<'gc> InlineScope<'gc> {
    /// The local scope of a function called in `parent`.
    pub fn local(parent: Gc<'gc, Scope<'gc>>) -> Self {
        Self {
            parent,
            class: ScopeClass::Local,
            state: Cell::new(InlineState::Inline(None)),
        }
    }

    /// The timeline scope of `clip`.
    pub fn target(parent: Gc<'gc, Scope<'gc>>, clip: Object<'gc>) -> Self {
        Self {
            parent,
            class: ScopeClass::Target,
            state: Cell::new(InlineState::Inline(Some(clip))),
        }
    }
}

/// The scope chain of a running frame, by its innermost scope.
///
/// Not `Collect`, so it can't be stored in a GC object: that takes [`ScopeRef::to_heap`].
#[derive(Clone, Copy)]
pub enum ScopeRef<'a, 'gc> {
    Inline(&'a InlineScope<'gc>),
    Heap(Gc<'gc, Scope<'gc>>),
}

impl<'a, 'gc> From<&'a InlineScope<'gc>> for ScopeRef<'a, 'gc> {
    fn from(scope: &'a InlineScope<'gc>) -> Self {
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
    pub fn to_heap(self, mc: &Mutation<'gc>) -> Gc<'gc, Scope<'gc>> {
        let inline = match self {
            Self::Heap(scope) => return scope,
            Self::Inline(inline) => inline,
        };
        match inline.state.get() {
            InlineState::Heap(scope) => scope,
            InlineState::Inline(values) => {
                let scope = Gc::new(
                    mc,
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
    pub fn fork_with_target(self, clip: Object<'gc>, mc: &Mutation<'gc>) -> Gc<'gc, Scope<'gc>> {
        Scope::fork_with_target(self.to_heap(mc), clip, mc)
    }

    /// The scope's object, created now if a local scope has none yet.
    pub fn locals_cell(self, mc: &Mutation<'gc>) -> Object<'gc> {
        let inline = match self {
            Self::Heap(scope) => return Scope::locals_cell(scope, mc),
            Self::Inline(inline) => inline,
        };
        match inline.state.get() {
            InlineState::Heap(scope) => Scope::locals_cell(scope, mc),
            InlineState::Inline(Some(values)) => values,
            InlineState::Inline(None) => {
                let values = Object::new_without_proto(mc);
                inline.state.set(InlineState::Inline(Some(values)));
                values
            }
        }
    }

    /// The scope's object if it has one (a local scope may not have one yet, which is the same
    /// as an empty object).
    pub(crate) fn existing(self) -> Option<Object<'gc>> {
        match self {
            Self::Heap(scope) => scope.values.get(),
            Self::Inline(inline) => match inline.state.get() {
                InlineState::Heap(scope) => scope.values.get(),
                InlineState::Inline(values) => values,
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
        let mut scope = self;
        loop {
            // The current target (`this` if it's a clip, otherwise the caller's target) stands in
            // for a removed clip that no longer takes part in variable resolution.
            let values = match scope.existing() {
                Some(values) => match values.as_display_object() {
                    Some(clip) if clip.avm1_removed() => {
                        activation.target_clip_or_root().object1()
                    }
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
        let existing = self.existing();
        let removed = existing
            .and_then(|o| o.as_display_object())
            .is_some_and(|o| o.avm1_removed());

        if !removed
            && (self.class() == ScopeClass::Target
                || existing.is_some_and(|o| o.has_property(activation, name)))
        {
            // Value found on this object, so overwrite it.
            // Or we've hit the executing movie clip, so create it here.
            self.locals_cell(activation.gc()).set(name, value, activation)
        } else if let Some(parent) = self.parent() {
            // Traverse the scope chain in search of the value.
            parent.set(name, value, activation)
        } else {
            debug_assert_eq!(self.class(), ScopeClass::Global);
            // This should only happen for playerglobals; define it on the top level scope.
            self.locals_cell(activation.gc()).set(name, value, activation)
        }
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
            let target = self.locals_cell(activation.gc());
            // Does this property already exist on the target?
            if target.has_own_property(activation, name) {
                target.set(name, value, activation)
            } else {
                // Otherwise, carry up the scope chain
                parent.define_local(name, value, activation)
            }
        } else {
            self.locals_cell(activation.gc()).set(name, value, activation)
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
        mc: &Mutation<'gc>,
    ) {
        self.locals_cell(mc).define_value(mc, name, value, Attribute::empty());
    }

    /// Delete a value from scope.
    pub fn delete(self, activation: &mut Activation<'_, 'gc>, name: AvmString<'gc>) -> bool {
        if let Some(values) = self.existing()
            && values.has_property(activation, name)
        {
            return values.delete(activation, name);
        }

        if let Some(parent) = self.parent() {
            return parent.delete(activation, name);
        }

        false
    }
}
