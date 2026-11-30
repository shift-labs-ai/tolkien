//! The plain way to lex, for comparing the lexer with.
//!
//! The tests and `examples/fuzz.rs` include this file, so that they hold
//! the lexer to the same answer.

use tolkien::{Cursor, Matcher, OTHER};

/// The end of the token `matcher` finds at byte offset `pos` of `text`,
/// asked at its place in the whole text: it may read the character before
/// its token.
fn end(matcher: &dyn Matcher, text: &str, pos: usize) -> Option<usize> {
    let mut cur = Cursor::at(text, pos);
    (matcher.matches(&mut cur) && cur.pos() > pos).then(|| cur.pos())
}

/// The end of the token that matcher `index` finds at `pos` and keeps: it
/// gives way where a matcher of a kind it yields to keeps a token that
/// starts inside its own, at `pos` or where a token starts when the
/// matchers after this one cut the text from there, each taking what it
/// matches.
fn kept(matchers: &[Box<dyn Matcher>], index: usize, text: &str, pos: usize) -> Option<usize> {
    let matcher = matchers[index].as_ref();
    let first = text[pos..].chars().next()?;
    if !matcher.can_start(first) {
        return None;
    }
    let end_of_token = end(matcher, text, pos)?;
    let mut at = pos;
    while at < end_of_token {
        let first = text[at..].chars().next().expect("inside a token");
        let gives_way = (0..matchers.len()).any(|other| {
            matcher.yields().contains(&matchers[other].kind())
                && kept(matchers, other, text, at).is_some()
        });
        if gives_way {
            return None;
        }
        at = matchers[index + 1..]
            .iter()
            .filter(|later| later.can_start(first))
            .find_map(|later| end(later.as_ref(), text, at))
            .unwrap_or(at + first.len_utf8());
    }
    Some(end_of_token)
}

/// The kind, start and end of every token of `text`, found by asking every
/// matcher at every position, in the order given, and letting each give
/// way to the kinds it yields to. A character that no matcher takes is an
/// `OTHER` token.
///
/// This is what a [`tolkien::Lexer`] over the same matchers must give,
/// however it gets there.
pub fn tokens(matchers: &[Box<dyn Matcher>], text: &str) -> Vec<(&'static str, usize, usize)> {
    let mut tokens = Vec::new();
    let mut pos = 0;
    while let Some(first) = text[pos..].chars().next() {
        let (kind, end) = (0..matchers.len())
            .find_map(|index| {
                kept(matchers, index, text, pos).map(|end| (matchers[index].kind(), end))
            })
            .unwrap_or((OTHER, pos + first.len_utf8()));
        tokens.push((kind, pos, end));
        pos = end;
    }
    tokens
}
