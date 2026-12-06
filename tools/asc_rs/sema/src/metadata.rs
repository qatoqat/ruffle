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

    /// The value of argument `index` (keyless or keyed). Out of range is a
    /// Java `ArrayIndexOutOfBoundsException` (ICE).
    // java: MetaData.java:53 getValue(int)
    pub fn get_value_at(&self, index: usize) -> Atom {
        match self.values.as_deref().and_then(|v| v.get(index)) {
            Some(MetaValue::Keyless(obj) | MetaValue::KeyValue { obj, .. }) => *obj,
            None => panic!("asc: MetaData.getValue({index}) out of bounds"),
        }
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
    }
}
