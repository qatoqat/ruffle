// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of MetaDataEvaluator.java
//!
//! Owner: WP E. Parses `[Name(key="value", …)]` metadata nodes into
//! [`MetaData`] records (`Sema::metadata`) and attaches them to the slots of
//! the definitions they precede (after FlowAnalyzer bound those). With
//! `-d`, also adds the `__go_to_definition_help` position metadata.
//!
//! The order in which metadata records are created and attached to slots
//! decides the ABC metadata order (DESIGN.md §2.12), so the walk follows
//! Java exactly.

use asc_syntax::ast::{ArgumentList, List};
use asc_syntax::ast::{
    CallExpression, ClassDefinition, DocComment, EvalOverload, ExpressionStatement, FunctionCommon,
    FunctionDefinition, Identifier, IncludeDirective, LiteralArray, LiteralBoolean, LiteralNumber,
    LiteralRegExp, LiteralString, LiteralXml, MemberExpression, MetaData as MetaDataNode, NodeTag,
    Program, Selector, SetExpression, StatementList, TokenKind, TypeExpression, TypedIdentifier,
    UnaryExpression, VariableBinding, VariableDefinition, query,
};

use crate::Cx;
use crate::builder::BuilderTag;
use crate::cx::FileSwitch;
use crate::diag::ErrorCode;
use crate::idx::{Atom, MetaId, NodeId, ObjId, SlotId};
use crate::metadata::{MetaData, MetaValue};
use crate::value::ObjFlags;

/// `MetaDataEvaluator.GO_TO_CTOR_DEFINITION_HELP`
pub const GO_TO_CTOR_DEFINITION_HELP: &str = "__go_to_ctor_definition_help";
/// `MetaDataEvaluator.GO_TO_DEFINITION_HELP`
pub const GO_TO_DEFINITION_HELP: &str = "__go_to_definition_help";

/// Java `MetaDataEvaluator`: every instance field. Its `evaluate` overloads
/// return `KeylessValue`/`KeyValuePair` ([`MetaValue`]) or `null`.
#[derive(Debug, Default)]
pub struct MetaDataEvaluator {
    /// `doing_class`
    pub doing_class: bool,
    /// `addGoToDefinitionHelpPosition`
    pub add_go_to_definition_help_position: bool,
    /// `addGoToDefinitionHelpFile`
    pub add_go_to_definition_help_file: bool,
    /// `current`: the `MetaDataNode` being evaluated
    pub current: Option<NodeId>,
    /// `doccomments`
    pub doccomments: Vec<NodeId>,
    /// `IncludeDirectiveNode.prev_cx` of the includes being walked (Java
    /// keeps it on the node; the start and end markers are the same node).
    include_prev: Vec<(NodeId, FileSwitch)>,
}

impl MetaDataEvaluator {
    /// `MetaDataEvaluator()` is `new(false, false)`; `MetaDataEvaluator(debug)`
    /// is `new(debug, debug)`.
    // java: MetaDataEvaluator.java:46 MetaDataEvaluator(boolean, boolean) + :37, :41
    pub fn new(
        add_go_to_definition_help_position: bool,
        add_go_to_definition_help_file: bool,
    ) -> Self {
        MetaDataEvaluator {
            add_go_to_definition_help_position,
            add_go_to_definition_help_file,
            ..Self::default()
        }
    }
}

