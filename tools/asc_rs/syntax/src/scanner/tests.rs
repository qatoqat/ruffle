// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Scanner unit tests: token dumps of small inputs, with the expected
//! output derived by hand from Scanner.java.

use super::*;
use crate::diag::DiagCode;

fn scanner(src: &str, save_comments: bool) -> Scanner {
    Scanner::new(
        InputBuffer::new(src, "t.as"),
        ScannerOptions {
            save_comments,
            ..ScannerOptions::default()
        },
    )
}

/// One line per token: `pos kind [text]`, `!` before tokens after a line
/// terminator; errors as `error <code>@<line>:<col>`.
fn dump_with(src: &str, save_comments: bool) -> String {
    let mut s = scanner(src, save_comments);
    let mut out = Vec::new();
    loop {
        let t = s.next_token(true);
        for d in s.take_diagnostics() {
            let loc = d.loc.as_ref().unwrap();
            out.push(format!(
                "error {}@{}:{}",
                d.code.java_code(),
                loc.line,
                loc.col
            ));
        }
        let nl = if s.follows_line_terminator() { "!" } else { "" };
        let mut line = format!("{nl}{} {:?}", s.input.position_of_mark(), t);
        if let Some(text) = s.current_token_text() {
            line.push_str(&format!(" {:?}", text.to_string_lossy()));
        }
        out.push(line);
        if t == TokenKind::Eos {
            break;
        }
    }
    out.join("\n")
}

fn dump(src: &str) -> String {
    dump_with(src, false)
}

fn kinds(src: &str) -> Vec<TokenKind> {
    let mut s = scanner(src, false);
    let mut out = Vec::new();
    loop {
        let t = s.next_token(true);
        assert!(s.take_diagnostics().is_empty(), "{src:?}");
        if t == TokenKind::Eos {
            return out;
        }
        out.push(t);
    }
}

#[test]
fn hello() {
    assert_eq!(
        dump("throw new Error(\"hello\");\n"),
        "0 Throw\n6 New\n10 Identifier \"Error\"\n15 LeftParen\n16 StringLiteral \"\\\"hello\\\"\"\n\
         23 RightParen\n24 SemiColon\n!26 Eos"
    );
}

#[test]
fn punctuators() {
    use TokenKind as T;
    let src = "- -- -= ! != !== % %= & && &&= &= ( ) * *= , . .. ... .< / /= : :: ; ? @ [ ] ^ ^= \
               { | || ||= |= } ~ + ++ += < << <<= <= = == === > >= >> >>= >>> >>>= </";
    // `/` and `/=` follow `.<`/`/`, which are not lookback tokens: give the
    // division its operand by scanning them after identifiers instead.
    let src = src.replace(" / /= ", " a / a /= ");
    assert_eq!(
        kinds(&src),
        [
            T::Minus,
            T::MinusMinus,
            T::MinusAssign,
            T::Not,
            T::NotEquals,
            T::StrictNotEquals,
            T::Modulus,
            T::ModulusAssign,
            T::BitwiseAnd,
            T::LogicalAnd,
            T::LogicalAndAssign,
            T::BitwiseAndAssign,
            T::LeftParen,
            T::RightParen,
            T::Mult,
            T::MultAssign,
            T::Comma,
            T::Dot,
            T::DoubleDot,
            T::TripleDot,
            T::DotLessThan,
            T::Identifier,
            T::Div,
            T::Identifier,
            T::DivAssign,
            T::Colon,
            T::DoubleColon,
            T::SemiColon,
            T::QuestionMark,
            T::AtSign,
            T::LeftBracket,
            T::RightBracket,
            T::BitwiseXor,
            T::BitwiseXorAssign,
            T::LeftBrace,
            T::BitwiseOr,
            T::LogicalOr,
            T::LogicalOrAssign,
            T::BitwiseOrAssign,
            T::RightBrace,
            T::BitwiseNot,
            T::Plus,
            T::PlusPlus,
            T::PlusAssign,
            T::LessThan,
            T::LeftShift,
            T::LeftShiftAssign,
            T::LessThanOrEquals,
            T::Assign,
            T::Equals,
            T::StrictEquals,
            T::GreaterThan,
            T::GreaterThanOrEquals,
            T::RightShift,
            T::RightShiftAssign,
            T::UnsignedRightShift,
            T::UnsignedRightShiftAssign,
            T::XmlTagStartEnd,
        ]
    );
}

