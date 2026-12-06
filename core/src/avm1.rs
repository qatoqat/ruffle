//! ActionScript Virtual Machine 1 (AS1 & AS2) support.

#![warn(
    clippy::allow_attributes,
    clippy::allow_attributes_without_reason,
    clippy::let_underscore_must_use,
    clippy::unwrap_used,
    clippy::manual_let_else
)]
// clippy::needless_pass_by_ref_mut is helpful, but right now there are too many instances of it.
// clippy::get_first is good in theory, but natives read their arguments as
// `args.get(0)`, `args.get(1)`, ...; `first()` for the first one would be less consistent.
#![expect(
    clippy::needless_pass_by_ref_mut,
    clippy::get_first,
    reason = "see the comment above"
)]

#[cfg(test)]
#[macro_use]
mod test_utils;

#[macro_use]
mod function;
#[macro_use]
mod property_decl;
#[macro_use]
mod str_enum;

mod activation;
mod amf;
mod callable_value;
mod clamp;
mod error;
mod flv;
mod fscommand;
pub(crate) mod globals;
mod object;
// object_reference.rs is owned by another branch (exp-avm1-name-lookups); its one `#[allow]`
// becomes the `?` clippy asks for once that branch merges.
#[expect(
    clippy::allow_attributes,
    clippy::allow_attributes_without_reason,
    reason = "see the comment above"
)]
mod object_reference;
pub use object_reference::MovieClipReference;
mod parameters;
mod property;
pub(crate) mod property_map;
mod runtime;
mod scope;
mod scratch;
mod value;
mod xml;

pub use activation::{Activation, ActivationIdentifier};
pub use error::Error;
pub use flv::FlvValueAvm1Ext;
pub use function::ExecutionReason;
pub use globals::array::ArrayBuilder;
pub use globals::context_menu::make_context_menu_state;
pub use globals::sound::start as start_sound;
pub use object::{NativeObject, Object, ObjectHandle, ObjectPtr};
pub use property::Attribute;
pub use property_map::PropertyMap;
use ruffle_common::avm_string::AvmString;
use ruffle_wstr::WStr;
pub use runtime::Avm1;
pub use value::Value;

#[macro_export]
macro_rules! avm_warn {
    ($activation: ident, $($arg:tt)*) => (
        tracing::warn!($($arg)*)
    )
}

#[macro_export]
macro_rules! avm_error {
    ($activation: ident, $($arg:tt)*) => (
        tracing::error!($($arg)*)
    )
}

#[macro_export]
macro_rules! avm1_stub {
    ($activation: ident, $class: expr) => {{
        #[cfg_attr(
            feature = "known_stubs",
            linkme::distributed_slice($crate::stub::KNOWN_STUBS)
        )]
        static STUB: $crate::stub::Stub = $crate::stub::Stub::Avm1Constructor { class: $class };
        $activation.context.stub_tracker.encounter(&STUB);
    }};
    ($activation: ident, $class: expr, $method: expr) => {{
        #[cfg_attr(
            feature = "known_stubs",
            linkme::distributed_slice($crate::stub::KNOWN_STUBS)
        )]
        static STUB: $crate::stub::Stub = $crate::stub::Stub::Avm1Method {
            class: $class,
            method: $method,
            specifics: None,
        };
        $activation.context.stub_tracker.encounter(&STUB);
    }};
    ($activation: ident, $class: expr, $method: expr, $specifics: expr) => {{
        #[cfg_attr(
            feature = "known_stubs",
            linkme::distributed_slice($crate::stub::KNOWN_STUBS)
        )]
        static STUB: $crate::stub::Stub = $crate::stub::Stub::Avm1Method {
            class: $class,
            method: $method,
            specifics: Some($specifics),
        };
        $activation.context.stub_tracker.encounter(&STUB);
    }};
}

pub trait Avm1StrRepresentable: Sized {
    fn from_avm1_str(s: &WStr) -> Option<Self>;

    fn as_avm1_str<'gc>(
        &self,
        context: &impl crate::string::HasStringContext<'gc>,
    ) -> AvmString<'gc>;
}
