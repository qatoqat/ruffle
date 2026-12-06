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
        let mut ce = ConfigurationEvaluator::new();
        assert!(ce.eval(&mut cx, id).is_none());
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
                .is_none()
        );
        // The IdentifierNode arms (FlowAnalyzer's checkFeature is ported).
        assert_eq!(sess.diags.len(), 2);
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
