pub use crate::avm2::object::dictionary_allocator;

use crate::avm2::Error;
use crate::avm2::activation::Activation;
use crate::avm2::function::FunctionArgs;
use crate::avm2::value::Value;

/// `new Dictionary(true)`: object keys are held weakly (see `DictionaryObject`).
pub fn set_weak_keys<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    if let Some(dict) = this.as_object().and_then(|o| o.as_dictionary_object()) {
        // (A subclass may call `super(true)` more than once.)
        if !dict.has_weak_keys() {
            dict.set_weak_keys(activation.gc());
            activation.avm2().weak_key_dicts.push(dict.downgrade());
        }
    }
    Ok(Value::Undefined)
}
