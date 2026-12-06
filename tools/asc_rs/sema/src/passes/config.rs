// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConfigurationEvaluator.java
//!
//! Owner: WP E. Conditional compilation: `CONFIG::name` namespaces and
//! constants are defined in throw-away `ConfigurationBuilder` scopes, config
//! references are folded into literals, and definitions whose config
//! attribute is false are replaced by the empty statement.
//!
//! Slot ids and var indices come from session-wide counters, so the scopes
//! and slots this pass creates are allocated in Java order (DESIGN.md §2.12).
//! `Value` results follow Java: `None` is `null`, an `ObjectValue` constant
//! is `Value::Obj`, a name is a fresh `Value::Ref`.

use asc_syntax::ast::{
    ArgumentList, AttributeList, BinaryExpression, BoxExpr, CallExpression, CaseLabel, CatchClause,
    ClassDefinition, Coerce, ConditionalExpression, DefCommon, DoStatement, EvalOverload,
    ExpressionStatement, FinallyClause, ForStatement, FunctionCommon, FunctionDefinition,
    FunctionSignature, IfStatement, Invoke, LabeledStatement, List, LiteralArray, LiteralField,
    LiteralNumber, LiteralObject, LiteralString, LiteralVector, MemberExpression, MetaData,
    NamespaceDefinition, NodeTag, Parameter, ParameterList, ParenExpression, ParenListExpression,
    Pragma, Program, QualifiedIdentifier, ReturnStatement, Selector, SetExpression, StatementList,
    SuperExpression, SuperStatement, SwitchStatement, ThrowStatement, ToObject, TryStatement,
    TypedIdentifier, UnaryExpression, VariableBinding, VariableDefinition, WhileStatement,
    WithStatement, query,
};
use asc_syntax::ast::{Identifier, LiteralBoolean, TokenKind};

use crate::builder::{self, configuration};
use crate::cx::Cx;
use crate::diag::ErrorCode;
use crate::idx::{Atom, LookupSet, NodeId, ObjId, RefId};
use crate::jvm;
use crate::namespace::NsKind;
use crate::numeric::{self, NumberConstantExt, NumberUsage};
use crate::object;
use crate::reference;
use crate::runtime::{
    TYPE_BOOLEAN, TYPE_DECIMAL, TYPE_DOUBLE, TYPE_INT, TYPE_NUMBER, TYPE_STRING, TYPE_UINT_EXTERNAL,
};
use crate::slot::SlotFlags;
use crate::types::{self, TypeId};
use crate::value::{Value, dispatch};

/// `ConfigurationEvaluator.UNDEFINED`
pub const UNDEFINED: &str = "undefined";
/// `ConfigurationEvaluator.TRUE`
pub const TRUE: &str = "true";
/// `ConfigurationEvaluator.FALSE`
pub const FALSE: &str = "false";

/// The result of `lessthan`: Java returns one of the interned constants
/// [`UNDEFINED`], [`TRUE`], [`FALSE`] (compared with `==`), or `null`
/// (`None`, when either side is not a number).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum LessThan {
    Undefined,
    True,
    False,
}

/// Java `ConfigurationEvaluator`: every instance field.
#[derive(Debug, Default)]
pub struct ConfigurationEvaluator {
    /// `fold_expressions`
    pub fold_expressions: bool,
    /// `top_level`
    pub top_level: bool,
    /// `config_namespaces` (lookup only, PORTING.md §1 #10)
    pub config_namespaces: LookupSet<Atom>,
}

impl ConfigurationEvaluator {
    // java: ConfigurationEvaluator.java:41 ConfigurationEvaluator() (field initialisers)
    pub fn new() -> Self {
        Self::default()
    }
}

impl ConfigurationEvaluator {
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

    /// `cx.booleanTrue()` / `cx.booleanFalse()`.
    // java: ConfigurationEvaluator.java:49 getBooleanObjectValue(Context, boolean)
    fn get_boolean_object_value(cx: &mut Cx, b: bool) -> Value {
        Value::Obj(if b {
            cx.boolean_true()
        } else {
            cx.boolean_false()
        })
    }

    // java: ConfigurationEvaluator.java:60 checkFeature(Context, Node)
    pub fn check_feature(&mut self, cx: &mut Cx, id: NodeId) -> bool {
        let _ = (cx, id);
        true
    }
}

// ---- small helpers (Java field reads and casts) ----

/// `node.pos()`.
// java: n/a — Node.pos()
fn pos(cx: &Cx, id: NodeId) -> u32 {
    query::pos(cx.ast, id)
}

/// `ref.getPosition()` as an error position.
// java: n/a — ReferenceValue.getPosition() passed to Context.error
fn ref_pos(cx: &Cx, r: RefId) -> u32 {
    query::java_position(cx.sema.refs[r].src_position)
}

/// `node.getPosition()` as a `ReferenceValue.setPosition` argument.
// java: n/a — Node.getPosition()
fn node_position(cx: &Cx, id: NodeId) -> i32 {
    i32::try_from(query::pos(cx.ast, id)).expect("asc: positions fit 26 bits")
}

/// `ti.getTypeValue()` of `obj.getType(cx)` (Java may see `null`).
// java: n/a — `obj.getType(cx).getTypeValue()`
fn type_value_of(cx: &mut Cx, obj: ObjId) -> Option<TypeId> {
    let ti = object::get_type(cx, obj);
    cx.sema.type_infos[ti].ty
}

/// `obj.getNumberUsage()` as the value `getValueOfNumberLiteral` reads.
// java: n/a — ObjectValue.getNumberUsage()
fn number_usage_of(cx: &Cx, obj: ObjId) -> Option<NumberUsage> {
    cx.sema.objects[obj]
        .number_usage
        .map(|u| cx.sema.number_usages[u])
}

/// `node.numberUsage` of an AST node, by value.
// java: n/a — `node.numberUsage`
fn node_number_usage(cx: &Cx, u: Option<asc_syntax::ast::NumberUsageId>) -> Option<NumberUsage> {
    u.map(|u| cx.sema.number_usages[u])
}

/// `new ObjectValue(text, type)` with the text interned.
// java: ObjectValue.java:194 ObjectValue(String, TypeValue)
fn new_constant(cx: &mut Cx, text: &str, ty: TypeId) -> Value {
    let value = cx.atoms.intern(text);
    Value::Obj(object::new_value(cx.sema, value, Some(ty)))
}

/// A `ConfigurationBuilder` scope (`new ObjectValue(cx, new
/// ConfigurationBuilder(), null)`).
// java: ConfigurationEvaluator.java:162 (new ConfigurationBuilder + new ObjectValue)
fn new_config_scope(cx: &mut Cx) -> ObjId {
    let bui = cx.sema.new_builder(configuration::new());
    object::new_built(cx, bui, None)
}

// ---- evaluate(Context, XxxNode) arms (NAMING.md R2), in Java declaration order ----

impl ConfigurationEvaluator {
    // java: ConfigurationEvaluator.java:64 evaluate(Context, Node)
    pub fn node(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:68 evaluate(Context, IncrementNode)
    pub fn increment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.fold_selector_expr(cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:73 evaluate(Context, DeleteExpressionNode)
    pub fn delete_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.fold_selector_expr(cx, id);
        None
    }

    /// `node.expr = evalAndFold(cx, node.expr)` on a selector.
    // java: n/a — shared body of the IncrementNode/DeleteExpressionNode/SuperExpression-like arms
    fn fold_selector_expr(&mut self, cx: &mut Cx, id: NodeId) {
        let expr = cx.ast.get::<Selector>(id).expr;
        let e = self.eval_and_fold_opt(cx, expr);
        cx.ast.get_mut::<Selector>(id).expr = e;
    }

    // java: ConfigurationEvaluator.java:78 evaluate(Context, IdentifierNode)
    pub fn identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let name = cx.ast.get::<Identifier>(id).name;
        let public = cx.public_namespace();
        let r = reference::new_single_ns(cx, None, name, public, TokenKind::Get as i32);
        Some(Value::Ref(r))
    }

