// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (pass state and the evaluate dispatch)
//!
//! Owners: `program.rs` WP F5, `package_import.rs` WP F5, `namespaces.rs` WP F5, `class.rs` WP F5, `inherit.rs` WP F5, `function.rs` WP F4, `vars.rs` WP F3, `stmt.rs` WP F3, `expr.rs` WP F2.
//! Every `evaluate(Context, XxxNode)` overload is one method (NAMING.md R2)
//! in the file of its owner; [`FlowAnalyzer::eval`] is Java's
//! `node.evaluate(cx, this)`. Unported arms report an `unported` diagnostic
//! at the node and return `None` (Java `null`).

mod class;
mod expr;
mod function;
mod inherit;
mod namespaces;
mod package_import;
mod program;
mod stmt;
mod vars;

/// The Java statics `FlowAnalyzer.inheritClassSlotsStatic` (also called by
/// `TypeValue.instantiateParameterizedType`) and `inheritSlots` (also called
/// by the ScriptCompiler driver); WP F5.
pub use inherit::{inherit_class_slots_static, inherit_slots};

use asc_syntax::ast::query::{self, ScopeBuilder};
use asc_syntax::ast::{EvalOverload, NodeTag};

use crate::Cx;
use crate::idx::NodeId;

use indexmap::IndexSet;

use crate::builder::BuilderTag;
use crate::flow::graph::FlowGraph;
use crate::idx::{Atom, BuilderId, ObjId, RefId, TypeInfoId};
use crate::names::Names;
use crate::namespace::NsId;
use crate::passes::EmitState;
use crate::value::{QName, Value};
use asc_syntax::ast::{MultinamesId, NodeListId, NsListId, NumberUsageId, RefSetId};

/// `FlowAnalyzer.INTRINSIC`
pub const INTRINSIC: &str = "intrinsic";
/// `FlowAnalyzer.INTERNAL`
pub const INTERNAL: &str = "internal";
/// `FlowAnalyzer.PUBLIC`
pub const PUBLIC: &str = "public";
/// `FlowAnalyzer.PRIVATE`
pub const PRIVATE: &str = "private";
/// `FlowAnalyzer.PROTECTED`
pub const PROTECTED: &str = "protected";
/// `FlowAnalyzer.PROTOTYPE`
pub const PROTOTYPE: &str = "prototype";
/// `FlowAnalyzer.STATIC`
pub const STATIC: &str = "static";

/// `FlowAnalyzer.CaseList` (an `ObjectList<Node>` with a flag): the case
/// expressions of the `switch` being analysed.
#[derive(Clone, Debug, Default)]
pub struct CaseList {
    /// The list itself (Java `extends ObjectList<Node>`); `None` is the
    /// `null` entry of a `default:` label.
    pub exprs: Vec<Option<NodeId>>,
    /// `hasDefault`
    pub has_default: bool,
}

