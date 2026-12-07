//! Special object that implements `super`

use core::fmt;

use crate::avm1::activation::Activation;
use crate::avm1::error::Error;
use crate::avm1::function::ExecutionReason;
use crate::avm1::object::{ExecutionName, search_prototype};
use crate::avm1::{NativeObject, Object, Value};
use crate::string::{AvmString, StringContext};
use gc_arena::Collect;
use ruffle_macros::istr;

/// Implementation of the `super` object in AS2.
///
/// A `SuperObject` references all data from another object, but with one layer
/// of prototyping removed. It's as if the given object had been constructed
/// with its parent class.
#[derive(Copy, Clone, Collect)]
#[collect(no_drop)]
pub struct SuperObject<'gc> {
    /// The object present as `this` throughout the superchain.
    this: Object<'gc>,

    /// The prototype depth of the currently-executing method.
    depth: u8,

    /// Adds a niche, so that enums containing this type can use it for their discriminant.
    _niche: ruffle_common::utils::ZeroU8,
}

impl fmt::Debug for SuperObject<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("SuperObject")
            .field("this", &self.this)
            .field("depth", &self.depth)
            .finish()
    }
}

impl<'gc> SuperObject<'gc> {
    /// Construct a `super` for an incoming stack frame.
    pub fn new(this: Object<'gc>, depth: u8) -> Self {
        Self {
            this,
            depth,
            _niche: Default::default(),
        }
    }

    /// The object a script sees.
    pub fn into_object(self, context: &StringContext<'gc>) -> Object<'gc> {
        Object::new_with_native(context, None::<Value<'_>>, NativeObject::Super(self))
    }

    pub fn this(&self) -> Object<'gc> {
        self.this
    }

    pub fn depth(&self) -> u8 {
        self.depth
    }

    /// The prototype depth of a method found `depth` levels above this `super`'s prototype.
    /// A chain deeper than `u8::MAX` is an error, like a prototype walk past 255 levels.
    fn inner_depth(&self, depth: u8) -> Result<u8, Error<'gc>> {
        self.depth()
            .checked_add(depth)
            .and_then(|d| d.checked_add(1))
            .ok_or(Error::PrototypeRecursionLimit)
    }

    fn base_proto(&self, activation: &mut Activation<'_, 'gc>) -> Option<Object<'gc>> {
        let mut proto = self.this();
        for _ in 0..self.depth() {
            let Value::Object(p) = proto.proto(activation) else {
                return None;
            };
            proto = p;
        }
        Some(proto)
    }

    pub(super) fn proto(&self, activation: &mut Activation<'_, 'gc>) -> Value<'gc> {
        match self.base_proto(activation) {
            Some(p) => p.proto(activation),
            None => Value::Undefined,
        }
    }

    pub(super) fn call(
        &self,
        name: impl Into<ExecutionName<'gc>>,
        activation: &mut Activation<'_, 'gc>,
        args: &[Value<'gc>],
    ) -> Result<Value<'gc>, Error<'gc>> {
        let Some(proto) = self.base_proto(activation) else {
            return Ok(Value::Undefined);
        };

        let constructor = istr!("__constructor__");
        let Some(Value::Object(constructor)) = proto.get_opt(constructor, activation, false)?
        else {
            return Ok(Value::Undefined);
        };

        let NativeObject::Function(constr) = constructor.native() else {
            return Ok(Value::Undefined);
        };

        constr.exec_constructor(
            name.into(),
            activation,
            self.this().into(),
            self.inner_depth(0)?,
            args,
            ExecutionReason::ConstructorCall,
            constructor,
        )
    }

    pub(super) fn call_method(
        &self,
        name: AvmString<'gc>,
        args: &[Value<'gc>],
        activation: &mut Activation<'_, 'gc>,
        reason: ExecutionReason,
    ) -> Result<Value<'gc>, Error<'gc>> {
        // 'special' method calls appear to skip the `__resolve` fallback logic
        let call_resolve_fn = !matches!(reason, ExecutionReason::Special);
        let (this, proto) = (self.this(), self.proto(activation));
        let Some((Value::Object(method), depth)) =
            search_prototype(proto, name, activation, this, call_resolve_fn)?
        else {
            return Ok(Value::Undefined);
        };

        match method.as_function() {
            Some(exec) => exec.exec(
                ExecutionName::Dynamic(name),
                activation,
                this.into(),
                self.inner_depth(depth)?,
                args,
                reason,
                method,
            ),
            None => method.call(name, activation, this.into(), args),
        }
    }
}