impl MetaDataEvaluator {
    /// Java `node.evaluate(cx, this)`: `Node.evaluate` (and every
    /// `*Node.evaluate` override) calls `checkFeature` and then the
    /// `evaluate(Context, XxxNode)` overload chosen by the node's class
    /// (`NodeTag::eval_overload`). Port every `x.evaluate(cx, this)` as
    /// `self.eval(cx, x)`; a direct Java call of an overload
    /// (`evaluate(cx, (ListNode) n)`) is a direct call of that arm.
    // java: Node.java:120 evaluate(Context, Evaluator) + every *Node.evaluate override
    pub fn eval(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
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
    fn dispatch(&mut self, cx: &mut Cx, tag: NodeTag, id: NodeId) -> Option<MetaValue> {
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

    // java: MetaDataEvaluator.java:52 checkFeature(Context, Node)
    pub fn check_feature(&mut self, cx: &mut Cx, id: NodeId) -> bool {
        let _ = (cx, id);
        true
    }
}

// ---- helpers (Java casts and MetaDataNode accessors) ----

/// `(KeylessValue) v` where Java may see `null`: a `KeyValuePair` is the
/// Java `ClassCastException` (an ICE).
// java: n/a — the `(KeylessValue)` casts of MetaDataEvaluator
fn as_keyless(v: Option<MetaValue>) -> Option<Atom> {
    match v {
        None | Some(MetaValue::Null) => None,
        Some(MetaValue::Keyless(a)) => Some(a),
        Some(MetaValue::KeyValue { .. }) => {
            panic!("asc: ClassCastException: KeyValuePair cannot be cast to KeylessValue")
        }
    }
}

/// `MetaDataNode.md`, created on first use (`setId`/`setValues` do
/// `if (this.md == null) this.md = new MetaData()`).
// java: MetaDataNode.java:94 setId(String) + :104 setValues(Value[]) (the `new MetaData()` part)
fn md_or_create(cx: &mut Cx, node: NodeId) -> MetaId {
    if let Some(md) = cx.ast.get::<MetaDataNode>(node).md {
        return md;
    }
    let md = cx.sema.metadata.push(MetaData::new());
    cx.ast.get_mut::<MetaDataNode>(node).md = Some(md);
    md
}

// java: MetaDataNode.java:94 setId(String)
fn set_id(cx: &mut Cx, node: NodeId, id: Atom) {
    let md = md_or_create(cx, node);
    cx.sema.metadata[md].id = Some(id);
}

// java: MetaDataNode.java:104 setValues(Value[])
fn set_values(cx: &mut Cx, node: NodeId, values: Vec<MetaValue>) {
    let md = md_or_create(cx, node);
    cx.sema.metadata[md].values = Some(values);
}

// java: MetaDataNode.java:89 getId()
fn get_id(cx: &Cx, node: NodeId) -> Option<Atom> {
    cx.ast
        .get::<MetaDataNode>(node)
        .md
        .and_then(|md| cx.sema.metadata[md].id)
}

// java: MetaDataNode.java:110 getMetadata()
fn get_metadata(cx: &Cx, node: NodeId) -> Option<MetaId> {
    cx.ast.get::<MetaDataNode>(node).md
}

/// `slot.getMetadata() == null`.
// java: Slot.java:365 getMetadata()
fn slot_has_no_metadata(cx: &Cx, slot: SlotId) -> bool {
    cx.sema.slots[slot]
        .aux()
        .and_then(|a| a.metadata.as_ref())
        .is_none()
}

/// The `metaData` statement list of a definition, as a snapshot of its
/// items (Java iterates the live list; nothing adds to it meanwhile).
// java: n/a — `def.metaData.items`
fn meta_data_items(cx: &Cx, def: NodeId) -> Option<Vec<Option<NodeId>>> {
    let list = cx.ast.get::<asc_syntax::ast::DefCommon>(def).meta_data?;
    Some(cx.ast.get::<StatementList>(list).items.clone())
}

// ---- evaluate(Context, XxxNode) arms (NAMING.md R2), in Java declaration order ----

impl MetaDataEvaluator {
    // java: MetaDataEvaluator.java:86 evaluate(Context, Node)
    pub fn node(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = id;
        cx.internal_error(crate::cx::NO_POS, "error: undefined meta data method");
        None
    }

    // java: MetaDataEvaluator.java:94 evaluate(Context, IdentifierNode)
    pub fn identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        Some(MetaValue::Keyless(cx.ast.get::<Identifier>(id).name))
    }

    /// `[Id]` or `[Id(args)]`: sets the record's id and argument values.
    // java: MetaDataEvaluator.java:99 evaluate(Context, MetaDataNode)
    pub fn meta_data(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        self.current = Some(id);

        let elementlist = cx
            .ast
            .get::<MetaDataNode>(id)
            .data
            .and_then(|d| cx.ast.get::<LiteralArray>(d).elementlist);
        let elementlist = elementlist?;
        let items = cx.ast.get::<ArgumentList>(elementlist).items.clone();
        if items.len() > 1 {
            let p = query::pos(cx.ast, id);
            cx.error(p, ErrorCode::MetaDataAttributesHasMoreThanOneElement, &[]);
            return None;
        }
        let first = *items
            .first()
            .expect("asc: IndexOutOfBoundsException: empty metadata");
        if let Some(men) = first.filter(|&f| cx.ast.tag(f) == NodeTag::MemberExpression) {
            let selector = cx.ast.get::<MemberExpression>(men).selector;
            let current = self.current.expect("asc: current is set above");
            match cx.ast.tag(selector) {
                NodeTag::CallExpression => {
                    let CallExpression { sel, args, .. } = *cx.ast.get::<CallExpression>(selector);
                    if let Some(expr) = sel.expr {
                        let val = self.eval(cx, expr);
                        let val = as_keyless(val).expect("asc: NPE: metadata name");
                        set_id(cx, current, val);
                    }
                    if let Some(args) = args {
                        let arg_items = cx.ast.get::<ArgumentList>(args).items.clone();
                        set_values(cx, id, vec![MetaValue::Null; arg_items.len()]);
                        for (i, n) in arg_items.into_iter().enumerate() {
                            let n = n.expect("asc: NPE: metadata argument");
                            let value = self.eval(cx, n);
                            if value.is_none() {
                                let p = query::pos(cx.ast, n);
                                cx.error(p, ErrorCode::InvalidMetaData, &[]);
                            }
                            let md = get_metadata(cx, id).expect("asc: setValues created it");
                            let values = cx.sema.metadata[md]
                                .values
                                .as_mut()
                                .expect("asc: setValues set it");
                            values[i] = value.unwrap_or(MetaValue::Null);
                        }
                    }
                }
                NodeTag::GetExpression => {
                    // This is a metadatadata node for something like [Foo], with no arguments, so don't fill in
                    // the values, otherwise this case is indistinquishable from [Foo("Foo")] which will be handled
                    // by the CallExpressionNode block above.
                    if let Some(expr) = cx.ast.get::<Selector>(selector).expr {
                        let value = self.eval(cx, expr);
                        let value = as_keyless(value).expect("asc: NPE: metadata name");
                        set_id(cx, current, value);
                    }
                }
                _ => {}
            }
            cx.ast.get_mut::<MetaDataNode>(id).data = None;
        } else {
            let p = match first {
                Some(f) => query::pos(cx.ast, f),
                None => query::pos(cx.ast, id),
            };
            cx.error(p, ErrorCode::InvalidMetaData, &[]);
        }

        None
    }

    /// A doc comment is metadata too; consecutive comments for the same
    /// definition keep only the last (except after `[Event]`-like metadata).
    // java: MetaDataEvaluator.java:180 evaluate(Context, DocCommentNode)
    pub fn doc_comment(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        self.meta_data(cx, id);

        let mut add_node = true;
        if let Some(&dcn) = self.doccomments.last()
            && cx.ast.get::<MetaDataNode>(dcn).def == cx.ast.get::<MetaDataNode>(id).def
        {
            {
                let is_default = cx.ast.get::<DocComment>(id).is_default;
                let dcn_meta = cx.ast.get::<DocComment>(dcn).meta_data;
                let keeps_default = dcn_meta.is_some_and(|m| {
                    get_id(cx, m).is_some_and(|i| {
                        matches!(
                            cx.atoms.str(i),
                            "Event"
                                | "Style"
                                | "Effect"
                                | "SkinState"
                                | "Alternative"
                                | "DiscouragedForProfile"
                        )
                    })
                });
                if is_default && !keeps_default {
                    add_node = false;
                } else {
                    self.doccomments.pop();
                }
            }
        }
        if add_node {
            self.doccomments.push(id);
        }

        None
    }

    // java: MetaDataEvaluator.java:209 evaluate(Context, LiteralArrayNode)
    pub fn literal_array(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:214 evaluate(Context, LiteralVectorNode)
    pub fn literal_vector(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:219 evaluate(Context, MemberExpressionNode)
    pub fn member_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let MemberExpression { base, selector, .. } = *cx.ast.get::<MemberExpression>(id);
        if let Some(base) = base {
            self.eval(cx, base);
        }
        self.eval(cx, selector)
    }

    // java: MetaDataEvaluator.java:235 evaluate(Context, ApplyTypeExprNode)
    pub fn apply_type_expr(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:240 evaluate(Context, GetExpressionNode)
    pub fn get_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let expr = cx.ast.get::<Selector>(id).expr?;
        self.eval(cx, expr)
    }

    /// `key = value` inside metadata arguments.
    // java: MetaDataEvaluator.java:249 evaluate(Context, SetExpressionNode)
    pub fn set_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let SetExpression { sel, args, .. } = *cx.ast.get::<SetExpression>(id);
        let mut name = None;
        let mut value = None;

        if let Some(expr) = sel.expr {
            let val = self.eval(cx, expr);
            name = as_keyless(val).or(name);
        }
        if let Some(args) = args {
            let val = self.eval(cx, args);
            value = as_keyless(val).or(value);
        }

        match (name, value) {
            (Some(key), Some(obj)) => Some(MetaValue::KeyValue { key, obj }),
            _ => None,
        }
    }

    // java: MetaDataEvaluator.java:273 evaluate(Context, CallExpressionNode)
    pub fn call_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:278 evaluate(Context, ArgumentListNode)
    pub fn argument_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let mut val = None;
        let mut i = 0;
        while let Some(&n) = cx.ast.get::<ArgumentList>(id).items.get(i) {
            if let Some(n) = n {
                val = self.eval(cx, n);
            }
            i += 1;
        }
        val
    }