#[test]
fn reserved_words_and_identifiers() {
    use TokenKind as T;
    assert_eq!(
        kinds("as is get set use include native static final dynamic override config each"),
        [
            T::As,
            T::Is,
            T::Get,
            T::Set,
            T::Use,
            T::Include,
            T::Identifier,
            T::Identifier,
            T::Identifier,
            T::Identifier,
            T::Identifier,
            T::Identifier,
            T::Identifier,
        ]
    );
    // Only all-lowercase ASCII words are looked up.
    assert_eq!(
        dump("If _if if1 $x"),
        "0 Identifier \"If\"\n3 Identifier \"_if\"\n7 Identifier \"if1\"\n11 Identifier \"$x\"\n13 Eos"
    );
}

#[test]
fn unicode_identifiers_and_escapes() {
    assert_eq!(
        dump("caf\u{e9} \u{3b1}\u{3b2}"),
        "0 Identifier \"café\"\n5 Identifier \"αβ\"\n7 Eos"
    );
    // An escape decodes in the identifier text; escaped words are never
    // reserved.
    assert_eq!(
        dump(r"\u0069f a\u0062c"),
        "0 Identifier \"if\"\n8 Identifier \"abc\"\n16 Eos"
    );
    // A combining mark or digit continues an identifier, not starts one.
    assert_eq!(dump("a\u{301}1"), "0 Identifier \"a\\u{301}1\"\n3 Eos");
}

#[test]
fn config_namespaces() {
    use TokenKind as T;
    assert_eq!(
        kinds("CONFIG::debug { } config namespace CONFIG;"),
        [
            T::Identifier,
            T::DoubleColon,
            T::Identifier,
            T::LeftBrace,
            T::RightBrace,
            T::Identifier,
            T::Namespace,
            T::Identifier,
            T::SemiColon,
        ]
    );
    // The parser scans `-config` code with `report_pos = false`.
    let mut s = scanner("CONFIG const debug = true;", true);
    s.input.report_pos = false;
    assert_eq!(s.next_token(true), T::Identifier);
    assert_eq!(s.input.position_of_mark(), -1);
}

#[test]
fn numbers() {
    assert_eq!(
        dump("0 07 0x1F 0XaB 1.5 .5 1e3 1E+3 2.5e-3 0.0 10 1. 5d 0u"),
        "0 NumberLiteral \"0\"\n2 NumberLiteral \"07\"\n5 NumberLiteral \"0x1F\"\n\
         10 NumberLiteral \"0XaB\"\n15 NumberLiteral \"1.5\"\n19 NumberLiteral \".5\"\n\
         22 NumberLiteral \"1e3\"\n26 NumberLiteral \"1E+3\"\n31 NumberLiteral \"2.5e-3\"\n\
         38 NumberLiteral \"0.0\"\n42 NumberLiteral \"10\"\n45 NumberLiteral \"1.\"\n\
         48 NumberLiteral \"5\"\n49 Identifier \"d\"\n51 NumberLiteral \"0\"\n52 Identifier \"u\"\n53 Eos"
    );
    // `1.toString` lexes as `1.` then an identifier.
    assert_eq!(
        dump("1.x"),
        "0 NumberLiteral \"1.\"\n2 Identifier \"x\"\n3 Eos"
    );
    // A bad exponent drops the literal and the character after the `e`.
    assert_eq!(dump("1ex"), "error 1093@1:1\n3 Eos");
    // `0x` without a digit: the next character is consumed too.
    assert_eq!(
        dump("0xg 1"),
        "error 1093@1:1\n4 NumberLiteral \"1\"\n5 Eos"
    );
}

