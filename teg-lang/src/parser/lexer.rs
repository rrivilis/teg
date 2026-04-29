/// Lexer for TEG-Lang surface syntax.
///
/// The concrete syntax is a textual projection of the geometric Phemic sheet.
/// Sheet declarations, region nesting, cuts, and edge operators are all
/// represented here as tokens. The geometry is recovered by the parser.

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    // Sheet keywords
    Sheet,
    Assertion,
    Question,
    Command,
    // Cut keywords
    VersoCut,
    RectoCut,
    // Region keyword
    Region,
    // Macro keyword
    Macro,
    // Tincture keywords (10)
    Argent,
    Or,
    Azure,
    Sable,
    Gules,
    Purpure,
    Vert,
    Vair,
    Ermine,
    Potent,
    // Punctuation
    Colon,
    LBrace,
    RBrace,
    // Fat arrow used as macro LHS/RHS separator
    FatArrow, // =>
    // Edge operators
    Identity, // --
    DepArrow, // ->
    RefArrow, // -ref->
    // Generic identifier (non-keyword)
    Ident(String),
    // Pattern variable: $name — used in macro LHS/RHS to denote wildcards
    PatternVar(String),
    // End of input
    Eof,
}

#[derive(Debug, Clone)]
pub struct LexError {
    pub message: String,
    pub pos: usize,
}

impl std::fmt::Display for LexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "lex error at position {}: {}", self.pos, self.message)
    }
}

pub fn tokenize(input: &str) -> Result<Vec<Token>, LexError> {
    let chars: Vec<char> = input.chars().collect();
    let mut pos = 0;
    let mut tokens = Vec::new();

    while pos < chars.len() {
        // Skip whitespace
        if chars[pos].is_ascii_whitespace() {
            pos += 1;
            continue;
        }

        // Line comment
        if pos + 1 < chars.len() && chars[pos] == '/' && chars[pos + 1] == '/' {
            pos += 2;
            while pos < chars.len() && chars[pos] != '\n' {
                pos += 1;
            }
            continue;
        }

        match chars[pos] {
            '{' => { tokens.push(Token::LBrace); pos += 1; }
            '}' => { tokens.push(Token::RBrace); pos += 1; }
            ':' => { tokens.push(Token::Colon);  pos += 1; }

            // Pattern variable: $identifier
            '$' => {
                pos += 1; // consume '$'
                if pos >= chars.len() || !(chars[pos].is_ascii_alphabetic() || chars[pos] == '_') {
                    return Err(LexError {
                        message: "'$' must be followed by an identifier".to_string(),
                        pos: pos - 1,
                    });
                }
                let start = pos;
                while pos < chars.len()
                    && (chars[pos].is_ascii_alphanumeric() || chars[pos] == '_')
                {
                    pos += 1;
                }
                let name: String = chars[start..pos].iter().collect();
                tokens.push(Token::PatternVar(name));
            }

            // Fat arrow '=>' for macro separator (must come before '=')
            '=' => {
                if pos + 1 < chars.len() && chars[pos + 1] == '>' {
                    tokens.push(Token::FatArrow);
                    pos += 2;
                } else {
                    return Err(LexError {
                        message: "unexpected '=' not followed by '>'".to_string(),
                        pos,
                    });
                }
            }

            '-' => {
                // Check -ref-> first (longest match)
                if pos + 5 < chars.len()
                    && chars[pos+1] == 'r'
                    && chars[pos+2] == 'e'
                    && chars[pos+3] == 'f'
                    && chars[pos+4] == '-'
                    && chars[pos+5] == '>'
                {
                    tokens.push(Token::RefArrow);
                    pos += 6;
                } else if pos + 1 < chars.len() && chars[pos+1] == '>' {
                    tokens.push(Token::DepArrow);
                    pos += 2;
                } else if pos + 1 < chars.len() && chars[pos+1] == '-' {
                    tokens.push(Token::Identity);
                    pos += 2;
                } else {
                    return Err(LexError {
                        message: "unexpected '-' not followed by '>', '-', or 'ref->'".to_string(),
                        pos,
                    });
                }
            }

            c if c.is_ascii_alphabetic() || c == '_' => {
                let start = pos;
                while pos < chars.len()
                    && (chars[pos].is_ascii_alphanumeric() || chars[pos] == '_')
                {
                    pos += 1;
                }
                let word: String = chars[start..pos].iter().collect();
                let tok = keyword_or_ident(word);
                tokens.push(tok);
            }

            other => {
                return Err(LexError {
                    message: format!("unexpected character {:?}", other),
                    pos,
                });
            }
        }
    }

    tokens.push(Token::Eof);
    Ok(tokens)
}

fn keyword_or_ident(s: String) -> Token {
    match s.as_str() {
        "sheet"      => Token::Sheet,
        "assertion"  => Token::Assertion,
        "question"   => Token::Question,
        "command"    => Token::Command,
        "verso_cut"  => Token::VersoCut,
        "recto_cut"  => Token::RectoCut,
        "region"     => Token::Region,
        "macro"      => Token::Macro,
        "argent"     => Token::Argent,
        "or"         => Token::Or,
        "azure"      => Token::Azure,
        "sable"      => Token::Sable,
        "gules"      => Token::Gules,
        "purpure"    => Token::Purpure,
        "vert"       => Token::Vert,
        "vair"       => Token::Vair,
        "ermine"     => Token::Ermine,
        "potent"     => Token::Potent,
        _            => Token::Ident(s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lex_simple_sheet() {
        let tokens = tokenize("sheet assertion { }").unwrap();
        assert_eq!(tokens[0], Token::Sheet);
        assert_eq!(tokens[1], Token::Assertion);
        assert_eq!(tokens[2], Token::LBrace);
        assert_eq!(tokens[3], Token::RBrace);
        assert_eq!(tokens[4], Token::Eof);
    }

    #[test]
    fn lex_ref_arrow() {
        let tokens = tokenize("a -ref-> b").unwrap();
        assert_eq!(tokens[1], Token::RefArrow);
    }

    #[test]
    fn lex_dep_arrow() {
        let tokens = tokenize("a -> b").unwrap();
        assert_eq!(tokens[1], Token::DepArrow);
    }

    #[test]
    fn lex_identity() {
        let tokens = tokenize("a -- b").unwrap();
        assert_eq!(tokens[1], Token::Identity);
    }

    #[test]
    fn lex_line_comment() {
        let tokens = tokenize("// comment\nsheet").unwrap();
        assert_eq!(tokens[0], Token::Sheet);
    }

    #[test]
    fn lex_bad_char_is_error() {
        assert!(tokenize("@").is_err());
    }

    #[test]
    fn lex_lone_dash_is_error() {
        assert!(tokenize("a - b").is_err());
    }
}