/// Java `FlowAnalyzer`: every instance field (DESIGN.md §2.9). The Java
/// `static boolean debug` is constant `false` and dropped; the commented-out
/// "never used" members are not ported.
///
/// FlowAnalyzer extends `Emitter` with `impl` = a `FlowGraphEmitter`, so its
/// emitter calls reach [`FlowGraph`] (`self.fg`); calls of `Emitter` methods
/// that `FlowGraphEmitter` does not override are no-ops in Java (`impl.impl`
/// is `null`) and are not ported. The `Emitter` base fields are `es`.
#[derive(Debug)]
pub struct FlowAnalyzer {
    /// `impl` / `getEmitter()`: the flow graph builder.
    pub fg: FlowGraph,
    /// The `Emitter` base fields (`doing_method`, `doing_class`, …).
    pub es: EmitState,
    /// `interfaceMethods` (`null` outside `scanInterfaceMethods`)
    pub interface_methods: Option<Names>,
    /// `define_cv`
    pub define_cv: bool,
    /// `errorNodeSeen`
    pub error_node_seen: bool,
    /// `endpoint_dominator_is_set`
    pub endpoint_dominator_is_set: bool,
    /// `found_circular_or_duplicate_class_definition`
    pub found_circular_or_duplicate_class_definition: bool,
    /// `endpoint_dominator` (compared by identity: `NodeId ==`)
    pub endpoint_dominator: Option<NodeId>,
    /// `case_exprs`
    pub case_exprs: Vec<CaseList>,
    /// `fexprs_sets`: the `fexprs` lists of the enclosing definitions (shared
    /// with the nodes, hence handles).
    pub fexprs_sets: Vec<NodeListId>,
    /// `clsdefs_sets`
    pub clsdefs_sets: Vec<NodeListId>,
    /// `instanceinits_sets`
    pub instanceinits_sets: Vec<NodeListId>,
    /// `staticfexprs_sets`
    pub staticfexprs_sets: Vec<NodeListId>,
    /// `usednamespaces_sets` (`Namespaces` shared with the nodes)
    pub usednamespaces_sets: Vec<NsListId>,
    /// `used_def_namespaces_sets`
    pub used_def_namespaces_sets: Vec<NsListId>,
    /// `importednames_sets`
    pub importednames_sets: Vec<MultinamesId>,
    /// `private_namespaces`
    pub private_namespaces: Vec<NsId>,
    /// `default_namespaces`
    pub default_namespaces: Vec<NsId>,
    /// `public_namespaces`
    pub public_namespaces: Vec<NsId>,
    /// `protected_namespaces`
    pub protected_namespaces: Vec<NsId>,
    /// `static_protected_namespaces`
    pub static_protected_namespaces: Vec<NsId>,
    /// `max_params_stack`
    pub max_params_stack: Vec<i32>,
    /// `max_locals_stack`
    pub max_locals_stack: Vec<i32>,
    /// `max_temps_stack`
    pub max_temps_stack: Vec<i32>,
    /// `fun_name_stack`
    pub fun_name_stack: Vec<Atom>,
    /// `with_used_stack`
    pub with_used_stack: Vec<i32>,
    /// `exceptions_used_stack`
    pub exceptions_used_stack: Vec<i32>,
    /// `number_usage_stack` (shared `NumberUsage` objects)
    pub number_usage_stack: Vec<NumberUsageId>,
    /// `region_name_stack`
    pub region_name_stack: Vec<Atom>,
    /// `package_name` (`""` initially)
    pub package_name: Atom,
    /// `import_context` (`ObjectList<Boolean>`; starts as `[false]`)
    pub import_context: Vec<bool>,
    /// `strict_context`
    pub strict_context: Vec<bool>,
    /// `this_contexts` (`cx.*_this` kinds)
    pub this_contexts: Vec<i32>,
    /// `super_context`
    pub super_context: Vec<i32>,
    /// `resolveInheritance` (`true` initially)
    pub resolve_inheritance: bool,
    /// `import_def_unresolved_sets` (the `ProgramNode` sets, shared)
    pub import_def_unresolved_sets: Vec<RefSetId>,
    /// `package_unresolved_sets`
    pub package_unresolved_sets: Vec<RefSetId>,
    /// `ns_unresolved_sets`
    pub ns_unresolved_sets: Vec<RefSetId>,
    /// `fa_unresolved_sets`
    pub fa_unresolved_sets: Vec<RefSetId>,
    /// `ce_unresolved_sets`
    pub ce_unresolved_sets: Vec<RefSetId>,
    /// `body_unresolved_sets`
    pub body_unresolved_sets: Vec<RefSetId>,
    /// `rt_unresolved_sets`
    pub rt_unresolved_sets: Vec<RefSetId>,
    /// `unresolved`: scratch set, drained into the tops of the sets above
    /// (PORTING.md §1 #1). NONDET-IN-JAVA (identity-hashed `HashSet`).
    pub unresolved: IndexSet<RefId>,
    /// `programNode_temp`
    pub program_node_temp: i32,
    /// `local_file_namespace`
    pub local_file_namespace: Option<NsId>,
    /// `loop_index`
    pub loop_index: i32,
    /// `inside_switch`
    pub inside_switch: i32,
    /// `inside_loop`
    pub inside_loop: i32,
    /// `IncludeDirectiveNode.prev_cx` of the includes being analysed,
    /// innermost last (the `include` arm pushes on the opening directive and
    /// pops on the closing one; WP F5).
    pub include_prev_cx: Vec<crate::cx::FileSwitch>,
}

