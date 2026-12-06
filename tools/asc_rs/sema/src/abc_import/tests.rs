// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Tests for `AbcParser`/`AbcData` (WP J): hand-built ABCs checked against
//! what AbcParser.java builds for them, and the playerglobal import.

use std::path::PathBuf;

use asc_abc::bytes::WriteExt;
use asc_abc::consts::*;
use asc_syntax::ast::*;

use super::data::{AbcData, NameData, TraitData};
use super::*;
use crate::idx::{FileId, Interner};
use crate::metadata::MetaValue;
use crate::session::{Options, Session};
use crate::slot::param::{PARAM_OPTIONAL, PARAM_REST, PARAM_VOID};
use crate::unit::EmitUnit;

/// A session set up as `Compiler.compile` leaves it before the imports: the
/// emitter unit and the global object exist (`GlobalBuilder.build` creates
/// the builtin types). Returns the session and a fresh import context.
fn session() -> (Session, FileId) {
    let mut sess = Session::new(Options::default());
    sess.sema
        .statics
        .set_abc_version(crate::features::TARGET_AVM2);
    let main = sess.add_file(PathBuf::from("Test.as"));
    let import = sess.add_file(PathBuf::from("lib.abc"));
    let mut cx = sess.cx(main);
    let unit = cx.sema.units.push(EmitUnit::new());
    cx.set_emitter(unit);
    let bui = cx.sema.new_builder(builder::global::new());
    object::new_built(&mut cx, bui, None);
    (sess, import)
}

/// A minimal ABC writer for the tests (only what `AbcData` reads).
#[derive(Default)]
struct Abc {
    ints: Vec<i32>,
    strings: Vec<&'static str>,
    /// (kind, name string)
    namespaces: Vec<(u8, i32)>,
    ns_sets: Vec<Vec<i32>>,
    /// raw multiname entries (kind byte first)
    multinames: Vec<Vec<i64>>,
    methods: Vec<Vec<u8>>,
    metadata: Vec<Vec<u8>>,
    instances: Vec<Vec<u8>>,
    classes: Vec<Vec<u8>>,
    scripts: Vec<Vec<u8>>,
}

impl Abc {
    fn string(&mut self, s: &'static str) -> i32 {
        self.strings.push(s);
        self.strings.len() as i32
    }

    fn package_ns(&mut self, name: i32) -> i32 {
        self.namespaces.push((CONSTANT_PACKAGENAMESPACE, name));
        self.namespaces.len() as i32
    }

    fn qname(&mut self, ns: i32, name: i32) -> i32 {
        self.multinames.push(vec![
            i64::from(CONSTANT_QNAME),
            i64::from(ns),
            i64::from(name),
        ]);
        self.multinames.len() as i32
    }

    fn bytes(&self) -> Vec<u8> {
        let mut b = Vec::new();
        b.write_u16(16);
        b.write_u16(46);
        let pool = |b: &mut Vec<u8>, n: usize| b.write_u32(if n == 0 { 0 } else { n as i64 + 1 });
        pool(&mut b, self.ints.len());
        for &i in &self.ints {
            b.write_u32(i64::from(i));
        }
        b.write_u32(0); // uints
        b.write_u32(0); // doubles
        b.write_u32(self.strings.len() as i64 + 1);
        for s in &self.strings {
            b.write_u32(s.len() as i64);
            b.extend_from_slice(s.as_bytes());
        }
        pool(&mut b, self.namespaces.len());
        for &(kind, name) in &self.namespaces {
            b.write_u8(i32::from(kind));
            b.write_u32(i64::from(name));
        }
        pool(&mut b, self.ns_sets.len());
        for set in &self.ns_sets {
            b.write_u32(set.len() as i64);
            for &n in set {
                b.write_u32(i64::from(n));
            }
        }
        pool(&mut b, self.multinames.len());
        for mn in &self.multinames {
            b.write_u8(mn[0] as i32);
            for &v in &mn[1..] {
                b.write_u32(v);
            }
        }
        for table in [&self.methods, &self.metadata] {
            b.write_u32(table.len() as i64);
            for e in table {
                b.extend_from_slice(e);
            }
        }
        b.write_u32(self.instances.len() as i64);
        for e in self.instances.iter().chain(&self.classes) {
            b.extend_from_slice(e);
        }
        b.write_u32(self.scripts.len() as i64);
        for e in &self.scripts {
            b.extend_from_slice(e);
        }
        b.write_u32(0); // method bodies (not read)
        b
    }
}

