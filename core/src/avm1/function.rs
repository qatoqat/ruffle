//! Code relating to executable functions + calling conventions.

use super::NativeObject;
use crate::avm1::Object;
use crate::avm1::activation::{Activation, FrameSpec};
use crate::avm1::error::Error;
use crate::avm1::globals::array::ArrayClass;
use crate::avm1::object::super_object::SuperObject;
use crate::avm1::object_reference::MovieClipReference;
use crate::avm1::property::{Attribute, PropertyId};
use crate::avm1::property_decl::PropertyOrder;
use crate::avm1::runtime::Avm1ConstantPool;
use crate::avm1::scope::{Arguments, InlineScope, Scope, ScopeClass, ScopeRef, Specials};
use crate::avm1::value::Value;
use crate::context::UpdateContext;
use crate::display_object::TDisplayObject;
use crate::string::{AvmString, HasStringContext as _, StringContext, SwfStrExt as _};
use crate::tag_utils::SwfSlice;
use gc_arena::{Collect, Gc, Mutation};
use ruffle_macros::istr;
use std::{borrow::Cow, num::NonZeroU8};
use swf::{SwfStr, avm1::types::FunctionFlags};

/// Represents a function defined in Ruffle's code.
pub type NativeFunction = for<'gc> fn(
    &mut Activation<'_, 'gc>,
    Object<'gc>,
    &[Value<'gc>],
) -> Result<Value<'gc>, Error<'gc>>;

/// A function defined in Ruffle's code that also takes a primitive string as `this`, so that
/// calling it on one needs no `String` object (see `Activation::call_string_method`). Any other
/// `this` is an object, as for a [`NativeFunction`].
pub type StringMethod = for<'gc> fn(
    &mut Activation<'_, 'gc>,
    Value<'gc>,
    &[Value<'gc>],
) -> Result<Value<'gc>, Error<'gc>>;

/// Represents a function defined in Ruffle's code, compatible with ASnative.
pub type TableNativeFunction = for<'gc> fn(
    &mut Activation<'_, 'gc>,
    Object<'gc>,
    &[Value<'gc>],
    u16,
) -> Result<Value<'gc>, Error<'gc>>;

/// Indicates the reason for an execution
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum ExecutionReason {
    /// This execution is a "normal" function call from ActionScript bytecode.
    FunctionCall,

    /// This execution is a "normal" constructor call from ActionScript bytecode.
    ConstructorCall,

    /// This execution is a property call, such as a getter, a setter, or
    /// a watcher call.
    /// A watcher has no id if what it watches isn't a property yet, or is built in.
    PropertyCall { property_id: Option<PropertyId> },

    /// This execution is a "special" internal function call from the player,
    /// such as `toString` or event handlers.
    Special,
}

/// Hands out a function's preloaded registers, in the order its values are loaded.
struct Preload {
    next: u8,
}

impl Preload {
    /// Local register #0 is always left free.
    fn new() -> Self {
        Self { next: 1 }
    }

    /// Put `value` in the next register.
    fn load<'gc>(&mut self, frame: &mut Activation<'_, 'gc>, value: Value<'gc>) {
        frame.set_local_register(self.next, value);
        self.next += 1;
    }
}

/// Represents a function defined in the AVM1 runtime, either through
/// `DefineFunction` or `DefineFunction2`.
#[derive(Clone, Collect)]
#[collect(no_drop)]
pub struct Avm1Function<'gc> {
    /// The file format version of the SWF that generated this function.
    swf_version: u8,

    /// A reference to the underlying SWF data.
    data: SwfSlice,

    /// The name of the function, if not anonymous.
    name: Option<AvmString<'gc>>,

    /// The number of registers to allocate for this function's private register
    /// set. Any register beyond this ID will be served from the global one.
    register_count: u8,

    /// The parameters of the function.
    params: Box<[Param<'gc>]>,

    /// The scope the function was born into.
    scope: Gc<'gc, Scope<'gc>>,

    /// The constant pool the function executes with.
    constant_pool: Avm1ConstantPool<'gc>,

    /// The base movie clip that the function was defined on.
    /// This is the movie clip that contains the bytecode.
    base_clip: MovieClipReference<'gc>,

    /// The flags that define the preloaded registers of the function.
    #[collect(require_static)]
    flags: FunctionFlags,
}

