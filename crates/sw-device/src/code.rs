//! The one-time code (contract §4) as a person types or pastes it.

/// The code alphabet: 32 symbols, no `I L O U` (contract §4).
pub const CODE_ALPHABET: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeError {
    Length,
    /// A symbol outside the alphabet (`I`, `L`, `O`, `U`, punctuation, …).
    Symbol(char),
}

impl std::fmt::Display for CodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Length => write!(f, "A code has eight letters and digits, like K7QM-2XRA."),
            Self::Symbol(c) => write!(
                f,
                "A code never has {:?} in it (0 is a zero and 1 a one; there is no I, L, O or U).",
                c.to_ascii_uppercase()
            ),
        }
    }
}

/// What a terminal in bracketed-paste mode puts around a paste.
const PASTE_MARKS: [&str; 2] = ["\u{1b}[200~", "\u{1b}[201~"];

/// Accepts what a person types or pastes: any case, with or without dashes and spaces, or inside
/// bracketed-paste marks. Answers the wire form, `XXXX-XXXX`.
pub fn normalize_code(input: &str) -> Result<String, CodeError> {
    let mut text = input.to_owned();
    for mark in PASTE_MARKS {
        text = text.replace(mark, "");
    }
    let mut symbols = String::with_capacity(8);
    for c in text.chars() {
        if c.is_whitespace() || matches!(c, '-' | '\u{2010}'..='\u{2015}') {
            continue;
        }
        let up = c.to_ascii_uppercase();
        if !CODE_ALPHABET.contains(up) {
            return Err(CodeError::Symbol(c));
        }
        symbols.push(up);
    }
    if symbols.len() != 8 {
        return Err(CodeError::Length);
    }
    Ok(format!("{}-{}", &symbols[..4], &symbols[4..]))
}
