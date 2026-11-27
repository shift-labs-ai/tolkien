//! Numbers as they are written in text.

use super::BASE;
use crate::chars::{is_comma, is_connector_punctuation, is_full_stop, is_number, is_percent_sign};
use crate::cursor::Cursor;
use crate::matcher::Matcher;

/// Kind of [`LikeNumber`] tokens.
pub const LIKE_NUMBER: &str = "LIKE_NUMBER";

/// A number: `2009`, `0.5`, `1,000`, `10_000`, `100%`, `6.0.1`.
///
/// It starts with a number character and is number characters, with one
/// full stop, one connector or one comma between two of them. A comma
/// joins where it groups or sets off a fraction: the digits before it,
/// back to the mark before them, are at most three. So `1,000,000` and
/// `12,5` are one number each, and `3853188075594270,588` is two with a
/// comma between them. A percent sign right after the number is a part of
/// it.
///
/// No mark stands before the first number character. In `=42`, `>42` and
/// `-42` the number is `42`, and the mark is a token of its own: a matcher
/// that looks for an address, a card or a code starts where the number
/// does, and would not if the mark were taken with it. No mark other than
/// those three joins: `10-15`, `3+4` and `1|2` are two numbers each.
pub struct LikeNumber;

/// The most digits a group has before a comma that groups or sets off a
/// fraction.
const MAX_GROUP: usize = 3;

impl Matcher for LikeNumber {
    fn kind(&self) -> &'static str {
        LIKE_NUMBER
    }

    fn overrides(&self) -> &'static [&'static str] {
        BASE
    }

    fn can_start(&self, first: char) -> bool {
        is_number(first)
    }

    fn matches(&self, cur: &mut Cursor<'_>) -> bool {
        let mut group = cur.advance_while(is_number);
        if group == 0 {
            return false;
        }
        loop {
            let joins = |c: char| {
                is_full_stop(c)
                    || is_connector_punctuation(c)
                    || (is_comma(c) && group <= MAX_GROUP)
            };
            if !cur.followed_by(joins, is_number) {
                break;
            }
            cur.advance();
            group = cur.advance_while(is_number);
        }
        cur.advance_if(is_percent_sign);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_text_without_a_number() {
        for text in ["-", "a", "abc", "-a", "~a", "!!", "   ", "", ".5", "%"] {
            assert_eq!(LikeNumber.match_prefix(text), None, "{text:?}");
        }
    }

    #[test]
    fn takes_no_mark_before_a_number() {
        for text in [
            "-15", "+15", "=42", ">42", "<3", "~15", "#1", ",5", "--1", "-.5",
        ] {
            assert_eq!(LikeNumber.match_prefix(text), None, "{text:?}");
        }
    }

    #[test]
    fn matches_numbers() {
        for (text, expected) in [
            ("6.0.1", "6.0.1"),
            ("1", "1"),
            ("100", "100"),
            ("10_000", "10_000"),
            ("10_000_0", "10_000_0"),
            ("1,000", "1,000"),
            ("1,000,000", "1,000,000"),
            ("1.000.000,00", "1.000.000,00"),
            ("12,5", "12,5"),
            ("10.5", "10.5"),
            ("0.1%", "0.1%"),
            ("0.1 ", "0.1"),
            ("100%", "100%"),
            ("100% ", "100%"),
            ("100%.", "100%"),
            ("100%,", "100%"),
            ("1,000 ", "1,000"),
            ("1,000!!", "1,000"),
            ("1.", "1"),
            ("1.-", "1"),
            ("100%,!", "100%"),
            ("215.114.180.213. As", "215.114.180.213"),
            ("18+", "18"),
            ("½ cup", "½"),
            ("٣٥ ", "٣٥"),
        ] {
            assert_eq!(LikeNumber.match_prefix(text), Some(expected), "{text:?}");
        }
    }

    #[test]
    fn ends_at_a_mark_that_joins_no_number() {
        for (text, expected) in [
            ("5%-10%", "5%"),
            ("10-15", "10"),
            ("3+4", "3"),
            ("1|2", "1"),
            ("1=2", "1"),
            ("452649651...6", "452649651"),
            ("1..2", "1"),
            ("3853188075594270,588", "3853188075594270"),
            ("4306,104.89.19.167", "4306"),
            ("756.5237.3748,24", "756.5237.3748"),
            ("200000,00", "200000"),
        ] {
            assert_eq!(LikeNumber.match_prefix(text), Some(expected), "{text:?}");
        }
    }
}
