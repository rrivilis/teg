//! Parser module for TEG-Lang surface syntax.
//!
//! Pipeline: source text → lexer (tokens) → parser (AST) → lowerer (engine).
//!
//! The public entry point is `parse(input)` which runs the full pipeline and
//! returns a `PropagationEngine` ready for the caller to run to fixpoint.

pub mod ast;
pub mod lexer;
pub mod lower;
#[allow(clippy::module_inception)]
pub mod parser;

use crate::dialogue::engine::PropagationEngine;
pub use lexer::LexError;
pub use lower::LowerError;
pub use parser::ParseError;

#[derive(Debug)]
pub enum Error {
    Lex(LexError),
    Parse(ParseError),
    Lower(LowerError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Lex(e)   => write!(f, "lex error: {}", e),
            Error::Parse(e) => write!(f, "parse error: {}", e),
            Error::Lower(e) => write!(f, "lower error: {}", e),
        }
    }
}

/// Parse TEG-Lang source text into a ready PropagationEngine.
///
/// No fixpoint has been run yet — caller decides when to run it.
pub fn parse(input: &str) -> Result<PropagationEngine, Error> {
    let tokens = lexer::tokenize(input).map_err(Error::Lex)?;
    let ast = parser::Parser::new(tokens).parse().map_err(Error::Parse)?;
    lower::lower(ast).map_err(Error::Lower)
}

#[cfg(test)]
mod tests {
    use crate::core::tincture::Tincture;

    #[test]
    fn parse_fig6_possibility() {
        let src = r#"sheet assertion { region r : azure { will_rain } }"#;
        let engine = super::parse(src).unwrap();
        // root has one child region
        assert_eq!(engine.sheet.root.children.len(), 1);
        // child is azure
        assert_eq!(engine.sheet.root.children[0].tincture, Tincture::Azure);
        // child has one node
        assert_eq!(engine.sheet.root.children[0].nodes.len(), 1);
    }

    #[test]
    fn parse_fig2_strict_implication() {
        let src = r#"
            sheet assertion {
                verso_cut : azure {
                    man x
                    falls_in_business x
                    recto_cut {
                        tries x
                    }
                }
            }
        "#;
        let engine = super::parse(src).unwrap();
        let root = &engine.sheet.root;
        assert_eq!(root.children.len(), 1);
        let outer = &root.children[0];
        assert_eq!(outer.tincture, Tincture::Azure);
        assert_eq!(outer.children.len(), 1);
        let inner = &outer.children[0];
        assert_eq!(inner.nodes.len(), 1); // tries (x is shared from outer)
    }

    #[test]
    fn parse_unknown_sheet_mode_is_error() {
        let src = r#"sheet declaration { }"#;
        assert!(super::parse(src).is_err());
    }

    #[test]
    fn parse_missing_brace_is_error() {
        let src = r#"sheet assertion { verso_cut : azure { will_rain "#;
        assert!(super::parse(src).is_err());
    }

    #[test]
    fn parse_variable_deduplication() {
        // 'x' appears in both 'man x' and 'falls_in_business x' — should be one node.
        let src = r#"sheet assertion { man x   falls_in_business x }"#;
        let engine = super::parse(src).unwrap();
        // Root should have 3 nodes: man (pred), x (value), falls_in_business (pred)
        // x is created once and shared
        assert_eq!(engine.sheet.root.nodes.len(), 3);
    }

    #[test]
    fn parse_question_sheet() {
        let src = r#"sheet question { will_rain }"#;
        let engine = super::parse(src).unwrap();
        use crate::core::sheet::SheetMode;
        assert_eq!(engine.sheet.mode, SheetMode::Interrogation);
    }

    #[test]
    fn parse_command_sheet() {
        let src = r#"sheet command { go }"#;
        let engine = super::parse(src).unwrap();
        use crate::core::sheet::SheetMode;
        assert_eq!(engine.sheet.mode, SheetMode::Destination);
    }
}
