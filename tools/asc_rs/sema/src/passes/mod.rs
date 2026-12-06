// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! The analysis passes and the state they share (DESIGN.md §2.9).
//!
//! Each pass is a struct holding exactly the Java fields, with one method per
//! `evaluate(Context, XxxNode)` overload (NAMING.md R2) and an `eval`
//! dispatcher that is Java's `node.evaluate(cx, this)` (`checkFeature`, then
//! the overload). Unported arms report an `unported` diagnostic at the node
//! ([`unported_arm`]) and return Java `null`.
//!
//! - [`config`] — ConfigurationEvaluator (WP E)
//! - [`metadata`] — MetaDataEvaluator (WP E)
//! - [`flow_analyzer`] — FlowAnalyzer (WP F2–F5)
//! - [`constant`] — ConstantEvaluator (WP G1–G3)
//!
//! CodeGenerator is `asc_codegen::generator`.

pub mod config;
pub mod constant;
pub mod flow_analyzer;
pub mod metadata;

use crate::Cx;
use crate::diag::report_unported;
use crate::idx::{Atom, NodeId};

/// The `this_contexts` kinds of Java's `Evaluator` interface
/// (Evaluator.java:33), shared by every pass.
pub mod this_ctx {
    /// `Evaluator.global_this`
    pub const GLOBAL_THIS: i32 = 0;
    /// `Evaluator.instance_this`
    pub const INSTANCE_THIS: i32 = 1;
    /// `Evaluator.error_this`
    pub const ERROR_THIS: i32 = 2;
    /// `Evaluator.cinit_this`
    pub const CINIT_THIS: i32 = 3;
    /// `Evaluator.package_this`
    pub const PACKAGE_THIS: i32 = 4;
    /// `Evaluator.init_this`: in a property initializer, `this` is not allowed.
    pub const INIT_THIS: i32 = 5;
}

/// The `super_context` kinds of Java's `Evaluator` interface
/// (Evaluator.java:40), shared by every pass.
pub mod super_ctx {
    /// `Evaluator.super_statement`
    pub const SUPER_STATEMENT: i32 = 0;
    /// `Evaluator.super_expression`
    pub const SUPER_EXPRESSION: i32 = 1;
    /// `Evaluator.super_error`
    pub const SUPER_ERROR: i32 = 2;
    /// `Evaluator.super_error2`: a this/super/return/throw was already seen.
    pub const SUPER_ERROR2: i32 = 3;
    /// `Evaluator.super_error_es4`: super must be in the initializer list.
    pub const SUPER_ERROR_ES4: i32 = 4;
}

/// The fields of Java's `Emitter` base class, which FlowAnalyzer,
/// ConstantEvaluator, CodeGenerator, FlowGraphEmitter and
/// ActionBlockEmitter all extend (DESIGN.md §2.9: "the `doing_method`/
/// `doing_class` state becomes a small `EmitState` struct, shared by
/// composition"). The delegating `impl` calls are explicit in Rust: a pass
/// calls its emitter (`self.fg`, `self.em`) directly, and sets these flags
/// where Java's `Emitter.StartMethod`/`FinishMethod`/`StartClass`/
/// `FinishClass` would (`doing_method = true` … `false`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct EmitState {
    /// `doing_method` (`doingMethod()`)
    pub doing_method: bool,
    /// `doing_class` (`doingClass()`)
    pub doing_class: bool,
    /// `doing_package` (`doingPackage()`; never set to `true` in asc)
    pub doing_package: bool,
    /// `origin` (`setOrigin` without an `impl`)
    pub origin: Atom,
    /// `lnNum` (`setPosition` without an `impl`)
    pub ln_num: i32,
    /// `colPos`
    pub col_pos: i32,
    /// `pos`
    pub pos: i32,
}

impl Default for EmitState {
    // java: Emitter.java:42 Emitter(Emitter) (field initialisers)
    fn default() -> Self {
        EmitState {
            doing_method: false,
            doing_class: false,
            doing_package: false,
            origin: Atom::EMPTY,
            ln_num: 0,
            col_pos: 0,
            pos: 0,
        }
    }
}