    // java: MetaDataEvaluator.java:291 evaluate(Context, LiteralBooleanNode)
    pub fn literal_boolean(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let text = if cx.ast.get::<LiteralBoolean>(id).value {
            "true"
        } else {
            "false"
        };
        Some(MetaValue::Keyless(cx.atoms.intern(text)))
    }

    // java: MetaDataEvaluator.java:305 evaluate(Context, LiteralNumberNode)
    pub fn literal_number(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        Some(MetaValue::Keyless(cx.ast.get::<LiteralNumber>(id).value))
    }

    // java: MetaDataEvaluator.java:310 evaluate(Context, LiteralStringNode)
    pub fn literal_string(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        Some(MetaValue::Keyless(cx.ast.get::<LiteralString>(id).value))
    }

    // java: MetaDataEvaluator.java:315 evaluate(Context, LiteralNullNode)
    pub fn literal_null(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = id;
        Some(MetaValue::Keyless(cx.atoms.intern("null")))
    }

    // java: MetaDataEvaluator.java:320 evaluate(Context, LiteralRegExpNode)
    pub fn literal_reg_exp(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        Some(MetaValue::Keyless(cx.ast.get::<LiteralRegExp>(id).value))
    }

    // java: MetaDataEvaluator.java:327 evaluate(Context, IncrementNode)
    pub fn increment(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:332 evaluate(Context, DeleteExpressionNode)
    pub fn delete_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:337 evaluate(Context, InvokeNode)
    pub fn invoke(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:342 evaluate(Context, ThisExpressionNode)
    pub fn this_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    /// Just the simple name.
    // java: MetaDataEvaluator.java:347 evaluate(Context, QualifiedIdentifierNode)
    pub fn qualified_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        Some(MetaValue::Keyless(cx.ast.get::<Identifier>(id).name))
    }

    // java: MetaDataEvaluator.java:352 evaluate(Context, QualifiedExpressionNode)
    pub fn qualified_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:357 evaluate(Context, LiteralXMLNode)
    pub fn literal_xml(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let list = cx.ast.get::<LiteralXml>(id).list?;
        self.eval(cx, list)
    }

    // java: MetaDataEvaluator.java:368 evaluate(Context, FunctionCommonNode)
    pub fn function_common(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:373 evaluate(Context, ParenExpressionNode)
    pub fn paren_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:378 evaluate(Context, ParenListExpressionNode)
    pub fn paren_list_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:383 evaluate(Context, LiteralObjectNode)
    pub fn literal_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:388 evaluate(Context, LiteralFieldNode)
    pub fn literal_field(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:393 evaluate(Context, SuperExpressionNode)
    pub fn super_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:398 evaluate(Context, SuperStatementNode)
    pub fn super_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:403 evaluate(Context, UnaryExpressionNode)
    pub fn unary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let expr = cx.ast.get::<UnaryExpression>(id).expr;
        self.eval(cx, expr);
        None
    }

    // java: MetaDataEvaluator.java:410 evaluate(Context, BinaryExpressionNode)
    pub fn binary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:415 evaluate(Context, ConditionalExpressionNode)
    pub fn conditional_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:420 evaluate(Context, ListNode)
    pub fn list(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let mut v = None;
        let mut i = 0;
        while let Some(&n) = cx.ast.get::<List>(id).items.get(i) {
            if let Some(n) = n {
                v = self.eval(cx, n);
            }
            i += 1;
        }
        v
    }

    // java: MetaDataEvaluator.java:435 evaluate(Context, StatementListNode)
    pub fn statement_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let mut i = 0;
        while let Some(&n) = cx.ast.get::<StatementList>(id).items.get(i) {
            if let Some(n) = n {
                self.eval(cx, n);
            }
            i += 1;
        }
        None
    }

    // java: MetaDataEvaluator.java:447 evaluate(Context, EmptyElementNode)
    pub fn empty_element(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    /// Unreachable through [`Self::eval`] (`Node.evaluate` skips the empty
    /// statement); kept for direct callers.
    // java: MetaDataEvaluator.java:452 evaluate(Context, EmptyStatementNode)
    pub fn empty_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:457 evaluate(Context, ExpressionStatementNode)
    pub fn expression_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let expr = cx.ast.get::<ExpressionStatement>(id).expr;
        self.eval(cx, expr);
        None
    }

    // java: MetaDataEvaluator.java:464 evaluate(Context, LabeledStatementNode)
    pub fn labeled_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:469 evaluate(Context, IfStatementNode)
    pub fn if_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:474 evaluate(Context, SwitchStatementNode)
    pub fn switch_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:479 evaluate(Context, CaseLabelNode)
    pub fn case_label(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:484 evaluate(Context, DoStatementNode)
    pub fn do_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:489 evaluate(Context, WhileStatementNode)
    pub fn while_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:494 evaluate(Context, ForStatementNode)
    pub fn for_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:499 evaluate(Context, WithStatementNode)
    pub fn with_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:504 evaluate(Context, ContinueStatementNode)
    pub fn continue_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:509 evaluate(Context, BreakStatementNode)
    pub fn break_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:514 evaluate(Context, ReturnStatementNode)
    pub fn return_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:519 evaluate(Context, ThrowStatementNode)
    pub fn throw_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:524 evaluate(Context, TryStatementNode)
    pub fn try_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:529 evaluate(Context, CatchClauseNode)
    pub fn catch_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:534 evaluate(Context, FinallyClauseNode)
    pub fn finally_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:539 evaluate(Context, UseDirectiveNode)
    pub fn use_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    /// The first visit of an include marker switches to the included file's
    /// context, the second switches back.
    // java: MetaDataEvaluator.java:544 evaluate(Context, IncludeDirectiveNode)
    pub fn include_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let IncludeDirective {
            in_this_include,
            cx: include_cx,
            ..
        } = *cx.ast.get::<IncludeDirective>(id);
        if !in_this_include {
            cx.ast.get_mut::<IncludeDirective>(id).in_this_include = true;
            // DANGER (Java): it may not be obvious that we are setting the
            // the context of the outer statementlistnode here
            let prev = cx.enter_file(include_cx);
            self.include_prev.push((id, prev));
        } else {
            cx.ast.get_mut::<IncludeDirective>(id).in_this_include = false;
            // restore prevailing context
            let at = self
                .include_prev
                .iter()
                .rposition(|(n, _)| *n == id)
                .expect("asc: NPE: IncludeDirectiveNode.prev_cx");
            let (_, prev) = self.include_prev.remove(at);
            cx.leave_file(prev);
        }
        None
    }

    // java: MetaDataEvaluator.java:565 evaluate(Context, ImportNode)
    pub fn import(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:570 evaluate(Context, BinaryProgramNode)
    pub fn binary_program(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:575 evaluate(Context, BinaryClassDefNode)
    pub fn binary_class_def(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:580 evaluate(Context, BinaryInterfaceDefinitionNode)
    pub fn binary_interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:587 evaluate(Context, ImportDirectiveNode)
    pub fn import_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:592 evaluate(Context, AttributeListNode)
    pub fn attribute_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    /// Attaches the definition's metadata to the slot of every binding.
    // java: MetaDataEvaluator.java:597 evaluate(Context, VariableDefinitionNode)
    pub fn variable_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let VariableDefinition { def, list, .. } = *cx.ast.get::<VariableDefinition>(id);
        if let Some(attrs) = def.attrs {
            self.eval(cx, attrs);
        }
        self.eval(cx, list);

        if self.add_go_to_definition_help_position {
            self.add_position_metadata(cx, id);
        }

        if let Some(meta_items) = meta_data_items(cx, id) {
            let bindings = cx.ast.get::<List>(list).items.clone();
            for it in bindings.into_iter().flatten() {
                if cx.ast.tag(it) != NodeTag::VariableBinding {
                    continue;
                }
                let slot = cx
                    .ast
                    .get::<VariableBinding>(it)
                    .r#ref
                    .and_then(|r| crate::reference::get_slot(cx, r, TokenKind::Get as i32));
                if let Some(slot) = slot
                    && slot_has_no_metadata(cx, slot)
                {
                    for meta_node in meta_items.iter().copied().flatten() {
                        if cx.ast.is::<MetaDataNode>(meta_node) {
                            self.add_metadata_to_slot(cx, slot, meta_node);
                        }
                    }
                }
            }
        }

        None
    }

    // java: MetaDataEvaluator.java:635 evaluate(Context, VariableBindingNode)
    pub fn variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let VariableBinding {
            variable,
            initializer,
            ..
        } = *cx.ast.get::<VariableBinding>(id);
        self.eval(cx, variable);

        if cx.sema.statics.es4_nullability && scope_is_instance(cx) {
            let scope = cx.scope();
            set_init_only(cx, scope, true);
        }

        if let Some(init) = initializer {
            self.eval(cx, init);
        }

        if cx.sema.statics.es4_nullability && scope_is_instance(cx) {
            let scope = cx.scope();
            set_init_only(cx, scope, false);
        }

        None
    }

    // java: MetaDataEvaluator.java:656 evaluate(Context, UntypedVariableBindingNode)
    pub fn untyped_variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:661 evaluate(Context, TypedIdentifierNode)
    pub fn typed_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let TypedIdentifier {
            identifier, r#type, ..
        } = *cx.ast.get::<TypedIdentifier>(id);
        self.eval(cx, identifier);
        if let Some(t) = r#type {
            self.eval(cx, t);
        }
        None
    }

