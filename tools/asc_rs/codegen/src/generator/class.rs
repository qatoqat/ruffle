// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CodeGenerator.java (class) + Emitter.java (class state)
//!
//! Owner: WP H3. The `evaluate` arms for `ClassDefinitionNode`, `InterfaceDefinitionNode`, `ClassNameNode`, `InheritanceNode`, `BinaryClassDefNode`, `BinaryInterfaceDefinitionNode`,
//! and their helpers: `pushStaticScopesHelper`, `removeConstantInitializers`, and the `Emitter` base methods that keep
//! `doing_class` (`StartClass`/`FinishClass`). (`isClassInitializerReference`
//! is H2's, a free fn in `member_call.rs`, its only caller.)
//!
//! ORDERING: mirrors CodeGenerator.evaluate(ClassDefinitionNode): nested
//! classes, then `$cinit` (StartMethod allocates its method_info first), the
//! static function expressions, the methods, then `FinishClass`; do not
//! reorder (method_info and class_info order, DESIGN.md §2.12).

use asc_sema::Cx;
use asc_sema::cx::NO_POS;
use asc_sema::diag::ErrorCode;
use asc_sema::idx::{Atom, NodeId, ObjId};
use asc_sema::jvm::Wtf8Buf;
use asc_sema::object;
use asc_sema::reference;
use asc_sema::runtime::TYPE_VOID;
use asc_sema::types::TypeId;
use asc_sema::value::{QName, Value};
use asc_syntax::ast::{
    AttributeList, ClassDefinition, ClassName, ExpressionStatement, Identifier, Inheritance, List,
    MemberExpression, PackageDefinition, TokenKind, query,
};

use super::CodeGenerator;
use super::function::switch_to_node_cx;

/// The class `TypeValue` of a class definition (`node.cframe`).
// java: n/a — `node.cframe` (an NPE when FlowAnalyzer did not set it)
fn cframe_of(cx: &Cx, id: NodeId) -> TypeId {
    let cframe = cx
        .ast
        .get::<ClassDefinition>(id)
        .cframe
        .expect("asc: NPE: ClassDefinitionNode.cframe is null");
    cx.sema.as_type(cframe)
}

/// `t.builder.classname`.
// java: n/a — `TypeValue.builder.classname`
fn builder_classname(cx: &Cx, t: ObjId) -> QName {
    let b = cx.sema.objects[t]
        .builder
        .expect("asc: NPE: TypeValue.builder is null");
    cx.sema.builders[b]
        .c
        .classname
        .clone()
        .expect("asc: NPE: builder.classname is null")
}

/// `classname + suffix` (Java string concatenation of `QName.toString()`).
// java: n/a — `node.cframe.builder.classname+"$cinit"`
fn classname_with_suffix(cx: &mut Cx, name: &QName, suffix: &str) -> Atom {
    let s = name.to_java_string(cx.sema, cx.atoms);
    let mut buf = Wtf8Buf::new();
    buf.push_wtf8(cx.atoms.wtf8(s));
    buf.push_str(suffix);
    cx.atoms.intern_wtf8(&buf)
}

/// The `name` of the class definition's name node.
// java: n/a — `node.name.name`
fn class_simple_name(cx: &Cx, id: NodeId) -> Atom {
    let name = cx.ast.get::<ClassDefinition>(id).name;
    cx.ast.get::<Identifier>(name).name
}

