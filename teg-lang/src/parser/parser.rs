//! Recursive descent parser for TEG-Lang surface syntax.
//!
//! Converts a flat `Vec<Token>` from the lexer into a `SheetDecl` AST.
//! All syntactic structure (cut nesting, region declarations, edge operators)
//! is resolved here. Semantic concerns (tincture inheritance, node deduplication,
//! cross-region reference validation) are handled in the lowerer.

use crate::core::tincture::Tincture;
use crate::parser::ast::{PatternNodeRef, PatternStmt, SheetDecl, SheetMode, Stmt};
use crate::parser::lexer::Token;

#[derive(Debug, Clone)]
pub struct ParseError {
    pub message: String,
    pub token_pos: usize,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "parse error at token {}: {}", self.token_pos, self.message)
    }
}

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    pub fn parse(mut self) -> Result<SheetDecl, ParseError> {
        let decl = self.parse_sheet()?;
        // Expect EOF after the sheet declaration.
        match self.peek() {
            Token::Eof => Ok(decl),
            _ => Err(ParseError {
                message: format!("expected end of input, found {:?}", self.peek()),
                token_pos: self.pos,
            }),
        }
    }

    fn peek(&self) -> &Token {
        self.tokens.get(self.pos).unwrap_or(&Token::Eof)
    }

    fn advance(&mut self) -> Token {
        let tok = self.tokens.get(self.pos).cloned().unwrap_or(Token::Eof);
        if self.pos < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn eat(&mut self, expected: &Token) -> Result<(), ParseError> {
        let tok = self.advance();
        if &tok == expected {
            Ok(())
        } else {
            Err(ParseError {
                message: format!("expected {:?}, found {:?}", expected, tok),
                token_pos: self.pos.saturating_sub(1),
            })
        }
    }

    fn eat_ident(&mut self) -> Result<String, ParseError> {
        match self.advance() {
            Token::Ident(s) => Ok(s),
            other => Err(ParseError {
                message: format!("expected identifier, found {:?}", other),
                token_pos: self.pos.saturating_sub(1),
            }),
        }
    }

    fn eat_tincture(&mut self) -> Result<Tincture, ParseError> {
        let pos = self.pos;
        match self.advance() {
            Token::Argent  => Ok(Tincture::Argent),
            Token::Or      => Ok(Tincture::Or),
            Token::Azure   => Ok(Tincture::Azure),
            Token::Sable   => Ok(Tincture::Sable),
            Token::Gules   => Ok(Tincture::Gules),
            Token::Purpure => Ok(Tincture::Purpure),
            Token::Vert    => Ok(Tincture::Vert),
            Token::Vair    => Ok(Tincture::Vair),
            Token::Ermine  => Ok(Tincture::Ermine),
            Token::Potent  => Ok(Tincture::PotentCounterPotent),
            other => Err(ParseError {
                message: format!("expected tincture keyword, found {:?}", other),
                token_pos: pos,
            }),
        }
    }

    /// Try to consume `: tincture`. Returns `Ok(Some(t))` if present, `Ok(None)` if not.
    fn try_eat_colon_tincture(&mut self) -> Result<Option<Tincture>, ParseError> {
        if self.peek() == &Token::Colon {
            self.advance(); // consume ':'
            let t = self.eat_tincture()?;
            Ok(Some(t))
        } else {
            Ok(None)
        }
    }

    fn parse_sheet(&mut self) -> Result<SheetDecl, ParseError> {
        self.eat(&Token::Sheet)?;
        let mode_pos = self.pos;
        let mode = match self.advance() {
            Token::Assertion => SheetMode::Assertion,
            Token::Question  => SheetMode::Question,
            Token::Command   => SheetMode::Command,
            other => {
                return Err(ParseError {
                    message: format!("expected sheet mode (assertion|question|command), found {:?}", other),
                    token_pos: mode_pos,
                })
            }
        };
        self.eat(&Token::LBrace)?;
        let stmts = self.parse_stmts()?;
        self.eat(&Token::RBrace)?;
        Ok(SheetDecl { mode, stmts })
    }

    fn parse_stmts(&mut self) -> Result<Vec<Stmt>, ParseError> {
        let mut stmts = Vec::new();
        loop {
            match self.peek() {
                Token::RBrace | Token::Eof => break,
                _ => {
                    let stmt = self.parse_stmt()?;
                    stmts.push(stmt);
                }
            }
        }
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, ParseError> {
        match self.peek().clone() {
            Token::VersoCut => {
                self.advance();
                let tincture = self.try_eat_colon_tincture()?;
                self.eat(&Token::LBrace)?;
                let body = self.parse_stmts()?;
                self.eat(&Token::RBrace)?;
                Ok(Stmt::VersoCut { tincture, body })
            }

            Token::RectoCut => {
                self.advance();
                let tincture = self.try_eat_colon_tincture()?;
                self.eat(&Token::LBrace)?;
                let body = self.parse_stmts()?;
                self.eat(&Token::RBrace)?;
                Ok(Stmt::RectoCut { tincture, body })
            }

            Token::Region => {
                self.advance();
                let name = self.eat_ident()?;
                self.eat(&Token::Colon)?;
                let tincture = self.eat_tincture()?;
                self.eat(&Token::LBrace)?;
                let body = self.parse_stmts()?;
                self.eat(&Token::RBrace)?;
                Ok(Stmt::Region { _name: name, tincture, body })
            }

            Token::Macro => {
                self.advance();
                let name = self.eat_ident()?;
                self.eat(&Token::Colon)?;
                let tincture = self.eat_tincture()?;
                self.eat(&Token::LBrace)?;
                // Parse LHS pattern stmts until `=>`
                let lhs = self.parse_pattern_stmts()?;
                self.eat(&Token::FatArrow)?;
                // Parse RHS pattern stmts until `}`
                let rhs = self.parse_pattern_stmts()?;
                self.eat(&Token::RBrace)?;
                Ok(Stmt::MacroDef { name, tincture, lhs, rhs })
            }

            Token::Ident(first) => {
                self.advance();
                match self.peek().clone() {
                    Token::Identity => {
                        self.advance();
                        let tgt = self.eat_ident()?;
                        Ok(Stmt::IdentityEdge { src: first, tgt })
                    }
                    Token::DepArrow => {
                        self.advance();
                        let tgt = self.eat_ident()?;
                        Ok(Stmt::DepEdge { src: first, tgt })
                    }
                    Token::RefArrow => {
                        self.advance();
                        let tgt = self.eat_ident()?;
                        Ok(Stmt::RefEdge { src: first, tgt })
                    }
                    Token::Ident(second) => {
                        self.advance();
                        Ok(Stmt::Apply { pred: first, var: second })
                    }
                    _ => Ok(Stmt::Node { name: first }),
                }
            }

            other => Err(ParseError {
                message: format!("unexpected token {:?}", other),
                token_pos: self.pos,
            }),
        }
    }

    // ── Pattern statement parsing (for macro LHS/RHS) ─────────────────────────

    /// Parse pattern statements until `=>` or `}` is encountered.
    /// Pattern stmts may use `$var` wildcards in addition to plain identifiers.
    fn parse_pattern_stmts(&mut self) -> Result<Vec<PatternStmt>, ParseError> {
        let mut stmts = Vec::new();
        loop {
            match self.peek() {
                Token::RBrace | Token::FatArrow | Token::Eof => break,
                _ => {
                    let stmt = self.parse_pattern_stmt()?;
                    stmts.push(stmt);
                }
            }
        }
        Ok(stmts)
    }

    fn parse_pattern_stmt(&mut self) -> Result<PatternStmt, ParseError> {
        // First token: either an Ident (predicate or literal) or a PatternVar.
        match self.peek().clone() {
            Token::PatternVar(var_name) => {
                self.advance();
                let src_ref = PatternNodeRef::Var(var_name);
                // Check for edge operators after the pattern var.
                match self.peek() {
                    Token::Identity => {
                        self.advance();
                        let tgt_ref = self.eat_pattern_node_ref()?;
                        Ok(PatternStmt::IdentityEdge { src: src_ref, tgt: tgt_ref })
                    }
                    Token::DepArrow => {
                        self.advance();
                        let tgt_ref = self.eat_pattern_node_ref()?;
                        Ok(PatternStmt::DepEdge { src: src_ref, tgt: tgt_ref })
                    }
                    _ => Ok(PatternStmt::Node(src_ref)),
                }
            }

            Token::Ident(name) => {
                self.advance();
                let first_ref = PatternNodeRef::Name(name.clone());
                match self.peek().clone() {
                    Token::Identity => {
                        self.advance();
                        let tgt_ref = self.eat_pattern_node_ref()?;
                        Ok(PatternStmt::IdentityEdge { src: first_ref, tgt: tgt_ref })
                    }
                    Token::DepArrow => {
                        self.advance();
                        let tgt_ref = self.eat_pattern_node_ref()?;
                        Ok(PatternStmt::DepEdge { src: first_ref, tgt: tgt_ref })
                    }
                    Token::PatternVar(var_name) => {
                        // `pred $var` — apply pattern
                        self.advance();
                        Ok(PatternStmt::Apply {
                            pred: name,
                            var: PatternNodeRef::Var(var_name),
                        })
                    }
                    Token::Ident(second) => {
                        // `pred name` — apply with literal arg
                        self.advance();
                        Ok(PatternStmt::Apply {
                            pred: name,
                            var: PatternNodeRef::Name(second),
                        })
                    }
                    _ => Ok(PatternStmt::Node(first_ref)),
                }
            }

            other => Err(ParseError {
                message: format!("expected pattern node (identifier or $var), found {:?}", other),
                token_pos: self.pos,
            }),
        }
    }

    /// Consume a pattern node reference: either `$var` or an identifier.
    fn eat_pattern_node_ref(&mut self) -> Result<PatternNodeRef, ParseError> {
        match self.advance() {
            Token::PatternVar(v) => Ok(PatternNodeRef::Var(v)),
            Token::Ident(s) => Ok(PatternNodeRef::Name(s)),
            other => Err(ParseError {
                message: format!("expected pattern node ref ($var or identifier), found {:?}", other),
                token_pos: self.pos.saturating_sub(1),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::lexer::tokenize;

    fn parse(src: &str) -> Result<SheetDecl, ParseError> {
        let tokens = tokenize(src).expect("lex failed");
        Parser::new(tokens).parse()
    }

    #[test]
    fn parse_empty_assertion_sheet() {
        let decl = parse("sheet assertion { }").unwrap();
        assert_eq!(decl.mode, SheetMode::Assertion);
        assert!(decl.stmts.is_empty());
    }

    #[test]
    fn parse_region_stmt() {
        let decl = parse("sheet assertion { region r : azure { } }").unwrap();
        assert_eq!(decl.stmts.len(), 1);
        assert!(matches!(&decl.stmts[0], Stmt::Region { tincture: Tincture::Azure, .. }));
    }

    #[test]
    fn parse_verso_cut_with_tincture() {
        let decl = parse("sheet assertion { verso_cut : azure { } }").unwrap();
        assert!(matches!(
            &decl.stmts[0],
            Stmt::VersoCut { tincture: Some(Tincture::Azure), .. }
        ));
    }

    #[test]
    fn parse_verso_cut_without_tincture() {
        let decl = parse("sheet assertion { verso_cut { } }").unwrap();
        assert!(matches!(
            &decl.stmts[0],
            Stmt::VersoCut { tincture: None, .. }
        ));
    }

    #[test]
    fn parse_bad_mode_is_error() {
        assert!(parse("sheet declaration { }").is_err());
    }
}