    // java: MetaDataEvaluator.java:670 evaluate(Context, BinaryFunctionDefinitionNode)
    pub fn binary_function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    /// Attaches the function's metadata to its slot (of the accessor kind);
    /// `[Version(n)]` sets the definition's version.
    // java: MetaDataEvaluator.java:675 evaluate(Context, FunctionDefinitionNode)
    pub fn function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let fexpr = cx.ast.get::<FunctionDefinition>(id).fexpr;
        let (kind, r) = {
            let f = cx.ast.get::<FunctionCommon>(fexpr);
            (f.kind as i32, f.sem.r#ref)
        };
        let func_slot = r.and_then(|r| crate::reference::get_slot(cx, r, kind));

        if self.add_go_to_definition_help_position {
            self.add_position_metadata(cx, id);
        }

        if let Some(func_slot) = func_slot
            && slot_has_no_metadata(cx, func_slot)
            && let Some(meta_items) = meta_data_items(cx, id)
        {
            for meta_node in meta_items.into_iter().flatten() {
                if cx.ast.is::<MetaDataNode>(meta_node) {
                    self.add_metadata_to_slot(cx, func_slot, meta_node);
                    let i = self.is_version_metadata(cx, meta_node);
                    if i > -1 {
                        cx.ast.get_mut::<FunctionDefinition>(id).version = i;
                    }
                }
            }
        }
        None
    }