impl FlowAnalyzer {
    // java: FlowAnalyzer.java:164 FlowAnalyzer(Emitter)
    pub fn new(fg: FlowGraph) -> Self {
        FlowAnalyzer {
            fg,
            es: EmitState::default(),
            interface_methods: None,
            define_cv: false,
            error_node_seen: false,
            endpoint_dominator_is_set: false,
            found_circular_or_duplicate_class_definition: false,
            endpoint_dominator: None,
            case_exprs: Vec::new(),
            fexprs_sets: Vec::new(),
            clsdefs_sets: Vec::new(),
            instanceinits_sets: Vec::new(),
            staticfexprs_sets: Vec::new(),
            usednamespaces_sets: Vec::new(),
            used_def_namespaces_sets: Vec::new(),
            importednames_sets: Vec::new(),
            private_namespaces: Vec::new(),
            default_namespaces: Vec::new(),
            public_namespaces: Vec::new(),
            protected_namespaces: Vec::new(),
            static_protected_namespaces: Vec::new(),
            max_params_stack: Vec::new(),
            max_locals_stack: Vec::new(),
            max_temps_stack: Vec::new(),
            fun_name_stack: Vec::new(),
            with_used_stack: Vec::new(),
            exceptions_used_stack: Vec::new(),
            number_usage_stack: Vec::new(),
            region_name_stack: Vec::new(),
            package_name: Atom::EMPTY,
            import_context: vec![false],
            strict_context: Vec::new(),
            this_contexts: Vec::new(),
            super_context: Vec::new(),
            resolve_inheritance: true,
            import_def_unresolved_sets: Vec::new(),
            package_unresolved_sets: Vec::new(),
            ns_unresolved_sets: Vec::new(),
            fa_unresolved_sets: Vec::new(),
            ce_unresolved_sets: Vec::new(),
            body_unresolved_sets: Vec::new(),
            rt_unresolved_sets: Vec::new(),
            unresolved: IndexSet::new(),
            program_node_temp: 0,
            local_file_namespace: None,
            loop_index: 0,
            inside_switch: 0,
            inside_loop: 0,
            include_prev_cx: Vec::new(),
        }
    }
}

impl FlowAnalyzer {
    /// Java `node.evaluate(cx, this)`: `Node.evaluate` (and every
    /// `*Node.evaluate` override) calls `checkFeature` and then the
    /// `evaluate(Context, XxxNode)` overload chosen by the node's class
    /// (`NodeTag::eval_overload`). Port every `x.evaluate(cx, this)` as
    /// `self.eval(cx, x)`; a direct Java call of an overload
    /// (`evaluate(cx, (ListNode) n)`) is a direct call of that arm.
    // java: Node.java:120 evaluate(Context, Evaluator) + every *Node.evaluate override
    pub fn eval(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let tag = cx.ast.tag(id);
        if tag.eval_overload() == EvalOverload::Skip {
            return None;
        }
        if !self.check_feature(cx, id) {
            return None;
        }
        self.dispatch(cx, tag, id)
    }

