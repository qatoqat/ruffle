// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ContextStatics.java (+ the per-file fields of Context.java, ConfigVar.java)
//!
//! One [`Session`] per compilation owns every arena (DESIGN.md §2.6, §0.2):
//! the AST, the semantic graph ([`Sema`]), diagnostics and the per-file
//! states. Every Java static and every `ContextStatics` field lives in
//! [`Sema`] ([`Statics`], [`Builtins`]), in [`Options`], or is deleted
//! (§2.10). `Session: Send`; nothing here is global.

use std::path::PathBuf;

use crate::builder::Builder;
use crate::builtins::Builtins;
use crate::cx::Cx;
use crate::diag::Diagnostics;
use crate::flow::graph::Block;
use crate::idx::{
    Atom, BlockId, BuilderId, FileId, IndexVec, Interner, LookupMap, LookupSet, MetaId, NodeId,
    ObjId, RefId, SlotId, TypeInfoId, UnitId,
};
use crate::metadata::MetaData;
use crate::names::{Multinames, NsSetTable};
use crate::namespace::NsId;
use crate::numeric::NumberUsage;
use crate::reference::ReferenceValue;
use crate::slot::Slot;
use crate::types::{TypeId, TypeInfo};
use crate::unit::EmitUnit;
use crate::value::ObjectValue;
use asc_syntax::ast::{Ast, MultinamesId, NumberUsageId};
use asc_syntax::input::InputBuffer;

/// The semantic graph: index tables for every semantic object
/// (DESIGN.md §2.4). Append-only for the whole session.
#[derive(Debug)]
pub struct Sema {
    pub objects: IndexVec<ObjId, ObjectValue>,
    pub slots: IndexVec<SlotId, Slot>,
    pub refs: IndexVec<RefId, ReferenceValue>,
    pub builders: IndexVec<BuilderId, Builder>,
    pub type_infos: IndexVec<TypeInfoId, TypeInfo>,
    pub metadata: IndexVec<MetaId, MetaData>,
    /// `ContextStatics.internNamespaces`
    pub ns_sets: NsSetTable,
    /// Well-known objects (ObjectValue statics + ContextStatics caches).
    pub b: Builtins,
    /// The other `ContextStatics` fields.
    pub statics: Statics,
    /// One per Java emitter: `global_method_names` and the info name maps.
    pub units: IndexVec<UnitId, EmitUnit>,
    /// Shared `NumberUsage` objects (AST nodes and objects hold handles).
    pub number_usages: IndexVec<NumberUsageId, NumberUsage>,
    /// Shared `Multinames` objects (`imported_names` of AST nodes and the
    /// FlowAnalyzer `importednames_sets`).
    pub multinames: IndexVec<MultinamesId, Multinames>,
    /// Flow-graph blocks (`Context.newBlock()`): `Node.block` points here and
    /// ConstantEvaluator reads them after FlowAnalyzer (WP0d).
    pub blocks: IndexVec<BlockId, Block>,
}

impl Sema {
    /// Empty tables plus the eager `ObjectValue.init()` objects.
    // java: n/a — `ContextStatics` construction + `ObjectValue.init()`
    pub fn new(atoms: &mut Interner) -> Self {
        let mut objects = IndexVec::new();
        let b = Builtins::new(&mut objects, atoms);
        Sema {
            objects,
            slots: IndexVec::new(),
            refs: IndexVec::new(),
            builders: IndexVec::new(),
            type_infos: IndexVec::new(),
            metadata: IndexVec::new(),
            ns_sets: NsSetTable::new(),
            b,
            statics: Statics::new(),
            units: IndexVec::new(),
            number_usages: IndexVec::new(),
            multinames: IndexVec::new(),
            blocks: IndexVec::new(),
        }
    }
}

