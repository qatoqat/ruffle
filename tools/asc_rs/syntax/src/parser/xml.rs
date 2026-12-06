// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! XML (E4X) literals: `Parser.java:1180–1500` (owner: C1).
//!
//! The parser drives the scanner's XML states: `pushState`/`popState`
//! around each element and each `{expression}`, and `state = xmltext` /
//! `start` inside element content, exactly where Java does.
//!
//! An XML literal becomes a `LiteralXMLNode` over a list whose items are
//! string literals and `+` expressions: [`Parser::concat_xml`] folds
//! adjacent strings as Java does, so the shape of the `+` tree (and the
//! positions of the folded strings) follow Java.
//!
//! ```text
//! XMLElement
//!     '<' '>' ... '</' '>'                              (an XML list)
//!     '<' XMLName XMLAttributes '>' XMLElementContent '</' XMLName? '>'
//!     '<' XMLName XMLAttributes '/>'
//! XMLName
//!     '{' ExpressionList '}'
//!     name ([.-:] name)*
//! ```

use super::{Mode, ParseError, Parser, in_xml_token_set};
use crate::ast::{Atom, BinaryExpression, List, LiteralString};
use crate::diag::ErrorCode;
use crate::idx::NodeId;
use crate::jvm::Wtf8Buf;
use crate::scanner::State;
use crate::token::TokenKind;