    /// The overload resolution of `evaluator.evaluate(cx, this)`.
    // java: n/a — static overload choice of the Evaluator interface (NodeTag::eval_overload)
    fn dispatch(&mut self, cx: &mut Cx, tag: NodeTag, id: NodeId) -> Option<Value> {
        use NodeTag as T;
        match tag {
            T::ApplyTypeExpr => self.apply_type_expr(cx, id),
            T::ArgumentList => self.argument_list(cx, id),
            T::AttributeList => self.attribute_list(cx, id),
            T::BinaryClassDef => self.binary_class_def(cx, id),
            T::BinaryExpression => self.binary_expression(cx, id),
            T::BinaryFunctionDefinition => self.binary_function_definition(cx, id),
            T::BinaryInterfaceDefinition => self.binary_interface_definition(cx, id),
            T::BinaryProgram => self.binary_program(cx, id),
            T::Block => self.node(cx, id),
            T::Box => self.box_(cx, id),
            T::BreakStatement => self.break_statement(cx, id),
            T::CallExpression => self.call_expression(cx, id),
            T::CaseLabel => self.case_label(cx, id),
            T::CatchClause => self.catch_clause(cx, id),
            T::ClassDefinition => self.class_definition(cx, id),
            T::ClassName => self.class_name(cx, id),
            T::Coerce => self.coerce(cx, id),
            T::Comment => None,
            T::ConditionalExpression => self.conditional_expression(cx, id),
            T::ConfigNamespaceDefinition => self.config_namespace_definition(cx, id),
            T::ContinueStatement => self.continue_statement(cx, id),
            T::DefaultXmlNamespace => self.default_xml_namespace(cx, id),
            T::DeleteExpression => self.delete_expression(cx, id),
            T::DoStatement => self.do_statement(cx, id),
            T::DocComment => self.doc_comment(cx, id),
            T::EmptyElement => self.empty_element(cx, id),
            T::EmptyStatement => None,
            T::Error => self.error(cx, id),
            T::ExpressionStatement => self.expression_statement(cx, id),
            T::FinallyClause => self.finally_clause(cx, id),
            T::ForStatement => self.for_statement(cx, id),
            T::FunctionCommon => self.function_common(cx, id),
            T::FunctionDefinition => self.function_definition(cx, id),
            T::FunctionName => self.function_name(cx, id),
            T::FunctionSignature => self.function_signature(cx, id),
            T::GetExpression => self.get_expression(cx, id),
            T::HasNext => self.has_next(cx, id),
            T::Identifier => self.identifier(cx, id),
            T::IdentifierError => self.identifier(cx, id),
            T::IfStatement => self.if_statement(cx, id),
            T::Import => self.import(cx, id),
            T::ImportDirective => self.import_directive(cx, id),
            T::IncludeDirective => self.include_directive(cx, id),
            T::Increment => self.increment(cx, id),
            T::Inheritance => self.inheritance(cx, id),
            T::InterfaceDefinition => self.interface_definition(cx, id),
            T::Invoke => self.invoke(cx, id),
            T::LabeledStatement => self.labeled_statement(cx, id),
            T::List => self.list(cx, id),
            T::ListError => self.list(cx, id),
            T::LiteralArray => self.literal_array(cx, id),
            T::LiteralBoolean => self.literal_boolean(cx, id),
            T::LiteralField => self.literal_field(cx, id),
            T::LiteralNull => self.literal_null(cx, id),
            T::LiteralNumber => self.literal_number(cx, id),
            T::LiteralObject => self.literal_object(cx, id),
            T::LiteralRegExp => self.literal_reg_exp(cx, id),
            T::LiteralString => self.literal_string(cx, id),
            T::LiteralVector => self.literal_vector(cx, id),
            T::LiteralXml => self.literal_xml(cx, id),
            T::LoadRegister => self.load_register(cx, id),
            T::MemberExpression => self.member_expression(cx, id),
            T::MetaData => self.meta_data(cx, id),
            T::NamespaceDefinition => self.namespace_definition(cx, id),
            T::PackageDefinition => self.package_definition(cx, id),
            T::PackageIdentifiers => self.package_identifiers(cx, id),
            T::PackageName => self.package_name(cx, id),
            T::Parameter => self.parameter(cx, id),
            T::ParameterList => self.parameter_list(cx, id),
            T::ParenExpression => self.paren_expression(cx, id),
            T::ParenListExpression => self.paren_list_expression(cx, id),
            T::Pragma => self.pragma(cx, id),
            T::PragmaExpression => self.pragma_expression(cx, id),
            T::Program => self.program(cx, id),
            T::QualifiedExpression => self.qualified_expression(cx, id),
            T::QualifiedIdentifier => self.qualified_identifier(cx, id),
            T::Register => self.register(cx, id),
            T::RestExpression => self.rest_expression(cx, id),
            T::RestParameter => self.rest_parameter(cx, id),
            T::ReturnStatement => self.return_statement(cx, id),
            T::SetExpression => self.set_expression(cx, id),
            T::StatementList => self.statement_list(cx, id),
            T::StoreRegister => self.store_register(cx, id),
            T::SuperExpression => self.super_expression(cx, id),
            T::SuperStatement => self.super_statement(cx, id),
            T::SwitchStatement => self.switch_statement(cx, id),
            T::ThisExpression => self.this_expression(cx, id),
            T::ThrowStatement => self.throw_statement(cx, id),
            T::ToObject => self.to_object(cx, id),
            T::TryStatement => self.try_statement(cx, id),
            T::TypeExpression => self.type_expression(cx, id),
            T::TypeIdentifier => self.identifier(cx, id),
            T::TypedIdentifier => self.typed_identifier(cx, id),
            T::UnaryExpression => self.unary_expression(cx, id),
            T::UntypedVariableBinding => self.untyped_variable_binding(cx, id),
            T::UseDirective => self.use_directive(cx, id),
            T::UseNumeric => self.use_numeric(cx, id),
            T::UsePragma => self.node(cx, id),
            T::UsePrecision => self.use_precision(cx, id),
            T::UseRounding => self.use_rounding(cx, id),
            T::VariableBinding => self.variable_binding(cx, id),
            T::VariableDefinition => self.variable_definition(cx, id),
            T::WhileStatement => self.while_statement(cx, id),
            T::WithStatement => self.with_statement(cx, id),
        }
    }