/// `ContextStatics` instance fields that are not well-known objects.
///
/// Dropped: `nodeFactory` (the `Ast` is the node factory),
/// `bytecodeFactory` (no state), `handler` (diagnostics are a sink),
/// `errorCodeMap`/`languageID` (English only), the `LANG_*` constants.
#[derive(Debug)]
pub struct Statics {
    /// `emitter` (`cx.getEmitter()`): the current emit unit. Shared by all
    /// contexts, as in Java.
    pub emitter: Option<UnitId>,
    /// `scopes`: the scope chain, shared by all contexts (`cx.pushScope`).
    pub scopes: Vec<ObjId>,
    /// `versions` (API version stack, only with `check_version`)
    pub versions: Vec<i32>,
    /// `withDepth` (default `-1`)
    pub with_depth: i32,
    /// `pathspec` (`cx.setPath`/`cx.path()`)
    pub pathspec: Option<String>,
    /// `scriptname` (`cx.setScriptName`/`cx.scriptName()`)
    pub scriptname: Option<String>,
    /// `global` (bottom of the scope chain)
    pub global: Option<ObjId>,
    /// `builtins` (`HashMap<String, TypeValue>`; lookup only on the paths
    /// in scope; `cleanSlots` in `reuse()` is not ported).
    pub builtins: LookupMap<Atom, TypeId>,
    /// `userDefined` (`Map<String, TypeValue>`; lookup only, as `builtins`).
    pub user_defined: LookupMap<Atom, TypeId>,
    /// `namespaces` (public/explicit namespaces by name)
    pub namespaces: LookupMap<Atom, NsId>,
    /// `internal_namespaces`
    pub internal_namespaces: LookupMap<Atom, NsId>,
    /// `protected_namespaces`
    pub protected_namespaces: LookupMap<Atom, NsId>,
    /// `static_protected_namespaces`
    pub static_protected_namespaces: LookupMap<Atom, NsId>,
    /// `private_namespaces`
    pub private_namespaces: LookupMap<Atom, NsId>,
    /// `validImports`
    pub valid_imports: LookupSet<Atom>,
    /// `globalPrototype`
    pub global_prototype: Option<ObjId>,
    /// `nextSlotID` (private; starts at 1)
    pub next_slot_id: i32,
    /// `expectedSlotID` (private; `-1` = none)
    pub expected_slot_id: i32,
    /// `unresolved_ns_count`
    pub unresolved_ns_count: i32,
    /// `ticket_count` (`getUniqueNamespaceName`)
    pub ticket_count: i32,
    /// `use_static_semantics` (`-strict`)
    pub use_static_semantics: bool,
    /// `dialect` (default 9)
    pub dialect: i32,
    /// `check_version`
    pub check_version: bool,
    /// `use_namespaces` (auto-opened namespaces)
    pub use_namespaces: Vec<Atom>,
    /// `abc_version` (`Features.TARGET_AVM*`, default 1)
    pub abc_version: i32,
    /// `es4_numerics`
    pub es4_numerics: bool,
    /// `es4_nullability`
    pub es4_nullability: bool,
    /// `es4_vectors` (default `true`)
    pub es4_vectors: bool,
    /// `includePaths` (recursive include detection)
    pub include_paths: Vec<String>,
}

impl Statics {
    /// Java field initialisers.
    // java: n/a — ContextStatics field initialisers
    pub fn new() -> Self {
        Statics {
            emitter: None,
            scopes: Vec::new(),
            versions: Vec::new(),
            with_depth: -1,
            pathspec: None,
            scriptname: None,
            global: None,
            builtins: LookupMap::new(),
            user_defined: LookupMap::new(),
            namespaces: LookupMap::new(),
            internal_namespaces: LookupMap::new(),
            protected_namespaces: LookupMap::new(),
            static_protected_namespaces: LookupMap::new(),
            private_namespaces: LookupMap::new(),
            valid_imports: LookupSet::new(),
            global_prototype: None,
            next_slot_id: 1,
            expected_slot_id: -1,
            unresolved_ns_count: 0,
            ticket_count: 0,
            use_static_semantics: false,
            dialect: 9,
            check_version: false,
            use_namespaces: Vec::new(),
            abc_version: 1,
            es4_numerics: false,
            es4_nullability: false,
            es4_vectors: true,
            include_paths: Vec::new(),
        }
    }

    /// The expected id if one was pushed (then cleared), else the next id.
    // java: ContextStatics.java:102 getNextSlotID()
    pub fn get_next_slot_id(&mut self) -> i32 {
        if self.expected_slot_id != -1 {
            let id = self.expected_slot_id;
            self.expected_slot_id = -1;
            id
        } else {
            let id = self.next_slot_id;
            self.next_slot_id += 1;
            id
        }
    }

