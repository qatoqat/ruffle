// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of the well-known objects of ObjectValue.java (statics) and ContextStatics.java (`_xxxType` caches)
//!
//! Two groups (DESIGN.md §2.10 "Statics"):
//! - the `ObjectValue` statics (`undefinedValue`, `nullValue`, the attribute
//!   marker objects, …), created eagerly by [`Builtins::new`] exactly as
//!   `ObjectValue.init()` does; they allocate no slot ids;
//! - the `ContextStatics` caches behind `cx.publicNamespace()`,
//!   `cx.noType()`, `cx.booleanType()`, …, created **lazily, on first
//!   call**, by the `Cx` accessors. Their creation runs builders that
//!   allocate slot ids and disp ids, so the first-call order is
//!   byte-deciding (GlobalBuilder.build forces it). Hence `Option`s.
//!
//! ORDERING: mirrors ObjectValue.init() and the lazy Context.xxxType()
//! accessors; do not reorder. Owner of the lazy creation: WP D2.

use crate::idx::{IndexVec, Interner, ObjId};
use crate::namespace::{NsId, NsKind, new_namespace_value};
use crate::types::TypeId;
use crate::value::{ObjKind, ObjectValue};

/// Well-known objects of one session.
#[derive(Clone, Debug)]
pub struct Builtins {
    // ---- ObjectValue statics (eager, ObjectValue.init() order) ----
    /// `ObjectValue.undefinedValue`
    pub undefined: ObjId,
    /// `ObjectValue.nullValue`
    pub null: ObjId,
    /// `ObjectValue.enumerableNamespace` (a plain object, not a namespace)
    pub enumerable_namespace: ObjId,
    /// `ObjectValue.labelNamespace` (private, name `"label namespace"`)
    pub label_namespace: NsId,
    /// `ObjectValue.loopLabelNamespace` (private, name `"loop label namespace name"`)
    pub loop_label_namespace: NsId,
    /// `ObjectValue.objectPrototype`
    pub object_prototype: ObjId,
    /// `ObjectValue.internalNamespace` (a plain object)
    pub internal_namespace: ObjId,
    /// `ObjectValue.intrinsicAttribute`
    pub intrinsic_attribute: ObjId,
    /// `ObjectValue.intrinsicNamespace`
    pub intrinsic_namespace: ObjId,
    /// `ObjectValue.staticAttribute`
    pub static_attribute: ObjId,
    /// `ObjectValue.dynamicAttribute`
    pub dynamic_attribute: ObjId,
    /// `ObjectValue.finalAttribute`
    pub final_attribute: ObjId,
    /// `ObjectValue.virtualAttribute`
    pub virtual_attribute: ObjId,
    /// `ObjectValue.overrideAttribute`
    pub override_attribute: ObjId,
    /// `ObjectValue.nativeAttribute`
    pub native_attribute: ObjId,

    // ---- ContextStatics caches (lazy, see module docs) ----
    /// `_publicNamespace`
    pub public_namespace: Option<NsId>,
    /// `_AS3Namespace`
    pub as3_namespace: Option<NsId>,
    /// `_anyNamespace`
    pub any_namespace: Option<NsId>,
    /// `_noType` (`*`)
    pub no_type: Option<TypeId>,
    /// `_objectType`
    pub object_type: Option<TypeId>,
    /// `_arrayType`
    pub array_type: Option<TypeId>,
    /// `_voidType`
    pub void_type: Option<TypeId>,
    /// `_nullType`
    pub null_type: Option<TypeId>,
    /// `_booleanType`
    pub boolean_type: Option<TypeId>,
    /// `_stringType`
    pub string_type: Option<TypeId>,
    /// `_typeType` (`Class`)
    pub type_type: Option<TypeId>,
    /// `_functionType`
    pub function_type: Option<TypeId>,
    /// `_intType`
    pub int_type: Option<TypeId>,
    /// `_uintType`
    pub uint_type: Option<TypeId>,
    /// `_doubleType`
    pub double_type: Option<TypeId>,
    /// `_numberType`
    pub number_type: Option<TypeId>,
    /// `_decimalType` (only with `es4_numerics`; unsupported)
    pub decimal_type: Option<TypeId>,
    /// `_xmlType`
    pub xml_type: Option<TypeId>,
    /// `_xmlListType`
    pub xml_list_type: Option<TypeId>,
    /// `_regExpType`
    pub reg_exp_type: Option<TypeId>,
    /// `_vectorType`
    pub vector_type: Option<TypeId>,
    /// `_vectorObjType` (`Vector.<*>`)
    pub vector_obj_type: Option<TypeId>,
    /// `_booleanTrue`
    pub boolean_true: Option<ObjId>,
    /// `_booleanFalse`
    pub boolean_false: Option<ObjId>,
}

impl Builtins {
    /// `ObjectValue.init()`: allocate the static objects in Java order.
    // java: ObjectValue.java:93 init()
    pub fn new(objects: &mut IndexVec<ObjId, ObjectValue>, atoms: &mut Interner) -> Self {
        let mut plain = || objects.push(ObjectValue::new(ObjKind::Plain));
        let undefined = plain();
        let null = plain();
        let enumerable_namespace = plain();

        let mut label = new_namespace_value(NsKind::Private);
        label.name = atoms.intern("label namespace");
        let label_namespace = NsId(objects.push(label));
        let mut loop_label = new_namespace_value(NsKind::Private);
        loop_label.name = atoms.intern("loop label namespace name");
        let loop_label_namespace = NsId(objects.push(loop_label));

        let mut plain = || objects.push(ObjectValue::new(ObjKind::Plain));
        Builtins {
            undefined,
            null,
            enumerable_namespace,
            label_namespace,
            loop_label_namespace,
            object_prototype: plain(),
            internal_namespace: plain(),
            intrinsic_attribute: plain(),
            intrinsic_namespace: plain(),
            static_attribute: plain(),
            dynamic_attribute: plain(),
            final_attribute: plain(),
            virtual_attribute: plain(),
            override_attribute: plain(),
            native_attribute: plain(),
            public_namespace: None,
            as3_namespace: None,
            any_namespace: None,
            no_type: None,
            object_type: None,
            array_type: None,
            void_type: None,
            null_type: None,
            boolean_type: None,
            string_type: None,
            type_type: None,
            function_type: None,
            int_type: None,
            uint_type: None,
            double_type: None,
            number_type: None,
            decimal_type: None,
            xml_type: None,
            xml_list_type: None,
            reg_exp_type: None,
            vector_type: None,
            vector_obj_type: None,
            boolean_true: None,
            boolean_false: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_order_and_label_namespaces() {
        let mut objects = IndexVec::new();
        let mut atoms = Interner::new();
        let b = Builtins::new(&mut objects, &mut atoms);
        assert_eq!(objects.len(), 15);
        assert!(b.undefined < b.null && b.null < b.enumerable_namespace);
        assert!(b.label_namespace.obj() < b.loop_label_namespace.obj());
        assert!(b.loop_label_namespace.obj() < b.object_prototype);
        assert!(
            b.virtual_attribute < b.override_attribute && b.override_attribute < b.native_attribute
        );
        let label = &objects[b.label_namespace.obj()];
        assert_eq!(atoms.str(label.name), "label namespace");
        assert_eq!(label.ns_data().map(|n| n.ns_kind), Some(NsKind::Private));
        assert_eq!(objects[b.undefined].method_info, -1);
    }
}
