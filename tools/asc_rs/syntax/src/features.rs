// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `Features.java` (macromedia.asc.embedding.avmplus): dialect, target and
//! language-feature switches. Owner: WP D4.
//!
//! In Java these are mutable `static` fields, set once by `Features`'
//! static initialiser from the `ES4`/`E4X`/`AS3`/`ES3` system properties.
//! asc is never run with those properties, so the initialiser always takes
//! the `!ES4 && !AS3` branch (`AS3 = E4X = true`), then `AS3` sets `ES4`, and
//! the `ES4`, `AS3` and `E4X` blocks run in that order. The resulting values
//! are constants here; the order of the blocks only matters for the two
//! flags that `AS3`/`ES4` explicitly reset to `false` (`HAS_HASHPRAGMAS`,
//! `HAS_CONSTPARAMETERS`).
//!
//! `FUTURE_ABC` is the only flag asc writes after start-up (`-abcfuture` in
//! Main and ScriptCompiler); nothing reads it, so it lives in the drivers'
//! options and has no constant here. `COMPILE_TIME_IF_KEYWORD` belongs with
//! `COMPILE_TIME_IF` (`false`) and is unreachable.

// ---- Dialect selection (static initialiser, no system properties) ----

/// `Features.ES4` (set because `AS3` is set).
pub const ES4: bool = true;
/// `Features.E4X`
pub const E4X: bool = true;
/// `Features.AS3` (the default when neither `ES4` nor `AS3` is given).
pub const AS3: bool = true;
/// `Features.ES3` (documentation only).
pub const ES3: bool = false;

// ---- Embedding switches (field initialisers; never changed) ----

/// `LOOKUP_LEXICAL_REFERENCES`
pub const LOOKUP_LEXICAL_REFERENCES: bool = false;
/// `SPECIAL_FUNCTION_SYNTAX` (NodeFactory post-processing).
pub const SPECIAL_FUNCTION_SYNTAX: bool = false;
/// `TRANSLATE_COMPOUND_NAMES` (package names as compound names).
pub const TRANSLATE_COMPOUND_NAMES: bool = true;
/// `COMPILE_TIME_IF`
pub const COMPILE_TIME_IF: bool = false;
/// `KEEP_GLOBAL_THIS_EXPLICIT`
pub const KEEP_GLOBAL_THIS_EXPLICIT: bool = false;
/// `NO_NESTED_FUNCTIONS`
pub const NO_NESTED_FUNCTIONS: bool = false;
/// `DUPLICATE_FUNCTION_NAME_ERROR`
pub const DUPLICATE_FUNCTION_NAME_ERROR: bool = false;
/// `IDENTIFIER_EVAL_PROLOG`
pub const IDENTIFIER_EVAL_PROLOG: bool = true;
/// `IDENTIFIER_EVAL_EPILOG`
pub const IDENTIFIER_EVAL_EPILOG: bool = true;
/// `PASS_ESCAPES_TO_BACKEND` (InputBuffer string escapes).
pub const PASS_ESCAPES_TO_BACKEND: bool = false;
/// `USE_DEFINED_NAME_AS_INTERNAL_NAME` (NodeFactory function names).
pub const USE_DEFINED_NAME_AS_INTERNAL_NAME: bool = false;
/// `DONT_SET_FUNCTIONS_EXPRESSIONS`
pub const DONT_SET_FUNCTIONS_EXPRESSIONS: bool = false;
/// `USE_STATIC_SEMANTICS` (the live switch is `Statics::use_static_semantics`).
pub const USE_STATIC_SEMANTICS: bool = false;

// ---- Language features (final values after the static initialiser) ----