    // java: ContextStatics.java:115 pushExpectedSlotID(int)
    pub fn push_expected_slot_id(&mut self, id: i32) {
        self.expected_slot_id = id;
    }

    /// `es4_*` flags and `abc_version` for `Features.TARGET_AVM1/2`.
    // java: ContextStatics.java:173 setAbcVersion(int)
    pub fn set_abc_version(&mut self, target_avm: i32) {
        use crate::features::{TARGET_AVM1, TARGET_AVM2};
        match target_avm {
            TARGET_AVM1 => {
                self.es4_numerics = false;
                self.es4_nullability = false;
                self.es4_vectors = false;
            }
            TARGET_AVM2 => {
                self.es4_numerics = false; // Are we supporting decimal for FP10?
                self.es4_nullability = false; // Nullability support not in VM yet
                self.es4_vectors = true; // Will be supporting vectors for FP10
            }
            _ => {} // Java `assert false` (off in the shipped jar)
        }
        self.abc_version = target_avm;
    }

    /// `Features.TARGET_AVM2` for SWF versions above 9, else `TARGET_AVM1`.
    // java: ContextStatics.java:163 getTargetAVM(int)
    pub fn get_target_avm(swf_version: i32) -> i32 {
        if swf_version > 9 {
            return crate::features::TARGET_AVM2;
        }
        crate::features::TARGET_AVM1
    }

    /// Forget a package or class's namespaces (all five maps).
    // java: ContextStatics.java:375 removeNamespace(String)
    pub fn remove_namespace(&mut self, name: Atom) {
        // package name: e.g. mx.controls
        // class name: e.g. mx.controls:Button
        self.internal_namespaces.remove(&name);
        self.private_namespaces.remove(&name);
        self.protected_namespaces.remove(&name);
        self.static_protected_namespaces.remove(&name);
        self.namespaces.remove(&name);
    }

    // Not ported: `clear()`/`reuse()` (one Session per compilation),
    // `cleanSlots`/`cleanSlot` (only used by `reuse()`),
    // `getRequiredUseNamespaces` (dead: returns an empty list).
    // `getNamespace(String, byte)` allocates objects, so it is
    // `Cx::get_namespace_kind`.
}

impl Default for Statics {
    // java: n/a — same as Statics::new
    fn default() -> Self {
        Self::new()
    }
}

/// Compiler-wide flags read by the semantic passes: the static
/// `ContextStatics` booleans. The driver's `asc_compiler::Options` (argv)
/// fills it, together with the `Statics` fields (`dialect`, `-strict`, …).
///
/// `useVerboseErrors` and `useSanityStyleErrors` decide message text, so they
/// are `Diagnostics::style` (`diag::MessageStyle`, WP0e) rather than fields
/// here.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// `ContextStatics.useSimpleLogWarnings`
    pub simple_log_warnings: bool,
    /// `ContextStatics.omitTrace`
    pub omit_trace: bool,
}

/// Java `ConfigVar` (`-define=NS::name,value`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigVar {
    pub ns: String,
    pub name: String,
    pub value: String,
}

/// The per-file part of a Java `Context` (one per source file or included
/// file; `Cx::with_file` is `switchToContext`).
#[derive(Debug)]
pub struct FileState {
    /// `Context.input` (`null` for contexts without source, e.g. ABC imports)
    pub input: Option<InputBuffer>,
    /// The file's path, as given to the loader.
    pub path: PathBuf,
    /// `parser_scanner_input_origin` (`setOrigin`, `getErrorOrigin`)
    pub origin: Atom,
    /// `qualified_origin` (`setQualifiedOrigin`)
    pub qualified_origin: String,
    /// `config_vars`
    pub config_vars: Vec<ConfigVar>,
    /// The parsed `ProgramNode`, once parsed.
    pub program: Option<NodeId>,
    /// `def_types` (`setDefType`/`getDefType`; `null` elements are `None`).
    /// Java shares this list between a context and its `makeCopyOf()`.
    pub def_types: Vec<Option<TypeInfoId>>,
    /// `unresolved_namespaces`: Java `TreeMap<UnresolvedNamespace,
    /// ObjectList<ObjectValue>>` ordered by `ObjectValueCompare`; kept sorted
    /// by `names::qual_cmp`, with the scope chain saved per namespace.
    /// `None` = Java `null`.
    pub unresolved_namespaces: Option<Vec<(NsId, Vec<ObjId>)>>,
    /// `comments` (doc comments collected by the parser)
    pub comments: Vec<NodeId>,
    /// `scriptAssistParsing`
    pub script_assist_parsing: bool,
    /// `spaceOperators`
    pub space_operators: bool,
    /// `decimalParams` (decimal is unsupported; kept for the parser)
    pub decimal_params: i32,
}

