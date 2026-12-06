// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of the driver call sites into Parser, AbcParser, NodeFactory, FlowAnalyzer.inheritSlots and ConstantEvaluator.PreprocessDefinitionTypeInfo
//!
//! Owner: WP K. The drivers ([`crate::compile`], [`crate::script`]) call the
//! other work packages through these functions, one per Java call site
//! shape. Where the callee did not exist when the driver was ported, the
//! function reports `Unported` (naming the callee and its owner) instead of
//! guessing; the integrator replaces the body with the real call once the
//! callee lands. Each body says what it must call, in Java terms.

use std::path::{Path, PathBuf};

use asc_sema::Cx;
use asc_sema::cx::CxHost;
use asc_sema::diag::{Diagnostic, ErrorCode};
use asc_sema::idx::{Atom, BuilderId, FileId, NodeId, ObjId, RefId};
use asc_sema::session::FileState;
use asc_syntax::ast::factory::FactoryHost;
use asc_syntax::input::InputBuffer;
use asc_syntax::parser::{IncludeHost, ParseOptions, Parser};

use crate::loader::SourceLoader;
use asc_sema::passes::constant::ConstantEvaluator;
use asc_sema::passes::flow_analyzer::FlowAnalyzer;
use asc_syntax::ast::StatementList;

/// An entry point that is not available yet.
// java: n/a — the Unported diagnostic of a not-yet-wired call
fn missing(cx: &Cx, what: &str) -> Diagnostic {
    Diagnostic::unported(Some(cx.file), None, what)
}

/// `new Parser(cx, in, filename, encoding, emit_doc_info,
/// save_comment_nodes).parseProgram()`: parses `source` (the raw bytes of
/// the input stream) in the current file of `cx` and returns the
/// `ProgramNode`. Like Java's Parser and Scanner constructors, this sets
/// the file's origin (`cx.setOrigin`) and input (`cx.input`); `include`d
/// files are read through `loader` into contexts of their own.
// java: Compiler.java:138 compile(…) (new Parser(…).parseProgram()) + ScriptCompiler.java:387 parse(int,int)
pub(crate) fn parse_program(
    cx: &mut Cx,
    source: &[u8],
    filename: &str,
    emit_doc_info: bool,
    save_comment_nodes: bool,
    loader: &dyn SourceLoader,
) -> Result<NodeId, Diagnostic> {
    let file = cx.file;
    // `nodeFactory = cx.getNodeFactory()` (sets the factory's context).
    cx.ast.nf.set_context(file);
    cx.set_origin(filename);
    let env = cx.factory_env();
    let opts = ParseOptions {
        emit_doc_info,
        save_comment_nodes,
        dialect: cx.sema.statics.dialect,
        es4_vectors: cx.sema.statics.es4_vectors,
        es4_nullability: cx.sema.statics.es4_nullability,
        use_namespaces: cx.sema.statics.use_namespaces.clone(),
        config_var_code: cx.get_config_var_code(),
        style: cx.diags.style,
        ..ParseOptions::default()
    };
    let input = InputBuffer::from_bytes(source, opts.encoding.as_deref(), filename);
    let mut host = ParseHost {
        cx: CxHost {
            sema: &mut *cx.sema,
            diags: &mut *cx.diags,
            files: &mut *cx.files,
            file,
        },
        loader,
        new_files: Vec::new(),
    };
    let mut parser = Parser::new(&mut *cx.ast, &mut *cx.atoms, &env, &mut host, input, opts);
    let program = parser.parse_program();
    let input = parser.into_input();
    let new_files = host.new_files;
    cx.fs_mut().input = Some(input);
    // `cx.setOrigin(origin)` of each included file's Parser, deferred
    // until the interner is free again.
    for (f, origin) in new_files {
        cx.files[f].origin = cx.atoms.intern(&origin);
    }
    Ok(program)
}

/// The parser's `Context`: [`CxHost`] plus the file services of `include`
/// (`ctx.path()`, the include trail, `new Context(ctx.statics)`, file
/// reading through the driver's loader).
struct ParseHost<'a> {
    cx: CxHost<'a>,
    loader: &'a dyn SourceLoader,
    /// Contexts created for included files, with their origins.
    new_files: Vec<(FileId, String)>,
}

impl FactoryHost for ParseHost<'_> {
    // java: Context.java:251 error(int,int)
    fn error(&mut self, pos: i32, code: ErrorCode) {
        self.cx.error(pos, code);
    }

    // java: Parser.java:262 error(int)
    fn parser_error(&mut self, code: ErrorCode) {
        self.cx.parser_error(code);
    }

    // java: Parser.java:6210 generateAs3UseDirective(Context) (ReferenceValue construction)
    fn as3_reference(&mut self, name: Atom) -> RefId {
        self.cx.as3_reference(name)
    }

    // java: Context.java:492 localizedError(String,int,int,String,String,int)
    fn report_diagnostic(&mut self, d: Diagnostic) {
        self.cx.report_diagnostic(d);
    }

    // java: Context.java:798 errorCount()
    fn error_count(&self) -> u32 {
        self.cx.error_count()
    }

    // java: Parser.java:4756 parseIncludeDirective() (its Context/File services)
    fn includes(&mut self) -> Option<&mut dyn IncludeHost> {
        Some(self)
    }
}

