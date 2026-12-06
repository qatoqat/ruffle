//! User-defined properties

use crate::avm1::MovieClipReference;
use crate::avm1::{Object, Value};
use crate::string::AvmString;
use bitflags::bitflags;
use core::fmt;
use gc_arena::Collect;
use std::cell::Cell;
use std::num::NonZeroU32;

bitflags! {
    /// Attributes of properties in the AVM runtime.
    /// The values are significant and should match the order used by `object::as_set_prop_flags`.
    #[derive(Clone, Copy, Debug)]
    pub struct Attribute: u16 {
        const DONT_ENUM     = 1 << 0;
        const DONT_DELETE   = 1 << 1;
        const READ_ONLY     = 1 << 2;

        const VERSION_MASK  = 0x1FFF << 3;
        const VERSION_5     = 0b0000_0000_0000_0000;
        const VERSION_6     = 0b0000_0000_1000_0000;
        const VERSION_7     = 0b0000_0101_0000_0000;
        const VERSION_8     = 0b0001_0000_0000_0000;
        const VERSION_9     = 0b0010_0000_0000_0000;
        const VERSION_10    = 0b0100_0000_0000_0000;
    }
}

/// To check if a property is available in a specific SWF version, mask the property attributes
/// against the entry in this array. If the result is non-zero, the property should be hidden.
const VERSION_MASKS: [u16; 10] = [
    // SWFv4 and earlier: always hide
    // Shouldn't really be used because SWFv4 did not have much AS support.
    0b0111_1111_1111_1000,
    0b0111_1111_1111_1000,
    0b0111_1111_1111_1000,
    0b0111_1111_1111_1000,
    0b0111_1111_1111_1000,
    // SWFv5 and above
    0b0111_0100_1000_0000, // v5
    0b0111_0101_0000_0000, // v6
    0b0111_0000_0000_0000, // v7
    0b0110_0000_0000_0000, // v8
    0b0100_0000_0000_0000, // v9
];

thread_local! {
    /// The id of the next new property. Ids only need to differ within one player, which runs
    /// on one thread at a time, so a thread-local counter replaces a global atomic (a locked
    /// add for every property).
    static NEXT_PROPERTY_ID: Cell<NonZeroU32> = const { Cell::new(NonZeroU32::MIN) };
}

/// Identifies a property for as long as it exists, to count how deep its getter, setter or
/// watcher has recursed.
#[derive(Clone, Copy, Collect, Debug, Eq, PartialEq)]
#[collect(require_static)]
pub struct PropertyId(NonZeroU32);

impl PropertyId {
    /// A new id. The counter starts over after `u32::MAX` properties.
    fn next() -> Self {
        NEXT_PROPERTY_ID.with(|next| {
            let id = next.get();
            next.set(id.checked_add(1).unwrap_or(NonZeroU32::MIN));
            Self(id)
        })
    }
}

/// The accessors of a virtual property, and the value stored under them.
#[derive(Clone, Collect)]
#[collect(no_drop)]
struct VirtualSlot<'gc> {
    getter: Object<'gc>,
    setter: Option<Object<'gc>>,
    stored: Value<'gc>,
}

/// A property: its value (or getter/setter), attributes and id in 16 bytes. Each variant
/// repeats the attribute bits and the id so they sit in the padding after the tag that a separate
/// `Value` field would waste (24 bytes with `id`, `attributes` and a `Value` side by side).
/// `#[repr(u8)]` fixes every variant's layout to `{tag, attributes: u16, id: u32, payload}`.
#[derive(Clone, Collect)]
#[collect(no_drop)]
pub struct Property<'gc>(Slot<'gc>);

