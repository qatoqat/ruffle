// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Directive node payloads (DESIGN.md §3 `ast::directive`): `import`,
//! `include`, `use`, pragmas.
//!
//! Every Java field is listed with a `// java-field:` comment (checked by
//! `scripts/gen_ast_fields.py check`).

use super::def::DefCommon;
use super::kinds::children;
use crate::idx::{FileId, NodeId, RefId};

/// `ImportDirectiveNode` (`import a.b.C;`). `cx` is [`super::Node::file`].
#[derive(Copy, Clone, Debug)]
pub struct ImportDirective {
    pub def: DefCommon,
    // java-field: ImportDirectiveNode.attrs -> def.attrs
    // QUIRK: ImportDirectiveNode declares its own `attrs`, hiding
    // `DefinitionNode.attrs`; the constructor stores the same value in both
    // and asc never assigns either afterwards, so one field holds it.
    // java-field: ImportDirectiveNode.name -> name
    /// A `PackageNameNode`.
    pub name: Option<NodeId>,
    // java-field: ImportDirectiveNode.pkg_node -> pkg_node
    /// The `PackageDefinitionNode` of the imported package, if it is in this
    /// compilation (an alias, not a child).
    pub pkg_node: Option<NodeId>,
    // java-field: ImportDirectiveNode.ref -> r#ref
    pub r#ref: Option<RefId>,
    // java-field: ImportDirectiveNode.package_retrieved -> package_retrieved
    pub package_retrieved: bool,
    // java-field: ImportDirectiveNode.cx -> Node.file
}
children!(ImportDirective => def, name);

/// `ImportNode` (an `-import` file's program).
#[derive(Copy, Clone, Debug)]
pub struct Import {
    // java-field: ImportNode.filespec -> filespec
    pub filespec: Option<NodeId>,
    // java-field: ImportNode.program -> program
    pub program: Option<NodeId>,
}
children!(Import => filespec, program);

/// `IncludeDirectiveNode` (`include "file.as"`).
#[derive(Copy, Clone, Debug)]
pub struct IncludeDirective {
    pub def: DefCommon,
    // java-field: IncludeDirectiveNode.filespec -> filespec
    pub filespec: Option<NodeId>,
    // java-field: IncludeDirectiveNode.program -> program
    /// The included file's program.
    pub program: Option<NodeId>,
    // java-field: IncludeDirectiveNode.cx -> cx
    /// The context the included file was parsed in (differs from
    /// [`super::Node::file`], the file containing the directive).
    pub cx: FileId,
    // java-field: IncludeDirectiveNode.in_this_include -> in_this_include
    pub in_this_include: bool,
    // java-field: IncludeDirectiveNode.prev_cx -> (dropped: passes save the prevailing context themselves, Cx::with_file)
}
children!(IncludeDirective => filespec, program);

/// `UseDirectiveNode` (`use namespace x`).
#[derive(Copy, Clone, Debug)]
pub struct UseDirective {
    pub def: DefCommon,
    // java-field: UseDirectiveNode.expr -> expr
    pub expr: Option<NodeId>,
    // java-field: UseDirectiveNode.ref -> r#ref
    pub r#ref: Option<RefId>,
}
children!(UseDirective => def, expr);

/// `UsePragmaNode` (`use x y`; also the base of the numeric pragmas).
#[derive(Copy, Clone, Debug)]
pub struct UsePragma {
    // java-field: UsePragmaNode.identifier -> identifier
    pub identifier: Option<NodeId>,
    // java-field: UsePragmaNode.argument -> argument
    pub argument: Option<NodeId>,
}
children!(UsePragma => identifier, argument);

/// `UseNumericNode extends UsePragmaNode` (`use Number`/`int`/…).
#[derive(Copy, Clone, Debug)]
pub struct UseNumeric {
    pub pragma: UsePragma,
    // java-field: UseNumericNode.numeric_mode -> numeric_mode
    /// A `NumberUsage.use_*` constant.
    pub numeric_mode: i32,
}
children!(UseNumeric => pragma);

/// `UsePrecisionNode extends UsePragmaNode` (`use precision n`).
#[derive(Copy, Clone, Debug)]
pub struct UsePrecision {
    pub pragma: UsePragma,
    // java-field: UsePrecisionNode.precision -> precision
    /// 34 unless the argument is a number literal.
    pub precision: i32,
}
children!(UsePrecision => pragma);

/// `UseRoundingNode extends UsePragmaNode` (`use rounding MODE`).
#[derive(Copy, Clone, Debug)]
pub struct UseRounding {
    pub pragma: UsePragma,
    // java-field: UseRoundingNode.mode -> mode
    /// A `NumberUsage.round_*` constant.
    pub mode: i32,
}
children!(UseRounding => pragma);

/// `PragmaNode` (`use` with a list of pragma expressions).
#[derive(Copy, Clone, Debug)]
pub struct Pragma {
    // java-field: PragmaNode.list -> list
    pub list: Option<NodeId>,
}
children!(Pragma => list);

/// `PragmaExpressionNode`.
#[derive(Copy, Clone, Debug)]
pub struct PragmaExpression {
    // java-field: PragmaExpressionNode.identifier -> identifier
    pub identifier: Option<NodeId>,
    // java-field: PragmaExpressionNode.arg -> arg
    pub arg: Option<NodeId>,
}
children!(PragmaExpression => identifier, arg);
