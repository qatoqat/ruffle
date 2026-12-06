//! Object representation for `flash.utils.Dictionary`

use crate::avm2::Error;
use crate::avm2::activation::Activation;
use crate::avm2::dynamic_map::{DynamicKey, DynamicMap};
use crate::avm2::object::script_object::ScriptObjectData;
use crate::avm2::object::{ClassObject, Object, TObject, WeakObject};
use crate::avm2::value::Value;
use crate::string::AvmString;
use core::fmt;
use gc_arena::barrier::unlock;
use gc_arena::lock::RefLock;
use gc_arena::{Collect, Finalization, Gc, GcWeak, Mutation};
use ruffle_common::utils::HasPrefixField;

/// A class instance allocator that allocates Dictionary objects.
pub fn dictionary_allocator<'gc>(
    class: ClassObject<'gc>,
    activation: &mut Activation<'_, 'gc>,
) -> Result<Object<'gc>, Error<'gc>> {
    let base = ScriptObjectData::new(class);

    Ok(DictionaryObject(Gc::new(
        activation.gc(),
        DictionaryObjectData {
            base,
            weak_entries: RefLock::new(None),
        },
    ))
    .into())
}

/// An object that allows associations between objects and values.
///
/// This is implemented by way of "object space", parallel to the property
/// space that ordinary properties live in. This space has no namespaces, and
/// keys are objects instead of strings.
#[derive(Clone, Collect, Copy)]
#[collect(no_drop)]
pub struct DictionaryObject<'gc>(pub Gc<'gc, DictionaryObjectData<'gc>>);

#[derive(Clone, Collect, Copy, Debug)]
#[collect(no_drop)]
pub struct DictionaryObjectWeak<'gc>(pub GcWeak<'gc, DictionaryObjectData<'gc>>);

impl fmt::Debug for DictionaryObject<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DictionaryObject")
            .field("ptr", &Gc::as_ptr(self.0))
            .finish()
    }
}

type WeakEntries<'gc> = DynamicMap<WeakObject<'gc>, Value<'gc>>;

#[derive(Clone, Collect, HasPrefixField)]
#[collect(no_drop)]
#[repr(C, align(8))]
pub struct DictionaryObjectData<'gc> {
    /// Base script object
    base: ScriptObjectData<'gc>,

    /// `new Dictionary(true)`: the entries whose keys are held weakly (see `is_weak_key`). The
    /// others are in `base`, as are all those of a dictionary with strong keys (`None` here).
    ///
    /// Values are strong, as in Flash: one that refers to its own key keeps the entry alive.
    weak_entries: RefLock<Option<Box<WeakEntries<'gc>>>>,
}

/// Enumeration lists `base`'s entries first, then the weak ones, at indices from here on.
const WEAK_INDEX: u32 = 1 << 30;

/// Whether a dictionary with weak keys holds this key weakly. Not the objects that Ruffle itself
/// only caches weakly, and makes again when they are next asked for: as weak keys, they would
/// vanish while content can still name them.
/// - Functions, for bound methods (`VTable::get_or_init_bound_method`).
/// - `Vector.<T>` classes (`ClassObject::drop_dead_applications`).
fn is_weak_key(key: Object<'_>) -> bool {
    match key {
        Object::FunctionObject(_) => false,
        Object::ClassObject(class) => class.inner_class_definition().param().is_none(),
        _ => true,
    }
}

