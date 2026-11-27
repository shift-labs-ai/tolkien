//! Numbers as they are written in text.

use super::BASE;
use crate::chars::{
    is_comma, is_connector_punctuation, is_dash_punctuation, is_full_stop, is_letter, is_number,
    is_percent_sign,
};
use crate::cursor::Cursor;
use crate::matcher::Matcher;

/// Kind of [`LikeNumber`] tokens.
pub const LIKE_NUMBER: &str = "LIKE_NUMBER";

/// A number: `2009`, `0.5`, `1,000`, `10_000`, `100%`, `6.0.1`,
/// `543-21-6046`.
///
/// It starts with a number character and is number characters, with one
/// full stop, one connector, one dash or one comma between two of them. A
/// comma joins where it groups: at most three digits stand before it, back
/// to the mark before them, and exactly three after it. So `1,000,000` is
/// one number, and `3853188075594270,588`, `147,83167` and `12,5` are two
/// each with a comma between them: a comma also parts the fields of a
/// list, and what starts after it starts a token. A percent sign right
/// after the number is a part of it.
///
/// A sign before the first number character is a part of the number where
/// it is a sign: `-0.5`, `+15`, `x = -3`, `(+7)`. After a letter or a
/// number character it is not one: in `SSN-144` and `3+4` the dash and the
/// plus are tokens of their own, and `144` and `4` start one. No other
/// mark stands before a number: in `=42` and `>42` the number is
/// `42`. A matcher that looks for an address, a card or a code starts
/// where the number does, and would not if a mark were taken with it. No
/// mark other than the four above joins two numbers: `1|2` and `1=2` are
/// two each.
///
/// Which marks join is counted, not argued. Of 124,390 dashes between two
/// digits in labelled text, 104 are where a labelled value starts: a dash
/// joins the parts of one value, a telephone number or an account. A `>`,
/// an `=` or a `|` before a digit is where a value starts.
pub struct LikeNumber;

/// A sign of a number: plus, minus as a hyphen or as its own character, and
/// plus-minus.
pub(crate) fn is_sign(c: char) -> bool {
    matches!(c, '+' | '-' | '\u{2212}' | '\u{b1}')
}

/// The digits of a group that a comma sets off: at most this many before
/// the comma, and this many after it.
const GROUP: usize = 3;

/// True when the comma at the cursor groups: exactly [`GROUP`] number
/// characters follow it.
fn groups(cur: &Cursor<'_>) -> bool {
    let mut ahead = cur.clone();
    ahead.advance();
    ahead.advance_while(is_number) == GROUP
}

impl Matcher for LikeNumber {
    fn kind(&self) -> &'static str {
        LIKE_NUMBER
    }

    fn overrides(&self) -> &'static [&'static str] {
        BASE
    }

    fn can_start(&self, first: char) -> bool {
        is_number(first) || is_sign(first)
    }

    fn matches(&self, cur: &mut Cursor<'_>) -> bool {
        if cur.peek().is_some_and(is_sign) {
            let joins = cur.before().is_some_and(|c| is_letter(c) || is_number(c));
            if joins {
                return false;
            }
            cur.advance();
        }
        let mut group = cur.advance_while(is_number);
        if group == 0 {
            return false;
        }
        loop {
            let joins =
                |c: char| is_full_stop(c) || is_connector_punctuation(c) || is_dash_punctuation(c);
            let grouped = cur.peek().is_some_and(is_comma) && group <= GROUP && groups(cur);
            if !grouped && !cur.followed_by(joins, is_number) {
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
        for text in ["-", "a", "abc", "~a", "!!", "   ", "", ".5", "%"] {
            assert_eq!(LikeNumber.match_prefix(text), None, "{text:?}");
        }
    }

    #[test]
    fn takes_no_mark_before_a_number_but_a_sign() {
        for text in [
            "=42", ">42", "<3", "~15", "#1", ",5", "--1", "-.5", "-a", "+",
        ] {
            assert_eq!(LikeNumber.match_prefix(text), None, "{text:?}");
        }
        for (text, expected) in [
            ("-15", "-15"),
            ("+15", "+15"),
            ("-0.5", "-0.5"),
            ("\u{2212}3", "\u{2212}3"),
            ("\u{b1}2%", "\u{b1}2%"),
        ] {
            assert_eq!(LikeNumber.match_prefix(text), Some(expected), "{text:?}");
        }
    }

    #[test]
    fn a_sign_after_a_letter_or_a_digit_is_no_sign() {
        let number_at = |text: &'static str, at: usize| {
            let mut cur = Cursor::at(text, at);
            LikeNumber.matches(&mut cur).then(|| cur.since(at))
        };
        assert_eq!(number_at("SSN-144", 3), None);
        assert_eq!(number_at("5%-10%", 2), Some("-10%"));
        assert_eq!(number_at("3+4", 1), None);
        assert_eq!(number_at("x = -3", 4), Some("-3"));
        assert_eq!(number_at("(+7)", 1), Some("+7"));
        assert_eq!(number_at(">-71.106713<", 1), Some("-71.106713"));
        assert_eq!(number_at("1,-2", 2), Some("-2"));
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
            ("1.000.000,000", "1.000.000,000"),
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
            ("543-21-6046", "543-21-6046"),
            ("39-650908-828872-7.", "39-650908-828872-7"),
            ("10-15", "10-15"),
            ("1-", "1"),
            ("1--2", "1"),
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
            ("3+4", "3"),
            ("1|2", "1"),
            ("1=2", "1"),
            ("452649651...6", "452649651"),
            ("1..2", "1"),
            ("3853188075594270,588", "3853188075594270"),
            ("4306,104.89.19.167", "4306"),
            ("756.5237.3748,24", "756.5237.3748"),
            ("200000,00", "200000"),
            ("12,5", "12"),
            ("1.000.000,00", "1.000.000"),
            ("147,83167", "147"),
            ("37,33:46", "37"),
            ("105,3c:91", "105"),
            ("1,000,00", "1,000"),
            ("1,0000", "1"),
        ] {
            assert_eq!(LikeNumber.match_prefix(text), Some(expected), "{text:?}");
        }
    }
}