#[test]
fn es4_numeric_suffixes() {
    let mut s = Scanner::new(
        InputBuffer::new("5d 0x1i", "t.as"),
        ScannerOptions {
            es4_numerics: true,
            ..ScannerOptions::default()
        },
    );
    assert_eq!(s.next_token(true), TokenKind::NumberLiteral);
    assert_eq!(s.current_token_text().unwrap().to_string_lossy(), "5d");
    assert_eq!(s.next_token(true), TokenKind::NumberLiteral);
    assert_eq!(s.current_token_text().unwrap().to_string_lossy(), "0x1i");
}

#[test]
fn strings() {
    assert_eq!(
        dump(r#"'a' "b\"c" 'd\'e'"#),
        "0 StringLiteral \"'a'\"\n4 StringLiteral \"\\\"b\\\"c\\\"\"\n11 StringLiteral \"'d'e'\"\n17 Eos"
    );
    assert_eq!(dump("'a\\\nb'"), "0 StringLiteral \"'ab'\"\n6 Eos");
    let mut s = scanner(r#""it's""#, false);
    s.next_token(true);
    let (text, single) = s.get_current_string_token_text().unwrap();
    assert_eq!(
        (text.to_string_lossy().into_owned(), single),
        ("it's".to_owned(), false)
    );
    let mut s = scanner("'x'", false);
    s.next_token(true);
    assert!(s.get_current_string_token_text().unwrap().1);
}

#[test]
fn string_errors() {
    // A line end in a string: error, then skip to the next `'` (even in a
    // double-quoted string), and the literal ends there.
    assert_eq!(
        dump("\"ab\ncd' x"),
        "error 1095@1:1\n0 StringLiteral \"\\\"ab\\ncd'\"\n8 Identifier \"x\"\n9 Eos"
    );
    assert_eq!(dump("'ab"), "error 1097@1:1\n0 Eos");
}

#[test]
fn comments_skipped() {
    assert_eq!(
        dump("a // x\nb /* y\n */ c /** d */ e"),
        "0 Identifier \"a\"\n!7 Identifier \"b\"\n!18 Identifier \"c\"\n29 Identifier \"e\"\n30 Eos"
    );
    // An unterminated block comment is no error when comments are skipped.
    assert_eq!(dump("a /* x"), "0 Identifier \"a\"\n6 Eos");
}

#[test]
fn comments_saved() {
    assert_eq!(
        dump_with("a // x\nb /* y\n */ /**/ c", true),
        "0 Identifier \"a\"\n!2 SlashSlashComment \"// x\"\n!7 Identifier \"b\"\n\
         !9 BlockComment \"/* y\\n */\"\n18 BlockComment \"\"\n23 Identifier \"c\"\n24 Eos"
    );
    // A line comment at the end of the input is dropped.
    assert_eq!(dump_with("a // x", true), "0 Identifier \"a\"\n6 Eos");
    assert_eq!(dump_with("/* x", true), "error 1204@1:1\n4 Eos");
}

#[test]
fn doc_comments() {
    let mut s = scanner("/** Hello\n * @param x the x\n * @see Y */ a", true);
    assert_eq!(s.next_token(true), TokenKind::DocComment);
    assert_eq!(
        s.current_token_text().unwrap().to_string_lossy(),
        "<description><![CDATA[ Hello\n ]]></description>\n\
         <param><![CDATA[x the x\n ]]></param>\n<see><![CDATA[Y ]]></see>"
    );
    // The comment does not count as the last token for `/`.
    assert_eq!(s.next_token(true), TokenKind::Identifier);
}

#[test]
fn regexp_versus_division() {
    use TokenKind as T;
    assert_eq!(
        dump("x = /a\\/b/gi;"),
        "0 Identifier \"x\"\n2 Assign\n4 RegexpLiteral \"/a\\\\/b/gi\"\n12 SemiColon\n13 Eos"
    );
    assert_eq!(
        kinds("a / b / c"),
        [T::Identifier, T::Div, T::Identifier, T::Div, T::Identifier]
    );
    assert_eq!(
        kinds("(a) /= 2"),
        [
            T::LeftParen,
            T::Identifier,
            T::RightParen,
            T::DivAssign,
            T::NumberLiteral
        ]
    );
    assert_eq!(
        kinds("x[0] / 2"),
        [
            T::Identifier,
            T::LeftBracket,
            T::NumberLiteral,
            T::RightBracket,
            T::Div,
            T::NumberLiteral
        ]
    );
    // After a keyword (even `this`), `/` starts a regular expression.
    assert_eq!(
        kinds("return /x/;"),
        [T::Return, T::RegexpLiteral, T::SemiColon]
    );
    assert_eq!(
        dump("/x/\\u0067;"),
        "0 RegexpLiteral \"/x/\"\n3 Identifier \"g\"\n9 SemiColon\n10 Eos"
    );
}

#[test]
fn regexp_errors() {
    // A repeated flag drops the literal.
    assert_eq!(dump("/x/gg;"), "error 1093@1:1\n5 SemiColon\n6 Eos");
    // QUIRK: a literal at the very end of the input reads `0`, an
    // identifier part.
    assert_eq!(dump("/x/"), "error 1093@1:1\n3 Eos");
    assert_eq!(dump("/x\ny"), "error 1093@1:1\n3 Identifier \"y\"\n4 Eos");
}

#[test]
fn invalid_characters() {
    assert_eq!(
        dump("a # b"),
        "0 Identifier \"a\"\nerror 1093@1:3\n4 Identifier \"b\"\n5 Eos"
    );
    // A backslash is an error on its own; an invalid `\\u` escape also eats
    // the `u`.
    assert_eq!(dump("\\x1"), "error 1093@1:1\n1 Identifier \"x1\"\n3 Eos");
    assert_eq!(dump("\\uZZ"), "error 1093@1:1\n2 Identifier \"ZZ\"\n4 Eos");
    // Unicode white space and line separators.
    assert_eq!(
        dump("a\u{2003}b\u{2028}c\u{feff}d"),
        "0 Identifier \"a\"\n2 Identifier \"b\"\n!4 Identifier \"c\"\n6 Identifier \"d\"\n7 Eos"
    );
}

#[test]
fn follows_line_terminator_is_kept_without_reset() {
    let mut s = scanner("a\n/* c */ b", true);
    assert_eq!(s.next_token(true), TokenKind::Identifier);
    assert_eq!(s.next_token(true), TokenKind::BlockComment);
    assert!(s.follows_line_terminator());
    // The parser skips comments with `resetState = false`.
    assert_eq!(s.next_token(false), TokenKind::Identifier);
    assert!(s.follows_line_terminator());
}

#[test]
fn xml_markup_tokens() {
    assert_eq!(
        dump("<!-- c --> <![CDATA[x<y]]> <?pi a?>"),
        "0 XmlMarkup \"<!-- c -->\"\n11 XmlMarkup \" <![CDATA[x<y]]>\"\n27 XmlMarkup \" <?pi a?>\"\n35 Eos"
    );
    assert_eq!(dump("<!x"), "error 1093@1:1\n3 Eos");
}

/// Drives the scanner as Parser.parseXMLElement does for
/// `<a b="1">t{x}<c/>u</a>`.
#[test]
fn xml_element_states() {
    use TokenKind as T;
    let mut s = scanner("<a b=\"1\">t{x}<c/>u</a>;", false);
    let next = |s: &mut Scanner| {
        let t = s.next_token(true);
        let text = s
            .current_token_text()
            .map(|t| t.to_string_lossy().into_owned());
        (t, text)
    };
    assert_eq!(next(&mut s).0, T::LessThan);
    s.push_state(); // parseXMLLiteral
    assert_eq!(next(&mut s), (T::Identifier, Some("a".into())));
    assert_eq!(next(&mut s), (T::Identifier, Some("b".into())));
    assert_eq!(next(&mut s).0, T::Assign);
    assert_eq!(next(&mut s), (T::StringLiteral, Some("\"1\"".into())));
    assert_eq!(next(&mut s).0, T::GreaterThan);
    // parseXMLElementContent
    s.push_state();
    s.state = State::XmlText;
    assert_eq!(next(&mut s), (T::XmlText, Some("t".into())));
    s.state = State::XmlText;
    assert_eq!(next(&mut s).0, T::LeftBrace);
    s.push_state();
    assert_eq!(next(&mut s), (T::Identifier, Some("x".into())));
    assert_eq!(next(&mut s).0, T::RightBrace);
    s.pop_state();
    s.state = State::XmlText;
    assert_eq!(next(&mut s).0, T::LessThan);
    s.state = State::Start; // nested parseXMLElement
    assert_eq!(next(&mut s), (T::Identifier, Some("c".into())));
    assert_eq!(next(&mut s).0, T::XmlTagEndEnd);
    s.state = State::XmlText;
    assert_eq!(next(&mut s), (T::XmlText, Some("u".into())));
    s.state = State::XmlText;
    assert_eq!(next(&mut s).0, T::XmlTagStartEnd);
    s.pop_state();
    assert_eq!(next(&mut s), (T::Identifier, Some("a".into())));
    assert_eq!(next(&mut s).0, T::GreaterThan);
    s.pop_state();
    assert_eq!(next(&mut s).0, T::SemiColon);
    assert!(s.take_diagnostics().is_empty());
}

#[test]
fn xml_text_with_quotes_and_markup() {
    use TokenKind as T;
    let mut s = scanner("it's <!-- c --></x>", false);
    s.push_state();
    s.state = State::XmlText;
    assert_eq!(s.next_token(true), T::XmlText);
    assert_eq!(s.current_token_text().unwrap().to_string_lossy(), "it's ");
    s.state = State::XmlText;
    assert_eq!(s.next_token(true), T::XmlMarkup);
    assert_eq!(
        s.current_token_text().unwrap().to_string_lossy(),
        "<!-- c -->"
    );
    s.state = State::XmlText;
    assert_eq!(s.next_token(true), T::XmlTagStartEnd);
    // Text running into the end of the input is dropped.
    s.state = State::XmlText;
    assert_eq!(s.next_token(true), T::Eos);
}

#[test]
fn slash_greater_only_inside_xml() {
    use TokenKind as T;
    assert_eq!(
        kinds("a/>b"),
        [T::Identifier, T::Div, T::GreaterThan, T::Identifier]
    );
    let mut s = scanner("/>", false);
    s.push_state();
    assert_eq!(s.next_token(true), T::XmlTagEndEnd);
}

#[test]
fn errors_are_rendered_like_java() {
    let mut s = Scanner::new(
        InputBuffer::new("var a = 1;\n  x = 'b\n", "dir/t.as"),
        ScannerOptions::default(),
    );
    while s.next_token(true) != TokenKind::Eos {}
    let diags = s.take_diagnostics();
    assert_eq!(diags.len(), 1);
    let d = &diags[0];
    assert_eq!(
        d.code,
        DiagCode::Error(ErrorCode::LexicalLineTerminatorInSingleQuotedStringLiteral)
    );
    assert_eq!(d.pos, Some(17));
    assert_eq!(
        d.loc.as_deref(),
        Some(&SourceLoc {
            origin: "dir/t.as".into(),
            line: 2,
            col: 7,
            source: "  x = 'b".into(),
        })
    );
    assert!(
        d.message.starts_with("[Compiler] Error #1094: "),
        "{}",
        d.message
    );
}

#[test]
fn internal_errors() {
    let mut s = scanner(";", false);
    s.next_token(true);
    assert_eq!(s.get_current_token_text(), None);
    let d = s.take_diagnostics();
    assert_eq!(d.len(), 2);
    assert_eq!(d[0].code, DiagCode::Internal);
    assert_eq!(
        d[0].message,
        "Scanner internal: current token not a pseudo-terminal"
    );
    assert_eq!(d[1].code, DiagCode::Error(ErrorCode::LexicalGeneral));
    assert_eq!(
        s.get_current_token_text_or_type_text(TokenKind::SemiColon)
            .to_string_lossy(),
        TokenKind::SemiColon.class_name()
    );
    s.state = State::StartXml;
    assert_eq!(s.next_token(true), TokenKind::Eos);
    assert_eq!(s.take_diagnostics()[0].message, "invalid scanner state");
}

#[test]
fn bom_character_is_an_error_after_one_more_char() {
    // U+FFEF (not a BOM; Java's dead UTF-8 BOM check).
    assert_eq!(
        dump("\u{ffef}ab c"),
        "error 1093@1:1\n2 Identifier \"b\"\n4 Identifier \"c\"\n5 Eos"
    );
}