impl FileState {
    /// A context for `path` with no input yet.
    // java: Context.java:91 Context(ContextStatics)
    pub fn new(path: PathBuf) -> Self {
        FileState {
            input: None,
            path,
            origin: Atom::EMPTY,
            qualified_origin: String::new(),
            config_vars: Vec::new(),
            program: None,
            def_types: Vec::new(),
            unresolved_namespaces: None,
            comments: Vec::new(),
            script_assist_parsing: false,
            space_operators: false,
            decimal_params: 0,
        }
    }
}

/// Everything one compilation owns (DESIGN.md §2.6).
#[derive(Debug)]
pub struct Session {
    pub atoms: Interner,
    pub ast: Ast,
    pub sema: Sema,
    pub diags: Diagnostics,
    pub files: IndexVec<FileId, FileState>,
    pub opts: Options,
}

impl Session {
    // java: n/a — replaces `new ContextStatics()` + static init
    pub fn new(opts: Options) -> Self {
        let mut atoms = Interner::new();
        let sema = Sema::new(&mut atoms);
        Session {
            atoms,
            ast: Ast::new(),
            sema,
            diags: Diagnostics::default(),
            files: IndexVec::new(),
            opts,
        }
    }

    /// Register a file (a new Java `Context`).
    // java: Context.java:91 Context(ContextStatics)
    pub fn add_file(&mut self, path: PathBuf) -> FileId {
        self.files.push(FileState::new(path))
    }

    /// The `Context` view for `file` (a split borrow of the session).
    // java: n/a — split borrow replacing the Java `Context` object
    pub fn cx(&mut self, file: FileId) -> Cx<'_> {
        Cx {
            ast: &mut self.ast,
            sema: &mut self.sema,
            atoms: &mut self.atoms,
            diags: &mut self.diags,
            files: &mut self.files,
            opts: &self.opts,
            file,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_ids_come_from_the_counter_or_the_expected_id() {
        let mut s = Statics::new();
        assert_eq!(s.get_next_slot_id(), 1);
        assert_eq!(s.get_next_slot_id(), 2);
        s.push_expected_slot_id(40);
        assert_eq!(s.get_next_slot_id(), 40);
        assert_eq!(s.get_next_slot_id(), 3);
    }

    #[test]
    fn session_scopes_are_shared_statics() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let g = sess.sema.b.object_prototype;
        let mut cx = sess.cx(f);
        cx.push_scope(g);
        assert_eq!((cx.scope(), cx.global_scope()), (g, Some(g)));
        assert_eq!(cx.scope_at(7), g);
        cx.pop_scope();
        assert_eq!(cx.global_scope(), None);
        cx.set_origin("a.as");
        assert_eq!(cx.atoms.str(cx.get_error_origin()), "a.as");
    }

    #[test]
    fn cx_error_reports_into_the_session_sink() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let code = crate::diag::ErrorCode::all().next().expect("codes");
        let mut cx = sess.cx(f);
        cx.error(3, code, &["x"]);
        cx.internal_error(crate::cx::NO_POS, "boom");
        assert_eq!(cx.error_count(), 2);
        let d: Vec<_> = sess.diags.iter().collect();
        assert_eq!((d[0].file, d[0].pos), (Some(f), Some(3)));
        assert_eq!(d[1].pos, None);
        assert!(d[0].message.starts_with("[Compiler] Error #"));
    }
}