impl<'gc> Avm1Function<'gc> {
    /// Construct a function from a DefineFunction2 action.
    pub fn from_swf_function(
        gc_context: &Mutation<'gc>,
        swf_version: u8,
        actions: SwfSlice,
        swf_function: swf::avm1::types::DefineFunction2,
        scope: Gc<'gc, Scope<'gc>>,
        constant_pool: Avm1ConstantPool<'gc>,
        base_clip: MovieClipReference<'gc>,
    ) -> Self {
        let encoding = SwfStr::encoding_for_version(swf_version);
        let name = if swf_function.name.is_empty() {
            None
        } else {
            Some(AvmString::new(
                gc_context,
                swf_function.name.decode(encoding),
            ))
        };

        let params = swf_function
            .params
            .iter()
            .map(|p| Param {
                register: p.register_index,
                name: AvmString::new(gc_context, p.name.decode(encoding)),
            })
            .collect();

        Avm1Function {
            swf_version,
            data: actions,
            name,
            register_count: swf_function.register_count,
            params,
            scope,
            constant_pool,
            base_clip,
            flags: swf_function.flags,
        }
    }

    pub fn swf_version(&self) -> u8 {
        self.swf_version
    }

    pub fn name(&self) -> Option<AvmString<'gc>> {
        self.name
    }

    pub fn scope(&self) -> Gc<'gc, Scope<'gc>> {
        self.scope
    }

    pub fn register_count(&self) -> u8 {
        self.register_count
    }

    fn debug_string_for_call(
        &self,
        activation: &mut Activation<'_, 'gc>,
        name: ExecutionName<'gc>,
        args: &[Value<'gc>],
    ) -> String {
        let mut result = match self.name.map(ExecutionName::Dynamic).unwrap_or(name) {
            ExecutionName::Static(n) => n.to_owned(),
            ExecutionName::Dynamic(n) => n.to_utf8_lossy().into_owned(),
        };
        result.push('(');
        for (i, arg) in args.iter().enumerate() {
            if i > 0 {
                result.push_str(", ");
            }
            result.push_str(&arg.type_of(activation).to_string());
        }
        result.push(')');
        result
    }

    fn load_this(
        &self,
        frame: &mut Activation<'_, 'gc>,
        this: Value<'gc>,
        registers: &mut Preload,
    ) {
        let preload = self.flags.contains(FunctionFlags::PRELOAD_THIS);
        let suppress = self.flags.contains(FunctionFlags::SUPPRESS_THIS);

        if preload {
            // The register is set to undefined if both flags are set.
            let this = if suppress { Value::Undefined } else { this };
            registers.load(frame, this);
        }
    }

    fn load_root(&self, frame: &mut Activation<'_, 'gc>, registers: &mut Preload) {
        if self.flags.contains(FunctionFlags::PRELOAD_ROOT) {
            let root = frame.base_clip().avm1_root().object1_or_undef();
            registers.load(frame, root);
        }
    }

    fn load_parent(&self, frame: &mut Activation<'_, 'gc>, registers: &mut Preload) {
        if self.flags.contains(FunctionFlags::PRELOAD_PARENT) {
            // If _parent is undefined (because this is a root timeline), it actually does not get pushed,
            // and _global ends up incorrectly taking _parent's register.
            // See test for more info.
            if let Some(parent) = frame.base_clip().avm1_parent() {
                registers.load(frame, parent.object1_or_undef());
            }
        }
    }

    fn load_global(&self, frame: &mut Activation<'_, 'gc>, registers: &mut Preload) {
        if self.flags.contains(FunctionFlags::PRELOAD_GLOBAL) {
            let global = frame.global_object();
            registers.load(frame, global.into());
        }
    }

    /// Execute the given function bytecode.
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors Executable::exec; folding them into one struct costs instructions"
    )]
    fn exec(
        &self,
        name: ExecutionName<'gc>,
        activation: &mut Activation<'_, 'gc>,
        this: Value<'gc>,
        depth: u8,
        args: &[Value<'gc>],
        reason: ExecutionReason,
        callee: Object<'gc>,
    ) -> Result<Value<'gc>, Error<'gc>> {
        let this_obj = match this {
            Value::Object(obj) => Some(obj),
            _ => None,
        };

        let target = activation.target_clip_or_root();
        let is_closure = activation.swf_version() >= 6;

        let this_do = this_obj
            .and_then(|this| this.as_display_object())
            .unwrap_or(target);

        let base_clip = if is_closure || reason == ExecutionReason::Special {
            self.base_clip
                .resolve_reference(activation)
                .map(|(_, _, dobj)| dobj)
                .unwrap_or(this_do)
        } else {
            this_do
        };
        let (swf_version, parent_scope) = if is_closure {
            // Function calls in a v6+ SWF are proper closures, and "close" over the scope that defined the function:
            // * Use the SWF version from the SWF that defined the function.
            // * Use the base clip from when the function was defined.
            // * Close over the scope from when the function was defined.
            (self.swf_version(), self.scope())
        } else {
            // Function calls in a v5 SWF are *not* closures, and will use the settings of
            // `this`, regardless of the function's origin:
            // * Use the SWF version of `this`.
            // * Use the base clip of `this`.
            // * Allocate a new scope using the given base clip. No previous scope is closed over.
            let swf_version = base_clip.swf_version().max(5);
            let base_clip_obj = base_clip
                .object1()
                .expect("an AVM1 base clip has an AVM1 object");
            // TODO: It would be nice to avoid these extra Scope allocs.
            let scope = Gc::new(
                activation.gc(),
                Scope::new(activation.global_scope(), ScopeClass::Target, base_clip_obj),
            );
            (swf_version, scope)
        };

        let name = if cfg!(feature = "tracy_avm") {
            Cow::Owned(self.debug_string_for_call(activation, name, args))
        } else {
            Cow::Borrowed("[Anonymous]")
        };

        let is_this_inherited = self
            .flags
            .intersects(FunctionFlags::PRELOAD_THIS | FunctionFlags::SUPPRESS_THIS);
        let local_this = if is_this_inherited {
            activation.this_cell()
        } else {
            this
        };

        // The caller is the previous callee.
        let caller = activation.callee;
        let arguments = |context: &UpdateContext<'gc>| Arguments {
            class: ArrayClass::current(context, swf_version),
            args,
            callee,
            caller,
        };
        // TODO: `super` should only be defined if this was a method call (depth > 0?)
        // `f[""]()` emits a CallMethod op, causing `this` to be undefined, but `super` is a function; what is it?
        let zuper = || this_obj.map(|this| SuperObject::new(this, depth));

        // Those neither preloaded into a register nor suppressed are named locals.
        let named_arguments = !self
            .flags
            .intersects(FunctionFlags::PRELOAD_ARGUMENTS | FunctionFlags::SUPPRESS_ARGUMENTS);
        let named_super = !self
            .flags
            .intersects(FunctionFlags::PRELOAD_SUPER | FunctionFlags::SUPPRESS_SUPER);
        let specials;
        let local_scope = if named_arguments || named_super {
            specials = Specials::new(
                named_arguments.then(|| arguments(activation.context)),
                named_super.then(zuper).flatten(),
            );
            InlineScope::local(parent_scope, Some(&specials))
        } else {
            InlineScope::local(parent_scope, None)
        };

        let local_registers = super::scratch::Registers::new(usize::from(self.register_count()));

        let max_recursion_depth = activation.context.avm1.max_recursion_depth();
        let id = activation.id.function(&name, reason, max_recursion_depth)?;
        let spec = FrameSpec {
            swf_version,
            scope: ScopeRef::from(&local_scope),
            constant_pool: self.constant_pool,
            base_clip,
            this: local_this,
            callee: Some(callee),
        };
        let mut frame = Activation::new(activation.context, id, spec, &local_registers);

        let mut registers = Preload::new();
        self.load_this(&mut frame, this, &mut registers);
        // Contrarily to `this` and `super`, setting both `arguments` flags is equivalent to just setting `preload`.
        if self.flags.contains(FunctionFlags::PRELOAD_ARGUMENTS) {
            let arguments = arguments(frame.context).make(frame.strings_ref());
            registers.load(&mut frame, arguments.into());
        }
        if self.flags.contains(FunctionFlags::PRELOAD_SUPER) {
            // The register is set to undefined if both flags are set.
            let zuper = match zuper() {
                Some(zuper) if !self.flags.contains(FunctionFlags::SUPPRESS_SUPER) => {
                    zuper.into_object(frame.strings_ref()).into()
                }
                _ => Value::Undefined,
            };
            registers.load(&mut frame, zuper);
        }
        self.load_root(&mut frame, &mut registers);
        self.load_parent(&mut frame, &mut registers);
        self.load_global(&mut frame, &mut registers);

        // Any unassigned args are set to undefined to prevent assignments from leaking to the parent scope (#2166)
        let args_iter = args
            .iter()
            .cloned()
            .chain(std::iter::repeat(Value::Undefined));

        //TODO: What happens if the argument registers clash with the
        //preloaded registers? What gets done last?
        for (param, value) in self.params.iter().zip(args_iter) {
            if let Some(register) = param.register {
                frame.set_local_register(register.get(), value);
            } else {
                frame.force_define_local(param.name, value);
            }
        }

        Ok(frame.run_actions(self.data.clone())?.value())
    }
}

