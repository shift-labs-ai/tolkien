//! A value that stands after its name, and where it ends.
//!
//! A value stands after what names it: `password: hunter2`, `"key":
//! "9f8a"`, `<td>Passport</td><td>X1234567</td>`, `the PIN for this card
//! is 4821`. A lexer finds the names, as tokens of a kind a caller
//! chooses. A [`Named`] walks from a name to where its value starts, over
//! what ties the two: a sign, a quote, a word, markup, a verb a few words
//! on. It knows no word of any language: the words that tie are given to
//! it.
//!
//! Where a value ends is the same question whatever the value is: it
//! runs to the next white space, or to what closes the quote, bracket or
//! tag it stands right after, and the signs that end a sentence are no
//! part of it. A [`Value`] says what differs from one kind of value to
//! another, and [`Value::extent`] cuts one.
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

use std::collections::BTreeSet;

use crate::chars::{is_letter, is_number};
use crate::lexer::{Lexer, Token};
use crate::matcher::Matcher;
use crate::matchers::{ALPHA_NUMERIC_SEQUENCE, LINE_TERMINATION, WHITE_SPACE, WORD};
use crate::pattern::Class;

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
    ///
    /// # Panics
    /// If `start` is not on a character boundary of `text`.
    pub fn extent(
        &self,
        lexer: &Lexer,
        text: &str,
        start: usize,
        opened: bool,
        field: bool,
    ) -> Extent {
        self.extent_over(lexer.tokens_from(text, start), text, start, opened, field)
    }

    /// As [`Value::extent`], reading `tokens`, which are those of `text`
    /// from `start` on.
    fn extent_over<'t>(
        &self,
        tokens: impl Iterator<Item = Token<'t>>,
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
        let mut tokens = tokens.peekable();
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
                let goes_on = |next: &Token<'_>| {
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

/// The tokens of a text, read by their index.
pub(crate) trait Cut {
    fn len(&self) -> usize;
    fn kind(&self, at: usize) -> &'static str;
    fn start(&self, at: usize) -> usize;
    fn end(&self, at: usize) -> usize;
}

impl Cut for [Token<'_>] {
    fn len(&self) -> usize {
        <[Token<'_>]>::len(self)
    }

    fn kind(&self, at: usize) -> &'static str {
        self[at].kind
    }

    fn start(&self, at: usize) -> usize {
        self[at].start
    }

    fn end(&self, at: usize) -> usize {
        self[at].end
    }
}

/// Signs that tie a value to its name.
const TIES: &str = ":=>";
/// The longest value of an attribute of a tag, in UTF-16 code units.
const ATTRIBUTE_REACH: usize = 80;
/// The most attributes of a tag that is passed over. The bound keeps a
/// walk linear: every name inside a tag reads the rest of the tag.
const ATTRIBUTES: usize = 32;
/// A name starts its line when at most this many code units, none of
/// them a letter, stand before it there: a bullet, a number, emphasis.
const LINE_START: usize = 12;

fn char_at(text: &str, at: usize) -> Option<char> {
    text.get(at..)?.chars().next()
}

/// True when `c` is a small letter.
fn is_small(c: char) -> bool {
    is_letter(c) && !is_capital(c) && !c.to_uppercase().eq(std::iter::once(c))
}

/// True when a hyphen and a digit stand at `at`: what ends there is the
/// start of a code.
fn starts_code(text: &str, at: usize) -> bool {
    text[at..].starts_with('-') && char_at(text, at + 1).is_some_and(is_number)
}

/// True when no letter stands between the start of the line and `at`,
/// and at most [`LINE_START`] code units.
fn starts_line(text: &str, at: usize) -> bool {
    let mut units = 0;
    for c in text[..at].chars().rev() {
        if c == '\n' {
            return true;
        }
        units += c.len_utf16();
        if units > LINE_START || is_letter(c) {
            return false;
        }
    }
    true
}

/// Where the name of a tag or of an attribute that starts at `at` ends:
/// `at` where none starts.
fn tag_name_end(text: &str, at: usize) -> usize {
    let in_name = |c: char| matches!(c, '-' | '_' | ':') || is_letter(c) || is_number(c);
    let name = text[at..].find(|c| !in_name(c));
    at + name.unwrap_or(text.len() - at)
}