fn u32s(vals: &[i64]) -> Vec<u8> {
    let mut b = Vec::new();
    for &v in vals {
        b.write_u32(v);
    }
    b
}

/// ```as3
/// package {
///   [Meta("hello")] public var x:int = 5;
///   public const y:String = "hello";
///   public function f(a:int = 5, ...rest):String;
///   public class A { var x:int; }
/// }
/// ```
fn sample() -> Abc {
    let mut a = Abc::default();
    a.ints.push(5);
    let empty = a.string("");
    let s_x = a.string("x");
    let s_int = a.string("int");
    let s_f = a.string("f");
    let s_a = a.string("A");
    let s_object = a.string("Object");
    let s_param = a.string("a");
    let s_meta = a.string("Meta");
    let s_hello = a.string("hello");
    let s_y = a.string("y");
    let s_string = a.string("String");
    let public = a.package_ns(empty);
    let m_x = a.qname(public, s_x);
    let m_int = a.qname(public, s_int);
    let m_f = a.qname(public, s_f);
    let m_a = a.qname(public, s_a);
    let m_object = a.qname(public, s_object);
    let m_y = a.qname(public, s_y);
    let m_string = a.qname(public, s_string);

    // method 0: f(a:int = 5, ...rest):String
    let mut f = u32s(&[1, i64::from(m_string), i64::from(m_int), 0]);
    f.write_u8(METHOD_HASOPTIONAL | METHOD_NEEDREST | METHOD_HASPARAMNAMES);
    f.extend(u32s(&[1, 1]));
    f.write_u8(i32::from(CONSTANT_INTEGER));
    f.extend(u32s(&[i64::from(s_param)]));
    a.methods.push(f);
    // methods 1..=3: iinit, cinit, script init (no parameters)
    for _ in 0..3 {
        let mut m = u32s(&[0, 0, 0]);
        m.write_u8(0);
        a.methods.push(m);
    }

    a.metadata
        .push(u32s(&[i64::from(s_meta), 1, 0, i64::from(s_hello)]));

    // class A extends Object, sealed, one instance var `x:int`
    let mut inst = u32s(&[i64::from(m_a), i64::from(m_object)]);
    inst.write_u8(CLASS_FLAG_SEALED);
    inst.extend(u32s(&[0, 1, 1, i64::from(m_x)]));
    inst.write_u8(TRAIT_VAR);
    inst.extend(u32s(&[0, i64::from(m_int), 0]));
    a.instances.push(inst);
    a.classes.push(u32s(&[2, 0]));

    let mut script = u32s(&[3, 4]);
    script.extend(u32s(&[i64::from(m_x)]));
    script.write_u8(TRAIT_VAR | (TRAIT_FLAG_METADATA << 4));
    script.extend(u32s(&[1, i64::from(m_int), 1]));
    script.write_u8(i32::from(CONSTANT_INTEGER));
    script.extend(u32s(&[1, 0]));
    script.extend(u32s(&[i64::from(m_y)]));
    script.write_u8(TRAIT_CONST);
    script.extend(u32s(&[2, i64::from(m_string), i64::from(s_hello)]));
    script.write_u8(i32::from(CONSTANT_UTF8));
    script.extend(u32s(&[i64::from(m_f)]));
    script.write_u8(TRAIT_METHOD);
    script.extend(u32s(&[0, 0]));
    script.extend(u32s(&[i64::from(m_a)]));
    script.write_u8(TRAIT_CLASS);
    script.extend(u32s(&[3, 0]));
    a.scripts.push(script);
    a
}

