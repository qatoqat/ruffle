use crate::avm1::Value;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error<'gc> {
    #[error("Prototype recursion limit has been exceeded")]
    PrototypeRecursionLimit,

    #[error("A script in this movie has taken too long to execute and has been terminated.")]
    ExecutionTimeout,

    #[error(
        "{0} levels of function recursion were exceeded in one action list. This is probably an infinite loop."
    )]
    FunctionRecursionLimit(u16),

    #[error(
        "66 levels of special recursion were exceeded in one action list. This is probably an infinite loop."
    )]
    SpecialRecursionLimit,

    #[error("Property recursion limit has been hit.")]
    PropertyRecursionLimit,

    #[error("Couldn't parse AVM1 bytecode")]
    InvalidBytecode(#[from] swf::error::Avm1ParseError),

    #[error("A script has thrown a custom error.")]
    ThrownValue(Value<'gc>),
}

impl Error<'_> {
    /// Whether script can catch this error with `try`/`catch`.
    pub fn is_catchable(&self) -> bool {
        matches!(self, Error::ThrownValue(_))
    }

    /// Whether this error stops all further AVM1 execution once it reaches the
    /// top of an action list (see `Avm1::handle_error`).
    ///
    /// Every new variant must be classified here.
    pub fn halts(&self) -> bool {
        match self {
            Error::ThrownValue(_) => false,
            Error::ExecutionTimeout => true,
            // Flash stops the movie. With `inexact` only this action list ends: one broken
            // handler (a friend's card in Club Penguin) otherwise froze the whole game. These
            // end quickly, unlike a timeout, so running into them again costs little.
            Error::PrototypeRecursionLimit
            | Error::FunctionRecursionLimit(_)
            | Error::SpecialRecursionLimit
            | Error::PropertyRecursionLimit
            | Error::InvalidBytecode(_) => cfg!(not(feature = "inexact")),
        }
    }
}

/// The result of a getter, setter or watcher call, with `PropertyRecursionLimit`
/// turned into `Ok(None)`.
///
/// Flash ignores that limit at virtual-property sites (for compatibility with SWF<7),
/// while every other error, catchable or halting, propagates.
pub fn ignore_property_recursion<'gc, T>(
    result: Result<T, Error<'gc>>,
) -> Result<Option<T>, Error<'gc>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(Error::PropertyRecursionLimit) => Ok(None),
        Err(e) => Err(e),
    }
}