/// Where the opening tag ends that `at` is inside of, after its name:
/// attributes, each a name, `=` and a value in quotes, and then `>`.
/// `least` is how many attributes there have to be, and [`ATTRIBUTES`]
/// how many there may be.
fn tag_end(text: &str, mut at: usize, least: usize) -> Option<usize> {
    let mut attributes = 0;
    loop {
        if char_at(text, at) == Some('>') {
            return (attributes >= least).then_some(at + 1);
        }
        if attributes == ATTRIBUTES {
            return None;
        }
        if char_at(text, at) != Some(' ') {
            return None;
        }
        at += text[at..].len() - text[at..].trim_start_matches(' ').len();
        let name = tag_name_end(text, at);
        if name == at || char_at(text, name) != Some('=') {
            return None;
        }
        let quote = char_at(text, name + 1).filter(|c| matches!(c, '"' | '\''))?;
        // The quote that closes the value, within reach of its name.
        let mut units = 2;
        let mut closed = None;
        for (offset, c) in text[name + 2..].char_indices() {
            if units > ATTRIBUTE_REACH {
                break;
            }
            if c == quote {
                closed = Some(name + 2 + offset);
                break;
            }
            units += c.len_utf16();
        }
        at = closed? + 1;
        attributes += 1;
    }
}

/// Where the closing tag ends that starts at `at`, `</strong>`.
fn closing_tag_end(text: &str, at: usize) -> Option<usize> {
    if !text[at..].starts_with("</") {
        return None;
    }
    let name = tag_name_end(text, at + 2);
    (name > at + 2 && char_at(text, name) == Some('>')).then_some(name + 1)
}

/// Where the markup ends that stands between a name that ends at `at` and
/// its value. It is the rest of the opening tag the name is in,
/// attributes and all (`<passport type="str">170807895`), or the tag that
/// closes the name's cell and the one that opens the value's
/// (`<th>passport</th><td>170807895`), with white space between the two
/// or not. A name that is the value of an attribute is in its tag as
/// well: `<key name="passport" type="str">170807895`.
fn markup_after(text: &str, at: usize) -> Option<usize> {
    let rest = &text[at..];
    if rest.starts_with(' ') {
        return tag_end(text, at, 1);
    }
    if rest.starts_with("\" ") || rest.starts_with("\">") {
        return tag_end(text, at + 1, 0);
    }
    let closing = closing_tag_end(text, at)?;
    let opening = closing + rest[closing - at..].len()
        - rest[closing - at..]
            .trim_start_matches([' ', '\n', '\t', '\r'])
            .len();
    if char_at(text, opening) != Some('<') {
        return None;
    }
    let opened = tag_name_end(text, opening + 1);
    (opened > opening + 1)
        .then(|| tag_end(text, opened, 0))
        .flatten()
}

/// What a token is to a walk from a name to its value.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Space,
    Break,
    /// A name of the walk's own.
    Name,
    /// A word, and the name of another walk, which is a word to this one.
    Word,
    Other,
}

/// A value that stands after its name: [`Named::values`] finds one after
/// each name it is given.
///
/// The names are tokens of a kind the caller chose, and the caller says
/// which of them are this walk's own: several walks may share a lexer,
/// and the name of one is a word to the others.
///
/// A value is tied to its name by a sign (`:`, `=`, `>`), by a quote or
/// a bracket, by one of the words given as ties (`the password is
/// hunter2`), or by one of the verbs given, a few words on (`the PIN for
/// this card is 4821`). Or it only stands after its name, which says
/// less: [`NamedValue::tied`] tells the two apart. Markup between a name
/// and its value is passed over: the rest of the tag the name is in, and
/// the tags between a cell of a table and the next.
pub struct Named {
    value: Value,
    name: &'static str,
    lead: Option<&'static str>,
    words: Vec<&'static str>,
    ties: BTreeSet<String>,
    verbs: BTreeSet<String>,
    between: usize,
    numbers: BTreeSet<String>,
    pairs: Vec<(String, String)>,
    reach: usize,
    starts: Option<Class>,
    in_prose: bool,
}

/// A value found after a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NamedValue {
    /// The index of the name's token.
    pub name: usize,
    /// Byte offset of the value's first character.
    pub start: usize,
    /// Byte offset just past its last. A value may be empty, and may be
    /// a word: what a value has to be is for the caller to say.
    pub end: usize,
    /// True when a sign, a quote, a word or a verb ties the value to its
    /// name, and false when it only stands after it.
    pub tied: bool,
}