impl Parser<'_> {
    /// `nodeFactory.literalString(text, pos)` for a Rust string.
    fn xml_string(&mut self, text: &str, pos: i32) -> NodeId {
        let text = self.intern(text);
        self.nf(|nf| nf.literal_string(text, pos))
    }

    /// `scanner.getCurrentTokenTextOrTypeText(id)`, interned.
    fn current_text_or_type_atom(&mut self, id: TokenKind) -> Atom {
        let text = self.scanner.get_current_token_text_or_type_text(id);
        self.atoms.intern_wtf8(&text)
    }

    /// `XMLLiteral`: markup (a comment, CDATA or PI) or an element.
    // java: Parser.java:1180 parseXMLLiteral()
    pub fn parse_xml_literal(&mut self) -> NodeId {
        self.is_xmllist = false;
        let pos = self.pos();

        let first = if self.lookahead() == TokenKind::XmlMarkup {
            self.shift();
            let text = self.current_token_atom();
            self.nf(|nf| {
                let s = nf.literal_string(text, pos);
                nf.list(None, Some(s), -1)
            })
        } else {
            self.scanner.push_state();
            let first = self.parse_xml_element();
            self.scanner.pop_state();
            first
        };

        // `first` is never null here (Java checks it anyway).
        let list = self.nf(|nf| nf.list(None, Some(first), pos));
        let is_xmllist = self.is_xmllist;
        let mark = self.pos();
        self.nf(|nf| nf.literal_xml(Some(list), is_xmllist, mark))
    }

    /// `XMLElement` (see the module docs). Sets `is_xmllist` for
    /// `parseXMLLiteral`.
    // java: Parser.java:1214 parseXMLElement()
    pub fn parse_xml_element(&mut self) -> NodeId {
        let mut is_xmllist = false;

        self.match_token(TokenKind::LessThan);
        let mut result = if self.lookahead() == TokenKind::GreaterThan {
            is_xmllist = true;
            let s = self.xml_string("", 0);
            self.nf(|nf| nf.list(None, Some(s), -1))
        } else {
            let s = self.xml_string("<", 0);
            let result = self.nf(|nf| nf.list(None, Some(s), -1));
            let result = self.parse_xml_name(result);
            self.parse_xml_attributes(result)
        };

        if self.lookahead() == TokenKind::GreaterThan {
            self.shift();
            if !is_xmllist {
                let s = self.xml_string(">", 0);
                result = self.concat_xml(result, Some(s));
            }
            result = self.parse_xml_element_content(result);
            if self.lookahead() == TokenKind::Eos {
                self.error(ErrorCode::LexicalNoMatchingTag);
                let pos = self.pos();
                return self.error_node(pos, ErrorCode::LexicalNoMatchingTag);
            }
            self.match_token(TokenKind::XmlTagStartEnd); // "</"
            if self.lookahead() == TokenKind::GreaterThan {
                if !is_xmllist {
                    let pos = self.pos();
                    self.ctx_error(pos, ErrorCode::MissingXMLTagName, &[]);
                }
            } else {
                let s = self.xml_string("</", 0);
                result = self.concat_xml(result, Some(s));
                result = self.parse_xml_name(result);
                let s = self.xml_string(">", 0);
                result = self.concat_xml(result, Some(s));
            }
            self.match_token(TokenKind::GreaterThan);
        } else {
            self.match_token(TokenKind::XmlTagEndEnd); // "/>"
            let s = self.xml_string("/>", 0);
            result = self.concat_xml(result, Some(s));
        }
        self.is_xmllist = is_xmllist;
        result
    }

    /// `concatXML(left, right)`: `left + right`, folding string literals:
    /// `"a" + "b"` becomes `"ab"` (at `left`'s position, a one-item list
    /// counting as its item), and `(x + "a") + "b"` becomes `x + "ab"`.
    ///
    /// `right` is `None` only after an error (an attribute without a
    /// value); Java then builds `left + null`, here `left + ErrorNode`.
    // java: Parser.java:1270 concatXML(Node,Node)
    pub fn concat_xml(&mut self, left: NodeId, right: Option<NodeId>) -> NodeId {
        let right = match right {
            Some(r) => r,
            None => {
                // DIVERGENCE: Java's `null` operand (after an error).
                let pos = self.pos();
                self.error_node(pos, ErrorCode::ParserExpectingLeftBraceOrStringLiteral)
            }
        };

        let mut tmp_left = left;
        if let Some(list) = self.ast.try_get::<List>(left)
            && list.items.len() == 1
            && let Some(item) = list.items[0]
        {
            tmp_left = item;
        }

        let right_string = self.ast.try_get::<LiteralString>(right).map(|s| s.value);

        // Concatenate strings.
        if let (Some(l), Some(r)) = (
            self.ast.try_get::<LiteralString>(tmp_left).map(|s| s.value),
            right_string,
        ) {
            let value = self.concat_atoms(l, r);
            let pos = self.node_pos(left);
            return self.nf(|nf| nf.literal_string(value, pos));
        }

        // (x + "y") + "z" becomes x + ("yz").
        if let (Some(&BinaryExpression { op, lhs, rhs, .. }), Some(r)) =
            (self.ast.try_get::<BinaryExpression>(left), right_string)
            && op == TokenKind::Plus
            && let Some(y) = self.ast.try_get::<LiteralString>(rhs).map(|s| s.value)
        {
            let value = self.concat_atoms(y, r);
            let pos = self.node_pos(left);
            return self.nf(|nf| {
                let s = nf.literal_string(value, 0);
                nf.binary_expression(TokenKind::Plus, lhs, s, pos)
            });
        }

        // Couldn't optimize: an ordinary binary expression.
        self.nf(|nf| nf.binary_expression(TokenKind::Plus, left, right, -1))
    }

    /// `a + b` on interned strings (WTF-8, so lone surrogates survive).
    fn concat_atoms(&mut self, a: Atom, b: Atom) -> Atom {
        let mut s = Wtf8Buf::new();
        s.push_wtf8(self.atoms.wtf8(a));
        s.push_wtf8(self.atoms.wtf8(b));
        self.atoms.intern_wtf8(&s)
    }

    /// `XMLName: '{' ExpressionList '}' | name ([.-:] name)*`, appended to
    /// `first`. Names are any identifier or reserved word.
    // java: Parser.java:1314 parseXMLName(Node)
    pub fn parse_xml_name(&mut self, first: NodeId) -> NodeId {
        use TokenKind as T;
        let mut lt = self.lookahead();

        if lt == T::LeftBrace {
            self.shift();
            self.scanner.push_state(); // save the state of the scanner
            let list = self.parse_expression_list(Mode::AllowIn);
            let result = self.concat_xml(first, Some(list));
            self.match_token(T::RightBrace);
            self.scanner.pop_state(); // restore the state of the scanner
            return result;
        }

        // Java's own TODO: XML name recognition is not that of the XML
        // standard (and whitespace is allowed between the parts).
        let mut result = if in_xml_token_set(lt) || lt == T::Colon {
            self.shift();
            let text = self.current_text_or_type_atom(lt);
            let pos = self.pos();
            let s = self.nf(|nf| nf.literal_string(text, pos));
            self.concat_xml(first, Some(s))
        } else {
            self.error_args(
                ParseError::Syntax,
                ErrorCode::ErrorNodeError,
                "invalid xml name",
                "",
            );
            self.skip_error_kind(ParseError::Xml);
            let pos = self.pos();
            self.error_node(pos, ErrorCode::MissingXMLTagName)
        };

        lt = self.lookahead();
        loop {
            let separator = match lt {
                T::Dot => ".",
                T::Minus => "-",
                T::Colon => ":",
                _ => break,
            };

            self.shift();
            lt = self.lookahead();

            if in_xml_token_set(lt) {
                let s = self.xml_string(separator, 0);
                result = self.concat_xml(result, Some(s));
                let text = self.current_text_or_type_atom(lt);
                let pos = self.pos();
                let s = self.nf(|nf| nf.literal_string(text, pos));
                result = self.concat_xml(result, Some(s));
                self.shift();
                lt = self.lookahead();
            } else {
                self.error(ErrorCode::MissingXMLTagName);
                self.skip_error_kind(ParseError::Xml);
                let pos = self.pos();
                result = self.error_node(pos, ErrorCode::MissingXMLTagName);
            }
        }
        result
    }

    /// `XMLAttributes`: ` name=value` until `>`, `/>` or the end.
    // java: Parser.java:1389 parseXMLAttributes(Node)
    pub fn parse_xml_attributes(&mut self, first: NodeId) -> NodeId {
        let mut result = first;
        let mut lt = self.lookahead();
        while !(lt == TokenKind::GreaterThan
            || lt == TokenKind::XmlTagEndEnd
            || lt == TokenKind::Eos)
        {
            let s = self.xml_string(" ", 0);
            result = self.concat_xml(result, Some(s));
            result = self.parse_xml_attribute(result);
            lt = self.lookahead();
        }
        result
    }

    /// `XMLAttribute: XMLName ('=' (string | '{' ExpressionList '}'))?`.
    /// An expression value goes through `[[ToXMLAttrString]]`.
    // java: Parser.java:1403 parseXMLAttribute(Node)
    pub fn parse_xml_attribute(&mut self, first: NodeId) -> NodeId {
        let mut result = self.parse_xml_name(first);

        if self.lookahead() == TokenKind::Assign {
            self.shift();

            let mut value = None;
            let mut single_quote = false;

            if self.lookahead() == TokenKind::StringLiteral {
                self.shift();
                let (text, single) = self.current_string_token();
                let pos = self.pos();
                value = Some(self.nf(|nf| nf.literal_string_quoted(text, pos, single)));
                single_quote = single;
            } else if self.lookahead() == TokenKind::LeftBrace {
                self.shift();
                self.scanner.push_state(); // save the state of the scanner
                let expr = self.parse_expression_list(Mode::AllowIn);
                let name = self.intern("[[ToXMLAttrString]]");
                value = Some(self.nf(|nf| {
                    let args = nf.argument_list(None, Some(expr), -1);
                    nf.invoke(name, Some(args), 0)
                }));
                self.match_token(TokenKind::RightBrace);
                self.scanner.pop_state(); // restore the state of the scanner
            } else {
                self.error(ErrorCode::ParserExpectingLeftBraceOrStringLiteral);
            }

            let s = self.xml_string(if single_quote { "='" } else { "=\"" }, 0);
            result = self.concat_xml(result, Some(s));
            result = self.concat_xml(result, value);
            let s = self.xml_string(if single_quote { "'" } else { "\"" }, 0);
            result = self.concat_xml(result, Some(s));
        }
        result
    }

    /// `XMLElementContent`: markup, text, `{expression}` (through
    /// `[[ToXMLString]]`) and nested elements, up to `</`.
    // java: Parser.java:1446 parseXMLElementContent(Node)
    pub fn parse_xml_element_content(&mut self, first: NodeId) -> NodeId {
        use TokenKind as T;
        let mut result = first;

        self.scanner.push_state();

        self.scanner.state = State::XmlText;
        while !(self.lookahead() == T::XmlTagStartEnd || self.lookahead() == T::Eos) {
            let lt = self.lookahead();

            if lt == T::LeftBrace {
                self.shift();
                self.scanner.push_state(); // save the state of the scanner
                let expr = self.parse_expression_list(Mode::AllowIn);
                let name = self.intern("[[ToXMLString]]");
                let expr = self.nf(|nf| {
                    let args = nf.argument_list(None, Some(expr), -1);
                    nf.invoke(name, Some(args), 0)
                });
                result = self.concat_xml(result, Some(expr));
                self.match_token(T::RightBrace);
                self.scanner.pop_state(); // restore the state of the scanner
            } else if lt == T::LessThan {
                self.scanner.state = State::Start;
                let element = self.parse_xml_element();
                result = self.concat_xml(result, Some(element));
            } else if lt == T::XmlMarkup || lt == T::XmlText {
                let matched = self.match_token(lt);
                let text = self.current_text_or_type_atom(matched);
                let pos = self.pos();
                let s = self.nf(|nf| nf.literal_string(text, pos));
                result = self.concat_xml(result, Some(s));
            } else {
                self.error(ErrorCode::MissingXMLTagName);
                self.skip_error(T::RightBrace);
                self.scanner.pop_state();
                return result;
            }
            self.scanner.state = State::XmlText;
        }
        self.scanner.pop_state();
        result
    }
}
