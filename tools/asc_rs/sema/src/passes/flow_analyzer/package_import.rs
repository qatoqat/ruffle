// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (package import)
//!
//! Owner: WP F5. The `evaluate` arms for `PackageDefinitionNode`, `PackageNameNode`, `PackageIdentifiersNode`, `IncludeDirectiveNode`, `ImportNode`, `ImportDirectiveNode`, `PragmaNode`, `UsePrecisionNode`, `UseNumericNode`, `UseRoundingNode`, `PragmaExpressionNode`.

use asc_syntax::ast::{
    Import, ImportDirective, IncludeDirective, LiteralString, PackageDefinition,
    PackageIdentifiers, PackageName, Pragma, UseNumeric, UsePrecision, UseRounding, query,
};
use asc_syntax::token::TokenKind;

use crate::Cx;
use crate::builder;
use crate::diag::ErrorCode;
use crate::idx::{Atom, NodeId};
use crate::namespace::NsKind;
use crate::object;
use crate::passes::{super_ctx, this_ctx};
use crate::reference;
use crate::value::{QName, Value};

use super::FlowAnalyzer;
use super::inherit::inherit_slots;
use super::namespaces::{node_imported_names, toplevel_pkgdef};
use super::program::switch_to_node_cx;

impl FlowAnalyzer {
    /// Package definitions are visited three times: first (from the
    /// program, before its statements) to create the package namespaces,
    /// then as the start and end markers around the package body, to open
    /// and close the package's namespaces.
    // java: FlowAnalyzer.java:2895 evaluate(Context, PackageDefinitionNode)
    pub fn package_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // switch to original context
        let saved = switch_to_node_cx(cx, id);
        self.package_definition_in_cx(cx, id);
        cx.file = saved;
        None
    }

    /// The body of [`FlowAnalyzer::package_definition`], in the node's context.
    // java: FlowAnalyzer.java:2895 evaluate(Context, PackageDefinitionNode) (after `Context cx = node.cx`)
    fn package_definition_in_cx(&mut self, cx: &mut Cx, id: NodeId) {
        let p = cx.ast.get::<PackageDefinition>(id);
        let (public_namespace, in_this_pkg, name, r#ref) =
            (p.public_namespace, p.in_this_pkg, p.name, p.r#ref);

        if let Some(public) = public_namespace
            && !in_this_pkg
        {
            self.open_package(cx, id, public);
        } else if public_namespace.is_some() {
            self.close_package(cx, id);
        } else {
            if self.es.doing_package && self.import_context.last() != Some(&true) {
                let pos = query::pos(cx.ast, id);
                cx.error(pos, ErrorCode::NestedPackage, &[]);
                return;
            }

            let r = match r#ref {
                Some(r) => r,
                None => {
                    let name = name.expect("asc: NPE: PackageDefinitionNode.name");
                    let r = self
                        .eval(cx, name)
                        .map(|v| {
                            v.as_ref()
                                .expect("asc: ClassCastException: package name is not a reference")
                        })
                        .expect("asc: NPE: package name has no value");
                    cx.ast.get_mut::<PackageDefinition>(id).r#ref = Some(r);
                    r
                }
            };

            let ref_name = cx.sema.refs[r].name;
            let public = cx.get_namespace(ref_name, NsKind::Public);
            object::set_package(cx.sema, public.obj(), true);

            let internal = cx.get_namespace(ref_name, NsKind::Internal);
            let p = cx.ast.get_mut::<PackageDefinition>(id);
            p.public_namespace = Some(public.obj());
            p.internal_namespace = Some(internal.obj());
            let (used, used_def) = (p.used_namespaces, p.used_def_namespaces);

            let local = self
                .local_file_namespace
                .expect("asc: NPE: local_file_namespace before the program")
                .obj();
            cx.ast.ns_lists[used].push(local);
            cx.ast.ns_lists[used_def].push(local);

            let cx_public = cx.public_namespace();
            cx.ast.ns_lists[used].push(cx_public.obj());
            cx.ast.ns_lists[used_def].push(cx_public.obj());

            if cx_public != public {
                cx.ast.ns_lists[used].push(public.obj());
                cx.ast.ns_lists[used_def].push(public.obj());
            }
            cx.ast.ns_lists[used].push(internal.obj());
            cx.ast.ns_lists[used_def].push(internal.obj());
        }
    }

    /// The start marker of the package body: the package's namespaces
    /// become current.
    // java: FlowAnalyzer.java:2937 evaluate(Context, PackageDefinitionNode) (!node.in_this_pkg)
    fn open_package(&mut self, cx: &mut Cx, id: NodeId, public: crate::idx::ObjId) {
        cx.ast.get_mut::<PackageDefinition>(id).in_this_pkg = true;

        self.this_contexts.push(this_ctx::PACKAGE_THIS);
        self.super_context.push(super_ctx::SUPER_ERROR);
        self.strict_context.push(true);

        let p = cx.ast.get::<PackageDefinition>(id);
        let (internal, used, used_def) = (
            p.internal_namespace,
            p.used_namespaces,
            p.used_def_namespaces,
        );
        let public = cx.sema.as_ns(public);
        let internal = cx
            .sema
            .as_ns(internal.expect("asc: NPE: PackageDefinitionNode.internalNamespace"));
        self.public_namespaces.push(public);
        self.default_namespaces.push(internal);

        self.usednamespaces_sets.push(used);
        self.used_def_namespaces_sets.push(used_def);
        let imported = node_imported_names(cx, id);
        self.importednames_sets.push(imported);
    }

    /// The end marker of the package body.
    // java: FlowAnalyzer.java:2952 evaluate(Context, PackageDefinitionNode) (node.in_this_pkg)
    fn close_package(&mut self, cx: &mut Cx, id: NodeId) {
        cx.ast.get_mut::<PackageDefinition>(id).in_this_pkg = false;

        self.this_contexts.pop();
        self.super_context.pop();
        self.strict_context.pop();

        self.usednamespaces_sets.pop();
        self.used_def_namespaces_sets.pop();
        self.importednames_sets.pop();
        self.default_namespaces.pop();
        self.public_namespaces.pop();
    }

    // java: FlowAnalyzer.java:2974 evaluate(Context, PackageNameNode)
    pub fn package_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pid = cx
            .ast
            .get::<PackageName>(id)
            .id
            .expect("asc: NPE: PackageNameNode.id");
        self.eval(cx, pid)
    }

    /// A reference named after the package (`pkg_part`); the qualifier is
    /// set by the caller.
    // java: FlowAnalyzer.java:2979 evaluate(Context, PackageIdentifiersNode)
    pub fn package_identifiers(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let public = cx.public_namespace();
        let r = reference::new_single_ns(cx, None, Atom::EMPTY, public, TokenKind::Get as i32);

        // qualifier gets set by caller
        let pos = query::pos(cx.ast, id);
        let name = cx
            .ast
            .get::<PackageIdentifiers>(id)
            .pkg_part
            .expect("asc: NPE: PackageIdentifiersNode.pkg_part");
        let rv = &mut cx.sema.refs[r];
        rv.src_position = pos as i32;
        rv.name = name;
        Some(Value::Ref(r))
    }

    /// The opening directive of an included file switches the context to
    /// the included file's; the closing one switches back.
    // java: FlowAnalyzer.java:5547 evaluate(Context, IncludeDirectiveNode)
    pub fn include_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let IncludeDirective {
            cx: include_cx,
            in_this_include,
            ..
        } = *cx.ast.get::<IncludeDirective>(id);
        if !in_this_include {
            cx.ast.get_mut::<IncludeDirective>(id).in_this_include = true;
            // DANGER (Java): it may not be obvious that we are setting the
            // context of the outer statementlistnode here
            let prev = cx.enter_file(include_cx);
            self.include_prev_cx.push(prev);
        } else {
            cx.ast.get_mut::<IncludeDirective>(id).in_this_include = false;
            // restore prevailing context
            let prev = self
                .include_prev_cx
                .pop()
                .expect("asc: NPE: IncludeDirectiveNode.prev_cx");
            cx.leave_file(prev);
        }
        None
    }

    /// Copies the definitions of an imported program into the current scope.
    // java: FlowAnalyzer.java:5569 evaluate(Context, ImportNode)
    pub fn import(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let Import { filespec, program } = *cx.ast.get::<Import>(id);
        let baseobj = cx
            .ast
            .get::<asc_syntax::ast::Program>(program.expect("asc: NPE: ImportNode.program"))
            .frame
            .expect("asc: NPE: imported program without a frame");

        let obj = cx.scope();
        let spec = cx
            .ast
            .get::<LiteralString>(filespec.expect("asc: NPE: ImportNode.filespec"))
            .value;
        let public = cx.public_namespace();
        let qname = QName::new(Some(public), spec);
        let bui = cx.sema.new_builder(builder::import::new(qname));

        inherit_slots(cx, baseobj, obj, bui, false);
        None
    }

    // java: FlowAnalyzer.java:5722 evaluate(Context, ImportDirectiveNode)
    pub fn import_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let saved = switch_to_node_cx(cx, id);
        self.import_directive_in_cx(cx, id);
        cx.file = saved;
        None
    }

    /// The body of [`FlowAnalyzer::import_directive`], in the node's context.
    // java: FlowAnalyzer.java:5722 evaluate(Context, ImportDirectiveNode) (after `Context cx = node.cx`)
    fn import_directive_in_cx(&mut self, cx: &mut Cx, id: NodeId) {
        let ImportDirective { def, name, .. } = *cx.ast.get::<ImportDirective>(id);
        let Some(name) = name else { return };
        let val = self.eval(cx, name);
        let Some(r) = val.and_then(Value::as_ref) else {
            let pos = query::pos(cx.ast, name);
            cx.error(pos, ErrorCode::UnknownNamespace, &[]);
            return;
        };

        let ref_name = cx.sema.refs[r].name;
        let is_package = cx.is_namespace(ref_name) && {
            let ns = cx.get_namespace(ref_name, NsKind::Public);
            object::is_package(cx.sema, ns.obj())
        };
        if !is_package {
            let set = *self
                .package_unresolved_sets
                .last()
                .expect("asc: NPE: no package_unresolved set");
            cx.ast.ref_sets[set].insert(r);
        }

        let pkg_name = ref_name;
        let pid = cx
            .ast
            .get::<PackageName>(name)
            .id
            .expect("asc: NPE: PackageNameNode.id");
        let def_name = cx
            .ast
            .get::<PackageIdentifiers>(pid)
            .def_part
            .expect("asc: NPE: PackageIdentifiersNode.def_part");
        let pkgdef = toplevel_pkgdef(cx, def.pkgdef);
        if def_name != Atom::EMPTY {
            let importednames = match pkgdef {
                Some(p) => node_imported_names(cx, p),
                None => *self
                    .importednames_sets
                    .last()
                    .expect("asc: NPE: no imported names"),
            };

            // If there is one, then get the qualifier map for that name.
            // Otherwise, create a qualifier map and a new property.
            if cx.sema.multinames[importednames]
                .get(cx.atoms, def_name)
                .is_none()
            {
                cx.sema.multinames[importednames].put(cx.atoms, def_name, Vec::new());
            }

            // Add the qualifier to the qualifiers map, and set its value to index.
            let ns = cx.get_namespace(pkg_name, NsKind::Public);
            let mut prop = cx.sema.multinames[importednames]
                .get(cx.atoms, def_name)
                .expect("asc: just put")
                .to_vec();
            if !prop.contains(&ns) {
                prop.push(ns);
                cx.sema.multinames[importednames].put(cx.atoms, def_name, prop);
                let unresolved =
                    reference::new_single_ns(cx, None, def_name, ns, TokenKind::Get as i32);
                let set = *self
                    .import_def_unresolved_sets
                    .last()
                    .expect("asc: NPE: no import_def_unresolved set");
                cx.ast.ref_sets[set].insert(unresolved);
            }
        } else {
            let ns = cx.get_namespace(pkg_name, NsKind::Public).obj();
            match pkgdef {
                Some(p) => {
                    let used = cx.ast.get::<PackageDefinition>(p).used_namespaces;
                    cx.ast.ns_lists[used].push(ns);
                }
                None => {
                    let used = *self
                        .usednamespaces_sets
                        .last()
                        .expect("asc: NPE: no used namespaces");
                    cx.ast.ns_lists[used].push(ns);
                }
            }
        }
    }

    // java: FlowAnalyzer.java:6081 evaluate(Context, PragmaNode)
    pub fn pragma(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(list) = cx.ast.get::<Pragma>(id).list {
            self.eval(cx, list);
        }
        None
    }

    // java: FlowAnalyzer.java:6097 evaluate(Context, UsePrecisionNode)
    pub fn use_precision(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let precision = cx.ast.get::<UsePrecision>(id).precision;
        let current = *self
            .number_usage_stack
            .last()
            .expect("asc: NPE: no number usage");
        if (1..=34).contains(&precision) {
            cx.sema.number_usages[current].precision = precision;
        } else {
            let pos = query::pos(cx.ast, id);
            cx.error(pos, ErrorCode::InvalidPrecision, &[]);
        }
        None
    }

    // java: FlowAnalyzer.java:6117 evaluate(Context, UseNumericNode)
    pub fn use_numeric(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let mode = cx.ast.get::<UseNumeric>(id).numeric_mode;
        let current = *self
            .number_usage_stack
            .last()
            .expect("asc: NPE: no number usage");
        cx.sema.number_usages[current].set_usage(mode);
        None
    }

    // java: FlowAnalyzer.java:6132 evaluate(Context, UseRoundingNode)
    pub fn use_rounding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let mode = cx.ast.get::<UseRounding>(id).mode;
        let current = *self
            .number_usage_stack
            .last()
            .expect("asc: NPE: no number usage");
        cx.sema.number_usages[current].rounding = mode;
        None
    }

    // java: FlowAnalyzer.java:6148 evaluate(Context, PragmaExpressionNode)
    pub fn pragma_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "PragmaExpressionNode not yet implemented");
        None
    }
}