/// Where a walk arrived: the token a value starts at.
struct Reached {
    at: usize,
    tied: bool,
    opened: bool,
    field: bool,
}

impl Named {
    /// A walk from the tokens of the kind `name` to values of the form
    /// `value`, over at most `reach` tokens that are no white space.
    pub fn new(name: &'static str, value: Value, reach: usize) -> Self {
        Self {
            value,
            name,
            lead: None,
            words: vec![WORD],
            ties: BTreeSet::new(),
            verbs: BTreeSet::new(),
            between: 0,
            numbers: BTreeSet::new(),
            pairs: Vec::new(),
            reach,
            starts: None,
            in_prose: false,
        }
    }

    /// The same, with the tokens of the kind `lead` as names too: words
    /// that lead to a value and name nothing, as `your` does.
    pub fn with_leads(mut self, lead: &'static str) -> Self {
        self.lead = Some(lead);
        self
    }

    /// The same, with the tokens of `kinds` as words beside the built-in
    /// `WORD`.
    pub fn with_words(mut self, kinds: impl IntoIterator<Item = &'static str>) -> Self {
        self.words.extend(kinds);
        self
    }

    /// The same, with `words` tying a value to its name, in lower case:
    /// `is`, `of`.
    pub fn tied_by(mut self, words: impl IntoIterator<Item = String>) -> Self {
        self.ties = words.into_iter().collect();
        self
    }

    /// The same, with `verbs` tying a value to a name up to `between`
    /// words back, in lower case: `the PIN for this card is 4821`.
    pub fn tied_by_verbs(
        mut self,
        verbs: impl IntoIterator<Item = String>,
        between: usize,
    ) -> Self {
        self.verbs = verbs.into_iter().collect();
        self.between = between;
        self
    }

    /// The same, with `words` that only say the value is a number as a
    /// part of the name, in lower case: `passport number 123`.
    pub fn with_number_words(mut self, words: impl IntoIterator<Item = String>) -> Self {
        self.numbers = words.into_iter().collect();
        self
    }

    /// The same, passing over the first word of each pair where the
    /// second, which ties, follows it: `such` before `as`.
    pub fn with_pairs(mut self, pairs: impl IntoIterator<Item = (String, String)>) -> Self {
        self.pairs = pairs.into_iter().collect();
        self
    }

    /// The same, for a value that stands one space after its name and
    /// nowhere else, and starts with a character of `class`, after two
    /// signs that open a bracket or emphasis at most. It is asked before
    /// anything else, for names that are common words.
    pub fn starting_with(mut self, class: Class) -> Self {
        self.starts = Some(class);
        self
    }

    /// The same, for names that count only as words of a sentence: with
    /// a space or the start of a line before them, and a small letter in
    /// them.
    pub fn in_prose(mut self) -> Self {
        self.in_prose = true;
        self
    }