impl CodeGenerator<'_> {
    /// `doing_class = true`, then the emitter's `StartClass`.
    // java: Emitter.java:176 StartClass(String)
    pub(super) fn start_class(&mut self, cx: &mut Cx, name: Atom) {
        self.es.doing_class = true;
        self.em.start_class(cx, name);
    }

    /// `doing_class = false`, then the emitter's `FinishClass`.
    // java: Emitter.java:185 FinishClass(Context, QName, QName, boolean, boolean, boolean, boolean)
    pub(super) fn finish_class(
        &mut self,
        cx: &mut Cx,
        name: &QName,
        basename: Option<&QName>,
        is_dynamic: bool,
        is_final: bool,
        is_interface: bool,
        is_nullable: bool,
    ) {
        self.es.doing_class = false;
        self.em.finish_class(
            cx,
            name,
            basename,
            is_dynamic,
            is_final,
            is_interface,
            is_nullable,
        );
    }

    /// Pushes the class objects of `cframe` and its base classes
    /// (outermost first) as scopes; returns how many it pushed.
    // java: CodeGenerator.java:4289 pushStaticScopesHelper(Context, TypeValue)
    fn push_static_scopes_helper(&mut self, cx: &mut Cx, cframe: Option<TypeId>) -> i32 {
        let Some(cframe) = cframe else {
            return 0;
        };

        let mut count = 0;
        let baseclass = cx.sema.type_data(cframe).baseclass;
        if baseclass.is_some() {
            count = self.push_static_scopes_helper(cx, baseclass);
        }

        let qname = cx.sema.type_data(cframe).qname.clone();
        let namespaces: Vec<_> = qname.ns.into_iter().collect();

        let name = qname.name;
        self.em
            .find_property(cx, name, &namespaces, true, true, false);
        self.em
            .get_property(cx, name, &namespaces, true, false, false);
        self.em.push_scope(cx);

        count + 1
    }

    /// In a method (or class initializer): creates the class object
    /// (`newclass`), or runs the deferred class initializer `node.init`.
    /// Otherwise generates the class: `$cinit`, the methods, and the
    /// class/instance infos.
    // java: CodeGenerator.java:4313 evaluate(Context, ClassDefinitionNode)
    pub fn class_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let attrs = cx.ast.get::<ClassDefinition>(id).def.attrs;
        if attrs.is_some_and(|a| cx.ast.get::<AttributeList>(a).has_intrinsic) {
            return None;
        }

        // switch to original context
        let saved_file = switch_to_node_cx(cx, id);
        self.class_definition_in(cx, id);
        cx.file = saved_file;
        None
    }

    // java: CodeGenerator.java:4313 evaluate(Context, ClassDefinitionNode) (body, in node.cx)
    fn class_definition_in(&mut self, cx: &mut Cx, id: NodeId) {
        let origin = cx.get_error_origin();
        self.em.set_origin(cx, origin);

        if self.es.doing_method || self.es.doing_class {
            if cx.ast.get::<ClassDefinition>(id).needs_init {
                let cframe = cframe_of(cx, id);
                let base = cx.sema.type_data(cframe).baseclass;
                let scope = cx.scope();
                let base_class_node = base.and_then(|b| {
                    cx.sema.objects[scope]
                        .deferred_class_map
                        .as_ref()
                        .and_then(|m| m.get(&b).copied())
                });
                if let Some(base_node) =
                    base_class_node.filter(|&n| cx.ast.get::<ClassDefinition>(n).needs_init)
                {
                    let object = cx.atoms.get("Object");
                    let class = cx.atoms.get("Class");
                    if object.is_some()
                        && Some(class_simple_name(cx, id)) == object
                        && class.is_some()
                        && Some(class_simple_name(cx, base_node)) == class
                    {
                        // special case.  do not defer in this case.
                    } else {
                        if cx
                            .ast
                            .get::<ClassDefinition>(base_node)
                            .deferred_subclasses
                            .is_none()
                        {
                            let list = cx.ast.new_node_list();
                            cx.ast
                                .get_mut::<ClassDefinition>(base_node)
                                .deferred_subclasses = Some(list);
                        }
                        let baseclass = cx
                            .ast
                            .get::<ClassDefinition>(id)
                            .baseclass
                            .expect("asc: NPE: ClassDefinitionNode.baseclass is null");
                        let pos = query::pos(cx.ast, baseclass);
                        let base_name = class_simple_name(cx, base_node);
                        let base_name = cx.atoms.str(base_name).to_owned();
                        cx.error(pos, ErrorCode::ForwardReferenceToBaseClass, &[&base_name]);
                        let list = cx
                            .ast
                            .get::<ClassDefinition>(base_node)
                            .deferred_subclasses
                            .expect("asc: deferred_subclasses was just created");
                        cx.ast.node_lists[list].push(id);
                        return;
                    }
                }

                cx.ast.get_mut::<ClassDefinition>(id).needs_init = false;
                let init = cx
                    .ast
                    .get::<ClassDefinition>(id)
                    .init
                    .expect("asc: NPE: ClassDefinitionNode.init is null");
                self.eval(cx, init);

                // Initiailize any subclasses that were deferred
                if let Some(list) = cx.ast.get::<ClassDefinition>(id).deferred_subclasses {
                    let mut i = 0;
                    while i < cx.ast.node_lists[list].len() {
                        let n = cx.ast.node_lists[list][i];
                        self.eval(cx, n);
                        i += 1;
                    }
                    cx.ast.get_mut::<ClassDefinition>(id).deferred_subclasses = None;
                }

                return;
            }

            let mut pop_count = 0;

            if let Some(baseclass) = cx.ast.get::<ClassDefinition>(id).baseclass {
                // Must push scopes for base classes
                let cframe = cframe_of(cx, id);
                let base = cx.sema.type_data(cframe).baseclass;
                pop_count = self.push_static_scopes_helper(cx, base);

                self.eval(cx, baseclass);
            } else {
                self.em.push_null(cx);
            }
            let cframe = cframe_of(cx, id);
            let classname = builder_classname(cx, cframe.obj());
            self.em.new_class_object(cx, &classname);

            for _ in 0..pop_count {
                self.em.pop_scope(cx);
            }

            return;
        }

        let pkgdef = cx.ast.get::<ClassDefinition>(id).def.pkgdef;
        if let Some(pkgdef) = pkgdef.filter(|_| cx.get_scope_depth() == 1) {
            let used = cx.ast.get::<PackageDefinition>(pkgdef).used_namespaces;
            self.used_namespaces_sets.push(used);
        }

        let used = cx.ast.get::<ClassDefinition>(id).used_namespaces;
        self.used_namespaces_sets.push(used);

        // Interface initializer
        //
        // The class initializer gets the static properties of the class
        // definition.

        cx.push_static_class_scopes(id);

        // generate nested classes before the outer class
        if let Some(clsdefs) = cx.ast.get::<ClassDefinition>(id).clsdefs {
            let mut i = 0;
            while i < cx.ast.node_lists[clsdefs].len() {
                let clsdef = cx.ast.node_lists[clsdefs][i];
                self.eval(cx, clsdef);
                let cframe = cframe_of(cx, clsdef);
                let scope = cx.scope();
                object::get_deferred_class_map(cx.sema, scope).insert(cframe, clsdef);
                i += 1;
            }
        }

        self.current_class = Some(id);

        let r = cx
            .ast
            .get::<ClassDefinition>(id)
            .r#ref
            .expect("asc: NPE: ClassDefinitionNode.ref is null");
        let ref_name = cx.sema.refs[r].name;
        self.start_class(cx, ref_name);

        {
            self.push_stack_frame();

            let cframe = cframe_of(cx, id);
            let classname = builder_classname(cx, cframe.obj());
            let function_name = classname_with_suffix(cx, &classname, "$cinit");
            let temp_count = cx.ast.get::<ClassDefinition>(id).temp_count;
            let scope_count = cx.get_scope_depth() as i32;
            {
                let frame = self.frame();
                frame.function_name = Some(function_name);
                frame.max_params = 0;
                frame.max_locals = 0; // node->var_count; ISSUE (Java): always 0?
                frame.max_temps = temp_count;
                frame.activation_is_exposed = false;
                frame.with_this = true;
                frame.first_inner_scope = scope_count - 1;
                frame.register_scope_index = -1;
            }

            // Generate code for the class and instance initializers.

            self.start_method(cx, function_name, 0, 0, 0, false, 0);

            self.em.load_this(cx);
            self.em.push_scope(cx);

            let bui = cx.sema.objects[cframe.obj()]
                .builder
                .filter(|&b| cx.sema.builders[b].as_class().is_some());
            if bui.is_none() {
                cx.internal_error(NO_POS, "internal error: invalid class builder");
            }

            let private_namespace = cx
                .ast
                .get::<ClassDefinition>(id)
                .private_namespace
                .expect("asc: NPE: ClassDefinitionNode.private_namespace is null");
            let private_namespace = cx.sema.as_ns(private_namespace);
            self.em.new_namespace(cx, private_namespace);

            if let Some(statements) = cx.ast.get::<ClassDefinition>(id).statements {
                self.eval(cx, statements);
            }

            self.em.clear_position_info();
            self.em.set_position(0, 0, 0);
            self.em.return_(cx, TYPE_VOID);

            let scope_depth = cx.get_scope_depth() as i32;
            self.finish_method(
                cx,
                function_name,
                None,
                &[],
                None, // node->cframe
                0,
                scope_depth,
                Atom::EMPTY,
                false,
                false,
                &[],
            );

            if let Some(staticfexprs) = cx.ast.get::<ClassDefinition>(id).staticfexprs {
                let mut i = 0;
                while i < cx.ast.node_lists[staticfexprs].len() {
                    let expr = cx.ast.node_lists[staticfexprs][i];
                    self.eval(cx, expr);
                    i += 1;
                }
            }

            self.pop_stack_frame();
        }

        // Prototype initializer
        //
        // The prototype initializer sets up the prototype object with the
        // getter and setters for its children.

        let iframe = cx
            .ast
            .get::<ClassDefinition>(id)
            .iframe
            .expect("asc: NPE: ClassDefinitionNode.iframe is null");
        cx.push_scope(iframe);

        // (The commented-out `$iinit` generation is not ported.)

        // User defined methods

        if let Some(fexprs) = cx.ast.get::<ClassDefinition>(id).fexprs {
            let mut i = 0;
            while i < cx.ast.node_lists[fexprs].len() {
                let fexpr = cx.ast.node_lists[fexprs][i];
                self.eval(cx, fexpr);
                i += 1;
            }
        }

        let attrs = cx.ast.get::<ClassDefinition>(id).def.attrs;
        let is_dynamic = attrs.is_some_and(|a| cx.ast.get::<AttributeList>(a).has_dynamic);
        let is_final = attrs.is_some_and(|a| cx.ast.get::<AttributeList>(a).has_final);

        let cframe = cframe_of(cx, id);
        let mut basename = None;
        if let Some(base) = cx.sema.type_data(cframe).baseclass {
            let name = builder_classname(cx, base.obj());
            if cx.atoms.get("Class") != Some(name.name) {
                basename = Some(name);
            }
        }
        let classname = builder_classname(cx, cframe.obj()); // node->ref->name
        let is_nullable = cx.sema.type_data(cframe).is_nullable;
        self.finish_class(
            cx,
            &classname,
            basename.as_ref(),
            is_dynamic,
            is_final,
            false,
            is_nullable,
        );
        cx.pop_scope(); // iframe
        cx.pop_static_class_scopes(id);

        self.used_namespaces_sets.pop();

        if pkgdef.is_some() && cx.get_scope_depth() == 1 {
            self.used_namespaces_sets.pop();
        }
    }

    /// Like [`Self::class_definition`]: `$cinit` is just `returnvoid`, and
    /// the class object is created with a `null` base.
    // java: CodeGenerator.java:4553 evaluate(Context, InterfaceDefinitionNode)
    pub fn interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if self.es.doing_method || self.es.doing_class {
            if cx.ast.get::<ClassDefinition>(id).needs_init {
                cx.ast.get_mut::<ClassDefinition>(id).needs_init = false;
                let init = cx
                    .ast
                    .get::<ClassDefinition>(id)
                    .init
                    .expect("asc: NPE: InterfaceDefinitionNode.init is null");
                self.eval(cx, init);
                return None;
            }

            self.em.push_null(cx); // dummy for interface object
            let cframe = cframe_of(cx, id);
            let classname = builder_classname(cx, cframe.obj());
            self.em.new_class_object(cx, &classname);
            return None;
        }

        self.current_class = Some(id);
        let r = cx
            .ast
            .get::<ClassDefinition>(id)
            .r#ref
            .expect("asc: NPE: InterfaceDefinitionNode.ref is null");
        let ref_name = cx.sema.refs[r].name;
        self.start_class(cx, ref_name);

        cx.push_static_class_scopes(id);

        self.push_stack_frame();

        {
            let cframe = cframe_of(cx, id);
            let classname = builder_classname(cx, cframe.obj());
            let function_name = classname_with_suffix(cx, &classname, "$cinit");
            let temp_count = cx.ast.get::<ClassDefinition>(id).temp_count;
            {
                let frame = self.frame();
                frame.function_name = Some(function_name);
                frame.max_params = 0;
                frame.max_locals = 0; // ISSUE (Java): always 0?
                frame.register_scope_index = -1;
                frame.max_temps = temp_count;
                frame.activation_is_exposed = false;
            }
            self.start_method(cx, function_name, 0, 0, 0, false, 0);
            self.em.return_(cx, TYPE_VOID);
            let scope_depth = cx.get_scope_depth() as i32;
            self.finish_method(
                cx,
                function_name,
                None,
                &[],
                None,
                0,
                scope_depth,
                Atom::EMPTY,
                false,
                false,
                &[],
            );
        }

        let iframe = cx
            .ast
            .get::<ClassDefinition>(id)
            .iframe
            .expect("asc: NPE: InterfaceDefinitionNode.iframe is null");
        cx.push_scope(iframe);

        // (implicit initializers are emitted in $construct; the
        // commented-out `$iinit` generation is not ported.)

        self.pop_stack_frame();

        // User defined methods
        if let Some(fexprs) = cx.ast.get::<ClassDefinition>(id).fexprs {
            let mut i = 0;
            while i < cx.ast.node_lists[fexprs].len() {
                let fexpr = cx.ast.node_lists[fexprs][i];
                self.eval(cx, fexpr);
                i += 1;
            }
        }

        let cframe = cframe_of(cx, id);
        let classname = builder_classname(cx, cframe.obj());
        let is_nullable = cx.sema.type_data(cframe).is_nullable;
        self.finish_class(cx, &classname, None, false, false, true, is_nullable);
        cx.pop_scope();
        cx.pop_static_class_scopes(id);

        None
    }

    // java: CodeGenerator.java:4650 evaluate(Context, ClassNameNode)
    pub fn class_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let ClassName { pkgname, ident, .. } = *cx.ast.get::<ClassName>(id);
        if let Some(pkgname) = pkgname {
            self.eval(cx, pkgname);
        }
        if let Some(ident) = ident {
            self.eval(cx, ident);
        }
        None
    }

    // java: CodeGenerator.java:4663 evaluate(Context, InheritanceNode)
    pub fn inheritance(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let Inheritance {
            baseclass,
            interfaces,
        } = *cx.ast.get::<Inheritance>(id);
        if let Some(baseclass) = baseclass {
            self.eval(cx, baseclass);
        }
        if let Some(interfaces) = interfaces {
            self.eval(cx, interfaces);
        }
        None
    }

    // java: CodeGenerator.java:4909 evaluate(Context, BinaryClassDefNode)
    pub fn binary_class_def(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: CodeGenerator.java:4914 evaluate(Context, BinaryInterfaceDefinitionNode)
    pub fn binary_interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    /// Replaces the instance initializers whose slot has a constant
    /// initializer value (provided in the traits) with empty statements.
    // java: CodeGenerator.java:5080 removeConstantInitializers(Context, Node)
    pub(super) fn remove_constant_initializers(&self, cx: &mut Cx, def: NodeId) {
        // this could be more general but gets the important cases
        let Some(es) = cx.ast.try_get::<ExpressionStatement>(def) else {
            return;
        };
        let list = es.expr;
        if !query::is_list(cx.ast, list) {
            return;
        }
        let mut i = 0;
        while i < cx.ast.get::<List>(list).items.len() {
            let men = cx.ast.get::<List>(list).items[i];
            let r = men.and_then(|m| cx.ast.try_get::<MemberExpression>(m).map(|m| m.r#ref));
            if let Some(Some(v)) = r {
                let s = reference::get_slot(cx, v, TokenKind::Get as i32);
                let constant = s
                    .and_then(|s| cx.sema.slots[s].get_initializer_value())
                    .is_some_and(|iv| object::has_value(cx.sema, iv));
                if constant {
                    // If this is a constant initializer, then remove it from
                    // the list because the value will be provided in the
                    // traits
                    let empty = cx.nf(|nf| nf.empty_statement());
                    cx.ast.get_mut::<List>(list).items[i] = Some(empty);
                }
            }
            i += 1;
        }
    }
}