    /// Records the current flow-graph block on nodes reached while a method
    /// is being analysed (`node.block == null && doingMethod()`). Definition
    /// initializers are pre-processed before the method's flow analysis
    /// starts, so their nodes keep the block they got first.
    // java: FlowAnalyzer.java:176 checkFeature(Context, Node)
    pub fn check_feature(&mut self, cx: &mut Cx, id: NodeId) -> bool {
        if cx.ast[id].block.is_none() && self.es.doing_method {
            cx.ast[id].block = Some(self.fg.get_block());
        }
        true
    }
}

/// FlowAnalyzer's own `Emitter` base methods (`FlowAnalyzer extends Emitter`
/// with `impl` = the [`FlowGraph`]). Only these four do more than forward to
/// `impl`: they keep the `doing_method`/`doing_class` flags of [`EmitState`]
/// (`doingMethod()`, `doingClass()` read `self.es`). Every other emitter
/// call of FlowAnalyzer is a direct call on `self.fg` (FlowGraphEmitter
/// overrides it), or a no-op that is not ported (FlowGraphEmitter inherits
/// `Emitter`'s forwarder and its own `impl` is `null`: `PushScope`,
/// `PopScope`, `PushCaseIndex`, `CallFinally`, `FinallyClauseBegin`, …).
impl FlowAnalyzer {
    /// `StartMethod(name, param_count, local_count[, temp_count,
    /// needs_activation, needs_arguments])`. The 3-argument overload
    /// forwards `0, false, 0` (NAMING.md R3: callers pass them).
    // java: Emitter.java:157 StartMethod(String, int, int, int, boolean, int) + :152
    pub fn start_method(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        param_count: i32,
        local_count: i32,
        temp_count: i32,
        needs_activation: bool,
        needs_arguments: i32,
    ) {
        self.es.doing_method = true;
        self.fg.start_method(
            cx,
            name,
            param_count,
            local_count,
            temp_count,
            needs_activation,
            needs_arguments,
        );
    }

    // java: Emitter.java:166 FinishMethod(Context, String, TypeInfo, ObjectList, ObjectValue, int, int, String, boolean, boolean, String[])
    pub fn finish_method(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        ty: Option<TypeInfoId>,
        types: &[Option<TypeInfoId>],
        activation: Option<ObjId>,
        needs_arguments: i32,
        scope_depth: i32,
        debug_name: Atom,
        is_native: bool,
        is_interface: bool,
        arg_names: &[Atom],
    ) -> i32 {
        self.es.doing_method = false;
        self.fg.finish_method(
            cx,
            name,
            ty,
            types,
            activation,
            needs_arguments,
            scope_depth,
            debug_name,
            is_native,
            is_interface,
            arg_names,
        )
    }