#[derive(Clone, Collect)]
#[collect(no_drop)]
#[repr(u8)]
enum Slot<'gc> {
    Undefined(u16, PropertyId),
    Null(u16, PropertyId),
    Bool(u16, PropertyId, bool),
    Number(u16, PropertyId, f64),
    String(u16, PropertyId, AvmString<'gc>),
    Object(u16, PropertyId, Object<'gc>),
    MovieClip(u16, PropertyId, MovieClipReference<'gc>),
    /// Virtual properties (rare) are boxed, still carrying their stored data.
    Virtual(u16, PropertyId, Box<VirtualSlot<'gc>>),
}

const _: () = assert!(size_of::<Property<'_>>() == 16);

impl<'gc> Slot<'gc> {
    #[inline(always)]
    fn stored(value: Value<'gc>, attributes: u16, id: PropertyId) -> Self {
        match value {
            Value::Undefined => Slot::Undefined(attributes, id),
            Value::Null => Slot::Null(attributes, id),
            Value::Bool(b) => Slot::Bool(attributes, id, b),
            Value::Number(n) => Slot::Number(attributes, id, n),
            Value::String(s) => Slot::String(attributes, id, s),
            Value::Object(o) => Slot::Object(attributes, id, o),
            Value::MovieClip(m) => Slot::MovieClip(attributes, id, m),
        }
    }
}

impl<'gc> Property<'gc> {
    pub fn new_stored(data: Value<'gc>, attributes: Attribute) -> Self {
        let id = PropertyId::next();
        Self(Slot::stored(data, attributes.bits(), id))
    }

    pub fn new_virtual(
        getter: Object<'gc>,
        setter: Option<Object<'gc>>,
        attributes: Attribute,
    ) -> Self {
        let id = PropertyId::next();
        Self(Slot::Virtual(
            attributes.bits(),
            id,
            Box::new(VirtualSlot {
                getter,
                setter,
                stored: Value::Undefined,
            }),
        ))
    }

    /// The attribute bits and id, the same in every variant.
    #[inline(always)]
    fn head(&self) -> (u16, PropertyId) {
        match self.0 {
            Slot::Undefined(a, id)
            | Slot::Null(a, id)
            | Slot::Bool(a, id, _)
            | Slot::Number(a, id, _)
            | Slot::String(a, id, _)
            | Slot::Object(a, id, _)
            | Slot::MovieClip(a, id, _)
            | Slot::Virtual(a, id, _) => (a, id),
        }
    }

    #[inline(always)]
    fn attributes_mut(&mut self) -> &mut u16 {
        match &mut self.0 {
            Slot::Undefined(a, _)
            | Slot::Null(a, _)
            | Slot::Bool(a, _, _)
            | Slot::Number(a, _, _)
            | Slot::String(a, _, _)
            | Slot::Object(a, _, _)
            | Slot::MovieClip(a, _, _)
            | Slot::Virtual(a, _, _) => a,
        }
    }

    /// A number uniquely identifying the property.
    pub fn id(&self) -> PropertyId {
        self.head().1
    }

    #[inline]
    pub fn data(&self) -> Value<'gc> {
        match &self.0 {
            Slot::Undefined(..) => Value::Undefined,
            Slot::Null(..) => Value::Null,
            Slot::Bool(_, _, b) => Value::Bool(*b),
            Slot::Number(_, _, n) => Value::Number(*n),
            Slot::String(_, _, s) => Value::String(*s),
            Slot::Object(_, _, o) => Value::Object(*o),
            Slot::MovieClip(_, _, m) => Value::MovieClip(*m),
            Slot::Virtual(_, _, v) => v.stored,
        }
    }

    pub fn getter(&self) -> Option<Object<'gc>> {
        match &self.0 {
            Slot::Virtual(_, _, v) => Some(v.getter),
            _ => None,
        }
    }

    pub fn setter(&self) -> Option<Object<'gc>> {
        match &self.0 {
            Slot::Virtual(_, _, v) => v.setter,
            _ => None,
        }
    }

    /// Store data on this property, ignoring virtual setters.
    ///
    /// Read-only properties are not affected.
    pub fn set_data(&mut self, data: Value<'gc>) {
        if self.is_overwritable() {
            // Overwriting a property also clears SWF version requirements.
            let (a, id) = self.head();
            let a = a & !Attribute::VERSION_MASK.bits();
            match &mut self.0 {
                Slot::Virtual(attributes, _, v) => {
                    v.stored = data;
                    *attributes = a;
                }
                slot => *slot = Slot::stored(data, a, id),
            }
        }
    }

    /// Make this property virtual by attaching a getter/setter to it.
    pub fn set_virtual(&mut self, getter: Object<'gc>, setter: Option<Object<'gc>>) {
        let stored = self.data();
        let (a, id) = self.head();
        self.0 = Slot::Virtual(
            a,
            id,
            Box::new(VirtualSlot {
                getter,
                setter,
                stored,
            }),
        );
    }

    /// List this property's attributes.
    pub fn attributes(&self) -> Attribute {
        Attribute::from_bits_retain(self.head().0)
    }

    /// Re-define this property's attributes.
    pub fn set_attributes(&mut self, attributes: Attribute) {
        *self.attributes_mut() = attributes.bits();
    }

    pub fn is_enumerable(&self) -> bool {
        !self.attributes().contains(Attribute::DONT_ENUM)
    }

    pub fn can_delete(&self) -> bool {
        !self.attributes().contains(Attribute::DONT_DELETE)
    }

    pub fn is_overwritable(&self) -> bool {
        !self.attributes().contains(Attribute::READ_ONLY)
    }

    pub fn is_virtual(&self) -> bool {
        matches!(self.0, Slot::Virtual(..))
    }

    /// Checks if this property is accessible in the given SWF version.
    /// If `false`, the property should be returned as `undefined`.
    pub fn allow_swf_version(&self, swf_version: u8) -> bool {
        let mask = VERSION_MASKS
            .get(usize::from(swf_version))
            .copied()
            .unwrap_or_default();
        (self.head().0 & mask) == 0
    }
}

impl fmt::Debug for Property<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Property")
            .field("data", &self.data())
            .field("getter", &self.getter())
            .field("setter", &self.setter())
            .field("attributes", &self.attributes())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn property_ids_skip_zero_on_wrap() {
        NEXT_PROPERTY_ID.with(|next| next.set(NonZeroU32::MAX));
        for id in [u32::MAX, 1, 2] {
            assert_eq!(PropertyId::next().0.get(), id);
        }
    }
}
