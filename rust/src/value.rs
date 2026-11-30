//! The extent of a value in a text.
//!
//! A value stands after what names it: `password: hunter2`, `"key":
//! "9f8a"`, `<td>X1234567</td>`. Where it starts is for a caller to say.
//! Where it ends is the same question whatever the value is: it runs to
//! the next white space, or to what closes the quote, bracket or tag it
//! stands right after, and the signs that end a sentence are no part of
//! it. A [`Value`] says what differs from one kind of value to another,
//! and [`Value::extent`] cuts one.
//!
//! The text is read as the tokens of a [`Lexer`], from the start of the
//! value on: a closing quote inside a word (`don't`) closes nothing, and a
//! token is never cut in two.
//!
//! ```
//! use tolkien::value::Value;
//! use tolkien::Lexer;
//!
//! let lexer = Lexer::default();
//! let text = r#"{"password": "p@ss W0rd;", "id": 7}"#;
//! let extent = Value::new().extent(&lexer, text, 14, true, false);
//! assert_eq!(&text[extent.start..extent.end], "p@ss W0rd;");
//! ```

use crate::chars::{is_letter, is_number};
use crate::lexer::Lexer;
use crate::matcher::Matcher;
use crate::matchers::{LINE_TERMINATION, WHITE_SPACE};

/// What opens a value, and what closes it then.
const CLOSERS: [(char, char); 10] = [
    ('"', '"'),
    ('\'', '\''),
    ('`', '`'),
    ('“', '”'),
    ('‘', '’'),
    ('«', '»'),
    ('[', ']'),
    ('(', ')'),
    ('{', '}'),
    ('>', '<'),
];
/// The quotes that close a value, spaces and all.
const QUOTES: &str = "\"'`”’»";
/// Signs that end a sentence or a bracket, and seldom a value.
const ENDINGS: &str = ".,;)";
/// Signs that stand after a number and are no part of it.
const NUMBER_ENDINGS: &str = ".,;):\"'’”";
/// Signs that open a quote, a bracket or emphasis, and may be the first
/// sign of a value that keeps its marks.
const OPENERS: &str = "[('\"`*#";
/// The longest value in quotes that is taken whole, in UTF-16 code units.
const IN_QUOTES: usize = 63;
/// A key of letters and digits longer than this, in UTF-16 code units,
/// does not end with a quote: the quote closes what the key stands in.
const KEY: usize = 16;

fn closer_of(opener: char) -> Option<char> {
    CLOSERS
        .iter()
        .find(|&&(open, _)| open == opener)
        .map(|&(_, close)| close)
}

/// The character that ends at byte offset `at` of `text`.
fn before(text: &str, at: usize) -> Option<char> {
    text[..at].chars().next_back()
}

/// True when `c` is a capital letter.
fn is_capital(c: char) -> bool {
    is_letter(c) && !c.to_lowercase().eq(std::iter::once(c))
}

/// True when `closer` stands in `rest` after its first character, within
/// [`IN_QUOTES`] code units and on the same line.
fn closes_near(rest: &str, closer: char) -> bool {
    let mut units = 0;
    for c in rest.chars() {
        if c == '\n' || units > IN_QUOTES {
            return false;
        }
        if units > 0 && c == closer {
            return true;
        }
        units += c.len_utf16();
    }
    false
}

/// True when a `<br>` of markup starts `text`, however it is closed.
fn line_break_tag(text: &str) -> bool {
    ["<br>", "<br/>", "<br />"].iter().any(|form| {
        let start = text.as_bytes().get(..form.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(form.as_bytes()))
    })
}

/// True when only spaces stand between the start of `rest` and the end of
/// its line.
fn ends_line(rest: &str) -> bool {
    matches!(
        rest.trim_start_matches(' ').chars().next(),
        None | Some('\n' | '\r')
    )
}

/// What differs from one kind of value to another in where it ends.
#[derive(Default)]
pub struct Value {
    ends: String,
    spaced: bool,
    second_part: Option<Box<dyn Matcher>>,
    keeps_marks: bool,
}

