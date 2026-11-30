//! The plain way to lex, for comparing the lexer with.
//!
//! The tests and `examples/fuzz.rs` include this file, so that they hold
//! the lexer to the same answer.

use tolkien::{Cursor, Matcher, OTHER};

/// The kind, start and end of every token of `text`, found by asking every
/// matcher at every position, in the order given. A character that no
/// matcher takes is an `OTHER` token.
///
/// This is what a [`tolkien::Lexer`] over the same matchers must give,
/// however it gets there, where none of them gives way to another.
pub fn tokens(matchers: &[Box<dyn Matcher>], text: &str) -> Vec<(&'static str, usize, usize)> {
    let mut tokens = Vec::new();
    let mut pos = 0;
    while let Some(first) = text[pos..].chars().next() {
        // A matcher is asked at its place in the whole text: it may read
        // the character before its token.
        let (kind, len) = matchers
            .iter()
            .filter(|matcher| matcher.can_start(first))
            .find_map(|matcher| {
                let mut cur = Cursor::at(text, pos);
                (matcher.matches(&mut cur) && cur.pos() > pos)
                    .then(|| (matcher.kind(), cur.pos() - pos))
            })
            .unwrap_or((OTHER, first.len_utf8()));
        tokens.push((kind, pos, pos + len));
        pos += len;
    }
    tokens
}