    // java: Emitter.java:176 StartClass(String)
    pub fn start_class(&mut self, name: Atom) {
        self.es.doing_class = true;
        self.fg.start_class(name);
    }

    /// FlowGraphEmitter does not override this 7-argument overload (its own
    /// `FinishClass` takes 4), so `impl.FinishClass` runs `Emitter`'s body
    /// on the flow graph: it clears the flow graph's `doing_class`, and its
    /// `impl` is `null`.
    // java: Emitter.java:185 FinishClass(Context, QName, QName, boolean, boolean, boolean, boolean)
    pub fn finish_class(
        &mut self,
        name: &QName,
        basename: Option<&QName>,
        is_dynamic: bool,
        is_final: bool,
        is_interface: bool,
        is_nullable: bool,
    ) {
        let _ = (
            name,
            basename,
            is_dynamic,
            is_final,
            is_interface,
            is_nullable,
        );
        self.es.doing_class = false;
        self.fg.es.doing_class = false;
    }
}

/// FlowAnalyzer helpers shared by several work packages (F3–F5).
impl FlowAnalyzer {
    /// `cx.scope().builder` as `Node.initializerStatement` tests it.
    // java: n/a — the `cx.scope().builder instanceof …` tests of the initializerStatement overrides
    pub(super) fn scope_builder_kind(cx: &Cx) -> ScopeBuilder {
        let scope = cx.scope();
        match cx.sema.objects[scope]
            .builder
            .map(|b| cx.sema.builder_tag(b))
        {
            Some(BuilderTag::Activation | BuilderTag::Catch) => ScopeBuilder::Activation,
            Some(BuilderTag::Class | BuilderTag::Instance) => ScopeBuilder::ClassOrInstance,
            _ => ScopeBuilder::Other,
        }
    }

    /// `node.initializerStatement(cx)` with the session's NodeFactory.
    // java: Node.java:280 initializerStatement(Context) (virtual call with cx)
    pub(super) fn initializer_statement(cx: &mut Cx, node: NodeId) -> NodeId {
        let scope = Self::scope_builder_kind(cx);
        cx.nf(|nf| query::initializer_statement(nf, node, scope))
    }

    /// The innermost `ClassBuilder` on the scope chain.
    // java: FlowAnalyzer.java:6225 classBuilderOnScopeChain(Context)
    pub(super) fn class_builder_on_scope_chain(cx: &Cx) -> Option<BuilderId> {
        cx.get_scopes().iter().rev().find_map(|&scope| {
            cx.sema.objects[scope]
                .builder
                .filter(|&b| cx.sema.builder_tag(b) == BuilderTag::Class)
        })
    }

    /// The innermost scope whose builder has a register offset (not a
    /// catch or `with` scope).
    // java: FlowAnalyzer.java:6472 getVariableDefinitionScope(Context)
    pub(super) fn get_variable_definition_scope(cx: &Cx) -> Option<ObjId> {
        cx.get_scopes().iter().rev().copied().find(|&scope| {
            let bui = cx.sema.objects[scope]
                .builder
                .expect("asc: NPE: scope without a builder in getVariableDefinitionScope");
            cx.sema.builders[bui].has_register_offset()
        })
    }

    /// `xxx_unresolved_sets.last().addAll(unresolved)` (Java does not clear
    /// `unresolved` here; callers do).
    // java: n/a — `Set.addAll` of `unresolved` into the top of an unresolved-set stack
    pub(super) fn add_all_unresolved(&self, cx: &mut Cx, set: Option<RefSetId>) {
        let set = set.expect("asc: NPE: empty unresolved-set stack");
        cx.ast.ref_sets[set].extend(self.unresolved.iter().copied());
    }
}
