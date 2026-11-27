//! Identifiers and codes: letters mixed with digits.

use super::BASE;
use crate::chars::{is, is_letter, is_letter_or_digit};
use crate::cursor::Cursor;
use crate::matcher::Matcher;
use crate::unicode_tables as tables;

/// Kind of [`AlphaNumericSequence`] tokens.
pub const ALPHA_NUMERIC_SEQUENCE: &str = "ALPHA_NUMERIC_SEQUENCE";

/// A run of letters, digits and underscores that starts with a letter or a
/// digit and holds at least one letter: `armV7`, `some_word`, `123word`.
///
/// Unlike a [`Word`](super::Word), the run simply ends at the first character
/// that does not belong to it. An underscore at its end is kept, because
/// identifiers and passwords end with one. A dash does not join: `B-52`,
/// `SSN-144` and `26629-4996-based` are a run, a dash and what follows it,
/// so that what follows starts a token of its own. Only a word joins over a
/// dash, between letters.
pub struct AlphaNumericSequence;

impl Matcher for AlphaNumericSequence {
    fn kind(&self) -> &'static str {
        ALPHA_NUMERIC_SEQUENCE
    }

    fn overrides(&self) -> &'static [&'static str] {
        BASE
    }

    fn can_start(&self, first: char) -> bool {
        is_letter_or_digit(first)
    }

    fn matches(&self, cur: &mut Cursor<'_>) -> bool {
        if !cur.peek().is_some_and(is_letter_or_digit) {
            return false;
        }
        const JOINED: u32 = tables::DECIMAL_DIGIT | tables::UNDERSCORE;
        let (letters, _) = cur.advance_while2(is_letter, |c| is(c, JOINED));
        letters > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_runs_with_a_letter() {
        let m = AlphaNumericSequence;
        assert_eq!(m.match_prefix("armV7"), Some("armV7"));
        assert_eq!(m.match_prefix("word123 next"), Some("word123"));
        assert_eq!(m.match_prefix("123word"), Some("123word"));
        assert_eq!(m.match_prefix("some_word."), Some("some_word"));
        assert_eq!(m.match_prefix("B-52)"), Some("B"));
        assert_eq!(m.match_prefix("SSN-144"), Some("SSN"));
        assert_eq!(m.match_prefix("hello)"), Some("hello"));
        assert_eq!(m.match_prefix("v2.0"), Some("v2"));
        assert_eq!(m.match_prefix("armV7- next"), Some("armV7"));
        assert_eq!(m.match_prefix("some_word__)"), Some("some_word__"));
        assert_eq!(m.match_prefix("a_-"), Some("a_"));
        assert_eq!(m.match_prefix("26629a-4996"), Some("26629a"));
    }

    #[test]
    fn needs_a_letter_and_starts_with_a_letter_or_a_digit() {
        let m = AlphaNumericSequence;
        for text in ["123", "10_000", "1-2", "-", "_", "-a", "_a", " a", "", "!a"] {
            assert_eq!(m.match_prefix(text), None, "{text:?}");
        }
    }
}