    /// Evaluates the metadata node if needed and adds its record to the
    /// slot (doc comments are not metadata).
    // java: MetaDataEvaluator.java:703 addMetadataToSlot(Context, Slot, MetaDataNode)
    fn add_metadata_to_slot(&mut self, cx: &mut Cx, slot: SlotId, metadata: NodeId) {
        if cx.ast.tag(metadata) == NodeTag::DocComment {
            return;
        }
        if get_metadata(cx, metadata).is_none() {
            self.eval(cx, metadata);
        }
        // Don't add comments as metadata
        let md = get_metadata(cx, metadata);
        cx.sema.slots[slot].add_metadata(md);
        let i = self.is_version_metadata(cx, metadata);
        if i != -1 {
            // QUIRK: Java `(byte)i`.
            cx.sema.slots[slot].version = i as u8;
        }
    }

    /// `[Version(n)]` with API versioning on: `n`, else `-1`.
    // java: MetaDataEvaluator.java:720 isVersionMetadata(Context, MetaDataNode)
    fn is_version_metadata(&self, cx: &Cx, metadata: NodeId) -> i32 {
        if !cx.check_version() {
            return -1;
        }
        let Some(md) = get_metadata(cx, metadata) else {
            return -1;
        };
        let md = &cx.sema.metadata[md];
        let is_version = md.id.is_some_and(|i| cx.atoms.str(i) == "Version");
        match md.values.as_deref() {
            Some([MetaValue::Keyless(k)]) if is_version => {
                // not an integer: -1
                crate::api_versions::parse_int(cx.atoms.str(*k)).unwrap_or(-1)
            }
            _ => -1,
        }
    }