impl<'gc> DictionaryObject<'gc> {
    pub fn downgrade(self) -> DictionaryObjectWeak<'gc> {
        DictionaryObjectWeak(Gc::downgrade(self.0))
    }

    pub fn has_weak_keys(self) -> bool {
        self.0.weak_entries.borrow().is_some()
    }

    /// Holds object keys weakly from now on (`new Dictionary(true)`).
    pub fn set_weak_keys(self, mc: &Mutation<'gc>) {
        // A subclass can set keys before it calls `super(true)`. avmplus gives the dictionary a
        // new, empty table there (`DictionaryObject::init`).
        *self.base().values_mut(mc) = Default::default();
        *unlock!(Gc::write(mc, self.0), DictionaryObjectData, weak_entries).borrow_mut() =
            Some(Default::default());
    }

    /// The number of weakly held keys (inspect tools).
    #[cfg(feature = "inspect")]
    pub fn weak_len(self) -> usize {
        self.0.weak_entries.borrow().as_ref().map_or(0, |e| e.len())
    }

    /// Runs `f` on the weak entries, if `key` belongs there.
    fn with_weak<R>(self, key: Object<'gc>, f: impl FnOnce(&WeakEntries<'gc>) -> R) -> Option<R> {
        let entries = self.0.weak_entries.borrow();
        entries.as_ref().filter(|_| is_weak_key(key)).map(|e| f(e))
    }

    /// Like `with_weak`, to change the entries.
    fn with_weak_mut<R>(
        self,
        mc: &Mutation<'gc>,
        key: Object<'gc>,
        f: impl FnOnce(&mut WeakEntries<'gc>) -> R,
    ) -> Option<R> {
        if !self.has_weak_keys() || !is_weak_key(key) {
            return None;
        }
        let write = unlock!(Gc::write(mc, self.0), DictionaryObjectData, weak_entries);
        write.borrow_mut().as_mut().map(|e| f(e))
    }

    /// Removes the entries whose keys this collection found dead (GC finalization).
    pub fn drop_dead_keys(self, fc: &Finalization<'gc>) {
        let dead: Vec<_> = match &*self.0.weak_entries.borrow() {
            Some(entries) => entries.keys().copied().filter(|k| k.is_dead(fc)).collect(),
            None => return,
        };
        if dead.is_empty() {
            return;
        }
        let write = unlock!(Gc::write(fc, self.0), DictionaryObjectData, weak_entries);
        if let Some(entries) = &mut *write.borrow_mut() {
            for key in &dead {
                entries.remove(key);
            }
        }
    }

    /// Retrieve a value in the dictionary's object space.
    pub fn get_property_by_object(self, name: Object<'gc>) -> Value<'gc> {
        self.with_weak(name, |e| e.get(&name.downgrade()).map(|p| p.value))
            .unwrap_or_else(|| {
                let base = self.base();
                let values = base.values()?;
                values.get(&DynamicKey::Object(name)).map(|p| p.value)
            })
            .unwrap_or(Value::Undefined)
    }

    /// Set a value in the dictionary's object space.
    pub fn set_property_by_object(self, name: Object<'gc>, value: Value<'gc>, mc: &Mutation<'gc>) {
        self.with_weak_mut(mc, name, |e| e.insert(name.downgrade(), value))
            .unwrap_or_else(|| {
                self.base()
                    .insert_value(mc, DynamicKey::Object(name), value)
            })
    }

    /// Delete a value from the dictionary's object space.
    pub fn delete_property_by_object(self, name: Object<'gc>, mc: &Mutation<'gc>) {
        self.with_weak_mut(mc, name, |e| e.remove(&name.downgrade()))
            .unwrap_or_else(|| self.base().values_mut(mc).remove(&DynamicKey::Object(name)));
    }

    pub fn has_property_by_object(self, name: Object<'gc>) -> bool {
        self.with_weak(name, |e| e.contains_key(&name.downgrade()))
            .unwrap_or_else(|| {
                self.base()
                    .values()
                    .is_some_and(|v| v.contains_key(&DynamicKey::Object(name)))
            })
    }

    /// The next weak entry after `last` (0 to start) whose key is alive.
    fn next_weak(self, mut last: usize, mc: &Mutation<'gc>) -> Option<usize> {
        let entries = self.0.weak_entries.borrow();
        let entries = entries.as_ref()?;
        loop {
            last = entries.next(last)?;
            if entries.key_at(last)?.upgrade(mc).is_some() {
                return Some(last);
            }
        }
    }
}

impl<'gc> TObject<'gc> for DictionaryObject<'gc> {
    fn gc_base(&self) -> Gc<'gc, ScriptObjectData<'gc>> {
        HasPrefixField::as_prefix_gc(self.0)
    }

    // Calling `setPropertyIsEnumerable` on a `Dictionary` has no effect -
    // stringified properties are always enumerable.
    fn set_local_property_is_enumerable(
        &self,
        _mc: &Mutation<'gc>,
        _name: AvmString<'gc>,
        _is_enumerable: bool,
    ) {
    }

    fn get_next_enumerant(
        self,
        last_index: u32,
        activation: &mut Activation<'_, 'gc>,
    ) -> Result<u32, Error<'gc>> {
        let last_weak = match last_index.checked_sub(WEAK_INDEX) {
            Some(last_weak) => last_weak,
            None => match self.base().get_next_enumerant(last_index) {
                0 => 0,
                next => return Ok(next),
            },
        };
        Ok(self
            .next_weak(last_weak as usize, activation.gc())
            .map_or(0, |next| WEAK_INDEX + next as u32))
    }

    fn get_enumerant_name(
        self,
        index: u32,
        activation: &mut Activation<'_, 'gc>,
    ) -> Result<Value<'gc>, Error<'gc>> {
        let name = match index.checked_sub(WEAK_INDEX) {
            Some(index) => self.0.weak_entries.borrow().as_ref().and_then(|e| {
                let key = e.key_at(index as usize)?.upgrade(activation.gc())?;
                Some(key.into())
            }),
            None => self.base().get_enumerant_name(index),
        };
        Ok(name.unwrap_or(Value::Null))
    }

    fn get_enumerant_value(
        self,
        index: u32,
        _activation: &mut Activation<'_, 'gc>,
    ) -> Result<Value<'gc>, Error<'gc>> {
        let value = match index.checked_sub(WEAK_INDEX) {
            Some(index) => {
                let entries = self.0.weak_entries.borrow();
                entries.as_ref().and_then(|e| e.value_at(index as usize))
            }
            None => self
                .base()
                .values()
                .and_then(|v| v.value_at(index as usize)),
        };
        Ok(value.unwrap_or(Value::Undefined))
    }
}