#[derive(Debug, Clone, Collect)]
#[collect(no_drop)]
struct Param<'gc> {
    /// The register the argument will be preloaded into.
    ///
    /// If `register` is `None`, then this parameter will be stored in a named variable in the
    /// function activation and can be accessed using `GetVariable`/`SetVariable`.
    /// Otherwise, the parameter is loaded into a register and must be accessed with
    /// `Push`/`StoreRegister`.
    #[collect(require_static)]
    register: Option<NonZeroU8>,

    /// The name of the parameter.
    name: AvmString<'gc>,
}

/// Represents a function that can be defined in the Ruffle runtime or by the
/// AVM1 bytecode itself.
#[derive(Copy, Clone, Collect)]
#[collect(no_drop)]
enum Executable<'gc> {
    /// A function provided by the Ruffle runtime and implemented in Rust.
    Native(#[collect(require_static)] NativeFunction),

    StringMethod(#[collect(require_static)] StringMethod),

    TableNative {
        #[collect(require_static)]
        native: TableNativeFunction,
        index: u16,
    },

    /// ActionScript data defined by a previous `DefineFunction` or
    /// `DefineFunction2` action.
    Action(Gc<'gc, Avm1Function<'gc>>),
}

/// How deeply native functions may run one inside another.
///
/// Natives make no activation, so the function recursion limit doesn't count them:
/// `a.push(a); trace(a)` recursed through `Array.join` until the native stack overflowed.
const MAX_NATIVE_DEPTH: u16 = 256;

/// Call a native function with `this` coerced to an object, counting it in
/// `Avm1::native_depth`. Past `MAX_NATIVE_DEPTH` this is a `SpecialRecursionLimit`.
fn run_native<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    native: impl FnOnce(&mut Activation<'_, 'gc>, Object<'gc>) -> Result<Value<'gc>, Error<'gc>>,
) -> Result<Value<'gc>, Error<'gc>> {
    let depth = activation.context.avm1.native_depth;
    if depth >= MAX_NATIVE_DEPTH {
        tracing::error!("Too deep in native functions: {}", activation.id);
        return Err(Error::SpecialRecursionLimit);
    }
    let this = this.coerce_to_object_or_bare(activation)?;
    activation.context.avm1.native_depth = depth + 1;
    let result = native(activation, this);
    activation.context.avm1.native_depth = depth;
    result
}

/// Like `run_native`, with a primitive string as `this`.
pub(super) fn run_string_method<'gc>(
    activation: &mut Activation<'_, 'gc>,
    method: StringMethod,
    this: AvmString<'gc>,
    args: &[Value<'gc>],
) -> Result<Value<'gc>, Error<'gc>> {
    let depth = activation.context.avm1.native_depth;
    if depth >= MAX_NATIVE_DEPTH {
        tracing::error!("Too deep in native functions: {}", activation.id);
        return Err(Error::SpecialRecursionLimit);
    }
    activation.context.avm1.native_depth = depth + 1;
    let result = method(activation, this.into(), args);
    activation.context.avm1.native_depth = depth;
    result
}

/// Indicates the default name to use for this execution in debug builds.
#[derive(Debug)]
pub enum ExecutionName<'gc> {
    Static(&'static str),
    Dynamic(AvmString<'gc>),
}

impl From<&'static str> for ExecutionName<'_> {
    fn from(string: &'static str) -> Self {
        ExecutionName::Static(string)
    }
}

impl<'gc> From<AvmString<'gc>> for ExecutionName<'gc> {
    fn from(string: AvmString<'gc>) -> Self {
        ExecutionName::Dynamic(string)
    }
}

#[derive(Copy, Clone, Collect)]
#[collect(no_drop)]
pub struct FunctionObject<'gc> {
    /// The code that will be invoked when this object is called.
    function: Executable<'gc>,
    /// The code that will be invoked when this object is constructed.
    ///
    /// If `None`, falls back to `function`.
    #[collect(require_static)]
    constructor: Option<NativeFunction>,
}