/// The body of an unported `evaluate` arm: reports an `unported` diagnostic
/// at `node` naming the Java overload, and returns Java `null`.
pub fn unported_arm<T>(cx: &mut Cx, java: &str, node: NodeId) -> Option<T> {
    report_unported(cx, java, Some(node));
    None
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_syntax::ast::{EmptyStatement, Identifier, NodeKind};

    use super::config::ConfigurationEvaluator;
    use super::flow_analyzer::FlowAnalyzer;
    use super::metadata::MetaDataEvaluator;
    use crate::flow::graph::FlowGraph;
    use crate::idx::Atom;
    use crate::session::{Options, Session};

    fn ident(sess: &mut Session, file: crate::idx::FileId, pos: i32) -> crate::idx::NodeId {
        sess.ast.alloc(
            file,
            pos,
            NodeKind::Identifier(Identifier {
                name: Atom::EMPTY,
                r#ref: None,
                auth_orig_type_token: None,
            }),
        )
    }

    #[test]
    fn unported_arms_report_at_the_node_and_return_null() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let id = ident(&mut sess, f, 7);
        let mut cx = sess.cx(f);
        // (ConfigurationEvaluator is fully ported, WP E: call the helper.)
        let java = "ConfigurationEvaluator.java:78 evaluate(Context, IdentifierNode)";
        assert!(super::unported_arm::<()>(&mut cx, java, id).is_none());
        let d: Vec<_> = sess.diags.iter().collect();
        assert_eq!(d.len(), 1);
        assert!(d[0].is_port_failure());
        assert_eq!((d[0].file, d[0].pos), (Some(f), Some(7)));
        assert!(
            d[0].message.contains("ConfigurationEvaluator.java:"),
            "{}",
            d[0].message
        );
        assert!(
            d[0].message.contains("evaluate(Context, IdentifierNode)"),
            "{}",
            d[0].message
        );
        // The ported arm makes a public reference instead.
        let mut cx = sess.cx(f);
        let v = ConfigurationEvaluator::new().eval(&mut cx, id);
        assert!(v.is_some_and(|v| v.is_reference()));
        assert_eq!(sess.diags.len(), 1);
    }

    #[test]
    fn empty_statements_skip_check_feature_and_the_evaluator() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let id = sess
            .ast
            .alloc(f, 1, NodeKind::EmptyStatement(EmptyStatement));
        let mut cx = sess.cx(f);
        let mut fa = {
            let fg = FlowGraph::new(&mut cx, Atom::EMPTY);
            FlowAnalyzer::new(fg)
        };
        let mut md = MetaDataEvaluator::new(false, false);
        assert!(fa.eval(&mut cx, id).is_none());
        assert!(md.eval(&mut cx, id).is_none());
        assert!(sess.diags.is_empty());
    }

    #[test]
    fn every_pass_dispatches_without_panicking() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let id = ident(&mut sess, f, 3);
        let mut cx = sess.cx(f);
        let fg = FlowGraph::new(&mut cx, Atom::EMPTY);
        assert!(FlowAnalyzer::new(fg).eval(&mut cx, id).is_none());
        assert!(
            MetaDataEvaluator::new(false, false)
                .eval(&mut cx, id)
                .is_some()
        );
        // The IdentifierNode arms: FlowAnalyzer's (checkFeature is ported);
        // MetaDataEvaluator's is ported (WP E).
        assert_eq!(sess.diags.len(), 1);
    }

    #[test]
    fn flow_graph_starts_with_an_entry_block_and_an_open_one() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        let mut fg = FlowGraph::new(&mut cx, Atom::EMPTY);
        // InitGraph adds block 0, EnterBlock (hasLeader) adds block 1.
        assert_eq!(
            (fg.blocks.len(), fg.cur_block, fg.has_leader),
            (2, 1, false)
        );
        assert_eq!(cx.sema.blocks.len(), 2);
        assert_eq!(fg.get_block_index(), 1);
        assert!(fg.has_leader);
        assert_eq!(fg.get_block(), fg.blocks[1]);
    }
}