impl IncludeHost for ParseHost<'_> {
    // java: Context.java:914 path()
    fn path(&self) -> Option<String> {
        self.cx.sema.statics.pathspec.clone()
    }

    // java: Context.java:909 setPath(String)
    fn set_path(&mut self, path: Option<String>) {
        self.cx.sema.statics.pathspec = path;
    }

    // java: n/a — field `ContextStatics.includePaths`
    fn include_paths(&mut self) -> &mut Vec<String> {
        &mut self.cx.sema.statics.include_paths
    }

    // java: Parser.java:4813 parseIncludeDirective() (new FileInputStream(fixed_filespec))
    fn read_file(&mut self, path: &str) -> std::io::Result<Vec<u8>> {
        self.loader.load(Path::new(path))
    }

    // java: Context.java:91 Context(ContextStatics)
    fn new_context(&mut self, origin: &str) -> FileId {
        let f = self.cx.files.push(FileState::new(PathBuf::from(origin)));
        self.new_files.push((f, origin.to_owned()));
        f
    }

    // java: Scanner.java:132 Scanner(Context, InputStream, String, String, boolean) (cx.input = this.input)
    fn set_input(&mut self, file: FileId, input: InputBuffer) {
        self.cx.files[file].input = Some(input);
    }
}

/// `new AbcParser(cx, filespec).parseAbc()`: decodes an ABC file into a
/// `ProgramNode` holding a `BinaryProgramNode`. `Ok(None)` is Java's `null`
/// (an invalid ABC). A malformed ABC makes Java's constructor throw, which
/// asc does not catch: an internal error here.
// java: Compiler.java:101 compile(…) (new AbcParser(…).parseAbc()) + ScriptCompiler.java:391 parse(int,int)
pub(crate) fn parse_abc(
    cx: &mut Cx,
    bytes: &[u8],
    filespec: &str,
) -> Result<Option<NodeId>, Diagnostic> {
    asc_sema::abc_import::parse_abc(cx, bytes).map_err(|e| {
        Diagnostic::ice(
            Some(cx.file),
            None,
            format_args!("AbcParser({filespec}): {e}"),
        )
    })
}

/// `nodeFactory.Import(cx2, nodeFactory.literalString(filespec, 0), program)`
/// with the factory's context set to the current file of `cx` (Java's
/// `cx2.getNodeFactory()` calls `setContext(cx2)`).
// java: Compiler.java:130 compile(…) (NodeFactory.Import)
pub(crate) fn import_node(
    cx: &mut Cx,
    filespec: &str,
    program: Option<NodeId>,
) -> Result<NodeId, Diagnostic> {
    let file = cx.file;
    cx.ast.nf.set_context(file);
    let spec = cx.atoms.intern(filespec);
    Ok(cx.nf(|nf| {
        let first = nf.literal_string(spec, 0);
        nf.import(file, Some(first), program, -1)
    }))
}

/// The statements `Compiler.compile` prepends for one `-in` file:
/// `nodeFactory.statementList(null, nodeFactory.includeDirective(cx2,
/// nodeFactory.literalString(name, 0), program)).items`, built with the
/// factory's context set to the include's own file (`cx`'s current file).
// java: Compiler.java:191 compile(…) (includeDirective + statementList)
pub(crate) fn include_statements(
    cx: &mut Cx,
    name: &str,
    program: NodeId,
) -> Result<Vec<Option<NodeId>>, Diagnostic> {
    let file = cx.file;
    cx.ast.nf.set_context(file);
    let name = cx.atoms.intern(name);
    let istmts = cx.nf(|nf| {
        let first = nf.literal_string(name, 0);
        let idn = nf.include_directive(file, Some(first), Some(program), -1);
        nf.statement_list(None, Some(idn), -1)
    });
    Ok(cx.ast.get::<StatementList>(istmts).items.clone())
}

/// `fa.inheritSlots(from, to, builder, cx)`: copies the names and slots of
/// another file's global object `from` into `to` (ScriptCompiler).
// java: ScriptCompiler.java:482 sortInheritance() (FlowAnalyzer.inheritSlots) + :744, :760
pub(crate) fn inherit_slots(
    fa: &mut FlowAnalyzer,
    cx: &mut Cx,
    from: ObjId,
    to: ObjId,
    builder: BuilderId,
) -> Result<(), Diagnostic> {
    let _ = (fa, from, to, builder);
    // Wire to WP F5: `FlowAnalyzer::inherit_slots` (FlowAnalyzer.java:5592,
    // in passes/flow_analyzer/inherit.rs).
    Err(missing(
        cx,
        "FlowAnalyzer.java:5592 inheritSlots(ObjectValue, ObjectValue, Builder, Context) (WP F5)",
    ))
}

/// `ce.PreprocessDefinitionTypeInfo(cx, programNode)` (ScriptCompiler runs
/// it for every file before any file's ConstantEvaluator pass).
// java: ScriptCompiler.java:791 ce() (ConstantEvaluator.PreprocessDefinitionTypeInfo)
pub(crate) fn preprocess_definition_type_info(
    ce: &mut ConstantEvaluator,
    cx: &mut Cx,
    program: NodeId,
) -> Result<(), Diagnostic> {
    let _ = (ce, program);
    // Wire to WP G1: `ConstantEvaluator::preprocess_definition_type_info`
    // (ProgramNode overload, passes/constant/preprocess.rs).
    Err(missing(
        cx,
        "ConstantEvaluator.java PreprocessDefinitionTypeInfo(Context, ProgramNode) (WP G1)",
    ))
}