/// The slot of `name` (public) in object `ob`.
fn slot_named(cx: &mut Cx<'_>, ob: ObjId, name: &str) -> SlotId {
    let name = cx.atoms.intern(name);
    let public = cx.public_namespace();
    let index = object::get_index(cx.sema, ob, name, public, crate::names::NameKind::Get);
    assert!(index > 0, "no slot named {}", cx.atoms.str(name));
    object::get_slot(cx, ob, index).expect("slot")
}

#[test]
fn data_decodes_the_tables() {
    let mut atoms = Interner::new();
    let d = AbcData::read(&sample().bytes(), &mut atoms).expect("decodes");
    assert_eq!(d.ints, [0, 5]);
    assert_eq!(atoms.str(d.get_string(0).unwrap()), "");
    assert_eq!(atoms.str(d.get_string(2).unwrap()), "x");
    assert_eq!(
        d.get_namespace(1).unwrap().ns_kind,
        CONSTANT_PACKAGENAMESPACE
    );
    assert!(d.get_namespace(0).is_err(), "namespaces[0] is null");
    assert!(matches!(
        d.name_data[1],
        Some(NameData::QName { ns: 1, name: 2, .. })
    ));
    let mn = d.get_name(1, &atoms).unwrap();
    assert_eq!((mn.name_id, mn.ns_id, mn.ns_is_set), (2, 1, false));
    let f = d.get_method(0).unwrap();
    assert!(f.get_has_optional() && f.get_needs_rest() && f.get_has_param_names());
    assert_eq!(&*f.optional_param_kinds, &[i32::from(CONSTANT_INTEGER)]);
    let names = d.get_param_names(f).unwrap();
    assert_eq!(atoms.str(names[0]), "a");
    assert_eq!(d.get_class_info_size(), 1);
    let x = &d.get_script_info(0).unwrap().traits[0];
    assert!(x.has_metadata());
    assert_eq!(x.metadata.as_deref(), Some(&[0][..]));
    assert!(matches!(
        x.data,
        TraitData::Slot {
            slot_id: 1,
            value_index: 1,
            value_kind: 3,
            ..
        }
    ));
    let y = &d.get_script_info(0).unwrap().traits[1];
    assert!(y.is_const_trait());
}

#[test]
fn data_errors_where_java_throws() {
    let mut atoms = Interner::new();
    let good = sample().bytes();
    // Every truncation fails (a read past the end).
    for len in 0..good.len() - 1 {
        assert!(
            AbcData::read(&good[..len], &mut atoms).is_err(),
            "prefix {len}"
        );
    }
    // An empty string pool: `strings[0] = ""` is out of bounds.
    let mut b = Vec::new();
    b.write_u16(16);
    b.write_u16(46);
    for _ in 0..4 {
        b.write_u32(0);
    }
    assert!(AbcData::read(&b, &mut atoms).is_err());
    // An unknown multiname kind and an unknown trait kind.
    let mut a = sample();
    a.multinames.push(vec![0x42]);
    assert!(
        AbcData::read(&a.bytes(), &mut atoms)
            .unwrap_err()
            .message
            .contains("bad multiname type: 66")
    );
    let mut a = sample();
    a.scripts[0] = u32s(&[3, 1, 1]);
    a.scripts[0].write_u8(9);
    assert!(
        AbcData::read(&a.bytes(), &mut atoms)
            .unwrap_err()
            .message
            .contains("Invalid trait kind")
    );
    // RTQname entries decode, but `getName` refuses them.
    let mut a = sample();
    a.multinames.push(vec![i64::from(CONSTANT_RTQNAME), 2]);
    let d = AbcData::read(&a.bytes(), &mut atoms).unwrap();
    let idx = d.name_data.len() as i32 - 1;
    assert!(d.get_name(idx, &atoms).is_err());
    assert!(d.get_name(0, &atoms).is_err(), "nameData[0] is null");
}