    // java: ConfigurationEvaluator.java:82 evaluate(Context, InvokeNode)
    pub fn invoke(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let args = cx.ast.get::<Invoke>(id).args;
        self.eval(cx, args.expect("asc: NPE: InvokeNode.args"));
        self.fold_selector_expr(cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:88 evaluate(Context, ThisExpressionNode)
    pub fn this_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    /// `CONFIG::name`: a reference qualified by the config namespace that
    /// the qualifier names, else `null`.
    // java: ConfigurationEvaluator.java:92 evaluate(Context, QualifiedIdentifierNode)
    pub fn qualified_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let mut result = None;

        let qualifier = cx.ast.get::<QualifiedIdentifier>(id).qualifier;
        let mut val = match qualifier {
            Some(q) => self.eval(cx, q),
            None => None,
        };
        let attrs = qualifier.filter(|&q| cx.ast.tag(q) == NodeTag::AttributeList);
        let single_attr = attrs.filter(|&a| cx.ast.get::<AttributeList>(a).items.len() == 1);
        if let Some(a) = single_attr {
            // We are probably in a variable definition
            let item = cx.ast.get::<AttributeList>(a).items[0];
            val = self.eval(cx, item);
            if let Some(r) = val.and_then(Value::as_ref)
                && let Some(ns) = Self::config_ns_of(cx, r)
            {
                let name = cx.ast.get::<Identifier>(id).name;
                let ns = cx.sema.as_ns(ns);
                let temp = reference::new_single_ns(cx, None, name, ns, TokenKind::Get as i32);
                let q = qualifier.expect("asc: attrs is the qualifier");
                cx.sema.refs[temp].src_position = node_position(cx, q);
                result = Some(Value::Ref(temp));
            }
        } else if let Some(r) = val.and_then(Value::as_ref)
            && let Some(ns) = Self::config_ns_of(cx, r)
        {
            let name = cx.ast.get::<Identifier>(id).name;
            let ns = cx.sema.as_ns(ns);
            let temp = reference::new_single_ns(cx, None, name, ns, TokenKind::Get as i32);
            cx.sema.refs[temp].src_position = node_position(cx, id);
            result = Some(Value::Ref(temp));
        }
        result
    }

    /// `s = ref.getSlot(cx); s != null && s.getObjectValue() != null &&
    /// s.getObjectValue().isConfigNS()`: the config namespace object.
    // java: ConfigurationEvaluator.java:104 (shared by both branches of evaluate(Context, QualifiedIdentifierNode))
    fn config_ns_of(cx: &mut Cx, r: RefId) -> Option<ObjId> {
        let s = reference::get_slot(cx, r, TokenKind::Get as i32)?;
        let ov = cx.sema.slots[s].get_object_value()?;
        object::is_config_ns(cx.sema, ov).then_some(ov)
    }

    // java: ConfigurationEvaluator.java:128 evaluate(Context, QualifiedExpressionNode)
    pub fn qualified_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None // Should this do anything?
    }

    // java: ConfigurationEvaluator.java:132 evaluate(Context, LiteralBooleanNode)
    pub fn literal_boolean(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let value = cx.ast.get::<LiteralBoolean>(id).value;
        Some(Self::get_boolean_object_value(cx, value))
    }

    // java: ConfigurationEvaluator.java:136 evaluate(Context, LiteralNumberNode)
    pub fn literal_number(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let LiteralNumber {
            value,
            number_usage,
            ..
        } = *cx.ast.get::<LiteralNumber>(id);
        let usage = node_number_usage(cx, number_usage);
        let mut ty = None;
        let numeric = numeric::get_value_of_number_literal(cx, value, &mut ty, usage);
        let n = cx.ast.get_mut::<LiteralNumber>(id);
        n.numeric_value = Some(numeric);
        n.r#type = ty.map(TypeId::obj);
        Some(Value::Obj(object::new_value(cx.sema, value, ty)))
    }

    // java: ConfigurationEvaluator.java:143 evaluate(Context, LiteralStringNode)
    pub fn literal_string(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let value = cx.ast.get::<LiteralString>(id).value;
        let string = cx.string_type();
        Some(Value::Obj(object::new_value(cx.sema, value, Some(string))))
    }

    // java: ConfigurationEvaluator.java:147 evaluate(Context, LiteralNullNode)
    pub fn literal_null(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:151 evaluate(Context, LiteralRegExpNode)
    pub fn literal_reg_exp(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:155 evaluate(Context, LiteralXMLNode)
    pub fn literal_xml(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:159 evaluate(Context, FunctionCommonNode)
    pub fn function_common(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let FunctionCommon {
            signature, body, ..
        } = *cx.ast.get::<FunctionCommon>(id);
        self.eval(
            cx,
            signature.expect("asc: NPE: FunctionCommonNode.signature"),
        );

        let scope = new_config_scope(cx);
        cx.push_scope(scope);

        self.eval(cx, body.expect("asc: NPE: FunctionCommonNode.body"));

        cx.pop_scope();

        None
    }

    // java: ConfigurationEvaluator.java:173 evaluate(Context, ParenExpressionNode)
    pub fn paren_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<ParenExpression>(id).expr;
        let e = self.eval_and_fold_opt(cx, expr);
        cx.ast.get_mut::<ParenExpression>(id).expr = e;
        None
    }

    // java: ConfigurationEvaluator.java:178 evaluate(Context, ParenListExpressionNode)
    pub fn paren_list_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<ParenListExpression>(id).expr;
        let e = self.eval_and_fold_opt(cx, expr);
        cx.ast.get_mut::<ParenListExpression>(id).expr = e;
        None
    }

    /// Array and object literal elements `CONFIG::x, elem` (a two-item
    /// `ListNode` led by a config name) become `elem` when the config
    /// constant is true, and are removed otherwise.
    ///
    /// QUIRK: the loop stops before index 0, so the first element is never
    /// considered.
    // java: ConfigurationEvaluator.java:183 evalArrayOrObjectArgList(Context, ArgumentListNode)
    fn eval_array_or_object_arg_list(&mut self, cx: &mut Cx, list: Option<NodeId>) {
        let Some(list) = list else { return };
        let size = cx.ast.get::<ArgumentList>(list).items.len();
        for i in (1..size).rev() {
            let n = cx.ast.get::<ArgumentList>(list).items[i];
            let Some(l) = n.filter(|&n| cx.ast.is::<List>(n)) else {
                continue;
            };
            let items = cx.ast.get::<List>(l).items.clone();
            if items.len() != 2 {
                continue;
            }
            let first = list_item(&items, 0);
            if !query::is_configuration_name(cx.ast, first) {
                continue;
            }
            let config_val = self.eval(cx, first);
            let Some(r) = config_val
                .and_then(Value::as_ref)
                .filter(|&r| reference::is_config_ref(cx.sema, r))
            else {
                continue;
            };
            let v = dispatch::get_value(cx, Value::Ref(r));
            if v.is_none() {
                let name = cx.atoms.str(cx.sema.refs[r].name).to_owned();
                let p = ref_pos(cx, r);
                cx.error(p, ErrorCode::UnfoundProperty, &[&name]);
            } else {
                let obj = reference::get_value(cx, r)
                    .map(|v| v.as_obj().expect("asc: ClassCastException: config value"))
                    .expect("asc: NPE: config value");
                let b = Self::to_boolean(cx, obj);
                if b == Some(true) {
                    let second = list_item(&cx.ast.get::<List>(l).items, 1);
                    cx.ast.get_mut::<ArgumentList>(list).items[i] = Some(second);
                } else {
                    cx.ast.get_mut::<ArgumentList>(list).items.remove(i);
                }
            }
        }
    }

    // java: ConfigurationEvaluator.java:220 evaluate(Context, LiteralObjectNode)
    pub fn literal_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(fieldlist) = cx.ast.get::<LiteralObject>(id).fieldlist {
            self.eval_array_or_object_arg_list(cx, Some(fieldlist));
            self.eval(cx, fieldlist);
        }
        None
    }

    // java: ConfigurationEvaluator.java:229 evaluate(Context, LiteralFieldNode)
    pub fn literal_field(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let name = cx.ast.get::<LiteralField>(id).name;
        let name = self.eval_and_fold_opt(cx, name);
        cx.ast.get_mut::<LiteralField>(id).name = name;
        let value = cx.ast.get::<LiteralField>(id).value;
        let value = self.eval_and_fold_opt(cx, value);
        cx.ast.get_mut::<LiteralField>(id).value = value;
        None
    }

    // java: ConfigurationEvaluator.java:235 evaluate(Context, LiteralArrayNode)
    pub fn literal_array(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(elementlist) = cx.ast.get::<LiteralArray>(id).elementlist {
            self.eval_array_or_object_arg_list(cx, Some(elementlist));
            self.eval(cx, elementlist);
        }
        None
    }

    // java: ConfigurationEvaluator.java:244 evaluate(Context, LiteralVectorNode)
    pub fn literal_vector(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let LiteralVector {
            r#type,
            elementlist,
            ..
        } = *cx.ast.get::<LiteralVector>(id);
        self.eval(cx, r#type.expect("asc: NPE: LiteralVectorNode.type"));
        if let Some(elementlist) = elementlist {
            self.eval_array_or_object_arg_list(cx, Some(elementlist));
            self.eval(cx, elementlist);
        }
        None
    }

    // java: ConfigurationEvaluator.java:254 evaluate(Context, SuperExpressionNode)
    pub fn super_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<SuperExpression>(id).expr;
        let e = self.eval_and_fold_opt(cx, expr);
        cx.ast.get_mut::<SuperExpression>(id).expr = e;
        None
    }

