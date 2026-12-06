// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of MetaData.java (+ MetaDataEvaluator.KeylessValue/KeyValuePair)
//!
//! `[Name(key="value", "keyless")]` metadata, stored in `Sema::metadata` so
//! slots do not point back into the AST. Owner: WP D4 (model), E (evaluator).

use crate::idx::Atom;

/// A metadata argument: `MetaDataEvaluator.KeylessValue` /
/// `MetaDataEvaluator.KeyValuePair` (the `Value[]` elements of `MetaData`).
/// Both strings are interned in Java.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum MetaValue {
    /// `KeylessValue.obj`
    Keyless(Atom),
    /// `KeyValuePair.key`, `KeyValuePair.obj`
    KeyValue { key: Atom, obj: Atom },
    /// A `null` element: MetaDataEvaluator stores the `null` that an invalid
    /// argument evaluates to, after reporting `kError_InvalidMetaData`
    /// (MetaDataEvaluator.java:136–141), so `count()` still includes it.
    Null,
}

/// Java `MetaData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MetaData {
    /// `MetaData.id` (`null` until set)
    pub id: Option<Atom>,
    /// `MetaData.values` (`null` = no arguments)
    pub values: Option<Vec<MetaValue>>,
}

impl MetaData {
    // java: MetaData.java:32 MetaData()
    pub fn new() -> Self {
        Self::default()
    }

    /// The value of the first `key=value` argument with this key.
    // java: MetaData.java:38 getValue(String)
    pub fn get_value(&self, key: Atom) -> Option<Atom> {
        self.values.iter().flatten().find_map(|v| match *v {
            MetaValue::KeyValue { key: k, obj } if k == key => Some(obj),
            _ => None,
        })
    }

    /// The value of argument `index` (keyless or keyed); `None` for a
    /// [`MetaValue::Null`] element, as in Java. Out of range is a Java
    /// `ArrayIndexOutOfBoundsException` (ICE).
    // java: MetaData.java:53 getValue(int)
    pub fn value_at(&self, index: usize) -> Option<Atom> {
        match self.values.as_deref().and_then(|v| v.get(index)) {
            Some(MetaValue::Keyless(obj) | MetaValue::KeyValue { obj, .. }) => Some(*obj),
            Some(MetaValue::Null) => None,
            None => panic!("asc: MetaData.getValue({index}) out of bounds"),
        }
    }

    /// [`MetaData::value_at`] for callers that dereference the result
    /// (every Java caller but `apiVersionsOfSlot`'s `parseInt`): a `null`
    /// element is the Java `NullPointerException` at the call site (ICE).
    // java: MetaData.java:53 getValue(int)
    pub fn get_value_at(&self, index: usize) -> Atom {
        self.value_at(index)
            .unwrap_or_else(|| panic!("asc: MetaData.getValue({index}) is null (Java NPE)"))
    }

    // java: MetaData.java:73 count()
    pub fn count(&self) -> usize {
        self.values.as_ref().map_or(0, Vec::len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::idx::Interner;

    #[test]
    fn keyed_and_positional_values() {
        let mut a = Interner::new();
        let (k, v, w) = (a.intern("name"), a.intern("x"), a.intern("y"));
        let md = MetaData {
            id: Some(a.intern("Event")),
            values: Some(vec![
                MetaValue::Keyless(w),
                MetaValue::KeyValue { key: k, obj: v },
            ]),
        };
        assert_eq!(md.count(), 2);
        assert_eq!(md.get_value(k), Some(v));
        assert_eq!(md.get_value(w), None);
        assert_eq!((md.get_value_at(0), md.get_value_at(1)), (w, v));
        assert_eq!(MetaData::new().count(), 0);
        assert_eq!(MetaData::new().get_value(k), None);
    }

    #[test]
    fn null_element_counts_but_has_no_value() {
        let mut a = Interner::new();
        let k = a.intern("k");
        let md = MetaData {
            id: Some(a.intern("Foo")),
            values: Some(vec![
                MetaValue::Null,
                MetaValue::KeyValue { key: k, obj: k },
            ]),
        };
        assert_eq!(md.count(), 2);
        assert_eq!(md.value_at(0), None);
        assert_eq!(md.value_at(1), Some(k));
        assert_eq!(md.get_value(k), Some(k));
    }

    #[test]
    #[should_panic(expected = "out of bounds")]
    fn out_of_bounds_is_an_ice() {
        MetaData::new().value_at(0);
    }
}