/// `HAS_NONIDENTFIELDNAMES` (ES4, AS3)
pub const HAS_NONIDENTFIELDNAMES: bool = true;
/// `HAS_QUALIFIEDIDENTIFIERS` (ES4, AS3, E4X)
pub const HAS_QUALIFIEDIDENTIFIERS: bool = true;
/// `HAS_DESCENDOPERATORS` (E4X)
pub const HAS_DESCENDOPERATORS: bool = true;
/// `HAS_FILTEROPERATORS` (E4X)
pub const HAS_FILTEROPERATORS: bool = true;
/// `HAS_ATTRIBUTEIDENTIFIERS` (E4X)
pub const HAS_ATTRIBUTEIDENTIFIERS: bool = true;
/// `HAS_WILDCARDSELECTOR` (AS3, E4X)
pub const HAS_WILDCARDSELECTOR: bool = true;
/// `HAS_XMLLITERALS` (E4X)
pub const HAS_XMLLITERALS: bool = true;
/// `HAS_EXPRESSIONQUALIFIEDIDS` (ES4)
pub const HAS_EXPRESSIONQUALIFIEDIDS: bool = true;
/// `HAS_REGULAREXPRESSIONS` (ES4, AS3)
pub const HAS_REGULAREXPRESSIONS: bool = true;
/// `HAS_ACCESSSPECIFIERS` (ES4, AS3)
pub const HAS_ACCESSSPECIFIERS: bool = true;
/// `HAS_SUPEREXPRESSIONS` (ES4, AS3)
pub const HAS_SUPEREXPRESSIONS: bool = true;
/// `HAS_RESTPARAMETERS` (ES4)
pub const HAS_RESTPARAMETERS: bool = true;
/// `HAS_ISOPERATOR` (ES4, AS3)
pub const HAS_ISOPERATOR: bool = true;
/// `HAS_ASOPERATOR` (ES4, AS3)
pub const HAS_ASOPERATOR: bool = true;
/// `HAS_STRICTNOTEQUALS` (ES4, AS3)
pub const HAS_STRICTNOTEQUALS: bool = true;
/// `HAS_LOGICALASSIGNMENT` (ES4)
pub const HAS_LOGICALASSIGNMENT: bool = true;
/// `HAS_SUPERSTATEMENTS` (ES4)
pub const HAS_SUPERSTATEMENTS: bool = true;
/// `HAS_ATTRIBUTES` (ES4, AS3)
pub const HAS_ATTRIBUTES: bool = true;
/// `HAS_SQUAREBRACKETATTRS` (AS3)
pub const HAS_SQUAREBRACKETATTRS: bool = true;
/// `HAS_LABELEDSTATEMENTS` (ES4, AS3)
pub const HAS_LABELEDSTATEMENTS: bool = true;
/// `HAS_INCLUDEDIRECTIVES` (ES4, AS3)
pub const HAS_INCLUDEDIRECTIVES: bool = true;
/// `HAS_IMPORTDIRECTIVES` (ES4, AS3)
pub const HAS_IMPORTDIRECTIVES: bool = true;
/// `HAS_USEDIRECTIVES` (ES4, E4X)
pub const HAS_USEDIRECTIVES: bool = true;
/// `HAS_HASHPRAGMAS`: the AS3 block sets it to `false` (Scanner `#` pragmas off).
pub const HAS_HASHPRAGMAS: bool = false;
/// `HAS_CONSTVARIABLES` (ES4)
pub const HAS_CONSTVARIABLES: bool = true;
/// `HAS_CONSTPARAMETERS`: the ES4 block sets it to `false`.
pub const HAS_CONSTPARAMETERS: bool = false;
/// `HAS_CLASSDEFINITIONS` (ES4, AS3)
pub const HAS_CLASSDEFINITIONS: bool = true;
/// `HAS_COMPOUNDCLASSNAMES` (AS3)
pub const HAS_COMPOUNDCLASSNAMES: bool = true;
/// `HAS_INTERFACEDEFINITIONS` (AS3)
pub const HAS_INTERFACEDEFINITIONS: bool = true;
/// `HAS_NAMESPACEDEFINITIONS` (ES4, E4X)
pub const HAS_NAMESPACEDEFINITIONS: bool = true;
/// `HAS_TYPEDIDENTIFIERS` (ES4, AS3)
pub const HAS_TYPEDIDENTIFIERS: bool = true;
/// `HAS_ACCESSORDEFINITIONS` (ES4, AS3)
pub const HAS_ACCESSORDEFINITIONS: bool = true;
/// `HAS_PACKAGEDEFINITIONS` (ES4, AS3)
pub const HAS_PACKAGEDEFINITIONS: bool = true;
/// `HAS_RUNTIMECOMPILES` (ES4)
pub const HAS_RUNTIMECOMPILES: bool = true;

// ---- Dialects and targets (`static final`) ----

/// `DIALECT_ES3`: `Statics::dialect` default (`Context.dialect(int)`).
pub const DIALECT_ES3: i32 = 9;
/// `DIALECT_AS3`
pub const DIALECT_AS3: i32 = 10;

/// `TARGET_AVM1`: the Flash 9 VM (`Statics::abc_version`).
pub const TARGET_AVM1: i32 = 0;
/// `TARGET_AVM2`: the Flash 10 VM, the default target of Main and
/// ScriptCompiler.
pub const TARGET_AVM2: i32 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    /// The flags that are not simply `true`: these are the ones the order of
    /// the static initialiser's blocks decides.
    #[test]
    fn initialiser_outcome() {
        const { assert!(ES4 && AS3 && E4X && !ES3) };
        const { assert!(!HAS_HASHPRAGMAS && !HAS_CONSTPARAMETERS) };
        const { assert!(HAS_LOGICALASSIGNMENT && HAS_RESTPARAMETERS && HAS_EXPRESSIONQUALIFIEDIDS) };
        const { assert!(TARGET_AVM1 < TARGET_AVM2 && DIALECT_ES3 < DIALECT_AS3) };
    }
}