    // java: ConfigurationEvaluator.java:259 evaluate(Context, SuperStatementNode)
    pub fn super_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let call = cx.ast.get::<SuperStatement>(id).call;
        self.eval(cx, call.expect("asc: NPE: SuperStatementNode.call"));
        None
    }

    // java: ConfigurationEvaluator.java:264 evaluate(Context, MemberExpressionNode)
    pub fn member_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(base) = cx.ast.get::<MemberExpression>(id).base {
            let b = self.eval_and_fold(cx, base);
            cx.ast.get_mut::<MemberExpression>(id).base = Some(b);
        }
        let selector = cx.ast.get::<MemberExpression>(id).selector;
        self.eval(cx, selector)
    }

    // java: ConfigurationEvaluator.java:273 evaluate(Context, CallExpressionNode)
    pub fn call_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(args) = cx.ast.get::<CallExpression>(id).args {
            self.eval(cx, args);
        }
        None
    }

    // java: ConfigurationEvaluator.java:278 evaluate(Context, GetExpressionNode)
    pub fn get_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<Selector>(id).expr;
        self.eval(cx, expr.expect("asc: NPE: GetExpressionNode.expr"))
    }

    // java: ConfigurationEvaluator.java:283 evaluate(Context, ApplyTypeExprNode)
    pub fn apply_type_expr(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:288 evaluate(Context, SetExpressionNode)
    pub fn set_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let args = cx.ast.get::<SetExpression>(id).args;
        self.eval(cx, args.expect("asc: NPE: SetExpressionNode.args"));
        None
    }

    /// ECMA `ToBoolean` of a constant, or `None` for other types.
    // java: ConfigurationEvaluator.java:293 toBoolean(Context, ObjectValue)
    fn to_boolean(cx: &mut Cx, obj: ObjId) -> Option<bool> {
        let tv = type_value_of(cx, obj)?;
        if tv == cx.boolean_type() {
            Some(object::boolean_value(cx.sema, cx.atoms, obj))
        } else if tv == cx.string_type() {
            let s = object::get_value(cx.sema, obj);
            // `s == null || "".equals(s)`: Atom::EMPTY stands for both.
            Some(!cx.atoms.str(s).is_empty())
        } else if is_numeric_type(cx, Some(tv)) {
            let s = object::get_value(cx.sema, obj);
            let usage = number_usage_of(cx, obj);
            let mut ty = None;
            let d = numeric::get_value_of_number_literal(cx, s, &mut ty, usage).double_value();
            Some(!(d.is_nan() || d == 0.0))
        } else {
            None
        }
    }

    /// ECMA `ToString` of a constant (numbers in Java formatting), or `None`.
    // java: ConfigurationEvaluator.java:325 toString(Context, ObjectValue)
    fn to_string(cx: &mut Cx, obj: ObjId) -> Option<String> {
        let tv = type_value_of(cx, obj)?;
        if tv == cx.boolean_type() {
            let b = object::boolean_value(cx.sema, cx.atoms, obj);
            Some(if b { "true" } else { "false" }.to_owned())
        } else if tv == cx.string_type() {
            Some(cx.atoms.str(object::get_value(cx.sema, obj)).to_owned())
        } else if is_numeric_type(cx, Some(tv)) {
            let s = object::get_value(cx.sema, obj);
            let usage = number_usage_of(cx, obj);
            let mut ty = None;
            let v = numeric::get_value_of_number_literal(cx, s, &mut ty, usage);
            Some(v.to_java_string())
        } else {
            None
        }
    }

    /// ECMA `ToNumber` of a constant; `None` for other types and for strings
    /// that are not numbers (Java catches the `NumberFormatException`).
    // java: ConfigurationEvaluator.java:350 toNumber(Context, ObjectValue)
    fn to_number(cx: &mut Cx, obj: ObjId) -> Option<f64> {
        let tv = type_value_of(cx, obj)?;
        if tv == cx.boolean_type() {
            let b = object::boolean_value(cx.sema, cx.atoms, obj);
            Some(if b { 1.0 } else { 0.0 })
        } else if tv == cx.string_type() || is_numeric_type(cx, Some(tv)) {
            let s = object::get_value(cx.sema, obj);
            let usage = number_usage_of(cx, obj);
            let mut ty = None;
            numeric::try_get_value_of_number_literal(cx, s, &mut ty, usage)
                .ok()
                .map(|v| v.double_value())
        } else {
            None
        }
    }

    /// `(int)` of [`Self::to_number`]; NaN, infinities and zero give 0.
    // java: ConfigurationEvaluator.java:377 toInt(Context, ObjectValue)
    fn to_int(cx: &mut Cx, obj: ObjId) -> Option<i32> {
        let d = Self::to_number(cx, obj)?;
        Some(if d.is_infinite() || d.is_nan() || d == 0.0 {
            0
        } else {
            jvm::d2i(d)
        })
    }

    /// `(long)` of [`Self::to_number`]; NaN, infinities and zero give 0.
    // java: ConfigurationEvaluator.java:391 toUInt(Context, ObjectValue)
    fn to_uint(cx: &mut Cx, obj: ObjId) -> Option<i64> {
        let d = Self::to_number(cx, obj)?;
        Some(if d.is_infinite() || d.is_nan() || d == 0.0 {
            0
        } else {
            jvm::d2l(d)
        })
    }

    /// Folds `!` of a constant while a config initializer is evaluated.
    // java: ConfigurationEvaluator.java:405 evaluate(Context, UnaryExpressionNode)
    pub fn unary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let mut val = None;
        let expr = cx.ast.get::<UnaryExpression>(id).expr;
        if self.fold_expressions {
            let mut expr_val = self.eval(cx, expr);

            if let Some(new_expr) = self.fold_ref_value(cx, expr_val) {
                cx.ast.get_mut::<UnaryExpression>(id).expr = new_expr;
                expr_val = self.eval(cx, new_expr);
            }

            if let Some(expr_ov) = expr_val
                .filter(|&v| dispatch::has_value(cx.sema, v))
                .and_then(Value::as_obj)
                && cx.ast.get::<UnaryExpression>(id).op == TokenKind::Not
                && let Some(b) = Self::to_boolean(cx, expr_ov)
            {
                val = Some(Self::get_boolean_object_value(cx, !b));
            }
        } else {
            let e = self.eval_and_fold(cx, expr);
            cx.ast.get_mut::<UnaryExpression>(id).expr = e;
        }
        val
    }

    /// Folds arithmetic, logical, comparison and bit operators on constants
    /// while a config initializer is evaluated.
    // java: ConfigurationEvaluator.java:439 evaluate(Context, BinaryExpressionNode)
    pub fn binary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let mut val = None;
        if self.fold_expressions {
            let BinaryExpression { lhs, rhs, .. } = *cx.ast.get::<BinaryExpression>(id);
            let mut lhs_val = self.eval(cx, lhs);
            let mut rhs_val = self.eval(cx, rhs);

            let new_lhs = self.fold_ref_value(cx, lhs_val);
            let new_rhs = self.fold_ref_value(cx, rhs_val);
            if let Some(new_lhs) = new_lhs {
                cx.ast.get_mut::<BinaryExpression>(id).lhs = new_lhs;
                lhs_val = self.eval(cx, new_lhs);
            }
            if let Some(new_rhs) = new_rhs {
                cx.ast.get_mut::<BinaryExpression>(id).rhs = new_rhs;
                rhs_val = self.eval(cx, new_rhs);
            }

            if let (Some(lv), Some(rv)) = (lhs_val, rhs_val)
                && dispatch::has_value(cx.sema, lv)
                && dispatch::has_value(cx.sema, rv)
            {
                // `hasValue()` holds only for an ObjectValue.
                let lhs_ov = lv.as_obj().expect("asc: hasValue implies ObjectValue");
                let rhs_ov = rv.as_obj().expect("asc: hasValue implies ObjectValue");
                val = self.fold_binary(cx, id, lhs_ov, rhs_ov);
            }
        } else {
            let BinaryExpression { lhs, .. } = *cx.ast.get::<BinaryExpression>(id);
            let l = self.eval_and_fold(cx, lhs);
            cx.ast.get_mut::<BinaryExpression>(id).lhs = l;
            let rhs = cx.ast.get::<BinaryExpression>(id).rhs;
            let r = self.eval_and_fold(cx, rhs);
            cx.ast.get_mut::<BinaryExpression>(id).rhs = r;
        }
        val
    }

    /// The `switch(node.op)` of the folding branch.
    // java: ConfigurationEvaluator.java:464 (the operator switch of evaluate(Context, BinaryExpressionNode))
    fn fold_binary(&self, cx: &mut Cx, id: NodeId, lhs_ov: ObjId, rhs_ov: ObjId) -> Option<Value> {
        use TokenKind as K;
        let BinaryExpression {
            op, number_usage, ..
        } = *cx.ast.get::<BinaryExpression>(id);
        let usage = node_number_usage(cx, number_usage);

        let lt = type_value_of(cx, lhs_ov);
        let rt = type_value_of(cx, rhs_ov);

        // Both operands through getValueOfNumberLiteral with the node's usage.
        let numbers = |cx: &mut Cx| {
            let mut ty = None;
            let ls = object::get_value(cx.sema, lhs_ov);
            let ld = numeric::get_value_of_number_literal(cx, ls, &mut ty, usage).double_value();
            let rs = object::get_value(cx.sema, rhs_ov);
            let rd = numeric::get_value_of_number_literal(cx, rs, &mut ty, usage).double_value();
            (ld, rd)
        };

        match op {
            K::Plus => {
                if is_numeric_type(cx, lt) && is_numeric_type(cx, rt) {
                    let (ld, rd) = numbers(cx);
                    let d = ld + rd;
                    let number = cx.number_type();
                    return Some(new_constant(cx, &jvm::double_to_string(d), number));
                }
                let string = Some(cx.string_type());
                if lt == string || rt == string {
                    let ls = Self::to_string(cx, lhs_ov);
                    let rs = Self::to_string(cx, rhs_ov);
                    // Java `ls + rs` prints `null` for a null operand.
                    let s = format!(
                        "{}{}",
                        ls.as_deref().unwrap_or("null"),
                        rs.as_deref().unwrap_or("null")
                    );
                    let string = cx.string_type();
                    return Some(new_constant(cx, &s, string));
                }
                None
            }
            K::Minus | K::Mult | K::Div | K::Modulus => {
                if is_numeric_type(cx, lt) && is_numeric_type(cx, rt) {
                    let (ld, rd) = numbers(cx);
                    let d = match op {
                        K::Minus => ld - rd,
                        K::Mult => ld * rd,
                        K::Div => ld / rd,
                        // Java `%` on doubles is the truncated remainder, as Rust's.
                        _ => ld % rd,
                    };
                    let number = cx.number_type();
                    return Some(new_constant(cx, &jvm::double_to_string(d), number));
                }
                // QUIRK: the `break` is inside the `if`, so non-numeric
                // operands fall through into the LOGICALOR case.
                Self::fold_logical(cx, lhs_ov, rhs_ov, |a, b| a || b)
            }
            K::LogicalOr => Self::fold_logical(cx, lhs_ov, rhs_ov, |a, b| a || b),
            K::LogicalAnd => Self::fold_logical(cx, lhs_ov, rhs_ov, |a, b| a && b),
            K::Equals | K::NotEquals => {
                let b = Self::compare(cx, lhs_ov, rhs_ov);
                Some(Self::get_boolean_object_value(
                    cx,
                    if op == K::NotEquals { !b } else { b },
                ))
            }
            K::LessThan | K::GreaterThanOrEquals => {
                let less_result = Self::lessthan(cx, lhs_ov, rhs_ov);
                // QUIRK: a `null` result matches neither constant, so it
                // counts as the third case.
                let b = if op == K::LessThan {
                    !matches!(less_result, Some(LessThan::Undefined | LessThan::False))
                } else {
                    !matches!(less_result, Some(LessThan::Undefined | LessThan::True))
                };
                Some(Self::get_boolean_object_value(cx, b))
            }
            K::LessThanOrEquals | K::GreaterThan => {
                let less_result = Self::lessthan(cx, rhs_ov, lhs_ov);
                let b = if op == K::LessThanOrEquals {
                    !matches!(less_result, Some(LessThan::Undefined | LessThan::True))
                } else {
                    !matches!(less_result, Some(LessThan::Undefined | LessThan::False))
                };
                Some(Self::get_boolean_object_value(cx, b))
            }
            K::LeftShift | K::RightShift => {
                let li = Self::to_int(cx, lhs_ov);
                let ri = Self::to_int(cx, rhs_ov);
                let (li, ri) = (li?, ri?);
                let ri = (ri & 0x1F) as u32;
                let r = if op == K::LeftShift {
                    li.wrapping_shl(ri)
                } else {
                    li >> ri
                };
                let int = cx.int_type();
                Some(new_constant(cx, &r.to_string(), int))
            }
            K::UnsignedRightShift => {
                let ll = Self::to_uint(cx, lhs_ov);
                let rl = Self::to_uint(cx, rhs_ov);
                let (ll, rl) = (ll?, rl?);
                let rl = (rl & 0x1F) as u32;
                // QUIRK: a Java `long >>>`, so a negative left side becomes
                // a huge positive value; the result is still typed int.
                let r = ((ll as u64) >> rl) as i64;
                let int = cx.int_type();
                Some(new_constant(cx, &r.to_string(), int))
            }
            K::BitwiseAnd | K::BitwiseXor | K::BitwiseOr => {
                let li = Self::to_int(cx, lhs_ov);
                let ri = Self::to_int(cx, rhs_ov);
                let (li, ri) = (li?, ri?);
                let result = match op {
                    K::BitwiseAnd => li & ri,
                    K::BitwiseOr => li | ri,
                    _ => li ^ ri,
                };
                let int = cx.int_type();
                Some(new_constant(cx, &result.to_string(), int))
            }
            _ => None,
        }
    }

    /// The LOGICALOR/LOGICALAND cases: both operands must convert.
    // java: ConfigurationEvaluator.java:514 (the LOGICALOR_TOKEN/LOGICALAND_TOKEN cases)
    fn fold_logical(
        cx: &mut Cx,
        lhs_ov: ObjId,
        rhs_ov: ObjId,
        f: fn(bool, bool) -> bool,
    ) -> Option<Value> {
        let b = Self::to_boolean(cx, lhs_ov);
        let b2 = Self::to_boolean(cx, rhs_ov);
        match (b, b2) {
            (Some(b), Some(b2)) => Some(Self::get_boolean_object_value(cx, f(b, b2))),
            _ => None,
        }
    }

    /// The abstract relational comparison `lhs < rhs` on numbers.
    // java: ConfigurationEvaluator.java:661 lessthan(Context, ObjectValue, ObjectValue)
    fn lessthan(cx: &mut Cx, lhs: ObjId, rhs: ObjId) -> Option<LessThan> {
        let ld = Self::to_number(cx, lhs);
        let rd = Self::to_number(cx, rhs);
        let (ld, rd) = (ld?, rd?);
        if ld.is_nan() || rd.is_nan() {
            return Some(LessThan::Undefined);
        }
        if ld == rd {
            return Some(LessThan::False);
        }
        if ld.is_infinite() {
            return Some(if ld > 0.0 {
                LessThan::False
            } else {
                LessThan::True
            });
        }
        if rd.is_infinite() {
            return Some(if rd < 0.0 {
                LessThan::False
            } else {
                LessThan::True
            });
        }
        Some(if ld < rd {
            LessThan::True
        } else {
            LessThan::False
        })
    }

    /// Loose equality of two constants.
    // java: ConfigurationEvaluator.java:698 compare(Context, ObjectValue, ObjectValue)
    fn compare(cx: &mut Cx, lhs: ObjId, rhs: ObjId) -> bool {
        if !(object::has_value(cx.sema, lhs) && object::has_value(cx.sema, rhs)) {
            return false;
        }
        if lhs == rhs {
            return true;
        }
        let rhs_type = type_value_of(cx, rhs);
        let lhs_type = type_value_of(cx, lhs);

        if lhs_type == rhs_type {
            if lhs_type == Some(cx.string_type()) {
                let l = cx.atoms.str(object::get_value(cx.sema, lhs)).to_owned();
                return Self::to_string(cx, rhs).as_deref() == Some(l.as_str());
            } else if lhs_type == Some(cx.boolean_type()) {
                let b1 = Self::to_boolean(cx, lhs).expect("asc: NPE: toBoolean");
                let b2 = Self::to_boolean(cx, rhs).expect("asc: NPE: toBoolean");
                return b1 == b2;
            } else if is_numeric_type(cx, lhs_type) {
                let d1 = Self::to_number(cx, lhs).expect("asc: NPE: toNumber");
                let d2 = Self::to_number(cx, rhs).expect("asc: NPE: toNumber");
                return d1 == d2;
            }
        } else {
            let string = Some(cx.string_type());
            let boolean = Some(cx.boolean_type());
            if (is_numeric_type(cx, lhs_type) && is_numeric_type(cx, rhs_type))
                || (is_numeric_type(cx, lhs_type) && rhs_type == string)
                || (lhs_type == string && is_numeric_type(cx, rhs_type))
                || lhs_type == boolean
                || rhs_type == boolean
            {
                let d1 = Self::to_number(cx, lhs);
                let d2 = Self::to_number(cx, rhs);
                return matches!((d1, d2), (Some(d1), Some(d2)) if d1 == d2);
            }
        }
        false
    }

    // java: ConfigurationEvaluator.java:761 evaluate(Context, ConditionalExpressionNode)
    pub fn conditional_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let c = cx.ast.get::<ConditionalExpression>(id).condition;
        let c = self.eval_and_fold(cx, c);
        cx.ast.get_mut::<ConditionalExpression>(id).condition = c;
        let t = cx.ast.get::<ConditionalExpression>(id).thenexpr;
        let t = self.eval_and_fold(cx, t);
        cx.ast.get_mut::<ConditionalExpression>(id).thenexpr = t;
        let e = cx.ast.get::<ConditionalExpression>(id).elseexpr;
        let e = self.eval_and_fold(cx, e);
        cx.ast.get_mut::<ConditionalExpression>(id).elseexpr = e;
        None
    }

    // java: ConfigurationEvaluator.java:768 evaluate(Context, ArgumentListNode)
    pub fn argument_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let size = cx.ast.get::<ArgumentList>(id).items.len();
        for i in 0..size {
            if let Some(n) = cx.ast.get::<ArgumentList>(id).items[i] {
                let temp = self.eval_and_fold(cx, n);
                if temp != n {
                    cx.ast.get_mut::<ArgumentList>(id).items[i] = Some(temp);
                }
            }
        }
        None
    }

    // java: ConfigurationEvaluator.java:783 evaluate(Context, ListNode)
    pub fn list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let mut val = None;
        let size = cx.ast.get::<List>(id).items.len();
        for i in 0..size {
            let n = cx.ast.get::<List>(id).items[i].expect("asc: NPE: ListNode item");
            val = self.eval(cx, n);
            if let Some(temp) = self.fold_ref_value(cx, val) {
                cx.ast.get_mut::<List>(id).items[i] = Some(temp);
                val = self.eval(cx, temp);
            }
        }
        val
    }

    /// Drops definitions whose config attribute is false (and the metadata
    /// before them), evaluates the rest, and attaches metadata across
    /// `CONFIG::x { … }` blocks.
    // java: ConfigurationEvaluator.java:799 evaluate(Context, StatementListNode)
    pub fn statement_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(config_attrs) = cx.ast.get::<StatementList>(id).config_attrs {
            self.eval(cx, config_attrs);
            if !cx.ast.get::<AttributeList>(config_attrs).compile_definition {
                cx.ast.get_mut::<StatementList>(id).items.clear();
            }
            cx.ast.get_mut::<StatementList>(id).config_attrs = None;
        }

        let size = cx.ast.get::<StatementList>(id).items.len();
        for i in 0..size {
            let n = cx.ast.get::<StatementList>(id).items[i];
            match n {
                Some(def) if query::is_definition(cx.ast, def) => {
                    if let Some(attrs) = cx.ast.get::<DefCommon>(def).attrs {
                        self.eval(cx, attrs);

                        if !cx.ast.get::<AttributeList>(attrs).compile_definition {
                            let empty = cx.nf(|nf| nf.empty_statement());
                            cx.ast.get_mut::<StatementList>(id).items[i] = Some(empty);
                            Self::remove_meta_data(cx, def, id, i);
                            continue;
                        }
                    }

                    let def_tag = cx.ast.tag(def);
                    let old_toplevel = self.top_level;
                    if !matches!(
                        def_tag,
                        NodeTag::ConfigNamespaceDefinition | NodeTag::VariableDefinition
                    ) {
                        self.top_level = false;
                    }

                    self.eval(cx, def);

                    self.top_level = old_toplevel;

                    if def_tag == NodeTag::VariableDefinition {
                        let list = cx.ast.get::<VariableDefinition>(def).list;
                        if cx.ast.get::<List>(list).items.is_empty() {
                            Self::remove_meta_data(cx, def, id, i);
                            let empty = cx.nf(|nf| nf.empty_statement());
                            cx.ast.get_mut::<StatementList>(id).items[i] = Some(empty);
                        }
                    }
                }
                Some(stmt) if cx.ast.tag(stmt) == NodeTag::StatementList => {
                    if let Some(config_attrs) = cx.ast.get::<StatementList>(stmt).config_attrs {
                        self.eval(cx, config_attrs);
                        if cx.ast.get::<AttributeList>(config_attrs).compile_definition {
                            Self::attach_block_metadata(cx, id, i, stmt);
                        } else {
                            let empty = cx.nf(|nf| nf.empty_statement());
                            cx.ast.get_mut::<StatementList>(id).items[i] = Some(empty);
                        }
                        cx.ast.get_mut::<StatementList>(stmt).config_attrs = None;
                    }
                    let n = cx.ast.get::<StatementList>(id).items[i];
                    let temp = self.eval_and_fold_opt(cx, n);
                    if temp != n {
                        cx.ast.get_mut::<StatementList>(id).items[i] = temp;
                    }
                }
                _ => {
                    // (`n` is not a StatementListNode here.)
                    let old_top_level = self.top_level;
                    self.top_level = false;

                    let temp = self.eval_and_fold_opt(cx, n);
                    if temp != n {
                        cx.ast.get_mut::<StatementList>(id).items[i] = temp;
                    }

                    self.top_level = old_top_level;
                }
            }
        }

        None
    }

    /// The kept `CONFIG::x { … }` block at `list.items[i]`: metadata just
    /// before the block goes to the block's first definition, and metadata
    /// at the end of the block goes to the next definition after it.
    // java: ConfigurationEvaluator.java:854 (the compileDefinition branch of evaluate(Context, StatementListNode))
    fn attach_block_metadata(cx: &mut Cx, list: NodeId, i: usize, stmt: NodeId) {
        // Look for previous Metadata/DocComments if the stmtlist starts with a definition
        if let Some(def) = Self::starts_with_definition(cx, stmt) {
            for m in (0..i).rev() {
                let temp = cx.ast.get::<StatementList>(list).items[m];
                if let Some(meta) = temp.filter(|&t| cx.ast.is::<MetaData>(t)) {
                    cx.ast.get_mut::<MetaData>(meta).def = Some(def);
                    query::add_meta_data_node(cx.ast, def, meta);
                } else if !temp.is_some_and(|t| {
                    matches!(
                        cx.ast.tag(t),
                        NodeTag::IncludeDirective | NodeTag::EmptyStatement
                    )
                }) {
                    break;
                }
            }
        }
        let ends_with_metadata =
            query::last(cx.ast, stmt).is_some_and(|l| cx.ast.is::<MetaData>(l));
        if ends_with_metadata && let Some(def) = Self::find_next_definition(cx, list, i + 1) {
            let size = cx.ast.get::<StatementList>(stmt).items.len();
            for m in (0..size).rev() {
                let temp = cx.ast.get::<StatementList>(stmt).items[m];
                if let Some(meta) = temp.filter(|&t| cx.ast.is::<MetaData>(t)) {
                    cx.ast.get_mut::<MetaData>(meta).def = Some(def);
                    query::add_meta_data_node(cx.ast, def, meta);
                } else if !temp.is_some_and(|t| {
                    matches!(
                        cx.ast.tag(t),
                        NodeTag::IncludeDirective | NodeTag::EmptyStatement
                    )
                }) {
                    break;
                }
            }
        }
    }

    /// Replaces the metadata nodes before a removed definition with the
    /// empty statement and drops the definition's metadata list.
    // java: ConfigurationEvaluator.java:928 removeMetaData(Context, DefinitionNode, StatementListNode, int)
    fn remove_meta_data(cx: &mut Cx, def: NodeId, list: NodeId, def_index: usize) {
        if cx.ast.get::<DefCommon>(def).meta_data.is_none() {
            return;
        }
        for i in (0..def_index).rev() {
            let temp = cx.ast.get::<StatementList>(list).items[i];
            let meta = temp.filter(|&t| cx.ast.is::<MetaData>(t));
            if let Some(meta) = meta
                && cx.ast.get::<MetaData>(meta).def == Some(def)
            {
                let empty = cx.nf(|nf| nf.empty_statement());
                cx.ast.get_mut::<StatementList>(list).items[i] = Some(empty);
                cx.ast.get_mut::<MetaData>(meta).def = None;
            } else if !temp.is_some_and(|t| cx.ast.tag(t) == NodeTag::IncludeDirective) {
                break;
            }
        }
        cx.ast.get_mut::<DefCommon>(def).meta_data = None;
    }

    /// The first definition at or after `start`, skipping metadata and
    /// include directives; `None` if something else comes first.
    // java: ConfigurationEvaluator.java:955 findNextDefinition(Context, StatementListNode, int)
    fn find_next_definition(cx: &Cx, list: NodeId, start: usize) -> Option<NodeId> {
        let items = &cx.ast.get::<StatementList>(list).items;
        for &n in items.iter().skip(start) {
            if let Some(n) = n
                && (cx.ast.is::<MetaData>(n) || cx.ast.tag(n) == NodeTag::IncludeDirective)
            {
                continue;
            }
            return n.filter(|&n| cx.ast.is::<DefCommon>(n));
        }
        None
    }

    // java: ConfigurationEvaluator.java:977 startsWithDefinition(Context, StatementListNode)
    fn starts_with_definition(cx: &Cx, list: NodeId) -> Option<NodeId> {
        Self::find_next_definition(cx, list, 0)
    }

    /// Evaluates `n` and folds a config reference into a literal.
    // java: ConfigurationEvaluator.java:982 evalAndFold(Context, Node)
    fn eval_and_fold(&mut self, cx: &mut Cx, n: NodeId) -> NodeId {
        let val = self.eval(cx, n);
        self.fold_ref_value(cx, val).unwrap_or(n)
    }

    /// [`Self::eval_and_fold`] of a nullable field (`null` stays `null`).
    // java: ConfigurationEvaluator.java:982 evalAndFold(Context, Node)
    fn eval_and_fold_opt(&mut self, cx: &mut Cx, n: Option<NodeId>) -> Option<NodeId> {
        n.map(|n| self.eval_and_fold(cx, n))
    }

    /// A literal node for the value of a config constant reference (and
    /// evaluates it), or `None`. An undefined constant is
    /// `kError_UnfoundProperty`.
    // java: ConfigurationEvaluator.java:996 foldRefValue(Context, Value)
    fn fold_ref_value(&mut self, cx: &mut Cx, val: Option<Value>) -> Option<NodeId> {
        let ref_val = val.and_then(Value::as_ref)?;
        if !reference::is_config_ref(cx.sema, ref_val) {
            return None;
        }
        let ret = match reference::get_value(cx, ref_val) {
            None => {
                let name = cx.atoms.str(cx.sema.refs[ref_val].name).to_owned();
                let p = ref_pos(cx, ref_val);
                cx.error(p, ErrorCode::UnfoundProperty, &[&name]);
                None
            }
            Some(v) => self.literal_from_value(cx, v),
        };
        if let Some(ret) = ret {
            self.eval(cx, ret);
        }
        ret
    }

    /// A string, boolean or number literal node for a constant.
    // java: ConfigurationEvaluator.java:1023 literalFromValue(Context, Value)
    fn literal_from_value(&self, cx: &mut Cx, val: Value) -> Option<NodeId> {
        let obj_val = val.as_obj()?;
        let ti = object::get_type(cx, obj_val);
        let value = object::get_value(cx.sema, obj_val);
        match types::ti_get_type_id(cx.sema, ti) {
            TYPE_STRING => Some(cx.nf(|nf| nf.literal_string(value, 0))),
            TYPE_BOOLEAN => {
                let b = object::boolean_value(cx.sema, cx.atoms, obj_val);
                Some(cx.nf(|nf| nf.literal_boolean(b, -1)))
            }
            TYPE_NUMBER | TYPE_INT | TYPE_UINT_EXTERNAL | TYPE_DECIMAL | TYPE_DOUBLE => {
                Some(cx.nf(|nf| nf.literal_number(value, -1)))
            }
            _ => None,
        }
    }

    // java: ConfigurationEvaluator.java:1056 evaluate(Context, EmptyElementNode)
    pub fn empty_element(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    /// Unreachable through [`Self::eval`] (`Node.evaluate` skips the empty
    /// statement); kept for direct callers.
    // java: ConfigurationEvaluator.java:1060 evaluate(Context, EmptyStatementNode)
    pub fn empty_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1064 evaluate(Context, ExpressionStatementNode)
    pub fn expression_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<ExpressionStatement>(id).expr;
        let mut val = self.eval(cx, expr);
        if let Some(temp) = self.fold_ref_value(cx, val) {
            cx.ast.get_mut::<ExpressionStatement>(id).expr = temp;
            val = self.eval(cx, temp);
        }
        val
    }

    // java: ConfigurationEvaluator.java:1076 evaluate(Context, LabeledStatementNode)
    pub fn labeled_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let label = cx.ast.get::<LabeledStatement>(id).label;
        let label = self.eval_and_fold_opt(cx, label);
        cx.ast.get_mut::<LabeledStatement>(id).label = label;
        let statement = cx.ast.get::<LabeledStatement>(id).statement;
        let statement = self.eval_and_fold_opt(cx, statement);
        cx.ast.get_mut::<LabeledStatement>(id).statement = statement;
        None
    }

    // java: ConfigurationEvaluator.java:1082 evaluate(Context, IfStatementNode)
    pub fn if_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let c = cx.ast.get::<IfStatement>(id).condition;
        let c = self.eval_and_fold(cx, c);
        cx.ast.get_mut::<IfStatement>(id).condition = c;
        let t = cx.ast.get::<IfStatement>(id).then_actions;
        let t = self.eval_and_fold_opt(cx, t);
        cx.ast.get_mut::<IfStatement>(id).then_actions = t;
        let e = cx.ast.get::<IfStatement>(id).else_actions;
        let e = self.eval_and_fold_opt(cx, e);
        cx.ast.get_mut::<IfStatement>(id).else_actions = e;
        None
    }

    // java: ConfigurationEvaluator.java:1089 evaluate(Context, SwitchStatementNode)
    pub fn switch_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<SwitchStatement>(id).expr;
        let expr = self.eval_and_fold_opt(cx, expr);
        cx.ast.get_mut::<SwitchStatement>(id).expr = expr;
        if let Some(statements) = cx.ast.get::<SwitchStatement>(id).statements {
            self.eval(cx, statements);
        }
        None
    }

    // java: ConfigurationEvaluator.java:1096 evaluate(Context, CaseLabelNode)
    pub fn case_label(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let label = cx.ast.get::<CaseLabel>(id).label;
        let label = self.eval_and_fold_opt(cx, label);
        cx.ast.get_mut::<CaseLabel>(id).label = label;
        None
    }

    // java: ConfigurationEvaluator.java:1101 evaluate(Context, DoStatementNode)
    pub fn do_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<DoStatement>(id).expr;
        let expr = self.eval_and_fold_opt(cx, expr);
        cx.ast.get_mut::<DoStatement>(id).expr = expr;
        let statements = cx.ast.get::<DoStatement>(id).statements;
        let statements = self.eval_and_fold_opt(cx, statements);
        cx.ast.get_mut::<DoStatement>(id).statements = statements;
        None
    }

    // java: ConfigurationEvaluator.java:1107 evaluate(Context, WhileStatementNode)
    pub fn while_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<WhileStatement>(id).expr;
        let expr = self.eval_and_fold_opt(cx, expr);
        cx.ast.get_mut::<WhileStatement>(id).expr = expr;
        let statement = cx.ast.get::<WhileStatement>(id).statement;
        let statement = self.eval_and_fold_opt(cx, statement);
        cx.ast.get_mut::<WhileStatement>(id).statement = statement;
        None
    }

    // java: ConfigurationEvaluator.java:1113 evaluate(Context, ForStatementNode)
    pub fn for_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let n = cx.ast.get::<ForStatement>(id).initialize;
        let n = self.eval_and_fold_opt(cx, n);
        cx.ast.get_mut::<ForStatement>(id).initialize = n;
        let n = cx.ast.get::<ForStatement>(id).test;
        let n = self.eval_and_fold_opt(cx, n);
        cx.ast.get_mut::<ForStatement>(id).test = n;
        let n = cx.ast.get::<ForStatement>(id).increment;
        let n = self.eval_and_fold_opt(cx, n);
        cx.ast.get_mut::<ForStatement>(id).increment = n;
        let n = cx.ast.get::<ForStatement>(id).statement;
        let n = self.eval_and_fold_opt(cx, n);
        cx.ast.get_mut::<ForStatement>(id).statement = n;
        None
    }

    // java: ConfigurationEvaluator.java:1121 evaluate(Context, WithStatementNode)
    pub fn with_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<WithStatement>(id).expr;
        let expr = self.eval_and_fold_opt(cx, expr);
        cx.ast.get_mut::<WithStatement>(id).expr = expr;
        let statement = cx.ast.get::<WithStatement>(id).statement;
        let statement = self.eval_and_fold_opt(cx, statement);
        cx.ast.get_mut::<WithStatement>(id).statement = statement;
        None
    }

    // java: ConfigurationEvaluator.java:1127 evaluate(Context, ContinueStatementNode)
    pub fn continue_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1131 evaluate(Context, BreakStatementNode)
    pub fn break_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1135 evaluate(Context, ReturnStatementNode)
    pub fn return_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<ReturnStatement>(id).expr;
        let expr = self.eval_and_fold_opt(cx, expr);
        cx.ast.get_mut::<ReturnStatement>(id).expr = expr;
        None
    }

    // java: ConfigurationEvaluator.java:1140 evaluate(Context, ThrowStatementNode)
    pub fn throw_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<ThrowStatement>(id).expr;
        let expr = self.eval_and_fold_opt(cx, expr);
        cx.ast.get_mut::<ThrowStatement>(id).expr = expr;
        None
    }

    // java: ConfigurationEvaluator.java:1145 evaluate(Context, TryStatementNode)
    pub fn try_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let TryStatement {
            tryblock,
            catchlist,
            finallyblock,
            ..
        } = *cx.ast.get::<TryStatement>(id);
        if let Some(n) = tryblock {
            self.eval(cx, n);
        }
        if let Some(n) = catchlist {
            self.eval(cx, n);
        }
        if let Some(n) = finallyblock {
            self.eval(cx, n);
        }
        None
    }

    // java: ConfigurationEvaluator.java:1155 evaluate(Context, CatchClauseNode)
    pub fn catch_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(parameter) = cx.ast.get::<CatchClause>(id).parameter {
            let p = self.eval_and_fold(cx, parameter);
            cx.ast.get_mut::<CatchClause>(id).parameter = Some(p);
        }
        if let Some(statements) = cx.ast.get::<CatchClause>(id).statements {
            self.eval(cx, statements);
        }
        None
    }

    // java: ConfigurationEvaluator.java:1163 evaluate(Context, FinallyClauseNode)
    pub fn finally_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let FinallyClause {
            statements,
            default_catch,
        } = *cx.ast.get::<FinallyClause>(id);
        if let Some(n) = default_catch {
            self.eval(cx, n);
        }
        if let Some(n) = statements {
            self.eval(cx, n);
        }
        None
    }

    // java: ConfigurationEvaluator.java:1171 evaluate(Context, UseDirectiveNode)
    pub fn use_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None // TODO (Java) use number pragmas
    }

    // java: ConfigurationEvaluator.java:1176 evaluate(Context, IncludeDirectiveNode)
    pub fn include_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1180 evaluate(Context, ImportNode)
    pub fn import(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    /// Evaluates the metadata's literal array (folding config elements).
    // java: ConfigurationEvaluator.java:1184 evaluate(Context, MetaDataNode)
    pub fn meta_data(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let data = cx.ast.get::<MetaData>(id).data;
        self.literal_array(cx, data.expect("asc: NPE: MetaDataNode.data"));
        None
    }

    // java: ConfigurationEvaluator.java:1189 evaluate(Context, DocCommentNode)
    pub fn doc_comment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1193 evaluate(Context, ImportDirectiveNode)
    pub fn import_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    /// A trailing boolean attribute (a folded `CONFIG::x`) decides
    /// `compileDefinition` and is removed from the list.
    // java: ConfigurationEvaluator.java:1197 evaluate(Context, AttributeListNode)
    pub fn attribute_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let size = cx.ast.get::<AttributeList>(id).items.len();
        for i in 0..size {
            let n = cx.ast.get::<AttributeList>(id).items[i];
            let val1 = self.eval(cx, n);

            if let Some(obj) = val1.and_then(Value::as_obj)
                && i == size - 1
                && type_value_of(cx, obj) == Some(cx.boolean_type())
            {
                let b = object::boolean_value(cx.sema, cx.atoms, obj);
                let node = cx.ast.get_mut::<AttributeList>(id);
                node.compile_definition = b;
                node.items.pop();
            }
        }
        None
    }

    /// Evaluates the bindings, then drops one binding per config constant.
    // java: ConfigurationEvaluator.java:1218 evaluate(Context, VariableDefinitionNode)
    pub fn variable_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let list = cx.ast.get::<VariableDefinition>(id).list;
        self.eval(cx, list);
        let size = cx.ast.get::<List>(list).items.len();
        for i in (0..size).rev() {
            let n = cx.ast.get::<List>(list).items[i];
            if let Some(n) = n.filter(|&n| cx.ast.tag(n) == NodeTag::VariableBinding)
                && let Some(r) = cx.ast.get::<VariableBinding>(n).r#ref
                && reference::is_config_ref(cx.sema, r)
            {
                // QUIRK: removes the last binding, not binding `i`.
                cx.ast.get_mut::<List>(list).items.pop();
            }
        }
        None
    }

    /// `CONFIG::name = value`: defines a config constant in the current
    /// config scope, folding its initializer.
    // java: ConfigurationEvaluator.java:1235 evaluate(Context, VariableBindingNode)
    pub fn variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let variable = cx.ast.get::<VariableBinding>(id).variable;
        let ident = cx.ast.get::<TypedIdentifier>(variable).identifier;
        let val = self.eval(cx, ident);
        let r = val.and_then(Value::as_ref);

        let Some(r) = r.filter(|&r| reference::is_config_ref(cx.sema, r)) else {
            let init = cx.ast.get::<VariableBinding>(id).initializer;
            let init = self.eval_and_fold_opt(cx, init);
            cx.ast.get_mut::<VariableBinding>(id).initializer = init;
            return None;
        };

        if !self.is_top_level() {
            let p = pos(cx, id);
            cx.error(p, ErrorCode::InvalidConfigLocation, &[]);
            return None;
        }

        let obj = cx.scope();
        let bui = cx.sema.objects[obj]
            .builder
            .expect("asc: NPE: config scope without a builder");
        let (name, nss) = {
            let rv = &cx.sema.refs[r];
            (rv.name, cx.sema.ns_sets.get(rv.namespaces).to_vec())
        };
        let has_namespaces =
            object::has_names(cx, obj, TokenKind::Get as i32, name, &mut nss.clone(), true);
        if has_namespaces.is_none() {
            let var_id = builder::variable(cx, bui, obj);
            // TODO (Java): does the type of the slot matter?
            let no_type = cx.no_type();
            let slot_id =
                builder::explicit_var(cx, bui, obj, name, &nss, Some(no_type), None, None, var_id);
            let slot = object::get_slot(cx, obj, slot_id).expect("asc: NPE: config slot");
            let VariableBinding {
                kind,
                attrs,
                initializer,
                ..
            } = *cx.ast.get::<VariableBinding>(id);
            if kind != TokenKind::Const {
                let p = pos(cx, attrs.expect("asc: NPE: VariableBindingNode.attrs"));
                cx.error(p, ErrorCode::NonConstConfigVar, &[]);
            }
            cx.sema.slots[slot].flags.insert(SlotFlags::CONST);
            match initializer {
                None => {
                    let p = pos(cx, id);
                    cx.error(p, ErrorCode::NonConstantConfigInit, &[]);
                }
                Some(init) => {
                    // Turn on constant folding for expressions.
                    let old_fold = self.fold_expressions;
                    self.fold_expressions = true;
                    let init_val = self.eval(cx, init);
                    self.fold_expressions = old_fold;
                    if !init_val.is_some_and(|v| dispatch::has_value(cx.sema, v)) {
                        let p = pos(cx, init);
                        cx.error(p, ErrorCode::NonConstantConfigInit, &[]);
                    }
                    cx.sema.slots[slot].value = init_val;
                }
            }
            cx.ast.get_mut::<VariableBinding>(id).r#ref = Some(r);
        } else {
            let p = pos(cx, ident);
            let name = cx.atoms.str(name).to_owned();
            let ns0 = cx.atoms.str(cx.sema.ns_name(nss[0])).to_owned();
            cx.error(p, ErrorCode::ConflictingNameInNamespace, &[&name, &ns0]);
        }
        None
    }

    // java: ConfigurationEvaluator.java:1293 evaluate(Context, UntypedVariableBindingNode)
    pub fn untyped_variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None // not used
    }

    // java: ConfigurationEvaluator.java:1298 evaluate(Context, TypedIdentifierNode)
    pub fn typed_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let identifier = cx.ast.get::<TypedIdentifier>(id).identifier;
        self.eval(cx, identifier)
    }

    // java: ConfigurationEvaluator.java:1302 evaluate(Context, TypeExpressionNode)
    pub fn type_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1306 evaluate(Context, FunctionDefinitionNode)
    pub fn function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let fexpr = cx.ast.get::<FunctionDefinition>(id).fexpr;
        self.eval(cx, fexpr);
        None
    }

    // java: ConfigurationEvaluator.java:1311 evaluate(Context, BinaryFunctionDefinitionNode)
    pub fn binary_function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1315 evaluate(Context, FunctionNameNode)
    pub fn function_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1319 evaluate(Context, FunctionSignatureNode)
    pub fn function_signature(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let FunctionSignature {
            parameter, result, ..
        } = *cx.ast.get::<FunctionSignature>(id);
        if let Some(n) = parameter {
            self.eval(cx, n);
        }
        if let Some(n) = result {
            self.eval(cx, n);
        }
        None
    }

    // java: ConfigurationEvaluator.java:1325 evaluate(Context, ParameterNode)
    pub fn parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let init = cx.ast.get::<Parameter>(id).init;
        let init = self.eval_and_fold_opt(cx, init);
        cx.ast.get_mut::<Parameter>(id).init = init;
        None
    }

    // java: ConfigurationEvaluator.java:1330 evaluate(Context, ParameterListNode)
    pub fn parameter_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let size = cx.ast.get::<ParameterList>(id).items.len();
        for i in 0..size {
            let n = cx.ast.get::<ParameterList>(id).items[i];
            self.eval(cx, n);
        }
        None
    }

    // java: ConfigurationEvaluator.java:1340 evaluate(Context, RestExpressionNode)
    pub fn rest_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1344 evaluate(Context, RestParameterNode)
    pub fn rest_parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1348 evaluate(Context, InterfaceDefinitionNode)
    pub fn interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        self.class_definition(cx, id)
    }

    // java: ConfigurationEvaluator.java:1352 evaluate(Context, ClassDefinitionNode)
    pub fn class_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let scope = new_config_scope(cx);
        cx.push_scope(scope);

        if let Some(statements) = cx.ast.get::<ClassDefinition>(id).statements {
            self.eval(cx, statements);
        }

        cx.pop_scope();

        None
    }

    // java: ConfigurationEvaluator.java:1364 evaluate(Context, BinaryClassDefNode)
    pub fn binary_class_def(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1368 evaluate(Context, BinaryInterfaceDefinitionNode)
    pub fn binary_interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1372 evaluate(Context, ClassNameNode)
    pub fn class_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1376 evaluate(Context, InheritanceNode)
    pub fn inheritance(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1380 isTopLevel()
    fn is_top_level(&self) -> bool {
        self.top_level
    }

    /// `config namespace NAME`: a public const slot in the config scope
    /// whose value is a fresh internal namespace marked `config_ns`.
    // java: ConfigurationEvaluator.java:1385 evaluate(Context, ConfigNamespaceDefinitionNode)
    pub fn config_namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if !self.is_top_level() {
            let p = pos(cx, id);
            cx.error(p, ErrorCode::InvalidConfigLocation, &[]);
            return None;
        }
        let namespace_ids: Vec<Atom> = Vec::new();
        // can use public since the ConfigurationScopes won't exist after this evaluator.
        let namespaces = vec![cx.public_namespace()];

        // Get the current object and its builder
        let obj = cx.scope();
        let bui = cx.sema.objects[obj]
            .builder
            .expect("asc: NPE: config scope without a builder");

        let name_node = cx.ast.get::<NamespaceDefinition>(id).name;
        let name = cx.ast.get::<Identifier>(name_node).name;
        let has_namespaces = object::has_names(
            cx,
            obj,
            TokenKind::Get as i32,
            name,
            &mut namespaces.clone(),
            true,
        );
        if has_namespaces.is_none() {
            let var_id = builder::variable(cx, bui, obj);
            let no_type = cx.no_type();
            let slot_id = builder::explicit_var(
                cx,
                bui,
                obj,
                name,
                &namespaces,
                Some(no_type),
                None,
                None,
                var_id,
            );

            let s = object::get_slot(cx, obj, slot_id).expect("asc: NPE: config slot");

            let debug_name = cx.debug_name(
                "",
                cx.atoms.str(name),
                Some(&namespace_ids),
                TokenKind::Empty as i32,
            );
            let debug_name = cx.atoms.intern(&debug_name);
            let ns = cx.get_namespace(debug_name, NsKind::Internal);
            // `ns instanceof NamespaceValue` always holds.
            cx.sema.ns_data_mut(ns).config_ns = true;
            cx.sema.slots[s].set_object_value(Some(ns.obj()));

            cx.sema.slots[s].flags.insert(SlotFlags::CONST);

            self.config_namespaces.insert(name);
        }

        None
    }

    // java: ConfigurationEvaluator.java:1428 evaluate(Context, NamespaceDefinitionNode)
    pub fn namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let name_node = cx.ast.get::<NamespaceDefinition>(id).name;
        let name = cx.ast.get::<Identifier>(name_node).name;
        if self.config_namespaces.contains(&name) {
            let p = pos(cx, id);
            let name = cx.atoms.str(name).to_owned();
            cx.error(p, ErrorCode::ShadowedConfigNamespace, &[&name]);
        }
        None
    }

    // java: ConfigurationEvaluator.java:1434 evaluate(Context, PackageDefinitionNode)
    pub fn package_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1438 evaluate(Context, PackageIdentifiersNode)
    pub fn package_identifiers(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1442 evaluate(Context, PackageNameNode)
    pub fn package_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    /// The entry point: a config scope over the global object, then the
    /// program's statements at top level.
    // java: ConfigurationEvaluator.java:1446 evaluate(Context, ProgramNode)
    pub fn program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // Create a config builder and scope
        let scope = new_config_scope(cx);
        cx.push_scope(scope);

        self.top_level = true;

        // Only have to eval statements since this is run before hoisting
        let statements = cx.ast.get::<Program>(id).statements;
        self.eval(cx, statements.expect("asc: NPE: ProgramNode.statements"));

        self.top_level = false;

        cx.pop_scope();
        None
    }

    // java: ConfigurationEvaluator.java:1463 evaluate(Context, BinaryProgramNode)
    pub fn binary_program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1467 evaluate(Context, ErrorNode)
    pub fn error(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1471 evaluate(Context, ToObjectNode)
    pub fn to_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<ToObject>(id).expr;
        let e = self.eval_and_fold(cx, expr);
        cx.ast.get_mut::<ToObject>(id).expr = e;
        None
    }

    // java: ConfigurationEvaluator.java:1476 evaluate(Context, LoadRegisterNode)
    pub fn load_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1480 evaluate(Context, StoreRegisterNode)
    pub fn store_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1484 evaluate(Context, RegisterNode)
    pub fn register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1488 evaluate(Context, HasNextNode)
    pub fn has_next(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1492 evaluate(Context, BoxNode)
    pub fn box_(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<BoxExpr>(id).expr;
        let e = self.eval_and_fold(cx, expr);
        cx.ast.get_mut::<BoxExpr>(id).expr = e;
        None
    }

    // java: ConfigurationEvaluator.java:1497 evaluate(Context, CoerceNode)
    pub fn coerce(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let expr = cx.ast.get::<Coerce>(id).expr;
        let e = self.eval_and_fold(cx, expr);
        cx.ast.get_mut::<Coerce>(id).expr = e;
        None
    }

    // java: ConfigurationEvaluator.java:1502 evaluate(Context, PragmaNode)
    pub fn pragma(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let list = cx.ast.get::<Pragma>(id).list;
        self.eval(cx, list.expect("asc: NPE: PragmaNode.list"));
        None
    }

    // java: ConfigurationEvaluator.java:1507 evaluate(Context, PragmaExpressionNode)
    pub fn pragma_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1511 evaluate(Context, DefaultXMLNamespaceNode)
    pub fn default_xml_namespace(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1514 evaluate(Context, UsePrecisionNode)
    pub fn use_precision(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1519 evaluate(Context, UseNumericNode)
    pub fn use_numeric(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: ConfigurationEvaluator.java:1524 evaluate(Context, UseRoundingNode)
    pub fn use_rounding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }
}

/// `typeval == cx.numberType() || typeval == cx.intType() || typeval ==
/// cx.uintType()` (short-circuit order kept: each accessor may create its
/// type).
// java: ConfigurationEvaluator.java:757 isNumericType(Context, TypeValue)
fn is_numeric_type(cx: &mut Cx, typeval: Option<TypeId>) -> bool {
    typeval == Some(cx.number_type())
        || typeval == Some(cx.int_type())
        || typeval == Some(cx.uint_type())
}

/// `l.items.at(index)` where Java dereferences the item (a `null` item is
/// the Java NPE, an ICE).
// java: n/a — ListNode.items.at(int)
fn list_item(items: &[Option<NodeId>], index: usize) -> NodeId {
    items[index].expect("asc: NPE: ListNode item")
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