    /// The values after the names `own`, which are indexes into `tokens`,
    /// the tokens of `text`, in their order. A name inside the value
    /// before it names nothing.
    ///
    /// # Panics
    /// If `own` holds an index that is no token's, or `tokens` are not
    /// those of `text`.
    pub fn values(&self, text: &str, tokens: &[Token<'_>], own: &[usize]) -> Vec<NamedValue> {
        self.values_of(text, tokens, own)
    }

    /// As [`Named::values`], over tokens kept in any form.
    pub(crate) fn values_of<C: Cut + ?Sized>(
        &self,
        text: &str,
        cut: &C,
        own: &[usize],
    ) -> Vec<NamedValue> {
        let mut found = Vec::new();
        // Where the reading of the value before stopped.
        let mut in_value = 0;
        for &name in own {
            if cut.start(name) < in_value {
                continue;
            }
            let Some(reached) = self.reach(text, cut, own, name) else {
                continue;
            };
            let tokens = (reached.at..cut.len()).map(|at| Token {
                kind: cut.kind(at),
                start: cut.start(at),
                end: cut.end(at),
                text: &text[cut.start(at)..cut.end(at)],
            });
            let start = cut.start(reached.at);
            let extent = self
                .value
                .extent_over(tokens, text, start, reached.opened, reached.field);
            in_value = extent.stop;
            found.push(NamedValue {
                name,
                start: extent.start,
                end: extent.end,
                tied: reached.tied,
            });
        }
        found
    }

    fn role<C: Cut + ?Sized>(&self, cut: &C, own: &[usize], at: usize) -> Role {
        let kind = cut.kind(at);
        if kind == WHITE_SPACE {
            Role::Space
        } else if kind == LINE_TERMINATION {
            Role::Break
        } else if kind == self.name || Some(kind) == self.lead {
            match own.binary_search(&at) {
                Ok(_) => Role::Name,
                Err(_) => Role::Word,
            }
        } else if self.words.contains(&kind) {
            Role::Word
        } else {
            Role::Other
        }
    }

    /// Where the verb stands that ties a value to a name a few words
    /// back: `from` is the first token after the name that is no part of
    /// the tie, and words, with a comma among them, may come before the
    /// verb.
    fn verb_after<C: Cut + ?Sized>(
        &self,
        text: &str,
        cut: &C,
        own: &[usize],
        from: usize,
    ) -> Option<usize> {
        let mut words = 0;
        for at in from..cut.len() {
            let role = self.role(cut, own, at);
            if role == Role::Space {
                continue;
            }
            let piece = &text[cut.start(at)..cut.end(at)];
            if role != Role::Word {
                if piece == "," && words > 0 {
                    continue;
                }
                return None;
            }
            if words > 0 && self.verbs.contains(&piece.to_lowercase()) {
                return Some(at);
            }
            words += 1;
            if words > self.between {
                return None;
            }
        }
        None
    }

    /// The walk from the name at token `name` to where its value starts.
    fn reach<C: Cut + ?Sized>(
        &self,
        text: &str,
        cut: &C,
        own: &[usize],
        name: usize,
    ) -> Option<Reached> {
        let len = cut.len();
        let keeps_marks = self.value.keeps_marks;
        let (name_start, name_end) = (cut.start(name), cut.end(name));
        let piece_at = |at: usize| &text[cut.start(at)..cut.end(at)];
        let role = |at: usize| self.role(cut, own, at);
        let space_at = |at: usize| at < len && role(at) == Role::Space;
        if self.in_prose {
            let outside = before(text, name_start).unwrap_or('\n');
            if !matches!(outside, ' ' | '\n') || !piece_at(name).chars().any(is_small) {
                return None;
            }
        }
        if let Some(starts) = &self.starts {
            if char_at(text, name_end) != Some(' ') {
                return None;
            }
            let after = &text[name_end + 1..];
            let signs = after.chars().take(2).take_while(|&c| "[(*#".contains(c));
            let first = after[signs.count()..].chars().next();
            if !first.is_some_and(|c| starts.contains(c)) {
                return None;
            }
        }
        // A name with a hyphen and a digit right after it is the start of
        // a code, and names nothing: `MRN-482913`.
        if starts_code(text, name_end) {
            return None;
        }
        // The quote right after the name, which closes what the name is in.
        let name_quote = char_at(text, name_end).filter(|&c| QUOTES.contains(c));
        let after_name_quote =
            |start: usize| name_quote.is_some_and(|quote| start == name_end + quote.len_utf8());

        // Markup between a name and its value is passed over, to the `>`
        // that ends it: that sign ties the value.
        let mut at = name + 1;
        let markup = markup_after(text, name_end);
        while markup.is_some_and(|markup| at < len && cut.end(at) < markup) {
            at += 1;
        }
        let mut last = at + self.reach - 1;
        let mut tied = false;
        let mut by_colon = false;
        while at < len && at <= last {
            let here = role(at);
            if here == Role::Space {
                at += 1;
                continue;
            }
            if here == Role::Break {
                break;
            }
            let piece = piece_at(at);
            let start = cut.start(at);
            // A tag that closes what the name is in, and the tag that
            // opens the value's after it, are passed over.
            let closed = closing_tag_end(text, start).filter(|_| piece == "<");
            if let Some(closed) = closed {
                // An element that closes right where it opened has no value.
                if Some(start) == markup {
                    return None;
                }
                let opened = markup_after(text, start);
                let markup_end = opened.unwrap_or(closed);
                let from = at;
                while at < len && cut.end(at) < markup_end {
                    at += 1;
                }
                last += at - from;
                // The `>` of a tag that opens ties, and is read next. That
                // of one that only closes does not, and a number right
                // after it is the next thing in the row.
                if opened.is_some() {
                    continue;
                }
                if !tied && char_at(text, closed).is_some_and(is_number) {
                    return None;
                }
                at += 1;
                continue;
            }
            // What stands right after the tag a name is in is the value,
            // from its first sign on, where a value keeps its marks.
            if keeps_marks
                && piece != "<"
                && before(text, start) == Some('>')
                && (Some(start) == markup || start == name_end + 1)
            {
                tied = true;
                break;
            }
            // A word right before a star is cut as letters and digits.
            let before_star =
                cut.kind(at) == ALPHA_NUMERIC_SEQUENCE && char_at(text, cut.end(at)) == Some('*');
            let word = match here == Role::Word || before_star {
                true => piece.to_lowercase(),
                false => String::new(),
            };
            let mut chars = piece.chars();
            let sign = chars.next().filter(|_| chars.next().is_none());
            let sign_in = |signs: &str| sign.is_some_and(|sign| signs.contains(sign));
            // A sign after a tie and a space, with no space after it, is
            // the first sign of the value: `Password: =d1eFY`.
            let starts_value = tied && role(at - 1) == Role::Space && !space_at(at + 1);
            // A quote there opens a value that keeps its marks.
            if keeps_marks && starts_value && sign_in(QUOTES) {
                at += 1;
                break;
            }
            let pair = self.pairs.iter().find(|(first, _)| *first == word);
            if !word.is_empty() && self.ties.contains(&word) {
                tied = true;
            } else if sign_in(TIES) && starts_value {
                break;
            } else if sign_in(TIES) {
                tied = true;
                by_colon |= piece == ":";
            } else if sign.and_then(closer_of).is_some() {
                // The quote that closes the name ties nothing.
                let closes_name = start == name_end && sign_in(QUOTES);
                tied |= !closes_name && !sign_in("[({");
            } else if piece == "|" || piece == "," {
                // The bar between two cells of a table, and the comma that
                // sets a value off. With no space after it, it is the
                // first sign of a value, or one between the names of a
                // list where it stands right after the name or its quote.
                if !space_at(at + 1) {
                    if piece == "," && (start == name_end || after_name_quote(start)) {
                        return None;
                    }
                    break;
                }
            } else if piece == ")" && after_name_quote(start) {
                // A bracket after the quote that closes the name closes
                // what the name is in: `COUNT('id-card')=3776`.
                return None;
            } else if (piece == "<" && char_at(text, cut.end(at)) == Some('>'))
                || (piece == "!" && char_at(text, cut.end(at)) == Some('='))
            {
                // The first sign of `<>` and of `!=`: the second ties.
            } else if let Some((_, second)) = pair {
                if !(at + 2 < len && piece_at(at + 2).to_lowercase() == *second) {
                    break;
                }
            } else if !word.is_empty() && self.numbers.contains(&word) {
                // The word and the space before it are a part of the name.
                last += 2;
            } else if piece != "*" && piece != "#" {
                break;
            }
            at += 1;
        }
        if !tied {
            if let Some(verb) = self.verb_after(text, cut, own, at) {
                // White space and the stars of emphasis stand between the
                // verb and the value.
                at = verb + 1;
                while at < len && (role(at) == Role::Space || piece_at(at) == "*") {
                    at += 1;
                }
                tied = true;
            }
        }
        if at >= len {
            return None;
        }
        // A second name where the value should start speaks for itself.
        // So does the name of another walk that stands as a word; glued
        // to what follows, that one is the start of a value.
        let own_name = role(at) == Role::Name;
        if (own_name || cut.kind(at) == self.name) && !starts_code(text, cut.end(at)) {
            let next = char_at(text, cut.end(at)).unwrap_or('\n');
            if own_name || " \n\t|".contains(next) || NUMBER_ENDINGS.contains(next) {
                return None;
            }
        }
        // A name in quotes names what is tied to it, not what stands
        // after it.
        if !tied && name_quote.is_some() {
            return None;
        }
        let start = cut.start(at);
        Some(Reached {
            at,
            tied,
            // A quote right after the name closes the name, and opens no
            // value.
            opened: !after_name_quote(start),
            // A value that a colon ties to a name that starts its line.
            field: keeps_marks && by_colon && starts_line(text, name_start),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::{Class, Pattern, Step};
    use crate::trie::Trie;

    /// The values with a digit that a walk finds after the names `id`,
    /// `pin` and `your`, with whether each is tied: `=` before a tied
    /// one, a space before one that only follows. What a value has to be
    /// is a caller's to say, and a walk gives a word or nothing as well.
    fn found(named: &Named, text: &str) -> Vec<String> {
        let names = Pattern::new(
            "NAME",
            [
                Step::words(Trie::from_words_in_common_cases(["id", "pin", "your"])),
                Step::not(Class::letter() | Class::digit()),
            ],
        );
        let lexer = Lexer::with([Box::new(names) as Box<dyn Matcher>]).unwrap();
        let tokens: Vec<_> = lexer.tokens(text).collect();
        let own: Vec<usize> = (0..tokens.len())
            .filter(|&at| tokens[at].kind == "NAME")
            .collect();
        let values = named.values(text, &tokens, &own);
        let shown = |value: &NamedValue| {
            let tie = if value.tied { '=' } else { ' ' };
            format!(
                "{}{tie}{}",
                tokens[value.name].text,
                &text[value.start..value.end]
            )
        };
        let digit = |value: &&NamedValue| text[value.start..value.end].chars().any(is_number);
        values.iter().filter(digit).map(shown).collect()
    }

    fn walk() -> Named {
        let words = |words: &[&str]| {
            words
                .iter()
                .map(|word| word.to_string())
                .collect::<Vec<_>>()
        };
        Named::new("NAME", Value::new().ending_at("<\\?"), 6)
            .tied_by(words(&["is", "of", "as"]))
            .tied_by_verbs(words(&["is", "was"]), 5)
            .with_number_words(words(&["number", "code"]))
            .with_pairs([("such".to_string(), "as".to_string())])
    }

    #[test]
    fn a_value_is_tied_to_its_name_or_only_stands_after_it() {
        let named = walk();
        assert_eq!(found(&named, "PIN: 4821, ok"), ["PIN=4821"]);
        assert_eq!(found(&named, "the PIN is 4821."), ["PIN=4821"]);
        assert_eq!(found(&named, "{\"id\": \"X1 Y2\"}"), ["id=X1 Y2"]);
        assert_eq!(found(&named, "the pin 4821 and"), ["pin 4821"]);
        assert_eq!(found(&named, "a PIN of 405."), ["PIN=405"]);
        assert_eq!(found(&named, "a PIN such as 4821, or"), ["PIN=4821"]);
        assert_eq!(found(&named, "the PIN such 4821"), [] as [&str; 0]);
        assert_eq!(found(&named, "PIN Number**: 660388"), ["PIN=660388"]);
        assert_eq!(found(&named, "| PIN | 4821 |"), ["PIN 4821"]);
        assert_eq!(found(&named, "your PIN, 4821, is"), ["PIN 4821"]);
        // A line break, a far value, and a name that starts a code.
        assert_eq!(found(&named, "PIN:\n4821"), [] as [&str; 0]);
        assert_eq!(
            found(&named, "PIN of the card you got is 4821"),
            [] as [&str; 0]
        );
        assert_eq!(found(&named, "see PIN-4821 now"), [] as [&str; 0]);
    }

    #[test]
    fn a_verb_ties_a_value_to_a_name_a_few_words_back() {
        let named = walk();
        assert_eq!(
            found(&named, "The PIN for this card is 970. To"),
            ["PIN=970"]
        );
        assert_eq!(
            found(&named, "the PIN, which is 4821, is kept"),
            ["PIN=4821"]
        );
        assert_eq!(
            found(&named, "The PIN for this card was **970**"),
            ["PIN=970"]
        );
        // Six words between, and the end of a sentence between: no
        // verb ties, and the word after the name is no value here.
        assert_eq!(
            found(&named, "The PIN for all of these old blue cards is 9700"),
            [] as [&str; 0]
        );
        assert_eq!(
            found(&named, "Keep the PIN safe. It is 9700"),
            [] as [&str; 0]
        );
    }

    #[test]
    fn markup_between_a_name_and_its_value_is_passed_over() {
        let named = walk();
        assert_eq!(found(&named, "<pin type=\"str\">4821</pin>"), ["pin=4821"]);
        assert_eq!(found(&named, "<th>pin</th><td>4821</td>"), ["pin=4821"]);
        assert_eq!(found(&named, "<td>PIN</td>\n  <td>4821</td>"), ["PIN=4821"]);
        assert_eq!(found(&named, "<b>PIN:</b> 4821<br>"), ["PIN=4821"]);
        assert_eq!(
            found(&named, "<key name=\"pin\" type=\"str\">4821</key>"),
            ["pin=4821"]
        );
        // An empty element, a number after a tag that only closes, and
        // text that is no attribute.
        let values = found(&named, "<pin a=\"b\"></pin><x a=\"b\">19870412</x>");
        assert!(
            values.iter().all(|value| !value.contains("1987")),
            "{values:?}"
        );
        assert_eq!(found(&named, "<th>pin</th>4821"), [] as [&str; 0]);
        // A tag of more attributes than a walk passes over.
        let long = format!("<pin{}>4821</pin>", " a=\"b\"".repeat(ATTRIBUTES + 1));
        assert_eq!(found(&named, &long), [] as [&str; 0]);
        let short = format!("<pin{}>4821</pin>", " a=\"b\"".repeat(ATTRIBUTES));
        assert_eq!(found(&named, &short), ["pin=4821"]);
        assert_eq!(found(&named, "<b>pin</b> type 4821x and"), [] as [&str; 0]);
    }

    #[test]
    fn a_name_in_a_list_or_inside_a_value_names_nothing() {
        let named = walk();
        assert_eq!(found(&named, "`pin,id,alt`"), [] as [&str; 0]);
        assert_eq!(found(&named, "COUNT('pin')=3776"), [] as [&str; 0]);
        assert_eq!(found(&named, "\"pin\" LIMIT 18"), [] as [&str; 0]);
        assert_eq!(found(&named, "`pin`<>'4821' and"), ["pin=4821"]);
        // A second name where the value should start speaks for itself,
        // and a name inside a value names nothing.
        assert_eq!(found(&named, "an id, such as pin 4821, to"), ["pin 4821"]);
        assert_eq!(found(&named, "id: \"my pin 77\" and"), ["id=my pin 77"]);
        // Only the names given as its own are a walk's.
        let lexer = Lexer::default();
        let text = "PIN: 4821";
        let tokens: Vec<_> = lexer.tokens(text).collect();
        assert_eq!(named.values(text, &tokens, &[]), []);
    }

    #[test]
    fn a_walk_may_ask_where_its_name_stands_and_what_follows_it() {
        let code = Class::range('A', 'Z') | Class::digit();
        let after_a_space = walk().starting_with(code).in_prose();
        assert_eq!(
            found(&after_a_space, "send your BW5SSXTXKO now"),
            ["your BW5SSXTXKO"]
        );
        assert_eq!(
            found(&after_a_space, "with your [R9M53OIAJ3] and"),
            ["your R9M53OIAJ3"]
        );
        assert_eq!(
            found(&after_a_space, "send your: BW5SSXTXKO"),
            [] as [&str; 0]
        );
        assert_eq!(found(&after_a_space, "send your code"), [] as [&str; 0]);
        // Glued to a quote, or all in capitals, it is no word of a sentence.
        assert_eq!(found(&after_a_space, "\"your X1\""), [] as [&str; 0]);
        assert_eq!(found(&after_a_space, "send YOUR X1234"), [] as [&str; 0]);
        // A value that keeps its marks starts right after its tag, and is
        // a field after a colon where its name starts the line.
        let secret = Named::new("NAME", Value::new().keeping_marks(), 6);
        assert_eq!(found(&secret, "<pin>:Rx9</pin>"), ["pin=:Rx9"]);
        assert_eq!(found(&secret, "- PIN: te(!29;\n"), ["PIN=te(!29;"]);
        assert_eq!(found(&secret, "so the PIN: te(!29;\n"), ["PIN=te(!29"]);
        assert_eq!(found(&secret, "PIN: \"*Kp8\","), ["PIN=*Kp8"]);
        assert_eq!(found(&secret, "PIN: =d1eFY\n"), ["PIN==d1eFY"]);
    }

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