#[test]
fn imports_the_sample_program() {
    let (mut sess, import) = session();
    let bytes = sample().bytes();
    let mut cx = sess.cx(import);
    let prog = parse_abc(&mut cx, &bytes)
        .expect("decodes")
        .expect("parses");
    assert!(cx.get_scopes().is_empty(), "the frame was popped");

    // <ProgramNode <StatementList <BinaryProgramNode ...>>>
    assert_eq!(cx.ast.tag(prog), NodeTag::Program);
    let stmts = cx.ast.get::<Program>(prog).statements.unwrap();
    let bp = cx.ast.get::<StatementList>(stmts).items[0].unwrap();
    assert_eq!(cx.ast.tag(bp), NodeTag::BinaryProgram);
    let p = cx.ast.get::<Program>(bp).clone();
    let frame = p.frame.unwrap();

    // Top-level statements: x, its metadata, y, f (the class is in clsdefs).
    let items: Vec<NodeTag> = cx
        .ast
        .get::<StatementList>(p.statements.unwrap())
        .items
        .iter()
        .map(|i| cx.ast.tag(i.unwrap()))
        .collect();
    assert_eq!(
        items,
        [
            NodeTag::VariableDefinition,
            NodeTag::MetaData,
            NodeTag::VariableDefinition,
            NodeTag::BinaryFunctionDefinition
        ]
    );
    let clsdefs = &cx.ast.node_lists[p.clsdefs.unwrap()];
    assert_eq!(clsdefs.len(), 1);
    let cdn = clsdefs[0];
    assert_eq!(cx.ast.tag(cdn), NodeTag::BinaryClassDef);

    // x: a var slot with the metadata, and the QUIRK "5.0" initializer.
    let x_def = cx.ast.get::<StatementList>(p.statements.unwrap()).items[0].unwrap();
    let x_slot = slot_named(&mut cx, frame, "x");
    let s = &cx.sema.slots[x_slot];
    assert!(s.flags.contains(SlotFlags::IMPORTED) && !s.flags.contains(SlotFlags::CONST));
    let md = s.aux().unwrap().metadata.clone().unwrap();
    assert_eq!(md.len(), 1);
    let m = &cx.sema.metadata[md[0]];
    assert_eq!(cx.atoms.str(m.id.unwrap()), "Meta");
    let hello = cx.atoms.intern("hello");
    assert_eq!(m.values.as_deref(), Some(&[MetaValue::Keyless(hello)][..]));
    let x_init = s.get_initializer_value().unwrap();
    assert_eq!(cx.atoms.str(cx.sema.objects[x_init].value), "5.0");
    let meta_node = cx.ast.get::<StatementList>(p.statements.unwrap()).items[1].unwrap();
    assert_eq!(
        cx.ast.get::<asc_syntax::ast::MetaData>(meta_node).def,
        Some(x_def)
    );
    assert!(cx.ast.get::<DefCommon>(x_def).meta_data.is_some());
    let list = cx.ast.get::<VariableDefinition>(x_def).list;
    let bind = cx.ast.get::<List>(list).items[0].unwrap();
    let init = cx.ast.get::<VariableBinding>(bind).initializer.unwrap();
    assert_eq!(cx.atoms.str(cx.ast.get::<LiteralNumber>(init).value), "5.0");
    assert!(cx.ast.get::<VariableBinding>(bind).typeref.is_some());

    // y: a const with a String value.
    let y_slot = slot_named(&mut cx, frame, "y");
    let s = &cx.sema.slots[y_slot];
    assert!(s.flags.contains(SlotFlags::CONST));
    let y_val = s.get_object_value().unwrap();
    assert_eq!(cx.sema.objects[y_val].value, hello);

    // f: internal name f$0, (int = "5.0", ...rest): one optional, one rest.
    let f_def = cx.ast.get::<StatementList>(p.statements.unwrap()).items[3].unwrap();
    let fexpr = cx.ast.get::<FunctionDefinition>(f_def).fexpr;
    let fc = cx.ast.get::<FunctionCommon>(fexpr).clone();
    assert_eq!(cx.atoms.str(fc.internal_name), "f$0");
    assert_eq!(fc.def, Some(f_def));
    assert!(fc.sem.r#ref.is_some());
    let sig = *cx.ast.get::<FunctionSignature>(fc.signature.unwrap());
    assert!(sig.typeref.is_some() && sig.result.is_some());
    let params = cx
        .ast
        .get::<ParameterList>(sig.parameter.unwrap())
        .items
        .clone();
    assert_eq!(params.len(), 2);
    let a = *cx.ast.get::<Parameter>(params[0]);
    let a_init = a.init.unwrap();
    assert_eq!(
        cx.atoms.str(cx.ast.get::<LiteralNumber>(a_init).value),
        "5.0"
    );
    assert!(a.typeref.is_some() && a.r#ref.is_some());
    assert_eq!(cx.ast.tag(params[1]), NodeTag::RestParameter);
    assert!(!cx.ast.nf.has_rest, "has_rest is reset");
    let f_slot = slot_named(&mut cx, frame, "f");
    let f_id = cx.sema.slots[f_slot].id;
    let f_call = object::get_implicit_index(&mut cx, frame, f_id, TokenKind::Empty as i32);
    let f_call = object::get_slot(&mut cx, frame, f_call).unwrap();
    let s = &cx.sema.slots[f_call];
    assert_eq!(cx.atoms.str(s.get_method_name()), "f$0");
    assert_eq!(s.get_decl_styles(), Some(&[PARAM_OPTIONAL, PARAM_REST][..]));
    assert_eq!(s.types.len(), 2);

    // A: a ClassBuilder type extending Object, sealed, with a const slot.
    let c = cx.ast.get::<ClassDefinition>(cdn).clone();
    let cframe = cx.sema.as_type(c.cframe.unwrap());
    assert_eq!(cx.atoms.str(cx.sema.objects[cframe.obj()].name), "A");
    let object_type = cx.object_type();
    assert_eq!(cx.sema.type_data(cframe).baseclass, Some(object_type));
    assert_eq!(cx.sema.type_data(cframe).prototype, c.iframe);
    assert!(c.owns_cframe && c.baseref.is_some());
    assert_eq!(cx.ast.tag(c.baseclass.unwrap()), NodeTag::LiteralString);
    assert_eq!(
        cx.ast.node_lists[c.instanceinits.unwrap()].len(),
        0,
        "no AST for classes"
    );
    let cbui = cx.sema.objects[cframe.obj()].builder.unwrap();
    assert!(!cx.sema.builders[cbui].c.is_dynamic);
    let a_slot = slot_named(&mut cx, frame, "A");
    assert!(cx.sema.slots[a_slot].flags.contains(SlotFlags::CONST));
    assert_eq!(cx.sema.slots[a_slot].get_object_value(), Some(cframe.obj()));
    // The instance var and the constructor (no parameters: `void`).
    let iframe = c.iframe.unwrap();
    slot_named(&mut cx, iframe, "x");
    let a_id = cx.sema.slots[a_slot].id;
    let a_new = object::get_implicit_index(&mut cx, frame, a_id, TokenKind::New as i32);
    let a_new = object::get_slot(&mut cx, frame, a_new).unwrap();
    assert_eq!(
        cx.sema.slots[a_new].get_decl_styles(),
        Some(&[PARAM_VOID][..])
    );
    assert!(sess.diags.iter().next().is_none());
}

#[test]
fn a_bad_index_gives_null_and_pops_the_scopes_down_to_the_global() {
    let (mut sess, import) = session();
    let mut a = sample();
    // An instance method refers to a method_info that does not exist, so
    // the class and instance scopes are pushed when it fails.
    let mut inst = u32s(&[4, 5]);
    inst.write_u8(CLASS_FLAG_SEALED);
    inst.extend(u32s(&[0, 1, 1, 3]));
    inst.write_u8(TRAIT_METHOD);
    inst.extend(u32s(&[0, 99]));
    a.instances[0] = inst;
    let mut cx = sess.cx(import);
    let mut parser = AbcParser::new(&mut cx, &a.bytes()).expect("decodes");
    assert_eq!(parser.parse_abc(&mut cx), None);
    // QUIRK: Java pops until `scope() == globalScope()`. Imports run before
    // the main global is pushed, so the frame became the global and stays.
    let frame = cx.global_scope().expect("the frame is the global");
    assert_eq!(cx.get_scopes(), [frame]);
    assert_eq!(
        cx.sema.objects[frame]
            .builder
            .map(|b| cx.sema.builder_tag(b)),
        Some(builder::BuilderTag::Global)
    );
}

/// The playerglobal the Asc tests import (`-import`), as in HELLO_PATH §2.2.
#[test]
fn imports_playerglobal() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../core/playerglobal_cache/playerglobal_avm2.abc"
    );
    let bytes = std::fs::read(path).expect("playerglobal_avm2.abc");
    let (mut sess, import) = session();
    let mut cx = sess.cx(import);
    let prog = std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(256 << 20)
            .spawn_scoped(s, || parse_abc(&mut cx, &bytes))
            .unwrap()
            .join()
            .unwrap()
    })
    .expect("decodes")
    .expect("parses");
    let stmts = cx.ast.get::<Program>(prog).statements.unwrap();
    let bp = cx.ast.get::<StatementList>(stmts).items[0].unwrap();
    let p = cx.ast.get::<Program>(bp).clone();
    assert_eq!(cx.ast.node_lists[p.clsdefs.unwrap()].len(), 474);
    assert!(cx.get_scopes().is_empty());

    // `flash.display.Sprite extends DisplayObjectContainer`, resolved.
    let sprite = cx.atoms.intern("flash.display:Sprite");
    let sprite = cx.user_defined(sprite).expect("Sprite");
    assert!(cx.sema.type_data(sprite).resolved);
    let base = cx.sema.type_data(sprite).baseclass.unwrap();
    assert_eq!(
        cx.atoms.str(cx.sema.objects[base.obj()].name),
        "flash.display:DisplayObjectContainer"
    );
    // `trace` is a top-level function in the global frame.
    let frame = p.frame.unwrap();
    slot_named(&mut cx, frame, "trace");
    // Every one of the 40 metadata_info entries is referenced (PORTING.md
    // §5.5), each made into one shared `MetaData`.
    assert_eq!(cx.sema.metadata.len(), 40);
    // Interfaces are BinaryInterfaceDefinitionNodes with the impl node set.
    let clsdefs = cx.ast.node_lists[p.clsdefs.unwrap()].clone();
    let dispatcher = clsdefs
        .iter()
        .copied()
        .find(|&c| {
            let cframe = cx.ast.get::<ClassDefinition>(c).cframe.unwrap();
            cx.atoms.str(cx.sema.objects[cframe].name) == "flash.events:IEventDispatcher"
        })
        .expect("IEventDispatcher");
    assert_eq!(cx.ast.tag(dispatcher), NodeTag::BinaryInterfaceDefinition);
    // Top-level statements only: classes are not in the statement list.
    let top = cx
        .ast
        .get::<StatementList>(p.statements.unwrap())
        .items
        .clone();
    assert!(top.iter().all(|i| !matches!(
        cx.ast.tag(i.unwrap()),
        NodeTag::BinaryClassDef | NodeTag::BinaryInterfaceDefinition
    )));
    assert!(sess.diags.iter().next().is_none());
}