impl<'gc> FunctionObject<'gc> {
    /// Builds a new function object.
    ///
    /// `fn_proto` refers to the implicit proto of the function object, and the
    /// `prototype` refers to the explicit prototype of the function. If the
    /// prototype is present, it will be linked with the newly-created object.
    pub fn build(
        self,
        context: &StringContext<'gc>,
        fn_proto: Option<Value<'gc>>,
        prototype: Option<Object<'gc>>,
    ) -> Object<'gc> {
        let obj = Object::new(context, fn_proto);
        let native = NativeObject::Function(Gc::new(context.gc(), self));
        obj.set_native(context.gc(), native);

        if let Some(prototype) = prototype {
            prototype.define_value(
                context.gc(),
                istr!(context, "constructor"),
                Value::Object(obj),
                Attribute::DONT_ENUM,
            );
            obj.define_value(
                context.gc(),
                istr!(context, "prototype"),
                prototype.into(),
                Attribute::DONT_ENUM | Attribute::DONT_DELETE,
            );
        }

        obj
    }

    /// Builds a system class object with own properties inserted in the
    /// `order` selected by [`PropertyOrder`].
    pub fn build_class_object(
        self,
        context: &StringContext<'gc>,
        fn_proto: Object<'gc>,
        prototype: Object<'gc>,
        function_class: Object<'gc>,
        order: PropertyOrder,
    ) -> Object<'gc> {
        let obj = Object::new_without_proto(context.gc());
        let native = NativeObject::Function(Gc::new(context.gc(), self));
        obj.set_native(context.gc(), native);

        let attr = Attribute::DONT_ENUM | Attribute::DONT_DELETE;
        let define = |name: AvmString<'gc>, value: Value<'gc>| {
            obj.define_value(context.gc(), name, value, attr);
        };
        let constructor_name = istr!(context, "constructor");
        let proto_name = istr!(context, "__proto__");
        let prototype_name = istr!(context, "prototype");

        match order {
            PropertyOrder::PrototypeFirst => {
                define(prototype_name, prototype.into());
                define(constructor_name, function_class.into());
                define(proto_name, fn_proto.into());
                prototype.define_value(context.gc(), constructor_name, Value::Object(obj), attr);
            }
            PropertyOrder::PrototypeLast => {
                define(constructor_name, function_class.into());
                define(proto_name, fn_proto.into());
                prototype.define_value(context.gc(), constructor_name, Value::Object(obj), attr);
                define(prototype_name, prototype.into());
            }
        }

        obj
    }

    /// A function that does nothing.
    ///
    /// This can also serve as a no-op constructor.
    pub fn empty() -> Self {
        Self {
            function: Executable::Native(|_, _, _| Ok(Value::Undefined)),
            constructor: None,
        }
    }

    /// A function with AVM1 bytecode.
    pub fn bytecode(function: Gc<'gc, Avm1Function<'gc>>) -> Self {
        Self {
            function: Executable::Action(function),
            constructor: None,
        }
    }

    /// A function with a native executable.
    pub fn native(function: NativeFunction) -> Self {
        Self {
            function: Executable::Native(function),
            constructor: None,
        }
    }

    pub fn string_method(method: StringMethod) -> Self {
        Self {
            function: Executable::StringMethod(method),
            constructor: None,
        }
    }

    /// The method to call without boxing a primitive string, if this is one.
    pub fn as_string_method(self) -> Option<StringMethod> {
        match self.function {
            Executable::StringMethod(method) => Some(method),
            _ => None,
        }
    }

    /// A function with a native executable, compatible with ASnative.
    pub fn table_native(native: TableNativeFunction, index: u16) -> Self {
        Self {
            function: Executable::TableNative { native, index },
            constructor: None,
        }
    }

    /// A native constructor.
    ///
    /// This differs from [`Self::native`] in two important ways:
    /// - When called through `new`, the return value will always become the result of the
    ///   operation. Native constructors should therefore generally return either `this`,
    ///   if the object was successfully constructed, or `undefined` if not.
    /// - When called as a normal function, `function` will be called instead of `constructor`;
    ///   if it is `None`, the return value will be `undefined`.
    pub fn constructor(constructor: NativeFunction, function: Option<NativeFunction>) -> Self {
        Self {
            function: Executable::Native(function.unwrap_or(|_, _, _| Ok(Value::Undefined))),
            constructor: Some(constructor),
        }
    }

    /// Execute the given code.
    ///
    /// This is fairly low-level; prefer using other call methods if possible.
    #[expect(
        clippy::too_many_arguments,
        reason = "the full call state of an AVM1 function call; one struct for it costs instructions"
    )]
    pub fn exec(
        self,
        name: ExecutionName<'gc>,
        activation: &mut Activation<'_, 'gc>,
        this: Value<'gc>,
        depth: u8,
        args: &[Value<'gc>],
        reason: ExecutionReason,
        callee: Object<'gc>,
    ) -> Result<Value<'gc>, Error<'gc>> {
        match self.function {
            // TODO: Change NativeFunction to accept `this: Value`.
            Executable::Native(nf) => run_native(activation, this, |act, this| nf(act, this, args)),
            Executable::StringMethod(method) => {
                run_native(activation, this, |act, this| method(act, this.into(), args))
            }
            // TODO: Change TableNativeFunction to accept `this: Value`.
            Executable::TableNative { native, index } => {
                run_native(activation, this, |act, this| native(act, this, args, index))
            }
            Executable::Action(af) => af.exec(name, activation, this, depth, args, reason, callee),
        }
    }

    /// Execute the given code as a constructor.
    ///
    /// This is fairly low-level; prefer using other call methods if possible.
    #[expect(
        clippy::too_many_arguments,
        reason = "the full call state of an AVM1 constructor call; one struct for it costs instructions"
    )]
    pub fn exec_constructor(
        self,
        name: ExecutionName<'gc>,
        activation: &mut Activation<'_, 'gc>,
        this: Value<'gc>,
        depth: u8,
        args: &[Value<'gc>],
        reason: ExecutionReason,
        callee: Object<'gc>,
    ) -> Result<Value<'gc>, Error<'gc>> {
        let constr = match self.constructor {
            Some(constr) => Executable::Native(constr),
            None => self.function,
        };
        match constr {
            // TODO: Change NativeFunction to accept `this: Value`.
            Executable::Native(nf) => run_native(activation, this, |act, this| nf(act, this, args)),
            Executable::StringMethod(method) => {
                run_native(activation, this, |act, this| method(act, this.into(), args))
            }
            // TODO: Change TableNativeFunction to accept `this: Value`.
            Executable::TableNative { native, index } => {
                run_native(activation, this, |act, this| native(act, this, args, index))
            }
            Executable::Action(af) => af.exec(name, activation, this, depth, args, reason, callee),
        }
    }

    pub fn call(
        self,
        name: impl Into<ExecutionName<'gc>>,
        activation: &mut Activation<'_, 'gc>,
        callee: Object<'gc>,
        this: Value<'gc>,
        args: &[Value<'gc>],
    ) -> Result<Value<'gc>, Error<'gc>> {
        self.exec(
            name.into(),
            activation,
            this,
            0,
            args,
            ExecutionReason::FunctionCall,
            callee,
        )
    }

    pub fn construct_on_existing(
        self,
        activation: &mut Activation<'_, 'gc>,
        callee: Object<'gc>,
        this: Object<'gc>,
        args: &[Value<'gc>],
    ) -> Result<(), Error<'gc>> {
        Self::define_constructor_props(activation, this, callee.into());

        // Always ignore the constructor's return value.
        let _ = self.exec_constructor(
            ExecutionName::Static("[ctor]"),
            activation,
            this.into(),
            1,
            args,
            ExecutionReason::ConstructorCall,
            callee,
        )?;

        Ok(())
    }

    pub fn construct(
        self,
        activation: &mut Activation<'_, 'gc>,
        callee: Object<'gc>,
        args: &[Value<'gc>],
    ) -> Result<Value<'gc>, Error<'gc>> {
        let prototype = callee.prototype(activation);
        let this = Object::new(activation.strings(), prototype);

        Self::define_constructor_props(activation, this, callee.into());

        // Propagate the return value only for native constructors.
        let propagate = self.constructor.is_some();
        let ret = self.exec_constructor(
            ExecutionName::Static("[ctor]"),
            activation,
            this.into(),
            1,
            args,
            ExecutionReason::ConstructorCall,
            callee,
        )?;
        Ok(if propagate { ret } else { this.into() })
    }

    fn define_constructor_props(
        activation: &mut Activation<'_, 'gc>,
        this: Object<'gc>,
        callee: Value<'gc>,
    ) {
        this.define_value(
            activation.gc(),
            istr!("__constructor__"),
            callee,
            Attribute::DONT_ENUM,
        );
        if activation.swf_version() < 7 {
            this.define_value(
                activation.gc(),
                istr!("constructor"),
                callee,
                Attribute::DONT_ENUM,
            );
        }
    }
}