/// Where a value is in a text, in byte offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extent {
    /// Where the value starts: the place asked about, one sign before it
    /// where that sign opens the value and nothing closes it, or one
    /// after it where a `#` stands there before a number.
    pub start: usize,
    /// Just past the value.
    pub end: usize,
    /// Where the reading stopped: the start of the token that ended the
    /// value, or the end of the text. What starts before it is inside
    /// the value.
    pub stop: usize,
}

impl Value {
    /// A value that runs to white space or to what closes it, without the
    /// signs after it that end a sentence or a number.
    pub fn new() -> Self {
        Self::default()
    }

    /// The same, ending before a token that is one of the signs of
    /// `signs`: a `<` or a `?` is no part of a number.
    pub fn ending_at(mut self, signs: &str) -> Self {
        self.ends = signs.to_string();
        self
    }

    /// The same, going on over one space between two digits: `123 45 6789`.
    pub fn spaced(mut self) -> Self {
        self.spaced = true;
        self
    }

    /// The same, going on over one space after a capital or a digit where
    /// the token after the space is the whole of what `part` matches: the
    /// `AB` of `1012 AB`.
    pub fn with_second_part(mut self, part: Box<dyn Matcher>) -> Self {
        self.second_part = Some(part);
        self
    }

    /// The same, for a value that may be made of any signs, as a password
    /// is: a sign that opens and is not closed is its first, and where it
    /// fills a field it keeps the signs at its end.
    pub fn keeping_marks(mut self) -> Self {
        self.keeps_marks = true;
        self
    }

    fn is_second_part(&self, piece: &str) -> bool {
        let part = self.second_part.as_ref();
        part.is_some_and(|part| part.match_prefix(piece) == Some(piece))
    }

    /// The extent of the value that starts at byte offset `start` of
    /// `text`, which is where a token of `lexer` starts.
    ///
    /// `opened` says that the character before `start` may open the
    /// value: a quote, a bracket, the `>` of a tag. It is false where
    /// that character closes what named the value. `field` says that the
    /// value is the whole of a field: where it also ends its line, a
    /// value that keeps its marks keeps those at its end.
    pub fn extent(
        &self,
        lexer: &Lexer,
        text: &str,
        start: usize,
        opened: bool,
        field: bool,
    ) -> Extent {
        let opener = before(text, start);
        let closer = opener.filter(|_| opened).and_then(closer_of);
        let quoted = closer
            .filter(|&closer| QUOTES.contains(closer))
            .is_some_and(|closer| closes_near(&text[start..], closer));
        let next_at = |at: usize| text[at..].chars().next();
        let mut end = start;
        let mut tokens = lexer.tokens_from(text, start).peekable();
        let stop = loop {
            let Some(token) = tokens.next() else {
                break text.len();
            };
            if token.kind == LINE_TERMINATION {
                break token.start;
            }
            if token.kind == WHITE_SPACE {
                if quoted {
                    end = token.end;
                    continue;
                }
                let last = before(text, end);
                let single = token.text == " " && end > start;
                let digits_go_on = self.spaced
                    && last.is_some_and(is_number)
                    && next_at(token.end).is_some_and(is_number);
                let goes_on = |next: &crate::Token<'_>| {
                    digits_go_on
                        || (last.is_some_and(|c| is_number(c) || is_capital(c))
                            && self.is_second_part(next.text))
                };
                if single && tokens.peek().is_some_and(goes_on) {
                    continue;
                }
                break token.start;
            }
            // A closing tag and an escaped line break are no part of any value.
            let next = next_at(token.end);
            if (token.text == "<" && next == Some('/')) || (token.text == "\\" && next == Some('n'))
            {
                break token.start;
            }
            // The content of an element ends at a tag, and a `<` that
            // opens none is the value's.
            let no_tag = self.keeps_marks && closer == Some('<') && !next.is_some_and(is_letter);
            let closes = closer.is_some_and(|closer| token.text.chars().eq([closer]));
            if closes && before(text, end) != Some('\\') && !no_tag {
                break token.start;
            }
            if token.text == "<" && line_break_tag(&text[token.start..]) {
                break token.start;
            }
            if self.ends.contains(token.text) {
                break token.start;
            }
            end = token.end;
        };
        let mut start = start;
        if closer.is_some() && next_at(end) == closer {
            return Extent { start, end, stop };
        }
        // A curly bracket that nothing closes is the first sign of the
        // value, and for a value that keeps its marks so is any sign that
        // opens and is not closed.
        if let Some(opener) = opener {
            let closed_by = closer_of(opener).unwrap_or(opener);
            let unclosed = opener == '{'
                || (self.keeps_marks
                    && OPENERS.contains(opener)
                    && before(text, start - opener.len_utf8()) == Some(' ')
                    && before(text, end) != Some(closed_by));
            if unclosed {
                start -= opener.len_utf8();
            }
        }
        let back = |end: &mut usize, wanted: &dyn Fn(char) -> bool| {
            while *end > start {
                match before(text, *end).filter(|&c| wanted(c)) {
                    Some(c) => *end -= c.len_utf8(),
                    None => break,
                }
            }
        };
        // A field that ends its line ends no sentence: its last sign is
        // its own. A bracket that closes is not, and a star is unless
        // stars open the value or two close it.
        let whole = self.keeps_marks && field && ends_line(&text[end..]);
        let emphasised = before(text, start) == Some('*') || text[..end].ends_with("**");
        if whole {
            back(&mut end, &|c| c == ')');
        } else {
            back(&mut end, &|c| ENDINGS.contains(c));
        }
        if !whole || emphasised {
            back(&mut end, &|c| c == '*');
        }
        if self.keeps_marks {
            // A quote after a key of letters and digits closes what the
            // key stands in. A password made of signs may end with one.
            let key = text[start..end].strip_suffix(['"', '\'']);
            let long = text[start..end].encode_utf16().count() > KEY;
            if long && key.is_some_and(|key| key.chars().all(|c| is_letter(c) || is_number(c))) {
                end -= 1;
            }
        } else {
            // A possessive, the signs after a number and a `#` before it
            // are no part of a number.
            if text[..end].ends_with("'s") {
                end = (end - 2).max(start);
            }
            back(&mut end, &|c| NUMBER_ENDINGS.contains(c));
            if text[start..].starts_with('#') {
                start += 1;
                end = end.max(start);
            }
        }
        Extent { start, end, stop }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::{Class, Pattern, Step};