    // java: MetaDataEvaluator.java:745 evaluate(Context, FunctionNameNode)
    pub fn function_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:750 evaluate(Context, FunctionSignatureNode)
    pub fn function_signature(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:755 evaluate(Context, ParameterNode)
    pub fn parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:760 evaluate(Context, ParameterListNode)
    pub fn parameter_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:765 evaluate(Context, RestExpressionNode)
    pub fn rest_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:770 evaluate(Context, RestParameterNode)
    pub fn rest_parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:775 evaluate(Context, InterfaceDefinitionNode)
    pub fn interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        self.class_definition(cx, id)
    }

    /// The class body (static scope), nested classes, the instance
    /// initializers (instance scope), then the class's own metadata.
    // java: MetaDataEvaluator.java:780 evaluate(Context, ClassDefinitionNode)
    pub fn class_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        if self.doing_class {
            return None;
        }
        self.doing_class = true; // inner classes are included multiple times in node->staticinits.  Don't double evaluate them.

        cx.push_static_class_scopes(id);

        if let Some(statements) = cx.ast.get::<ClassDefinition>(id).statements {
            self.eval(cx, statements);
        }

        // now do the nested classes
        self.doing_class = false;
        {
            let clsdefs = cx
                .ast
                .get::<ClassDefinition>(id)
                .clsdefs
                .expect("asc: NPE: ClassDefinitionNode.clsdefs");
            let mut i = 0;
            while let Some(&it) = cx.ast.node_lists[clsdefs].get(i) {
                self.eval(cx, it);
                i += 1;
            }
        }