    /// The value that starts at the first `^` of `marked`, which is taken
    /// out of the text, and where the reading stopped.
    fn cut(value: &Value, marked: &str, opened: bool, field: bool) -> (String, String) {
        let start = marked.find('^').expect("a mark");
        let text = marked.replacen('^', "", 1);
        let extent = value.extent(&Lexer::default(), &text, start, opened, field);
        (
            text[extent.start..extent.end].to_string(),
            text[extent.stop..].to_string(),
        )
    }

    fn value_of(value: &Value, marked: &str) -> String {
        cut(value, marked, true, false).0
    }

    #[test]
    fn a_value_runs_to_white_space_without_the_signs_that_end_a_sentence() {
        let plain = Value::new();
        assert_eq!(value_of(&plain, "is ^X1234567. Then"), "X1234567");
        assert_eq!(value_of(&plain, "is ^X1234567"), "X1234567");
        assert_eq!(value_of(&plain, "is ^79-424145-27.** x"), "79-424145-27");
        assert_eq!(value_of(&plain, "ID ^A8177484's access"), "A8177484");
        assert_eq!(value_of(&plain, "Card ^X22875724:\n"), "X22875724");
        assert_eq!(value_of(&plain, "Account ^#21355871 in"), "21355871");
        assert_eq!(value_of(&plain, "is ^X1\nY2"), "X1");
        assert_eq!(cut(&plain, "is ^X1, Y2", true, false).1, " Y2");
        assert_eq!(cut(&plain, "is ^X1", true, false).1, "");
    }