        let iframe = cx
            .ast
            .get::<ClassDefinition>(id)
            .iframe
            .expect("asc: NPE: ClassDefinitionNode.iframe");
        cx.push_scope(iframe);

        {
            let instanceinits = cx
                .ast
                .get::<ClassDefinition>(id)
                .instanceinits
                .expect("asc: NPE: ClassDefinitionNode.instanceinits");
            let mut i = 0;
            while let Some(&init) = cx.ast.node_lists[instanceinits].get(i) {
                let nullable_view =
                    cx.sema.statics.es4_nullability && !query::is_definition(cx.ast, init);
                if nullable_view {
                    set_init_only(cx, iframe, true);
                }

                self.eval(cx, init);

                if self.add_go_to_definition_help_position
                    && cx.ast.tag(init) == NodeTag::FunctionDefinition
                {
                    let fexpr = cx.ast.get::<FunctionDefinition>(init).fexpr;
                    if let Some(r) = cx.ast.get::<FunctionCommon>(fexpr).sem.r#ref
                        && cx.atoms.str(cx.sema.refs[r].name) == "$construct"
                    {
                        self.add_ctor_position_metadata(cx, id, init);
                    }
                }

                if cx.sema.statics.es4_nullability && !query::is_definition(cx.ast, init) {
                    set_init_only(cx, iframe, false);
                }
                i += 1;
            }
        }

        cx.pop_scope(); // iframe
        cx.pop_static_class_scopes(id);

        let class_slot = cx
            .ast
            .get::<ClassDefinition>(id)
            .r#ref
            .and_then(|r| crate::reference::get_slot(cx, r, TokenKind::Get as i32));
        if self.add_go_to_definition_help_position {
            self.add_position_metadata(cx, id);
        }
        if let Some(class_slot) = class_slot
            && slot_has_no_metadata(cx, class_slot)
            && let Some(meta_items) = meta_data_items(cx, id)
        {
            for meta_node in meta_items.into_iter().flatten() {
                if cx.ast.is::<MetaDataNode>(meta_node) {
                    self.add_metadata_to_slot(cx, class_slot, meta_node);
                    let i = self.is_version_metadata(cx, meta_node);
                    if i > -1 {
                        cx.ast.get_mut::<ClassDefinition>(id).version = i;
                    }
                }
            }
        }

        None
    }

    /// A `[__go_to_definition_help(pos=…)]` (or ctor) record for `def`.
    // java: MetaDataEvaluator.java:854 makePositionMetadata(Context, DefinitionNode, boolean)
    fn make_position_metadata(&self, cx: &mut Cx, def: NodeId, is_ctor: bool) -> NodeId {
        let mn = cx.nf(|nf| nf.meta_data(None, -1));
        let id = cx.atoms.intern(if is_ctor {
            GO_TO_CTOR_DEFINITION_HELP
        } else {
            GO_TO_DEFINITION_HELP
        });
        set_id(cx, mn, id);

        let pos_key = cx.atoms.intern("pos");
        let pos_value = cx.atoms.intern(&query::pos(cx.ast, def).to_string());
        let pos = MetaValue::KeyValue {
            key: pos_key,
            obj: pos_value,
        };
        let values = if self.add_go_to_definition_help_file {
            let file_key = cx.atoms.intern("file");
            let file = MetaValue::KeyValue {
                key: file_key,
                obj: cx.get_error_origin(),
            };
            vec![file, pos]
        } else {
            vec![pos]
        };
        set_values(cx, mn, values);

        mn
    }

    /// Add the ctors position info as metadata on the class - this is
    /// neccessary because ctors don't get an entry in the Classes Traits,
    /// and all metadata hangs off of the Traits.
    // java: MetaDataEvaluator.java:876 addCtorPositionMetadata(Context, ClassDefinitionNode, FunctionDefinitionNode)
    fn add_ctor_position_metadata(&self, cx: &mut Cx, cdn: NodeId, ctor: NodeId) {
        let mn = self.make_position_metadata(cx, ctor, true);
        query::add_meta_data_node(cx.ast, cdn, mn);
    }

    /// Add position metadata to a definition - Builder uses this to jump to
    /// definition.
    // java: MetaDataEvaluator.java:882 addPositionMetadata(Context, DefinitionNode)
    fn add_position_metadata(&self, cx: &mut Cx, def: NodeId) {
        let mn = self.make_position_metadata(cx, def, false);
        query::add_meta_data_node(cx.ast, def, mn);
    }

    // java: MetaDataEvaluator.java:886 evaluate(Context, ClassNameNode)
    pub fn class_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:891 evaluate(Context, InheritanceNode)
    pub fn inheritance(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:896 evaluate(Context, NamespaceDefinitionNode)
    pub fn namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:901 evaluate(Context, ConfigNamespaceDefinitionNode)
    pub fn config_namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:906 evaluate(Context, PackageDefinitionNode)
    pub fn package_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:911 evaluate(Context, PackageIdentifiersNode)
    pub fn package_identifiers(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:916 evaluate(Context, PackageNameNode)
    pub fn package_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:921 evaluate(Context, ProgramNode)
    pub fn program(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let Program {
            pkgdefs,
            statements,
            ..
        } = *cx.ast.get::<Program>(id);
        let mut i = 0;
        while let Some(&n) = cx.ast.node_lists[pkgdefs].get(i) {
            self.eval(cx, n);
            i += 1;
        }
        if let Some(statements) = statements {
            self.eval(cx, statements);
        }

        None
    }

    // java: MetaDataEvaluator.java:936 evaluate(Context, ErrorNode)
    pub fn error(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:941 evaluate(Context, ToObjectNode)
    pub fn to_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:946 evaluate(Context, LoadRegisterNode)
    pub fn load_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:951 evaluate(Context, StoreRegisterNode)
    pub fn store_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:956 evaluate(Context, HasNextNode)
    pub fn has_next(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:961 evaluate(Context, BoxNode)
    pub fn box_(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:966 evaluate(Context, CoerceNode)
    pub fn coerce(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:971 evaluate(Context, PragmaNode)
    pub fn pragma(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:976 evaluate(Context, UsePrecisionNode)
    pub fn use_precision(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:981 evaluate(Context, UseNumericNode)
    pub fn use_numeric(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:986 evaluate(Context, UseRoundingNode)
    pub fn use_rounding(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:991 evaluate(Context, PragmaExpressionNode)
    pub fn pragma_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:996 evaluate(Context, DefaultXMLNamespaceNode)
    pub fn default_xml_namespace(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:1001 evaluate(Context, RegisterNode)
    pub fn register(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let _ = (cx, id);
        None
    }

    // java: MetaDataEvaluator.java:1006 evaluate(Context, TypeExpressionNode)
    pub fn type_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<MetaValue> {
        let expr = cx.ast.get::<TypeExpression>(id).expr;
        self.eval(cx, expr.expect("asc: NPE: TypeExpressionNode.expr"))
    }
}

/// `cx.scope().builder instanceof InstanceBuilder`.
// java: n/a — the `instanceof InstanceBuilder` test of evaluate(Context, VariableBindingNode)
fn scope_is_instance(cx: &Cx) -> bool {
    let scope = cx.scope();
    cx.sema.objects[scope]
        .builder
        .is_some_and(|b| cx.sema.builder_tag(b) == BuilderTag::Instance)
}

/// `obj.setInitOnly(b)` (the `init_only_view` field).
// java: ObjectValue.java:893 setInitOnly(boolean)
fn set_init_only(cx: &mut Cx, obj: ObjId, b: bool) {
    cx.sema.objects[obj].flags.set(ObjFlags::INIT_ONLY_VIEW, b);
}

#[cfg(test)]
#[path = "metadata_tests.rs"]
mod tests;