    #[test]
    fn a_value_runs_to_what_closes_the_quote_bracket_or_tag_it_stands_after() {
        let plain = Value::new();
        assert_eq!(
            value_of(&plain, "\"^MARGA 658073 9 352\", x"),
            "MARGA 658073 9 352"
        );
        assert_eq!(value_of(&plain, "(^X1234567) expired"), "X1234567");
        assert_eq!(value_of(&plain, "<td>^X1234567</td>"), "X1234567");
        assert_eq!(value_of(&plain, "'^don't stop' x"), "don't stop");
        // A quote that is not closed on the line, or not near, closes nothing.
        assert_eq!(
            value_of(&plain, "\"^X1234567 and more\nnext \"line"),
            "X1234567"
        );
        let far = format!("\"^X1 {}\"", "a".repeat(70));
        assert_eq!(value_of(&plain, &far), "X1");
        // The quote before the value closes what named it.
        assert_eq!(
            cut(&plain, "`key`^phoh'ghai x", false, false).0,
            "phoh'ghai"
        );
        // An escaped quote closes nothing, and a curly bracket that
        // nothing closes is the first sign of the value.
        assert_eq!(value_of(&plain, r#""^6K{Ab\"y", "id""#), r#"6K{Ab\"y"#);
        assert_eq!(value_of(&plain, ": {^0w7/U\n"), "{0w7/U");
        assert_eq!(value_of(&plain, ": {^hunter2!}"), "hunter2!");
    }

    #[test]
    fn a_value_ends_at_its_own_signs_and_goes_on_over_a_space_where_it_may() {
        let number = Value::new().ending_at("<\\?");
        assert_eq!(value_of(&number, "is ^X1234567<br>"), "X1234567");
        assert_eq!(value_of(&number, "is ^X1234567?"), "X1234567");
        assert_eq!(value_of(&number, "is ^078 05 1120 on"), "078");
        assert_eq!(
            value_of(&Value::new().spaced(), "is ^078 05 1120 on"),
            "078 05 1120"
        );
        let capitals = Pattern::new("PART", [Step::exactly(2, Class::range('A', 'Z'))]);
        let coded = Value::new().with_second_part(Box::new(capitals));
        assert_eq!(value_of(&coded, "is ^1012 AB Amsterdam"), "1012 AB");
        assert_eq!(value_of(&coded, "is ^1012 ab"), "1012");
        assert_eq!(value_of(&coded, "is ^abc, AB"), "abc");
    }

    #[test]
    fn a_value_that_keeps_its_marks_keeps_them_where_it_fills_a_field() {
        let secret = Value::new().keeping_marks();
        let field = |marked: &str| cut(&secret, marked, true, true).0;
        assert_eq!(field("- Password: ^teyWyS(!29;\n\n3."), "teyWyS(!29;");
        assert_eq!(field("Password: ^Y+4v.  \nName"), "Y+4v.");
        assert_eq!(field("- Password: ^N2^1s4)\n"), "N2^1s4");
        assert_eq!(field("Wachtwoord: **^Kd82!x**\n2."), "Kd82!x");
        assert_eq!(field("the password is ^River@2025. Then"), "River@2025");
        assert_eq!(value_of(&secret, "is ^River@2025.\n"), "River@2025");
        // A sign that opens and is not closed is its first sign.
        assert_eq!(value_of(&secret, ": [^7~Rdr97'Ss\n"), "[7~Rdr97'Ss");
        assert_eq!(value_of(&secret, ": [^x9-Kq2.]"), "x9-Kq2.");
        assert_eq!(value_of(&secret, "password *^Hunter2!x* is"), "Hunter2!x");
        // The content of an element, a line break of markup, and a quote
        // after a long key.
        assert_eq!(value_of(&secret, "<p>^g3\\5<&cCDFZ</p>"), "g3\\5<&cCDFZ");
        assert_eq!(value_of(&secret, ": ^/KqW3!n\"(<br>\n"), "/KqW3!n\"(");
        assert_eq!(
            value_of(&secret, "Bearer ^Qb7mPn2kRtVyWzXs8lLjHfGd0xUe\"\n}"),
            "Qb7mPn2kRtVyWzXs8lLjHfGd0xUe"
        );
        assert_eq!(value_of(&secret, ": ^%FVT,NQxK7Z\"\n"), "%FVT,NQxK7Z\"");
    }
}
