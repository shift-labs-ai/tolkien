//! More matchers, to add to the built-in ones.
//!
//! The built-in matchers are what any text holds: words, numbers, dates.
//! The catalog holds what some texts hold and some users look for: network
//! addresses, identifiers, secrets, payment details, personal numbers and
//! the smaller forms of written text. None is in [`Lexer::default`]: each
//! costs a little wherever it can start, and each claims text the built-in
//! matchers would cut differently.
//!
//! ```
//! use tolkien::{catalog, Lexer};
//!
//! let lexer = Lexer::with(catalog::all()).unwrap();
//! let found: Vec<_> = lexer
//!     .tokens("Ping 192.168.1.20 (1d:d8:97:09:54:39) at +1 (555) 010-9999")
//!     .filter(|token| catalog::entries().iter().any(|entry| entry.kind == token.kind))
//!     .map(|token| (token.kind, token.text))
//!     .collect();
//! assert_eq!(
//!     found,
//!     [
//!         ("IPV4", "192.168.1.20"),
//!         ("MAC_ADDRESS", "1d:d8:97:09:54:39"),
//!         ("PHONE_NUMBER", "+1 (555) 010-9999"),
//!     ]
//! );
//! ```
//!
//! Take all of them with [`all`], a [`Group`] with [`group`], or one by
//! its kind with [`named`]. They are given in an order that matters: where
//! two could take the same text, the more specific stands first.
//!
//! A matcher here checks shape, as the built-in ones do. Some check
//! their digits as well: [`CARD_NUMBER`], [`IBAN`], [`ISIN`] and the
//! national numbers of a person, such as [`PL_PESEL`]. Each entry says
//! in its source what it checks and what it leaves.

use crate::chars::is_letter_or_digit;
use crate::matchers::{rest_of_address, MONTH_NAMES};
use crate::pattern::{Class, Pattern, Step};
use crate::{Cursor, Matcher, Trie};

/// What the matchers of the catalog are grouped by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// Addresses of machines and of things on a network.
    Network,
    /// Keys, tokens and other credentials.
    Secrets,
    /// Payment and account details.
    Finance,
    /// Numbers that identify a person or a device.
    Personal,
    /// Identifiers and numbers of technical text.
    Technical,
    /// The smaller forms of written text.
    Text,
}

impl Group {
    /// Every group.
    pub const ALL: [Group; 6] = [
        Group::Network,
        Group::Secrets,
        Group::Finance,
        Group::Personal,
        Group::Technical,
        Group::Text,
    ];

    /// The name of the group in lower case, as bindings and files give it.
    pub fn name(self) -> &'static str {
        match self {
            Group::Network => "network",
            Group::Secrets => "secrets",
            Group::Finance => "finance",
            Group::Personal => "personal",
            Group::Technical => "technical",
            Group::Text => "text",
        }
    }
}

/// A matcher of the catalog, and what it is known to do.
pub struct Entry {
    /// The kind of its tokens.
    pub kind: &'static str,
    /// The group it belongs to.
    pub group: Group,
    /// What it matches, in a line.
    pub summary: &'static str,
    /// Where its form is taken from, and where it departs from that.
    pub source: &'static str,
    /// Texts, and the token each starts with.
    pub matches: &'static [(&'static str, &'static str)],
    /// Texts that start with no token of this kind.
    pub rejects: &'static [&'static str],
    build: fn() -> Box<dyn Matcher>,
}

impl Entry {
    /// The matcher.
    pub fn matcher(&self) -> Box<dyn Matcher> {
        (self.build)()
    }
}

/// Every matcher of the catalog, in the order they are to be tried.
pub fn all() -> Vec<Box<dyn Matcher>> {
    entries().iter().map(Entry::matcher).collect()
}

/// The matchers of `group`, in the order they are to be tried.
pub fn group(group: Group) -> Vec<Box<dyn Matcher>> {
    let of_group = entries().iter().filter(|entry| entry.group == group);
    of_group.map(Entry::matcher).collect()
}

/// The matcher whose tokens are of the kind `kind`.
pub fn named(kind: &str) -> Option<Box<dyn Matcher>> {
    let entry = entries().iter().find(|entry| entry.kind == kind);
    entry.map(Entry::matcher)
}

// ── Classes and steps the matchers share ─────────────────────────────

fn digit() -> Class {
    Class::range('0', '9')
}

fn upper() -> Class {
    Class::range('A', 'Z')
}

fn lower() -> Class {
    Class::range('a', 'z')
}

fn hex() -> Class {
    digit() | Class::range('a', 'f') | Class::range('A', 'F')
}

/// ASCII letters and digits.
fn alnum() -> Class {
    upper() | lower() | digit()
}

/// Letters and digits of any script: what a token must not run into.
fn letter_or_digit() -> Class {
    Class::letter() | Class::digit()
}

/// The token is not the start of something longer.
fn end() -> Step {
    Step::not(letter_or_digit())
}

/// As [`end`], for tokens that an underscore or a dash goes on with.
fn end_of_identifier() -> Step {
    Step::not(letter_or_digit() | Class::chars("_-"))
}

fn text(text: &str) -> Step {
    Step::text(text)
}

fn words(words: &[&str]) -> Step {
    Step::words(Trie::from_words(words))
}

fn pattern<const N: usize>(kind: &'static str, steps: [Step; N]) -> Box<dyn Matcher> {
    Box::new(Pattern::new(kind, steps))
}

/// What is written as an IBAN, as tokens of the kind `kind`: two capital
/// letters, two digits, and 11 to 30 capital letters and digits, together
/// or in groups of up to four.
fn iban_form(kind: &'static str) -> Pattern {
    let body = || upper() | digit();
    Pattern::new(
        kind,
        [
            Step::exactly(2, upper()),
            Step::exactly(2, digit()),
            Step::either([
                vec![Step::between(11, 30, body())],
                vec![Step::repeat(8, [text(" "), Step::between(1, 4, body())])],
            ]),
            end(),
        ],
    )
    .with_count(body(), 15, 34)
}

/// The digits a check reads `text` as: a digit as itself and a capital
/// letter as the two digits of a number from 10 to 35. Spaces between
/// groups are passed over.
fn check_digits(text: &str) -> impl Iterator<Item = u32> + '_ {
    text.chars()
        .filter_map(|c| c.to_digit(36))
        .flat_map(|value| {
            (value >= 10)
                .then_some(value / 10)
                .into_iter()
                .chain([value % 10])
        })
}

/// True when the check digits of an IBAN are right: with its first four
/// characters moved to the end, the number leaves 1 when divided by 97.
fn iban_check(text: &str) -> bool {
    let moved = text.char_indices().filter(|(_, c)| *c != ' ').nth(4);
    let Some((at, _)) = moved else {
        return false;
    };
    let digits = check_digits(&text[at..]).chain(check_digits(&text[..at]));
    digits.fold(0, |left, digit| (left * 10 + digit) % 97) == 1
}

/// True when the last of `digits` is the check digit of Luhn's formula
/// over those before it: every second digit from the last but one is
/// doubled, and the digits of it all add up to a multiple of ten.
fn luhn(digits: impl DoubleEndedIterator<Item = u32>) -> bool {
    let doubled = |digit: u32| if digit > 4 { digit * 2 - 9 } else { digit * 2 };
    let sum: u32 = digits
        .rev()
        .enumerate()
        .map(|(place, digit)| {
            if place % 2 == 1 {
                doubled(digit)
            } else {
                digit
            }
        })
        .sum();
    sum.is_multiple_of(10)
}

/// True when the last digit of an ISIN is the check digit of Luhn's
/// formula over the digits before it, each letter read as two digits.
fn isin_check(text: &str) -> bool {
    luhn(check_digits(text).collect::<Vec<_>>().into_iter())
}

/// A dash, or none: what usage puts between the parts of a number.
fn dash() -> Step {
    Step::optional([text("-")])
}

/// Exactly `count` ASCII digits.
fn digits(count: usize) -> Step {
    Step::exactly(count, digit())
}

/// The number does not go on after a full stop or a dash with a digit:
/// it is no part of a longer one written in groups.
fn alone() -> Step {
    Step::not_before([Step::one(Class::chars(".-")), Step::one(digit())])
}

/// A pattern of the kind `kind` whose token has to pass `check`.
fn checked<const N: usize>(
    kind: &'static str,
    steps: [Step; N],
    check: fn(&str) -> bool,
) -> Box<dyn Matcher> {
    Box::new(Pattern::new(kind, steps).with_check(check))
}

/// The ASCII digits of `text`, each as its value.
fn digits_of(text: &str) -> Vec<u32> {
    let digits = text.bytes().filter(u8::is_ascii_digit);
    digits.map(|byte| u32::from(byte - b'0')).collect()
}

/// The digits, each times its weight, summed.
fn weighted(digits: &[u32], weights: &[u32]) -> u32 {
    digits
        .iter()
        .zip(weights)
        .map(|(digit, weight)| digit * weight)
        .sum()
}

/// The number `digits` stand for.
fn number(digits: &[u32]) -> u64 {
    digits
        .iter()
        .fold(0, |number, &digit| number * 10 + u64::from(digit))
}

/// The number the two digits from `at` on stand for.
fn two_at(digits: &[u32], at: usize) -> u32 {
    digits[at] * 10 + digits[at + 1]
}

/// True when `month` has a day `day`. 29 February is one in any year: a
/// number has two digits of its year, or none.
fn is_day(day: u32, month: u32) -> bool {
    const DAYS: [u32; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    (1..=12).contains(&month) && (1..=DAYS[month as usize - 1]).contains(&day)
}

/// The check letters of a Spanish DNI, by the number modulo 23.
const DNI_LETTERS: &str = "TRWAGMYFPDXBNJZSQVHLCKE";

/// True when the last character of `text` is the check letter of the
/// number `number`.
fn dni_letter(text: &str, number: u64) -> bool {
    text.bytes().last() == Some(DNI_LETTERS.as_bytes()[(number % 23) as usize])
}

/// The check of a Spanish DNI: its letter is that of its eight digits.
fn es_dni_check(text: &str) -> bool {
    dni_letter(text, number(&digits_of(text)))
}

/// The check of a Spanish NIE: its last letter is that of its digits
/// after a 0, 1 or 2 for its first letter, `X`, `Y` or `Z`.
fn es_nie_check(text: &str) -> bool {
    let first = match text.as_bytes()[0] {
        b'X' => 0,
        b'Y' => 1,
        _ => 2,
    };
    dni_letter(text, first * 10_000_000 + number(&digits_of(text)))
}

/// The letters of the months in an Italian tax code, January first.
const CF_MONTHS: &str = "ABCDEHLMPRST";

/// The check of an Italian tax code: its day is one of its month, and
/// its last letter is the sum of the others modulo 26, a character at an
/// odd place counted by `ODD` and one at an even place by its own value.
fn it_cf_check(text: &str) -> bool {
    const ODD: [u32; 26] = [
        1, 0, 5, 7, 9, 13, 15, 17, 19, 21, 2, 4, 18, 20, 11, 3, 6, 8, 12, 14, 16, 10, 22, 25, 24,
        23,
    ];
    // A digit, or the letter that stands for it where two persons would
    // share a code.
    let digit = |byte: u8| match byte {
        b'0'..=b'9' => u32::from(byte - b'0'),
        _ => "LMNPQRSTUV"
            .bytes()
            .position(|letter| letter == byte)
            .unwrap_or(0) as u32,
    };
    let value = |byte: u8| match byte {
        b'0'..=b'9' => u32::from(byte - b'0'),
        _ => u32::from(byte - b'A'),
    };
    let bytes = text.as_bytes();
    let month = CF_MONTHS
        .bytes()
        .position(|letter| letter == bytes[8])
        .map_or(0, |at| at as u32 + 1);
    let day = (digit(bytes[9]) * 10 + digit(bytes[10])) % 40;
    let sum: u32 = bytes[..15]
        .iter()
        .enumerate()
        .map(|(at, &byte)| {
            if at % 2 == 0 {
                ODD[value(byte) as usize]
            } else {
                value(byte)
            }
        })
        .sum();
    is_day(day, month) && u32::from(bytes[15] - b'A') == sum % 26
}

/// The check characters of a Finnish identity code, by the number modulo 31.
const HETU_CHECKS: &str = "0123456789ABCDEFHJKLMNPRSTUVWXY";

/// The check of a Finnish identity code: its date is one, its
/// individual number is from 002 to 899, and its last character is that
/// of the nine digits before it, the century sign left out.
fn fi_hetu_check(text: &str) -> bool {
    let date = digits_of(&text[..6]);
    let individual = number(&digits_of(&text[7..10]));
    let check = (number(&date) * 1000 + individual) % 31;
    is_day(two_at(&date, 0), two_at(&date, 2))
        && (2..=899).contains(&individual)
        && text.as_bytes()[10] == HETU_CHECKS.as_bytes()[check as usize]
}

/// The check of a Swedish personal identity number: its date is one,
/// and the last of its ten digits is the check digit of Luhn's formula.
fn se_check(text: &str) -> bool {
    let digits = digits_of(text);
    let digits = &digits[digits.len() - 10..];
    // 60 is added to the day of a coordination number.
    let day = two_at(digits, 4);
    is_day(if day > 60 { day - 60 } else { day }, two_at(digits, 2)) && luhn(digits.iter().copied())
}

/// The check of a Danish CPR number: its first six digits are a date.
fn dk_check(text: &str) -> bool {
    let digits = digits_of(text);
    is_day(two_at(&digits, 0), two_at(&digits, 2))
}

/// The check of a Czech birth number: its date is one, and its tenth
/// digit is its first nine modulo 11, 0 for 10. One of nine digits is of
/// before 1954: its year is not from 54 to 79.
fn cz_check(text: &str) -> bool {
    let digits = digits_of(text);
    let checked = match digits.get(9) {
        Some(&last) => u64::from(last) == number(&digits[..9]) % 11 % 10,
        None => !(54..80).contains(&two_at(&digits, 0)),
    };
    is_day(two_at(&digits, 4), two_at(&digits, 2) % 50 % 20) && checked
}

/// The check of a Russian SNILS: its last two digits are the sum of the
/// nine before them, each times its place from the right, modulo 101,
/// and 00 for 100.
fn ru_snils_check(text: &str) -> bool {
    let digits = digits_of(text);
    weighted(&digits[..9], &[9, 8, 7, 6, 5, 4, 3, 2, 1]) % 101 % 100 == two_at(&digits, 9)
}

/// The check of a United States ITIN: its fourth and fifth digits are
/// in the ranges the Internal Revenue Service issues.
fn us_itin_check(text: &str) -> bool {
    matches!(two_at(&digits_of(text), 3), 50..=65 | 70..=88 | 90..=92 | 94..=99)
}

/// The check of a Romanian CNP: its date is one, and its last digit is
/// the weighted sum of the twelve before it modulo 11, 1 for 10.
fn ro_cnp_check(text: &str) -> bool {
    let digits = digits_of(text);
    let check = weighted(&digits[..12], &[2, 7, 9, 1, 4, 6, 3, 5, 8, 2, 7, 9]) % 11;
    is_day(two_at(&digits, 5), two_at(&digits, 3))
        && digits[12] == if check == 10 { 1 } else { check }
}

/// The check of a Russian INN of a person: each of its last two digits
/// is the weighted sum of those before it modulo 11 and then 10.
fn ru_inn_check(text: &str) -> bool {
    let digits = digits_of(text);
    weighted(&digits[..10], &[7, 2, 4, 10, 3, 5, 9, 4, 6, 8]) % 11 % 10 == digits[10]
        && weighted(&digits[..11], &[3, 7, 2, 4, 10, 3, 5, 9, 4, 6, 8]) % 11 % 10 == digits[11]
}

/// The check of a Norwegian birth number: its date is one, its
/// individual number is one its year has, and each of its last two
/// digits is 11 less the weighted sum of those before it modulo 11.
fn no_check(text: &str) -> bool {
    let digits = digits_of(text);
    // 40 is added to the day of a D-number and to the month of an H-number.
    let less_40 = |number: u32| if number > 40 { number - 40 } else { number };
    let check =
        |count: usize, weights: &[u32]| (11 - weighted(&digits[..count], weights) % 11) % 11;
    // The individual number says the century, and is one its year has:
    // 000 to 499 for 1900 to 1999, 500 to 749 for 1854 to 1899, 500 to
    // 999 for 2000 to 2039, and 900 to 999 for 1940 to 1999 as well.
    let (year, individual) = (two_at(&digits, 4), digits[6] * 100 + two_at(&digits, 7));
    let issued =
        individual < 500 || year < 40 || (individual < 750 && year >= 54) || individual >= 900;
    is_day(less_40(two_at(&digits, 0)), less_40(two_at(&digits, 2)))
        && issued
        && check(9, &[3, 7, 6, 1, 8, 9, 4, 5, 2]) == digits[9]
        && check(10, &[5, 4, 3, 2, 7, 6, 5, 4, 3, 2]) == digits[10]
}

/// The check of a Polish PESEL: its date is one, with the century in
/// the month, and its last digit is 10 less the weighted sum of the ten
/// before it modulo 10.
fn pl_pesel_check(text: &str) -> bool {
    let digits = digits_of(text);
    let check = (10 - weighted(&digits[..10], &[1, 3, 7, 9, 1, 3, 7, 9, 1, 3]) % 10) % 10;
    is_day(two_at(&digits, 4), two_at(&digits, 2) % 20) && check == digits[10]
}

/// The check of a Greek AMKA: its first six digits are a date, and its
/// last is the check digit of Luhn's formula.
fn gr_amka_check(text: &str) -> bool {
    let digits = digits_of(text);
    is_day(two_at(&digits, 0), two_at(&digits, 2)) && luhn(digits.iter().copied())
}

/// The check of a Brazilian CPF: it is not all zeros, and each of its
/// last two digits is 11 less a weighted sum of those before it modulo
/// 11, 0 for 10.
fn br_cpf_check(text: &str) -> bool {
    let digits = digits_of(text);
    let first = (11 - weighted(&digits[..9], &[10, 9, 8, 7, 6, 5, 4, 3, 2]) % 11) % 11 % 10;
    let sum = weighted(&digits[..9], &[11, 10, 9, 8, 7, 6, 5, 4, 3]) + 2 * first;
    digits.iter().any(|&digit| digit != 0)
        && first == digits[9]
        && (11 - sum % 11) % 11 % 10 == digits[10]
}

/// The check of a Turkish identification number: its tenth digit is 10
/// less the sum of its first nine, every other one times three, modulo
/// 10, and its eleventh the sum of that digit and the nine modulo 10.
fn tr_kimlik_check(text: &str) -> bool {
    let digits = digits_of(text);
    let first = (10 - weighted(&digits[..9], &[3, 1, 3, 1, 3, 1, 3, 1, 3]) % 10) % 10;
    let second = (first + digits[..9].iter().sum::<u32>()) % 10;
    first == digits[9] && second == digits[10]
}

/// The check of a German tax identification number: one digit stands
/// twice or three times among the first ten, and the eleventh is the
/// check digit of ISO 7064, MOD 11,10.
fn de_steuer_id_check(text: &str) -> bool {
    let digits = digits_of(text);
    let mut times = [0; 10];
    for &digit in &digits[..10] {
        times[digit as usize] += 1;
    }
    let mut repeated = times.iter().filter(|&&count| count > 1);
    let once = matches!(repeated.next(), Some(2 | 3)) && repeated.next().is_none();
    let check = digits.iter().fold(5, |check, digit| {
        ((if check == 0 { 10 } else { check }) * 2 % 11 + digit) % 10
    });
    once && check == 1
}

/// The check of a Hungarian tax number of a person: its tenth digit is
/// the sum of the nine before it, each times its place, modulo 11.
fn hu_check(text: &str) -> bool {
    let digits = digits_of(text);
    weighted(&digits[..9], &[1, 2, 3, 4, 5, 6, 7, 8, 9]) % 11 == digits[9]
}

/// The check of a Ukrainian taxpayer number: its tenth digit is the
/// weighted sum of the nine before it modulo 11 and then 10.
fn ua_check(text: &str) -> bool {
    let digits = digits_of(text);
    // The first weight is -1: the sum is taken with the first digit off.
    let sum = weighted(&digits[1..9], &[5, 7, 9, 4, 6, 10, 5, 7]) as i32 - digits[0] as i32;
    sum.rem_euclid(11) % 10 == digits[9] as i32
}

/// The check of an NHS number: its ten digits, times 10 down to 1,
/// add up to a number that eleven divides.
fn gb_nhs_check(text: &str) -> bool {
    weighted(&digits_of(text), &[10, 9, 8, 7, 6, 5, 4, 3, 2, 1]).is_multiple_of(11)
}

/// The check of a Dutch BSN, the elfproef: it is not all zeros, and its
/// ninth digit is the sum of the eight before it, times 9 down to 2,
/// modulo 11.
fn nl_bsn_check(text: &str) -> bool {
    let digits = digits_of(text);
    let sum = weighted(&digits[..8], &[9, 8, 7, 6, 5, 4, 3, 2]);
    digits.iter().any(|&digit| digit != 0) && sum % 11 == digits[8]
}

/// The check of a Portuguese NIF: its ninth digit is 11 less the sum of
/// the eight before it, times 9 down to 2, modulo 11, 0 for 10.
fn pt_nif_check(text: &str) -> bool {
    let digits = digits_of(text);
    (11 - weighted(&digits[..8], &[9, 8, 7, 6, 5, 4, 3, 2]) % 11) % 11 % 10 == digits[8]
}

/// The check of an Israeli identity number: it is not all zeros, and
/// its last digit is the check digit of Luhn's formula.
fn il_id_check(text: &str) -> bool {
    let digits = digits_of(text);
    digits.iter().any(|&digit| digit != 0) && luhn(digits.iter().copied())
}

/// The check of a Greek AFM: it is not all zeros, and its ninth digit
/// is the sum of the eight before it, each times a power of two from
/// 256 down to 2, modulo 11 and then 10.
fn gr_afm_check(text: &str) -> bool {
    let digits = digits_of(text);
    let sum = digits[..8].iter().fold(0, |sum, digit| sum * 2 + digit);
    digits.iter().any(|&digit| digit != 0) && sum * 2 % 11 % 10 == digits[8]
}

/// Four numbers from 0 to 255 joined by full stops.
fn ipv4_parts() -> [Step; 7] {
    let part = || Step::number(3, 255);
    [
        part(),
        text("."),
        part(),
        text("."),
        part(),
        text("."),
        part(),
    ]
}

/// A number of degrees up to `most`, with a full stop and at least
/// `fraction` digits after it, and a minus sign before it or not.
fn degrees(most: u64, fraction: usize) -> [Step; 4] {
    [
        Step::optional([text("-")]),
        Step::number(3, most),
        text("."),
        Step::between(fraction, 8, digit()),
    ]
}

/// A number as it is written before a unit: digits, with full stops and
/// commas between them.
fn amount() -> [Step; 2] {
    [
        Step::run(digit()),
        Step::repeat(3, [Step::one(Class::chars(".,")), Step::run(digit())]),
    ]
}

// ── Matchers written by hand ─────────────────────────────────────────

/// An IPv6 address: eight groups of one to four hex digits joined by
/// colons, or fewer with one `::` standing for the groups left out. The
/// last two groups may be written as an IPv4 address: `::ffff:192.0.2.1`.
struct Ipv6 {
    /// The four numbers of an IPv4 address: [`ipv4_parts`].
    ipv4: Pattern,
}

impl Ipv6 {
    fn new() -> Self {
        Self {
            ipv4: Pattern::new(IPV6, ipv4_parts()),
        }
    }

    /// Moves past an IPv4 address, if one stands at the cursor.
    fn ipv4(&self, cur: &mut Cursor<'_>) -> bool {
        let mut ahead = cur.clone();
        let found = self.ipv4.matches(&mut ahead);
        if found {
            cur.set_pos(ahead.pos());
        }
        found
    }
}

impl Matcher for Ipv6 {
    fn kind(&self) -> &'static str {
        IPV6
    }

    fn can_start(&self, first: char) -> bool {
        first.is_ascii_hexdigit() || first == ':'
    }

    fn matches(&self, cur: &mut Cursor<'_>) -> bool {
        let mut shortened = cur.advance_str("::");
        let mut groups = 0;
        while groups < 8 {
            // An IPv4 address is the last two groups.
            if groups <= 6 && self.ipv4(cur) {
                groups += 2;
                break;
            }
            let digits = cur.advance_while(|c| c.is_ascii_hexdigit());
            if digits == 0 {
                break;
            }
            if digits > 4 {
                return false;
            }
            groups += 1;
            if !shortened && cur.advance_str("::") {
                shortened = true;
            } else if !(cur.followed_by(|c| c == ':', |c| c.is_ascii_hexdigit())
                && cur.advance().is_some())
            {
                break;
            }
        }
        let whole = if shortened {
            (1..=7).contains(&groups)
        } else {
            groups == 8
        };
        whole
            && !cur
                .peek()
                .is_some_and(|c| is_letter_or_digit(c) || c == ':')
            && !cur.followed_by(|c| c == '.', |c| c.is_ascii_digit())
    }
}

/// A telephone number, in one of three forms, with 7 to 15 digits, and
/// 9 at the least in the third.
///
/// International, after a `+`: `+1 (555) 010-9999`, `+44 20 7946 0958`.
/// With an area code in brackets: `(541) 893-1940`. Or digits alone in
/// groups joined by single dashes or full stops, where a leading zero or
/// two such marks set it apart from a number, and a group of four digits
/// or more from an IP address: `03.3122.2995`, `555-010-9999`. After a
/// leading zero a space joins groups too.
struct PhoneNumber;

impl PhoneNumber {
    /// Digits in groups: after the first, each follows one to `most` of
    /// the marks `joins` accepts. Returns how many digits were read, in how
    /// many groups, and how many the longest group has.
    fn groups(
        cur: &mut Cursor<'_>,
        joins: impl Fn(char) -> bool,
        most: usize,
    ) -> (usize, usize, usize) {
        let mut digits = cur.advance_while(|c| c.is_ascii_digit());
        let mut groups = usize::from(digits > 0);
        let mut longest = digits;
        // A number has few groups: the bound keeps a column of numbers
        // from being read whole at each of them.
        while groups < 7 {
            let mut ahead = cur.clone();
            let mut marks = 0;
            while marks < most && ahead.advance_if(&joins) {
                marks += 1;
            }
            let more = ahead.advance_while(|c| c.is_ascii_digit());
            if (marks == 0 && groups > 0) || more == 0 {
                break;
            }
            cur.set_pos(ahead.pos());
            digits += more;
            groups += 1;
            longest = longest.max(more);
        }
        (digits, groups, longest)
    }
}

impl Matcher for PhoneNumber {
    fn kind(&self) -> &'static str {
        PHONE_NUMBER
    }

    fn can_start(&self, first: char) -> bool {
        first.is_ascii_digit() || first == '+' || first == '('
    }

    fn matches(&self, cur: &mut Cursor<'_>) -> bool {
        let mark = |c: char| matches!(c, ' ' | '-' | '.');
        let digits = if cur.advance_if(|c| c == '+') {
            let (digits, _, _) = Self::groups(cur, |c| mark(c) || matches!(c, '(' | ')'), 2);
            (7..=15).contains(&digits).then_some(digits)
        } else if cur.advance_if(|c| c == '(') {
            let area = cur.advance_while(|c| c.is_ascii_digit());
            if !(2..=5).contains(&area) || !cur.advance_if(|c| c == ')') {
                return false;
            }
            let (rest, _, _) = Self::groups(cur, mark, 1);
            (7..=15).contains(&(area + rest)).then_some(area + rest)
        } else {
            let trunk = cur.peek() == Some('0');
            let start = cur.pos();
            let (digits, groups, longest) =
                Self::groups(cur, |c| matches!(c, '-' | '.') || (trunk && c == ' '), 1);
            let marks = cur.since(start).matches(['-', '.']).count();
            let set_apart = groups >= 2 && longest >= 4 && (trunk || marks >= 2);
            ((9..=15).contains(&digits) && set_apart).then_some(digits)
        };
        // Not the start of a longer run, of a time or of a date: a colon
        // or a slash alone ends a number as a full stop does.
        let whole = digits.is_some()
            && !cur.peek().is_some_and(is_letter_or_digit)
            && !cur.followed_by(
                |c| matches!(c, '-' | '.' | ':' | '/'),
                |c| c.is_ascii_digit(),
            );
        if whole {
            Self::extension(cur);
        }
        whole
    }
}

impl PhoneNumber {
    /// The words before the digits of an extension, each with the space
    /// that comes before it.
    const EXTENSIONS: [&'static str; 5] = [" x", " ext ", " ext. ", " extension ", ", extension "];

    /// Moves over the extension of a number that ends at the cursor: one
    /// of [`Self::EXTENSIONS`] and two to five digits that nothing goes
    /// on with. Stays where no extension stands.
    fn extension(cur: &mut Cursor<'_>) {
        let mut ahead = cur.clone();
        if !Self::EXTENSIONS.iter().any(|word| ahead.advance_str(word)) {
            return;
        }
        let digits = ahead.advance_while(|c| c.is_ascii_digit());
        if (2..=5).contains(&digits) && !ahead.peek().is_some_and(is_letter_or_digit) {
            cur.set_pos(ahead.pos());
        }
    }
}

/// A payment card number: 12 to 19 digits that a card network issues,
/// together or in groups joined by single spaces or dashes. The first
/// group has four digits or more; with 12 or more it is the whole number,
/// and what follows a space is something else, as the code of the card
/// is: `6011000990139424 870`.
struct CardNumber {
    kind: &'static str,
    /// True when the last digit has to be the check digit of Luhn's
    /// formula.
    checked: bool,
}

impl CardNumber {
    /// True when `digits` start as the numbers of a card network do and
    /// are as many as that network issues.
    fn issued(digits: &[u8]) -> bool {
        let prefix = |count: usize| {
            digits[..count]
                .iter()
                .fold(0u32, |sum, digit| sum * 10 + u32::from(digit - b'0'))
        };
        let (two, three, four) = (prefix(2), prefix(3), prefix(4));
        let length = digits.len();
        // Visa.
        if digits[0] == b'4' {
            return matches!(length, 13 | 16 | 19);
        }
        // Mastercard.
        if (51..=55).contains(&two) || (2221..=2720).contains(&four) {
            return length == 16;
        }
        // American Express.
        if matches!(two, 34 | 37) {
            return length == 15;
        }
        // Diners Club.
        if matches!(two, 30 | 36 | 38 | 39) {
            return (14..=19).contains(&length);
        }
        // Discover, UnionPay, JCB and Mir.
        if four == 6011
            || (644..=649).contains(&three)
            || matches!(two, 62 | 65)
            || (3528..=3589).contains(&four)
            || (2200..=2204).contains(&four)
        {
            return (16..=19).contains(&length);
        }
        // Maestro.
        matches!(four, 5018 | 5020 | 5038 | 5893 | 6304 | 6759 | 6761..=6763)
    }
}

impl Matcher for CardNumber {
    fn kind(&self) -> &'static str {
        self.kind
    }

    fn can_start(&self, first: char) -> bool {
        first.is_ascii_digit()
    }

    fn matches(&self, cur: &mut Cursor<'_>) -> bool {
        let mut digits = [0u8; 19];
        let mut count = 0;
        // Reads a run of digits into `digits` and gives their number: none
        // when there are more than a card number has.
        let mut run = |cur: &mut Cursor<'_>| {
            let mut read = 0;
            while let Some(digit) = cur.peek().filter(char::is_ascii_digit) {
                if count == digits.len() {
                    return None;
                }
                digits[count] = digit as u8;
                count += 1;
                read += 1;
                cur.advance();
            }
            Some(read)
        };
        let Some(first) = run(cur) else {
            return false;
        };
        if first < 4 {
            return false;
        }
        let mut groups = 1;
        while first < 12 && groups < 5 {
            let mut ahead = cur.clone();
            if !ahead.advance_if(|c| matches!(c, ' ' | '-')) {
                break;
            }
            match run(&mut ahead) {
                Some(0) => break,
                Some(_) => cur.set_pos(ahead.pos()),
                None => return false,
            }
            groups += 1;
        }
        let digits = &digits[..count];
        count >= 12
            && !cur.peek().is_some_and(is_letter_or_digit)
            && Self::issued(digits)
            && (!self.checked || luhn(digits.iter().map(|digit| u32::from(digit - b'0'))))
    }
}

/// The schemes of a [`URI`], each with the mark that ends it.
#[rustfmt::skip]
const SCHEMES: &[&str] = &[
    "ftp://", "ftps://", "sftp://", "ssh://", "git://", "file://", "s3://", "gs://", "ws://",
    "wss://", "ldap://", "ldaps://", "redis://", "rediss://", "amqp://", "amqps://", "mysql://",
    "postgres://", "postgresql://", "mongodb://", "mongodb+srv://", "smb://", "nfs://", "irc://",
    "ircs://", "rtsp://", "mailto:", "tel:", "sms:",
];

/// An address with one of [`SCHEMES`]: the scheme, and after it what a
/// [`LIKE_URL`](crate::matchers::LIKE_URL) has after its prefix, which
/// ends as that one does.
struct Uri(Trie);

impl Matcher for Uri {
    fn kind(&self) -> &'static str {
        URI
    }

    fn can_start(&self, first: char) -> bool {
        self.0.can_start(first)
    }

    fn matches(&self, cur: &mut Cursor<'_>) -> bool {
        // A letter, a digit, a slash or a plus first: `tel: 5` and
        // `mailto:?` are a word and a mark.
        self.0.advance_longest(cur)
            && cur
                .peek()
                .is_some_and(|c| is_letter_or_digit(c) || matches!(c, '/' | '+'))
            && rest_of_address(cur)
    }
}

/// An address whose authority starts with a user's name and a password:
/// `scheme://user:password@` and then what a URL goes on with.
struct UriWithPassword;

/// The most characters of a scheme, of a user's name and of a password. The
/// limits bound the work where no `@` follows.
const MAX_SCHEME: usize = 16;
const MAX_USER: usize = 64;
const MAX_PASSWORD: usize = 128;

impl Matcher for UriWithPassword {
    fn kind(&self) -> &'static str {
        URI_WITH_PASSWORD
    }

    fn can_start(&self, first: char) -> bool {
        first.is_ascii_lowercase()
    }

    fn matches(&self, cur: &mut Cursor<'_>) -> bool {
        let bytes = cur.rest().as_bytes();
        let run = |from: usize, most: usize, of: fn(u8) -> bool| {
            let rest = bytes.get(from..).unwrap_or_default();
            rest.iter().take(most + 1).take_while(|&&b| of(b)).count()
        };
        let scheme = run(0, MAX_SCHEME, |b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'+' | b'.' | b'-')
        });
        if !(2..=MAX_SCHEME).contains(&scheme) || !bytes[scheme..].starts_with(b"://") {
            return false;
        }
        // The user's name may be empty: `redis://:password@host`.
        let user_at = scheme + 3;
        let user = run(user_at, MAX_USER, |b| {
            b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'%' | b'+' | b'-' | b'~')
        });
        if user > MAX_USER || bytes.get(user_at + user) != Some(&b':') {
            return false;
        }
        // A password holds no slash, so a port and a path are not one, and
        // is not digits alone, as a port before an `@` in a path is.
        let password_at = user_at + user + 1;
        let password = run(password_at, MAX_PASSWORD, |b| {
            b.is_ascii_graphic() && !matches!(b, b'/' | b'@' | b'"' | b'\'' | b'<' | b'>')
        });
        if !(1..=MAX_PASSWORD).contains(&password) {
            return false;
        }
        let at = password_at + password;
        if bytes[password_at..at].iter().all(u8::is_ascii_digit) || bytes.get(at) != Some(&b'@') {
            return false;
        }
        cur.set_pos(cur.pos() + at + 1);
        cur.peek().is_some_and(is_letter_or_digit) && rest_of_address(cur)
    }
}

/// A cookie with its attributes: a name, `=`, and then the value and the
/// attributes, which a [`Pattern`] reads.
///
/// The name is read here, on bytes: a cookie starts as any word does, so
/// the matcher is asked at every word, and nearly every word is refused at
/// the character after it, which is no `=`.
struct HttpCookie(Pattern);

/// The most characters of a cookie's name.
const MAX_COOKIE_NAME: usize = 128;

impl Matcher for HttpCookie {
    fn kind(&self) -> &'static str {
        HTTP_COOKIE
    }

    fn can_start(&self, first: char) -> bool {
        first.is_ascii_alphanumeric() || first == '_'
    }

    fn matches(&self, cur: &mut Cursor<'_>) -> bool {
        let bytes = cur.rest().as_bytes();
        let name = bytes
            .iter()
            .take(MAX_COOKIE_NAME + 1)
            .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
            .count();
        if !(1..=MAX_COOKIE_NAME).contains(&name) || bytes.get(name) != Some(&b'=') {
            return false;
        }
        cur.set_pos(cur.pos() + name + 1);
        self.0.matches(cur)
    }
}

/// The characters of the data part of a bech32 address (BIP 173): letters
/// and digits without `1`, `b`, `i` and `o`.
const BECH32: &str = "qpzry9x8gf2tvdw0s3jn54khce6mua7l";

/// An ISBN: the groups a [`Pattern`] reads, and the number of digits the
/// form has, which depends on its first group.
struct Isbn(Pattern);

impl Matcher for Isbn {
    fn kind(&self) -> &'static str {
        ISBN
    }

    fn can_start(&self, first: char) -> bool {
        self.0.can_start(first)
    }

    fn matches(&self, cur: &mut Cursor<'_>) -> bool {
        let start = cur.pos();
        if !self.0.matches(cur) {
            return false;
        }
        let token = cur.since(start);
        let characters = token.chars().filter(|c| c.is_ascii_digit() || *c == 'X');
        // Ten in four groups; thirteen in five, or in one.
        let wanted = match token.split(['-', ' ']).count() {
            4 => 10,
            _ => 13,
        };
        characters.count() == wanted
    }
}

// ── The catalog ──────────────────────────────────────────────────────

/// Kind of IPv4 addresses with a prefix length: `10.0.0.0/8`.
pub const CIDR: &str = "CIDR";
/// Kind of IPv4 addresses: `192.168.1.20`.
pub const IPV4: &str = "IPV4";
/// Kind of IPv6 addresses: `2001:db8::1`.
pub const IPV6: &str = "IPV6";
/// Kind of MAC addresses: `1d:d8:97:09:54:39`.
pub const MAC_ADDRESS: &str = "MAC_ADDRESS";
/// Kind of addresses with a scheme other than `http`: `ssh://host/path`.
pub const URI: &str = "URI";
/// Kind of AWS access key IDs.
pub const AWS_ACCESS_KEY_ID: &str = "AWS_ACCESS_KEY_ID";
/// Kind of GitHub tokens.
pub const GITHUB_TOKEN: &str = "GITHUB_TOKEN";
/// Kind of Slack tokens.
pub const SLACK_TOKEN: &str = "SLACK_TOKEN";
/// Kind of Stripe API keys.
pub const STRIPE_KEY: &str = "STRIPE_KEY";
/// Kind of Google API keys.
pub const GOOGLE_API_KEY: &str = "GOOGLE_API_KEY";
/// Kind of npm access tokens.
pub const NPM_TOKEN: &str = "NPM_TOKEN";
/// Kind of JSON Web Tokens.
pub const JWT: &str = "JWT";
/// Kind of the first line of a PEM block: `-----BEGIN PRIVATE KEY-----`.
pub const PEM_HEADER: &str = "PEM_HEADER";
/// Kind of ISBNs written in groups: `978-3-16-148410-0`.
pub const ISBN: &str = "ISBN";
/// Kind of IMEI numbers written with dashes.
pub const IMEI: &str = "IMEI";
/// Kind of payment card numbers.
pub const CARD_NUMBER: &str = "CARD_NUMBER";
/// Kind of what is written as a card number and has another check digit.
pub const LIKE_CARD_NUMBER: &str = "LIKE_CARD_NUMBER";
/// Kind of international bank account numbers.
pub const IBAN: &str = "IBAN";
/// Kind of what is written as an IBAN and has other check digits.
pub const LIKE_IBAN: &str = "LIKE_IBAN";
/// Kind of Bitcoin addresses.
pub const BITCOIN_ADDRESS: &str = "BITCOIN_ADDRESS";
/// Kind of Ethereum addresses.
pub const ETHEREUM_ADDRESS: &str = "ETHEREUM_ADDRESS";
/// Kind of stock symbols written with a dollar sign: `$AAPL`.
pub const CASHTAG: &str = "CASHTAG";
/// Kind of United States social security numbers.
pub const US_SSN: &str = "US_SSN";
/// Kind of Swiss social insurance numbers (AHV, AVS).
pub const CH_AHV: &str = "CH_AHV";
/// Kind of German pension insurance numbers.
pub const DE_PENSION_NUMBER: &str = "DE_PENSION_NUMBER";
/// Kind of French social security numbers (NIR).
pub const FR_NIR: &str = "FR_NIR";
/// Kind of United Kingdom National Insurance numbers.
pub const UK_NINO: &str = "UK_NINO";
/// Kind of United Kingdom postcodes.
pub const UK_POSTCODE: &str = "UK_POSTCODE";
/// Kind of United Kingdom vehicle registrations.
pub const UK_VEHICLE_REGISTRATION: &str = "UK_VEHICLE_REGISTRATION";
/// Kind of United States ZIP+4 codes.
pub const US_ZIP_PLUS_4: &str = "US_ZIP_PLUS_4";
/// Kind of securities' numbers (ISIN).
pub const ISIN: &str = "ISIN";
/// Kind of vehicle identification numbers.
pub const VIN: &str = "VIN";
/// Kind of British driving licence numbers.
pub const UK_DRIVING_LICENCE: &str = "UK_DRIVING_LICENCE";
/// Kind of Swiss company identification numbers (UID).
pub const CH_UID: &str = "CH_UID";
/// Kind of Russian mobile numbers as they are dialled inside the country.
pub const RU_MOBILE_NUMBER: &str = "RU_MOBILE_NUMBER";
/// Kind of Spanish foreigners' identity numbers (NIE).
pub const ES_NIE: &str = "ES_NIE";
/// Kind of Spanish national identity numbers (DNI).
pub const ES_DNI: &str = "ES_DNI";
/// Kind of Italian tax codes of persons (codice fiscale).
pub const IT_CODICE_FISCALE: &str = "IT_CODICE_FISCALE";
/// Kind of Finnish personal identity codes (henkilötunnus).
pub const FI_HETU: &str = "FI_HETU";
/// Kind of Swedish personal identity numbers (personnummer).
pub const SE_PERSONNUMMER: &str = "SE_PERSONNUMMER";
/// Kind of Danish personal identification numbers (CPR).
pub const DK_CPR: &str = "DK_CPR";
/// Kind of Czech and Slovak birth numbers (rodné číslo).
pub const CZ_RODNE_CISLO: &str = "CZ_RODNE_CISLO";
/// Kind of Russian insurance numbers of an individual account (SNILS).
pub const RU_SNILS: &str = "RU_SNILS";
/// Kind of United States individual taxpayer identification numbers (ITIN).
pub const US_ITIN: &str = "US_ITIN";
/// Kind of Romanian personal numerical codes (CNP).
pub const RO_CNP: &str = "RO_CNP";
/// Kind of Russian taxpayer numbers of a person (INN).
pub const RU_INN: &str = "RU_INN";
/// Kind of Norwegian birth numbers (fødselsnummer).
pub const NO_FODSELSNUMMER: &str = "NO_FODSELSNUMMER";
/// Kind of Polish national identification numbers (PESEL).
pub const PL_PESEL: &str = "PL_PESEL";
/// Kind of Greek social security numbers (AMKA).
pub const GR_AMKA: &str = "GR_AMKA";
/// Kind of Brazilian taxpayer numbers of a person (CPF).
pub const BR_CPF: &str = "BR_CPF";
/// Kind of Turkish identification numbers (T.C. Kimlik No.).
pub const TR_KIMLIK: &str = "TR_KIMLIK";
/// Kind of German tax identification numbers (Steuer-IdNr).
pub const DE_STEUER_ID: &str = "DE_STEUER_ID";
/// Kind of Hungarian tax identification numbers of a person (adóazonosító jel).
pub const HU_ADOAZONOSITO: &str = "HU_ADOAZONOSITO";
/// Kind of Ukrainian taxpayer numbers of a person (RNOKPP).
pub const UA_RNOKPP: &str = "UA_RNOKPP";
/// Kind of National Health Service numbers of England, Wales and the Isle of Man.
pub const GB_NHS: &str = "GB_NHS";
/// Kind of Dutch citizen service numbers (BSN).
pub const NL_BSN: &str = "NL_BSN";
/// Kind of Portuguese tax identification numbers (NIF).
pub const PT_NIF: &str = "PT_NIF";
/// Kind of Israeli identity numbers (mispar zehut).
pub const IL_ID: &str = "IL_ID";
/// Kind of Greek tax registry numbers (AFM).
pub const GR_AFM: &str = "GR_AFM";
/// Kind of cookies with their attributes, as a `Set-Cookie` header has them.
pub const HTTP_COOKIE: &str = "HTTP_COOKIE";
/// Kind of addresses that hold a user's name and password.
pub const URI_WITH_PASSWORD: &str = "URI_WITH_PASSWORD";
/// Kind of telephone numbers.
pub const PHONE_NUMBER: &str = "PHONE_NUMBER";
/// Kind of pairs of a latitude and a longitude.
pub const COORDINATES: &str = "COORDINATES";
/// Kind of UUIDs.
pub const UUID: &str = "UUID";
/// Kind of digests written in hex: MD5, SHA-1, SHA-2.
pub const HASH: &str = "HASH";
/// Kind of numbers written in hex: `0xFF`.
pub const HEX_NUMBER: &str = "HEX_NUMBER";
/// Kind of version numbers after a `v`: `v1.2.3-beta`.
pub const VERSION: &str = "VERSION";
/// Kind of numbers with an exponent: `6.02e23`.
pub const SCIENTIFIC_NUMBER: &str = "SCIENTIFIC_NUMBER";
/// Kind of colours written in hex: `#ff8800`.
pub const HEX_COLOR: &str = "HEX_COLOR";
/// Kind of file paths that start at the home or the current directory.
pub const FILE_PATH: &str = "FILE_PATH";
/// Kind of Windows file paths: `C:\Users\dana`.
pub const WINDOWS_PATH: &str = "WINDOWS_PATH";
/// Kind of offsets from UTC: `UTC+02:00`.
pub const UTC_OFFSET: &str = "UTC_OFFSET";
/// Kind of ordinal numbers: `22nd`.
pub const ORDINAL: &str = "ORDINAL";
/// Kind of fractions: `3/4`.
pub const FRACTION: &str = "FRACTION";
/// Kind of lengths of time: `90 minutes`.
pub const DURATION: &str = "DURATION";
/// Kind of amounts with a unit: `5 km`.
pub const MEASUREMENT: &str = "MEASUREMENT";
/// Kind of abbreviations written with full stops: `e.g.`.
pub const ABBREVIATION: &str = "ABBREVIATION";
/// Kind of emoticons: `:-)`.
pub const EMOTICON: &str = "EMOTICON";

/// The matchers of the catalog and what each is known to do, in the order
/// they are to be tried.
pub fn entries() -> &'static [Entry] {
    ENTRIES
}

const ENTRIES: &[Entry] = &[
    // Secrets come first: each starts with a text nothing else starts with.
    Entry {
        kind: AWS_ACCESS_KEY_ID,
        group: Group::Secrets,
        summary: "`AKIA` or `ASIA` and sixteen characters of base32: capital letters and the digits 2 to 7",
        source: "AWS IAM User Guide, IAM identifiers: `AKIA` is an access key and `ASIA` a temporary one. AWS does not publish the alphabet; base32 is that of its examples and of the gitleaks rule",
        matches: &[
            ("AKIAIOSFODNN7EXAMPLE", "AKIAIOSFODNN7EXAMPLE"),
            ("ASIAIOSFODNN7EXAMPLE.", "ASIAIOSFODNN7EXAMPLE"),
        ],
        rejects: &[
            "AKIAIOSFODNN7EXAMPL",
            "AKIAIOSFODNN7EXAMPLEX",
            "akiaiosfodnn7example",
            "AKIA0000000000000000",
            "AIDAIOSFODNN7EXAMPLE",
        ],
        build: || {
            pattern(
                AWS_ACCESS_KEY_ID,
                [
                    Step::either([[text("AKIA")], [text("ASIA")]]),
                    Step::exactly(16, upper() | Class::range('2', '7')),
                    end(),
                ],
            )
        },
    },
    Entry {
        kind: GITHUB_TOKEN,
        group: Group::Secrets,
        summary: "`ghp_`, `gho_`, `ghu_`, `ghs_` or `ghr_` and 36 or more letters and digits, or `github_pat_` and 82 or more with underscores",
        source: "GitHub Docs, About authentication to GitHub, for the prefixes; GitHub Blog, Behind GitHub's new authentication token formats (2021), for the 36 characters. The 82 after `github_pat_` are from the gitleaks rule, not from GitHub",
        matches: &[
            (
                "ghp_abcdefghijklmnopqrstuvwxyzABCDEFGHIJ",
                "ghp_abcdefghijklmnopqrstuvwxyzABCDEFGHIJ",
            ),
            (
                "github_pat_11ABCDEFG0abcdefghijkl_0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVW ",
                "github_pat_11ABCDEFG0abcdefghijkl_0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVW",
            ),
        ],
        rejects: &[
            "ghp_short",
            "ghx_abcdefghijklmnopqrstuvwxyzABCDEFGHIJ",
            "github_pat_short",
            "github_pat_11ABCDEFG0abcdefghijkl_mnopqrstuvwxyz0123456789",
        ],
        build: || {
            pattern(
                GITHUB_TOKEN,
                [
                    Step::either([
                        vec![
                            words(&["ghp_", "gho_", "ghu_", "ghs_", "ghr_"]),
                            Step::between(36, 255, alnum()),
                        ],
                        vec![
                            text("github_pat_"),
                            Step::between(82, 255, alnum() | Class::chars("_")),
                        ],
                    ]),
                    end_of_identifier(),
                ],
            )
        },
    },
    Entry {
        kind: SLACK_TOKEN,
        group: Group::Secrets,
        summary: "`xoxb-`, `xoxp-`, `xapp-`, `xwfp-`, an older `xox` prefix or a rotating `xoxe` one, and ten or more letters, digits and dashes",
        source: "Slack developer docs, Tokens: `xoxb-`, `xoxp-`, `xapp-`, `xwfp-`, `xoxe.xapp-`. The older and rotating prefixes are from the gitleaks rules. Slack publishes no length",
        matches: &[
            (
                "xoxb-123456789012-abcdefABCDEF,",
                "xoxb-123456789012-abcdefABCDEF",
            ),
            ("xapp-1-A0123456789-0123456789-abcdef", "xapp-1-A0123456789-0123456789-abcdef"),
            ("xoxe.xoxp-1-ABCDEFGHIJKL", "xoxe.xoxp-1-ABCDEFGHIJKL"),
        ],
        rejects: &["xoxb-short", "xoxz-123456789012-abcdef"],
        build: || {
            pattern(
                SLACK_TOKEN,
                [
                    words(&[
                        "xoxb-", "xoxp-", "xoxa-", "xoxr-", "xoxs-", "xoxo-", "xoxe-", "xapp-",
                        "xwfp-", "xoxe.xoxb-", "xoxe.xoxp-", "xoxe.xapp-",
                    ]),
                    Step::between(10, 250, alnum() | Class::chars("-")),
                    end_of_identifier(),
                ],
            )
        },
    },
    Entry {
        kind: STRIPE_KEY,
        group: Group::Secrets,
        summary: "`sk_`, `pk_` or `rk_`, then `live_` or `test_`, and sixteen or more letters and digits",
        source: "Stripe Docs, API keys: secret, publishable and restricted keys in test and live mode. Stripe publishes no length",
        matches: &[("sk_live_abcdefghijklmnop1234", "sk_live_abcdefghijklmnop1234")],
        rejects: &["sk_live_short", "sk_prod_abcdefghijklmnop1234"],
        build: || {
            pattern(
                STRIPE_KEY,
                [
                    words(&[
                        "sk_live_", "sk_test_", "pk_live_", "pk_test_", "rk_live_", "rk_test_",
                    ]),
                    Step::between(16, 247, alnum()),
                    end_of_identifier(),
                ],
            )
        },
    },
    Entry {
        kind: GOOGLE_API_KEY,
        group: Group::Secrets,
        summary: "`AIza` and 35 letters, digits, dashes and underscores",
        source: "Not published by Google: the gitleaks rule `gcp-api-key`",
        matches: &[(
            "AIzaSyA-abcdefghijklmnopqrstuvwxyz01234",
            "AIzaSyA-abcdefghijklmnopqrstuvwxyz01234",
        )],
        rejects: &["AIzaSyA-short", "AIzaSyA-abcdefghijklmnopqrstuvwxyz012345"],
        build: || {
            pattern(
                GOOGLE_API_KEY,
                [
                    text("AIza"),
                    Step::exactly(35, alnum() | Class::chars("_-")),
                    end_of_identifier(),
                ],
            )
        },
    },
    Entry {
        kind: NPM_TOKEN,
        group: Group::Secrets,
        summary: "`npm_` and 36 letters and digits",
        source: "GitHub Changelog, npm has a new access token format (2021): the prefix, and the format of GitHub's tokens",
        matches: &[(
            "npm_abcdefghijklmnopqrstuvwxyz0123456789",
            "npm_abcdefghijklmnopqrstuvwxyz0123456789",
        )],
        rejects: &["npm_install", "npm_abcdefghijklmnopqrstuvwxyz01234567890"],
        build: || {
            pattern(
                NPM_TOKEN,
                [text("npm_"), Step::exactly(36, alnum()), end_of_identifier()],
            )
        },
    },
    Entry {
        kind: JWT,
        group: Group::Secrets,
        summary: "Three parts of base64url letters joined by full stops, the first two starting with `eyJ`; the third, the signature, may be empty",
        source: "RFC 7519 and RFC 7515: three base64url parts; a JSON object in base64url starts with `eyJ`; an unsecured JWT has an empty signature (RFC 7519, section 6)",
        matches: &[
            (
                "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl-_x and",
                "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl-_x",
            ),
            ("eyJhbGciOiJub25lIn0.eyJzdWIiOiIxIn0. x", "eyJhbGciOiJub25lIn0.eyJzdWIiOiIxIn0."),
        ],
        rejects: &["eyJhbGciOiJIUzI1NiJ9", "eyJhbGciOiJIUzI1NiJ9.payload.signature"],
        build: || {
            let base64url = || alnum() | Class::chars("_-");
            pattern(
                JWT,
                [
                    text("eyJ"),
                    Step::run(base64url()),
                    text(".eyJ"),
                    Step::run(base64url()),
                    text("."),
                    Step::between(0, usize::MAX, base64url()),
                    end_of_identifier(),
                ],
            )
        },
    },
    Entry {
        kind: PEM_HEADER,
        group: Group::Secrets,
        summary: "`-----BEGIN`, a label of up to eight words in capitals and digits with one space between them, `-----`",
        source: "RFC 7468, section 3: a label does not start or end with a space, and holds no two together. The standard allows any printable character but a hyphen in it, and a hyphen between words; the labels in use are words in capitals and digits",
        matches: &[
            ("-----BEGIN PRIVATE KEY-----", "-----BEGIN PRIVATE KEY-----"),
            (
                "-----BEGIN RSA PRIVATE KEY-----\nMII",
                "-----BEGIN RSA PRIVATE KEY-----",
            ),
            ("-----BEGIN X509 CRL-----", "-----BEGIN X509 CRL-----"),
        ],
        rejects: &[
            "-----BEGIN private key-----",
            "----BEGIN PRIVATE KEY-----",
            "-----BEGIN -",
            "-----BEGIN  KEY-----",
            "-----BEGIN KEY -----",
            "-----BEGIN RSA  KEY-----",
        ],
        build: || {
            pattern(
                PEM_HEADER,
                [
                    text("-----BEGIN "),
                    Step::between(1, 32, upper() | digit()),
                    Step::repeat(7, [text(" "), Step::between(1, 32, upper() | digit())]),
                    text("-----"),
                ],
            )
        },
    },
    // A cookie starts as any word does, and is asked at every one.
    Entry {
        kind: HTTP_COOKIE,
        group: Group::Secrets,
        summary: "A cookie as a `Set-Cookie` header gives it: `name=value` and one attribute or more after semicolons, of `Path`, `Domain`, `Expires`, `Max-Age`, `Secure`, `HttpOnly`, `SameSite` and `Partitioned`",
        source: "RFC 6265, section 4.1.1, for the value and the attributes; `SameSite` from RFC 6265bis and `Partitioned` from CHIPS. A name is letters, digits, `_`, `.` and `-`, fewer marks than the standard's token has. A cookie with no attribute is a name, `=` and a value, which anything is, and is not taken",
        matches: &[
            ("session=ab12cd34; Path=/; HttpOnly; Secure", "session=ab12cd34; Path=/; HttpOnly; Secure"),
            ("sid=s%3Aq8Gd0Zx.N2v7; Domain=.example.net; Expires=Fri, 15 Jul 2028 10:00:00 GMT.", "sid=s%3Aq8Gd0Zx.N2v7; Domain=.example.net; Expires=Fri, 15 Jul 2028 10:00:00 GMT"),
            ("tz=GMT+1;path=/;max-age=31536000 |", "tz=GMT+1;path=/;max-age=31536000"),
        ],
        rejects: &["session=ab12cd34", "a=1; b=2; c=3", "session=ab12cd34; Pathway=/", "=x; Path=/", "session; Path=/"],
        build: || {
            // RFC 6265: a cookie-octet is a printing ASCII character but a
            // space, a quote, a comma, a semicolon and a backslash.
            let octet = || {
                Class::chars("!")
                    | Class::range('#', '+')
                    | Class::range('-', ':')
                    | Class::range('<', '[')
                    | Class::range(']', '~')
            };
            let two = || Step::exactly(2, digit());
            let attribute = || {
                Step::either([
                    vec![
                        words(&["Expires=", "expires=", "EXPIRES="]),
                        Step::exactly(3, upper() | lower()),
                        text(", "),
                        two(),
                        Step::one(Class::chars(" -")),
                        Step::exactly(3, upper() | lower()),
                        Step::one(Class::chars(" -")),
                        Step::between(2, 4, digit()),
                        text(" "),
                        two(),
                        text(":"),
                        two(),
                        text(":"),
                        two(),
                        text(" GMT"),
                    ],
                    vec![
                        words(&[
                            "Path=", "path=", "PATH=", "Domain=", "domain=", "DOMAIN=",
                            "Max-Age=", "max-age=", "MAX-AGE=", "SameSite=", "samesite=",
                            "SAMESITE=",
                        ]),
                        Step::run(octet()),
                    ],
                    vec![
                        words(&[
                            "HttpOnly", "httponly", "HTTPONLY", "Secure", "secure", "SECURE",
                            "Partitioned", "partitioned",
                        ]),
                        Step::not(letter_or_digit() | Class::chars("=")),
                    ],
                ])
            };
            let next = || vec![text(";"), Step::optional([text(" ")]), attribute()];
            let mut after_the_name = vec![Step::between(0, 4096, octet())];
            after_the_name.extend(next());
            after_the_name.push(Step::repeat(16, next()));
            Box::new(HttpCookie(Pattern::new(HTTP_COOKIE, after_the_name)))
        },
    },
    // Network.
    Entry {
        kind: CIDR,
        group: Group::Network,
        summary: "An IPv4 address, a slash and a prefix length up to 32",
        source: "RFC 4632, section 3.1: a prefix length from 0 to 32",
        matches: &[("10.0.0.0/8", "10.0.0.0/8"), ("192.168.1.0/24.", "192.168.1.0/24")],
        rejects: &["10.0.0.0/33", "10.0.0.0", "10.0.0.0/8a", "10.0.0/8"],
        build: || {
            let [a, b, c, d, e, f, g] = ipv4_parts();
            pattern(CIDR, [a, b, c, d, e, f, g, text("/"), Step::number(2, 32), end()])
        },
    },
    Entry {
        kind: IPV4,
        group: Group::Network,
        summary: "Four numbers from 0 to 255 joined by full stops, with no letter or digit after a full stop behind them",
        source: "RFC 3986, section 3.2.2, `IPv4address`. Four numbers before a full stop and a letter or a digit are the start of a longer dotted code, and are not taken",
        matches: &[
            ("192.168.1.20", "192.168.1.20"),
            ("8.8.8.8, and", "8.8.8.8"),
            ("127.0.0.1.", "127.0.0.1"),
        ],
        rejects: &["256.1.1.1", "1.2.3", "1.2.3.4.5", "1.2.3.4a", "17.02.2009", "79.11.04.57.P24.9"],
        build: || {
            let [a, b, c, d, e, f, g] = ipv4_parts();
            let longer = Step::not_before([text("."), Step::one(letter_or_digit())]);
            pattern(IPV4, [a, b, c, d, e, f, g, longer, end()])
        },
    },
    Entry {
        kind: IPV6,
        group: Group::Network,
        summary: "Eight groups of hex digits joined by colons, or fewer around one `::`; the last two may be an IPv4 address",
        source: "RFC 4291, section 2.2. A zone after `%` (RFC 4007) is not read",
        matches: &[
            (
                "cc87:f687:8bdb:8a6c:ffac:0910:1bde:3a63",
                "cc87:f687:8bdb:8a6c:ffac:0910:1bde:3a63",
            ),
            ("2001:db8::1.", "2001:db8::1"),
            ("::1", "::1"),
            ("fe80::", "fe80::"),
            ("::ffff:192.168.1.20,", "::ffff:192.168.1.20"),
            ("64:ff9b::192.0.2.33", "64:ff9b::192.0.2.33"),
            ("0:0:0:0:0:ffff:10.0.0.1", "0:0:0:0:0:ffff:10.0.0.1"),
        ],
        rejects: &[
            "1d:d8:97:09:54:39",
            "10:30",
            "::",
            "1:2:3:4:5:6:7:8:9",
            "12345::1",
            "2001:db8::1::2",
            "std::vector",
            "::ffff:192.168.1.256",
            "::ffff:1.2.3.4.5",
            "1:2:3:4:5:6:7:1.2.3.4",
        ],
        build: || Box::new(Ipv6::new()),
    },
    Entry {
        kind: MAC_ADDRESS,
        group: Group::Network,
        summary: "Six pairs of hex digits joined by the same colon or dash, or three groups of four joined by full stops with a letter among them",
        source: "IEEE 802 as summarised in Wikipedia, MAC address: hyphens or colons between pairs, or the three groups of four that Cisco writes. Twelve hex digits with no separator are not taken",
        matches: &[
            ("1d:d8:97:09:54:39", "1d:d8:97:09:54:39"),
            ("1D-D8-97-09-54-39 ", "1D-D8-97-09-54-39"),
            ("0123.4567.89ab.", "0123.4567.89ab"),
        ],
        rejects: &[
            "1d:d8-97:09:54:39",
            "1d:d8:97:09:54",
            "1d:d8:97:09:54:3g",
            "1d:d8:97:09:54:39a",
            "0123.4567.8901",
            "0123.4567.89abc",
            "0123.4567",
        ],
        build: || {
            let pair = || Step::exactly(2, hex());
            let again = Step::same_separator;
            let four = |class: fn() -> Class| Step::exactly(4, class());
            let dotted = |class| [four(class), text("."), four(class), text("."), four(class)];
            let mut in_fours = vec![
                // Twelve digits are more often a number than an address.
                Step::not_before(dotted(digit)),
            ];
            in_fours.extend(dotted(hex));
            pattern(
                MAC_ADDRESS,
                [
                    Step::either([
                        vec![
                            pair(),
                            Step::separator(Class::chars(":-")),
                            pair(),
                            again(),
                            pair(),
                            again(),
                            pair(),
                            again(),
                            pair(),
                            again(),
                            pair(),
                        ],
                        in_fours,
                    ]),
                    end(),
                ],
            )
        },
    },
    // Before `URI`, and so before the built-in `LIKE_URL`: both take the
    // same address and do not say that it holds a password.
    Entry {
        kind: URI_WITH_PASSWORD,
        group: Group::Secrets,
        summary: "An address with a user's name, a colon and a password before the `@` of its host: `scheme://user:password@host` and what follows; the name may be empty, and the password is not digits alone",
        source: "RFC 3986, section 3.2.1, `userinfo`, where the `user:password` form is described and deprecated; database and broker addresses still carry it",
        matches: &[
            ("postgres://reporter:Quiet-Harbor-44@db.example:5432/app.", "postgres://reporter:Quiet-Harbor-44@db.example:5432/app"),
            ("redis://:p%40ss%21word9@cache:6379 x", "redis://:p%40ss%21word9@cache:6379"),
            ("https://dana:hunter2@files.example/a)", "https://dana:hunter2@files.example/a"),
        ],
        rejects: &[
            "postgres://db.example:5432/app",
            "http://host:8080/a@b",
            "ftp://host:2121@x",
            "ssh://git@host.example/repo.git",
            "https://example.com/path:with@colon",
            "x://a:b@c",
        ],
        build: || Box::new(UriWithPassword),
    },
    Entry {
        kind: URI,
        group: Group::Network,
        summary: "A scheme other than `http` and what follows: `ssh://`, `ftp://`, `s3://`, `postgres://`, `mailto:`, `tel:` and others; it ends as a `LIKE_URL` does",
        source: "RFC 3986 for the characters; the IANA registry of URI schemes for the schemes. `ftps`, `s3`, `gs`, `amqp`, `amqps`, `mysql`, `postgres`, `postgresql` and `mongodb+srv` are not registered and are taken because they are in use",
        matches: &[
            ("ssh://git@host.example/repo.git.", "ssh://git@host.example/repo.git"),
            ("mailto:dana@acme.com, or", "mailto:dana@acme.com"),
            ("s3://bucket/key?x=1", "s3://bucket/key?x=1"),
            ("postgres://db:5432/app)", "postgres://db:5432/app"),
            ("file:///etc/hosts", "file:///etc/hosts"),
            ("s3://bucket/a_(b)) and", "s3://bucket/a_(b)"),
            ("tel:+15550109999.", "tel:+15550109999"),
        ],
        rejects: &["ssh://", "mailto:", "http://example.com", "ssh:/x", "tel: 5", "mailto:?", "ssh://)."],
        build: || Box::new(Uri(Trie::from_words(SCHEMES))),
    },
    // Technical, and the address that starts as a hex number does.
    Entry {
        kind: UUID,
        group: Group::Technical,
        summary: "Hex digits in groups of 8, 4, 4, 4 and 12 joined by dashes",
        source: "RFC 9562, section 4",
        matches: &[(
            "123e4567-e89b-12d3-a456-426614174000.",
            "123e4567-e89b-12d3-a456-426614174000",
        )],
        rejects: &[
            "123e4567-e89b-12d3-a456-42661417400",
            "123e4567-e89b-12d3-a456-4266141740000",
            "123e4567e89b12d3a456426614174000x",
        ],
        build: || {
            let of = |count| Step::exactly(count, hex());
            pattern(
                UUID,
                [of(8), text("-"), of(4), text("-"), of(4), text("-"), of(4), text("-"), of(12), end()],
            )
        },
    },
    Entry {
        kind: ETHEREUM_ADDRESS,
        group: Group::Finance,
        summary: "`0x` and forty hex digits",
        source: "ERC-55: `0x` and 40 hex digits in any case. The checksum in the case of the letters is not checked",
        matches: &[(
            "0xe1dcd20433acf4060193a3df869fc93a5d656d7f",
            "0xe1dcd20433acf4060193a3df869fc93a5d656d7f",
        )],
        rejects: &[
            "0xe1dcd20433acf4060193a3df869fc93a5d656d7",
            "0xe1dcd20433acf4060193a3df869fc93a5d656d7f0",
        ],
        build: || pattern(ETHEREUM_ADDRESS, [text("0x"), Step::exactly(40, hex()), end()]),
    },
    Entry {
        kind: HASH,
        group: Group::Technical,
        summary: "32, 40, 56, 64, 96 or 128 hex digits: an MD5, SHA-1 or SHA-2 digest",
        source: "The digest lengths of MD5 (RFC 1321) and of SHA-1 and SHA-2 (FIPS 180-4), in hex",
        matches: &[
            ("d41d8cd98f00b204e9800998ecf8427e", "d41d8cd98f00b204e9800998ecf8427e"),
            (
                "da39a3ee5e6b4b0d3255bfef95601890afd80709 file",
                "da39a3ee5e6b4b0d3255bfef95601890afd80709",
            ),
            (
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
        ],
        rejects: &[
            "d41d8cd98f00b204e9800998ecf8427",
            "d41d8cd98f00b204e9800998ecf8427e0",
            "d41d8cd98f00b204e9800998ecf8427g",
        ],
        build: || {
            let of = |count| vec![Step::exactly(count, hex()), end()];
            pattern(
                HASH,
                [Step::either([of(128), of(96), of(64), of(56), of(40), of(32)])],
            )
        },
    },
    Entry {
        kind: HEX_NUMBER,
        group: Group::Technical,
        summary: "`0x` and hex digits",
        source: "The `0x` literal of C and of the languages after it",
        matches: &[("0xFF", "0xFF"), ("0x1f4a,", "0x1f4a"), ("0XDEADBEEF", "0XDEADBEEF")],
        rejects: &["0x", "0xZZ", "0x1g", "x1F"],
        build: || {
            pattern(
                HEX_NUMBER,
                [
                    Step::either([[text("0x")], [text("0X")]]),
                    Step::run(hex()),
                    end(),
                ],
            )
        },
    },
    Entry {
        kind: VERSION,
        group: Group::Technical,
        summary: "`v`, numbers joined by full stops, and a pre-release or build after a dash or a plus",
        source: "Semantic Versioning 2.0.0, items 9 and 10, with the `v` that tags carry. Two to four numbers are taken, where SemVer has three",
        matches: &[
            ("v1.2.3", "v1.2.3"),
            ("v2.0.", "v2.0"),
            ("V10.4.1-beta.2+build5 is", "V10.4.1-beta.2+build5"),
            ("v1.2.3.4", "v1.2.3.4"),
            ("v1.0.0-x-y.7-", "v1.0.0-x-y.7"),
        ],
        rejects: &["v1", "v1.", "version", "v1.2x", "1.2.3"],
        build: || {
            let part = || [text("."), Step::run(digit())];
            let [dot, number] = part();
            pattern(
                VERSION,
                [
                    Step::one(Class::chars("vV")),
                    Step::run(digit()),
                    dot,
                    number,
                    Step::repeat(2, part()),
                    // A letter or a digit first: the marks left out at
                    // the end then never reach back to the first one.
                    Step::repeat(
                        2,
                        [
                            Step::one(Class::chars("-+")),
                            Step::one(alnum()),
                            Step::between(0, 31, alnum() | Class::chars(".-")),
                        ],
                    ),
                    Step::trim_end(Class::chars(".-")),
                    end(),
                ],
            )
        },
    },
    Entry {
        kind: SCIENTIFIC_NUMBER,
        group: Group::Technical,
        summary: "A number, `e` or `E`, and an exponent",
        source: "The E notation of programming languages and of IEEE 754 decimal strings",
        matches: &[("6.02e23", "6.02e23"), ("1E-9,", "1E-9"), ("3e+8 m", "3e+8")],
        rejects: &["6.02e", "e23", "1e2x", "3e8a", "12"],
        build: || {
            pattern(
                SCIENTIFIC_NUMBER,
                [
                    Step::run(digit()),
                    Step::optional([text("."), Step::run(digit())]),
                    Step::one(Class::chars("eE")),
                    Step::optional([Step::one(Class::chars("+-"))]),
                    Step::run(digit()),
                    end(),
                ],
            )
        },
    },
    Entry {
        kind: HEX_COLOR,
        group: Group::Technical,
        summary: "`#` and 3, 4, 6 or 8 hex digits; without a letter among them, 6 only. A hashtag of those letters is one too: `#decade`",
        source: "CSS Color Module Level 4, the hex notations. Three, four or eight digits with no letter are left out, a departure: they are more often the number of an issue or of an account",
        matches: &[
            ("#fff", "#fff"),
            ("#FF8800;", "#FF8800"),
            ("#ff880080", "#ff880080"),
            ("#000000", "#000000"),
        ],
        rejects: &["#ff", "#fffff", "#ggg", "#fffg", "#tag", "#516", "#1234", "#53901976"],
        build: || {
            let of = |count| vec![Step::exactly(count, hex()), end_of_identifier()];
            pattern(
                HEX_COLOR,
                [
                    text("#"),
                    // Digits alone are the number of an issue or of an
                    // account, unless there are six of them.
                    Step::not_before([Step::between(3, 4, digit()), end_of_identifier()]),
                    Step::not_before([Step::exactly(8, digit()), end_of_identifier()]),
                    Step::either([of(8), of(6), of(4), of(3)]),
                ],
            )
        },
    },
    Entry {
        kind: FILE_PATH,
        group: Group::Technical,
        summary: "A path that starts with `~/` or `../`, or with `./` and holds a second slash or a full stop",
        source: "POSIX path notation. An absolute path is not taken: `/` starts too much else. Nor is `./configure`: after `./` a second slash or a full stop is asked for, since `Mr./Ms` is not a path",
        matches: &[
            ("~/Projects/tolkien/README.md.", "~/Projects/tolkien/README.md"),
            ("./src/main.rs:12", "./src/main.rs"),
            ("../docs/a-b_c/x.txt, and", "../docs/a-b_c/x.txt"),
            ("~/.ssh/config", "~/.ssh/config"),
            ("~/ab", "~/ab"),
            ("./a.out", "./a.out"),
            ("./.env,", "./.env"),
        ],
        rejects: &[
            "~/", "./ x", ".../x", "/usr/bin", "~user", "./././", "./..", "./-", "./C", "./C. 6608",
            "./Mr", "./Mr./Ms", "./configure", "~/a",
        ],
        build: || {
            let name = || letter_or_digit() | Class::chars("_~+@");
            let rest = || Step::between(0, usize::MAX, name() | Class::chars("/.-"));
            pattern(
                FILE_PATH,
                [
                    Step::either([
                        // A hidden name starts with one full stop. What
                        // comes after it is not a mark that is left out at
                        // the end, so leaving marks out never undoes the
                        // path.
                        vec![
                            words(&["~/", "../"]),
                            Step::optional([text(".")]),
                            Step::exactly(2, name()),
                            rest(),
                        ],
                        // `./` also stands between two abbreviations, as
                        // in `W./C.` and `Mr./Ms`: a second slash or a
                        // full stop with a name after it tells a path.
                        vec![
                            text("./"),
                            Step::either([
                                vec![text("."), Step::one(name())],
                                vec![
                                    Step::run(name() | Class::chars("-")),
                                    Step::one(Class::chars("/.")),
                                    Step::one(name()),
                                ],
                            ]),
                            rest(),
                        ],
                    ]),
                    Step::trim_end(Class::chars(".-/")),
                ],
            )
        },
    },
    Entry {
        kind: WINDOWS_PATH,
        group: Group::Technical,
        summary: "A drive letter, `:\\` and a path of names without spaces",
        source: "Microsoft Learn, Naming Files, Paths, and Namespaces. A name may hold spaces and more marks than are taken here",
        matches: &[
            ("C:\\Users\\dana\\notes.txt.", "C:\\Users\\dana\\notes.txt"),
            ("d:\\x and", "d:\\x"),
        ],
        rejects: &["C:\\", "C:/Users", "CC:\\x", "C:\\ x", "C:\\..", "C:\\\\x"],
        build: || {
            let name = || letter_or_digit() | Class::chars("_~+@$");
            pattern(
                WINDOWS_PATH,
                [
                    Step::one(upper() | lower()),
                    text(":\\"),
                    Step::one(name()),
                    Step::between(0, usize::MAX, name() | Class::chars("\\.-")),
                    Step::trim_end(Class::chars(".-\\")),
                ],
            )
        },
    },
    Entry {
        kind: UTC_OFFSET,
        group: Group::Technical,
        summary: "`UTC` or `GMT`, then `+` and hours up to 14 or `-` and hours up to 12, and `:00`, `:30` or `:45` or not",
        source: "The offsets in use, from UTC-12:00 to UTC+14:00 on the hour or at 30 or 45 minutes (Wikipedia, List of UTC offsets)",
        matches: &[
            ("UTC+2", "UTC+2"),
            ("GMT-05:00.", "GMT-05:00"),
            ("UTC+14 and", "UTC+14"),
            ("UTC+05:45", "UTC+05:45"),
            ("UTC+2:15", "UTC+2"),
        ],
        rejects: &["UTC", "UTC+15", "UTC-13", "UTC+2x", "utc+2", "EST+2"],
        build: || {
            pattern(
                UTC_OFFSET,
                [
                    words(&["UTC", "GMT"]),
                    Step::either([
                        [text("+"), Step::number(2, 14)],
                        [text("-"), Step::number(2, 12)],
                    ]),
                    Step::optional([text(":"), words(&["00", "30", "45"])]),
                    end(),
                ],
            )
        },
    },
    // Numbers in groups, the most specific first: an ISBN and an IMEI have
    // the digits of a card number, and an ISBN and a social security
    // number those of a telephone number.
    Entry {
        kind: ISBN,
        group: Group::Technical,
        summary: "The number of a book: 13 digits that start with `978` or `979`, together or in five groups, or 10 in four groups, of which the last may be an `X`",
        source: "The ISBN Users' Manual as summarised in Wikipedia, ISBN: 13 digits in five parts after `978` or `979`, or 10 in four parts with a check character that may be `X`",
        matches: &[
            ("978-3-931911-18-8", "978-3-931911-18-8"),
            ("979 10 90636 07 1.", "979 10 90636 07 1"),
            ("3-922296-21-1", "3-922296-21-1"),
            ("0-8044-2957-X,", "0-8044-2957-X"),
            ("9786164510432", "9786164510432"),
        ],
        rejects: &[
            "978-3-931911-18",
            "978-3-931911-18-88",
            "977-3-931911-18-8",
            "3-922296-21",
            "3-92229-21-1",
            "555-010-9999",
            "978-3 931911-18-8",
            "97861645104321",
            "9776164510432",
        ],
        build: || {
            let again = Step::same_separator;
            let groups = Pattern::new(
                ISBN,
                [Step::either([
                    vec![
                        Step::either([[text("978")], [text("979")]]),
                        Step::separator(Class::chars("- ")),
                        Step::between(1, 5, digit()),
                        again(),
                        Step::between(1, 7, digit()),
                        again(),
                        Step::between(1, 6, digit()),
                        again(),
                        Step::one(digit()),
                        end(),
                        Step::not_before([Step::between(0, 9, digit()), text("X")]),
                    ],
                    vec![
                        Step::either([[text("978")], [text("979")]]),
                        Step::exactly(10, digit()),
                        end(),
                    ],
                    vec![
                        Step::between(1, 5, digit()),
                        Step::separator(Class::chars("- ")),
                        Step::between(1, 7, digit()),
                        again(),
                        Step::between(1, 6, digit()),
                        again(),
                        Step::one(digit() | Class::chars("X")),
                        end(),
                    ],
                ])],
            );
            Box::new(Isbn(groups))
        },
    },
    Entry {
        kind: IMEI,
        group: Group::Personal,
        summary: "Digits in groups of 2, 6, 6 and 1 joined by dashes, or with a last group of 2 for the number with a software version",
        source: "3GPP TS 23.003 as summarised in Wikipedia, International Mobile Equipment Identity: `AA-BBBBBB-CCCCCC-D`, and `-EE` for an IMEISV",
        matches: &[
            ("39-650908-828872-7", "39-650908-828872-7"),
            ("39-650908-828872-77.", "39-650908-828872-77"),
        ],
        rejects: &["39-650908-828872", "39-650908-828872-777", "39-65090-828872-7"],
        build: || {
            let last = Step::between(1, 2, digit());
            pattern(
                IMEI,
                [digits(2), text("-"), digits(6), text("-"), digits(6), text("-"), last, end()],
            )
        },
    },
    Entry {
        kind: US_SSN,
        group: Group::Personal,
        summary: "Digits in groups of 3, 2 and 4 joined by the same dash, space or full stop, without the numbers that are never assigned: a first group of 000, 666 or 900 to 999, a group of zeros",
        source: "Social Security Administration, as summarised in Wikipedia, Social Security number: `AAA-GG-SSSS` and the numbers never assigned. A space or a full stop for the dash is usage",
        matches: &[("543-21-6046", "543-21-6046"), ("838 44 5162.", "838 44 5162"), ("078.05.1120,", "078.05.1120")],
        rejects: &[
            "543-21-604",
            "543-21-60466",
            "543-21 6046",
            "5432-1-6046",
            "543-21-6046-1",
            "543.21.6046.1",
            "543.21-6046",
            "000-21-6046",
            "666-21-6046",
            "900-21-6046",
            "543-00-6046",
            "543-21-0000",
        ],
        build: || {
            pattern(
                US_SSN,
                [
                    Step::not_before([words(&["000", "666", "9"])]),
                    digits(3),
                    Step::separator(Class::chars("- .")),
                    Step::not_before([text("00")]),
                    digits(2),
                    Step::same_separator(),
                    Step::not_before([text("0000")]),
                    digits(4),
                    alone(),
                    end(),
                ],
            )
        },
    },
    // National numbers and codes with a form of their own. Each starts
    // where a number or a word in capitals does.
    Entry {
        kind: CH_AHV,
        group: Group::Personal,
        summary: "`756`, four digits, four digits and two, joined by the same full stop, space or dash",
        source: "Federal Social Insurance Office, Die AHV-Nummer: 13 digits that start with the country code 756. The groups of 3, 4, 4 and 2 with full stops are how an insurance card prints it; a space or a dash for the full stop is usage. Without a separator it is any number of 13 digits and is not taken. The last digit is a check digit, which is not computed",
        matches: &[("756.1234.5678.97", "756.1234.5678.97"), ("756.9217.0769.85.", "756.9217.0769.85"), ("756-1234-5678-97", "756-1234-5678-97"), ("756 1234 5678 97 x", "756 1234 5678 97")],
        rejects: &["756.1234.5678.9", "757.1234.5678.97", "756.1234.5678.971", "756.1234.5678.97.1", "756.1234-5678.97", "756.1234.5678", "7561234567897"],
        build: || {
            pattern(
                CH_AHV,
                [
                    text("756"),
                    Step::separator(Class::chars(". -")),
                    digits(4),
                    Step::same_separator(),
                    digits(4),
                    Step::same_separator(),
                    digits(2),
                    alone(),
                    end(),
                ],
            )
        },
    },
    Entry {
        kind: DE_PENSION_NUMBER,
        group: Group::Personal,
        summary: "Two digits, six for a date of birth with a month up to 12, a capital, two digits and one: together, with single spaces between the parts, or in pairs joined by the same space, full stop or dash",
        source: "§ 147 SGB VI and § 2 VKVV: the area number of the insurer, day, month and year of birth in two digits each, the first letter of the name at birth, a serial number and a check digit. The day is not checked: it is 00 where it is not known, and 32 or 64 more where the serial numbers of a day ran out. The law fixes no way of writing it: the spaces between its parts and the pairs are usage. The check digit is not computed",
        matches: &[("65170839J088", "65170839J088"), ("65 170839 J 08 8.", "65 170839 J 08 8"), ("04000043F651", "04000043F651"), ("65.17.08.39.J08.8,", "65.17.08.39.J08.8"), ("65 17 08 39 J08 8", "65 17 08 39 J08 8")],
        rejects: &["65170839j088", "6517083J088", "65171339J088", "6541239J008", "65170839J0889", "65170839JK88", "65.17.13.39.J08.8", "65.17-08.39.J08.8", "65.17.08.39.J08.8.1"],
        build: || {
            let space = || Step::optional([text(" ")]);
            let two = || Step::exactly(2, digit());
            // A month in two digits: 00 where it is not known.
            let month = || {
                Step::either([
                    [text("0"), Step::one(digit())],
                    [text("1"), Step::one(Class::chars("012"))],
                ])
            };
            let again = Step::same_separator;
            pattern(
                DE_PENSION_NUMBER,
                [
                    Step::either([
                        vec![
                            two(),
                            space(),
                            two(),
                            month(),
                            two(),
                            space(),
                            Step::one(upper()),
                            space(),
                            two(),
                            space(),
                            Step::one(digit()),
                        ],
                        vec![
                            two(),
                            Step::separator(Class::chars(" .-")),
                            two(),
                            again(),
                            month(),
                            again(),
                            two(),
                            again(),
                            Step::one(upper()),
                            two(),
                            again(),
                            Step::one(digit()),
                            alone(),
                        ],
                    ]),
                    end(),
                ],
            )
        },
    },
    Entry {
        kind: FR_NIR,
        group: Group::Personal,
        summary: "`1` or `2`, then two digits for a year, two for a month, two for a department and three for a commune, apart or together, and three for an order, joined by the same space, dash or full stop, and a key of two digits after them or not",
        source: "INSEE, Comment est constitué mon NIR, and décret n° 82-103, article 4: sex, year and month of birth, place of birth in five characters (a department of two digits, or `2A` and `2B` for Corsica, and a commune), an order of three digits, and a key of two. The spaces between the parts are how a card prints it; a dash or a full stop for the space, and the place in one group of five, are usage. The month is not checked: codes from 20 up stand for one that is not known. Written with nothing between its parts it is 13 or 15 digits, which is any number, and is not taken; the key is not computed",
        matches: &[("1 21 12 77 131 232 50", "1 21 12 77 131 232 50"), ("2 91 03 2A 004 127.", "2 91 03 2A 004 127"), ("1-67-03-31164-226-92,", "1-67-03-31164-226-92"), ("2.80.09.87449.455.74 x", "2.80.09.87449.455.74"), ("2 97 09 64119 538 52", "2 97 09 64119 538 52")],
        rejects: &["3 21 12 77 131 232", "1 21 1 77 131 232 50", "1 21 12 77 131 23", "121127713123250", "1 21 12 77 131 2321", "1 21 12 2C 131 232", "1-21 12-77-131-232", "1-67-03-31164-226-92-1", "1.67.03.3116.226.92"],
        build: || {
            pattern(
                FR_NIR,
                [
                    Step::one(Class::chars("12")),
                    Step::separator(Class::chars(" -.")),
                    digits(2),
                    Step::same_separator(),
                    digits(2),
                    Step::same_separator(),
                    Step::either([vec![words(&["2A", "2B"])], vec![digits(2)]]),
                    Step::optional([Step::same_separator()]),
                    digits(3),
                    Step::same_separator(),
                    digits(3),
                    Step::optional([Step::same_separator(), digits(2), Step::not(digit())]),
                    alone(),
                    end(),
                ],
            )
        },
    },
    Entry {
        kind: UK_NINO,
        group: Group::Personal,
        summary: "Two capitals, six digits in pairs and one of `A` to `D`, with single spaces between the parts or none; the capitals are those the numbers are issued with",
        source: "HM Revenue and Customs, National Insurance Manual NIM39110: two prefix letters, six digits and a suffix `A` to `D`. `D`, `F`, `I`, `Q`, `U` and `V` stand in neither prefix letter, and `O` not in the second; the prefixes that are never issued (`BG`, `GB`, `NK`, `KN`, `TN`, `NT`, `ZZ`) are not left out",
        matches: &[("AB 12 34 56 C", "AB 12 34 56 C"), ("AB123456C.", "AB123456C"), ("JG 103759 A", "JG 103759 A")],
        rejects: &["AB 12 34 56 E", "DB 12 34 56 C", "AO 12 34 56 C", "AB 12 34 5 C", "ab 12 34 56 c", "AB 12 34 56 CD", "AB1234567C"],
        build: || {
            let space = || Step::optional([text(" ")]);
            let pair = || Step::exactly(2, digit());
            pattern(
                UK_NINO,
                [
                    Step::one(Class::chars("ABCEGHJKLMNOPRSTWXYZ")),
                    Step::one(Class::chars("ABCEGHJKLMNPRSTWXYZ")),
                    space(),
                    pair(),
                    space(),
                    pair(),
                    space(),
                    pair(),
                    space(),
                    Step::one(Class::range('A', 'D')),
                    end(),
                ],
            )
        },
    },
    Entry {
        kind: UK_POSTCODE,
        group: Group::Personal,
        summary: "An outward code of one or two capitals, a digit and a digit or a capital more or not, then a space or none, and an inward code of a digit and two capitals",
        source: "Royal Mail, the Postcode Address File, as summarised in Wikipedia, Postcodes in the United Kingdom: the six forms `A9 9AA`, `A99 9AA`, `A9A 9AA`, `AA9 9AA`, `AA99 9AA` and `AA9A 9AA`. Which letters stand where is not checked, and an outward code alone is not taken",
        matches: &[("SW1A 1AA", "SW1A 1AA"), ("M1 1AE.", "M1 1AE"), ("B33 8TH,", "B33 8TH"), ("CR26XH", "CR26XH"), ("DN55 1PT", "DN55 1PT")],
        rejects: &["SW1A 1A", "SW1A 1AAA", "sw1a 1aa", "SW1A  1AA", "S 1AA", "SWA1 1AA", "M1 1AE2"],
        build: || {
            let inward = || vec![Step::optional([text(" ")]), Step::one(digit()), Step::exactly(2, upper())];
            let mut longer = vec![Step::one(digit() | upper())];
            longer.extend(inward());
            pattern(
                UK_POSTCODE,
                [
                    Step::between(1, 2, upper()),
                    Step::one(digit()),
                    Step::either([longer, inward()]),
                    end(),
                ],
            )
        },
    },
    Entry {
        kind: UK_DRIVING_LICENCE,
        group: Group::Personal,
        summary: "Five capitals of a surname, filled up with `9`, six digits for a birth date with a month from 01 to 12 or 51 to 62 and a day up to 31, two initials with `9` for a second that is missing, a digit and two check characters: together, or in groups of 5, 6, 2 and 3 joined by the same space, full stop or dash",
        source: "Driver and Vehicle Licensing Agency, INS57P, How to check your driver number: `MORGA 657054 SM 9IJ`, the first five letters of the surname made up with 9, the year of birth in the first and last digit with the month between them (5 added to its first digit for a woman) and the day, the two initials with 9 for a second that is missing, and computer check characters. The groups are how the leaflet prints it; a full stop or a dash for the space is usage. The check characters are not computed, and the licences of Northern Ireland, which are eight digits, are not taken",
        matches: &[("MORGA657054SM9IJ", "MORGA657054SM9IJ"), ("MORGA 657054 SM 9IJ.", "MORGA 657054 SM 9IJ"), ("FOX99-803125-J9-9AB x", "FOX99-803125-J9-9AB"), ("SMITH.853148.JD.9AB", "SMITH.853148.JD.9AB")],
        rejects: &["MORGA657054SM9I", "MORGA657054SM9IJK", "MORGA 651354 SM 9IJ", "MORGA 657054 SM 9IJ 4", "9ORGA657054SM9IJ", "MO9GA657054SM9IJ", "MORGA 657054 9M 9IJ", "MORGA 657354 SM 9IJ", "MORGA.657054 SM.9IJ", "morga657054sm9ij", "MORGA 657054 9 849"],
        build: || {
            let join = Step::same_separator;
            // The first of five is a letter, and after a `9` only `9` follows.
            let surname = || {
                Step::either([
                    vec![Step::exactly(5, upper())],
                    vec![Step::exactly(4, upper()), text("9")],
                    vec![Step::exactly(3, upper()), text("99")],
                    vec![Step::exactly(2, upper()), text("999")],
                    vec![Step::one(upper()), text("9999")],
                ])
            };
            // A decade, a month (51 to 62 for a woman), a day and a year.
            let born = || {
                [
                    Step::one(digit()),
                    Step::either([
                        [Step::one(Class::chars("05")), Step::one(Class::range('1', '9'))],
                        [Step::one(Class::chars("16")), Step::one(Class::chars("012"))],
                    ]),
                    Step::either([
                        [text("0"), Step::one(Class::range('1', '9'))],
                        [Step::one(Class::chars("12")), Step::one(digit())],
                        [text("3"), Step::one(Class::chars("01"))],
                    ]),
                    Step::one(digit()),
                ]
            };
            let initials = || [Step::one(upper()), Step::one(upper() | Class::chars("9"))];
            let check = || [Step::one(digit()), Step::exactly(2, upper() | digit())];
            let [decade, month, day, year] = born();
            let [first, second] = initials();
            let [arbitrary, checks] = check();
            let together = vec![surname(), decade, month, day, year, first, second, arbitrary, checks];
            let [decade, month, day, year] = born();
            let [first, second] = initials();
            let [arbitrary, checks] = check();
            let grouped = vec![
                surname(),
                Step::separator(Class::chars(" .-")),
                decade,
                month,
                day,
                year,
                join(),
                first,
                second,
                join(),
                arbitrary,
                checks,
                Step::not_before([Step::one(Class::chars(" .-")), Step::one(digit())]),
            ];
            pattern(UK_DRIVING_LICENCE, [Step::either([together, grouped]), end()])
        },
    },
    Entry {
        kind: UK_VEHICLE_REGISTRATION,
        group: Group::Personal,
        summary: "Two capitals without `I`, `Q` and `Z`, two digits, a space or none, and three capitals without `I` and `Q`",
        source: "Driver and Vehicle Licensing Agency, INF104, section 3, the format in use since 1 September 2001: a memory tag of two letters, an age identifier of two digits and three letters at random. `I`, `Q` and `Z` stand in no memory tag, and `I` and `Q` in no registration of this format. Which tags and age identifiers are issued is not checked, and the older formats are not taken",
        matches: &[("BD51 SMR", "BD51 SMR"), ("KC45ORL.", "KC45ORL"), ("AB76 CDZ", "AB76 CDZ")],
        rejects: &["BD5 SMR", "BD51 SM", "BD51 SMRT", "bd51 smr", "BD51  SMR", "B51 SMR", "ZB51 SMR", "BD51 SQR", "IB51 SMR"],
        build: || {
            pattern(
                UK_VEHICLE_REGISTRATION,
                [
                    Step::exactly(2, Class::chars("ABCDEFGHJKLMNOPRSTUVWXY")),
                    Step::exactly(2, digit()),
                    Step::optional([text(" ")]),
                    Step::exactly(3, Class::chars("ABCDEFGHJKLMNOPRSTUVWXYZ")),
                    end(),
                ],
            )
        },
    },
    Entry {
        kind: US_ZIP_PLUS_4,
        group: Group::Personal,
        summary: "Five digits, a dash and four digits",
        source: "United States Postal Service, Domestic Mail Manual 602, section 1.8.2: five digits, a hyphen and four digits. Five digits alone are any number and are not taken",
        matches: &[("76865-6332", "76865-6332"), ("26629-4996.", "26629-4996")],
        rejects: &["76865-633", "76865-63321", "7686-6332", "76865-6332-1", "76865 6332"],
        build: || {
            pattern(
                US_ZIP_PLUS_4,
                [
                    Step::exactly(5, digit()),
                    text("-"),
                    Step::exactly(4, digit()),
                    Step::not_before([text("-"), Step::one(digit())]),
                    end(),
                ],
            )
        },
    },
    Entry {
        kind: CARD_NUMBER,
        group: Group::Finance,
        summary: "12 to 19 digits that start as the numbers of a card network do and are as many as it issues, written together or in up to five groups joined by single spaces or dashes, with the check digit the others give",
        source: "ISO/IEC 7812 for the 19 digits at the most, and the prefixes and lengths of Wikipedia, Payment card number, read on 27 November 2026: Visa (4; 13, 16 or 19 digits), Mastercard (51 to 55, 2221 to 2720; 16), American Express (34, 37; 15), Diners Club (30, 36, 38, 39; 14 to 19), Discover (6011, 644 to 649, 65; 16 to 19), JCB (3528 to 3589; 16 to 19), UnionPay (62; 16 to 19), Mir (2200 to 2204; 16 to 19) and Maestro (5018, 5020, 5038, 5893, 6304, 6759, 6761 to 6763; 12 to 19). A network changes its ranges, and the regional networks are not taken. Twelve digits or more together are the whole number: what follows a space is not a group of it. The last digit is the check digit of Luhn's formula (ISO/IEC 7812-1, annex B)",
        matches: &[
            ("4111111111111111", "4111111111111111"),
            ("4111 1111 1111 1111.", "4111 1111 1111 1111"),
            ("3782-822463-10005 x", "3782-822463-10005"),
            ("5500 0000 0000 0004,", "5500 0000 0000 0004"),
            ("6011000990139424 870", "6011000990139424"),
            ("676190764404.", "676190764404"),
        ],
        rejects: &[
            "4111 1111 1111",
            "4111111111111111x",
            "41111111111111111111",
            "4111  1111 1111 1111",
            "978-3-931911-18-8",
            "1 22 333 4444 55555",
            "1234 5678 9012 3456",
            "411111111111111",
            "0237156420121",
            "5500 0000 0000 000",
            "411111111111",
            "50209831618",
            "4111111111111112",
            "5500 0000 0000 0005",
        ],
        build: || {
            Box::new(CardNumber {
                kind: CARD_NUMBER,
                checked: true,
            })
        },
    },
    Entry {
        kind: LIKE_CARD_NUMBER,
        group: Group::Finance,
        summary: "What is written as a card number, whatever its check digit: a number somebody made up or mistyped",
        source: "The form of `CARD_NUMBER`, without the check digit of ISO/IEC 7812-1. Given after `CARD_NUMBER`, it takes what fails that check, so that no shorter number is read out of it",
        matches: &[
            ("4111111111111112", "4111111111111112"),
            ("5500 0000 0000 0005.", "5500 0000 0000 0005"),
        ],
        rejects: &["4111 1111 1111", "4111111111111112x", "1234 5678 9012 3456", "411111111111112"],
        build: || {
            Box::new(CardNumber {
                kind: LIKE_CARD_NUMBER,
                checked: false,
            })
        },
    },
    // Before `IBAN`: no country's IBAN has seventeen characters, and a
    // vehicle's number may be written as one is, check digits and all.
    Entry {
        kind: VIN,
        group: Group::Personal,
        summary: "Seventeen capitals and digits without `I`, `O` and `Q`, with a letter among them and four digits at the end",
        source: "49 CFR 565.13 and 565.15, which follow ISO 3779: seventeen characters, capitals, of the letters without `I`, `O` and `Q` and the digits, the last four numeric for every vehicle. Seventeen digits alone are any number and are not taken. The check digit at the ninth place is asked of vehicles for the United States only, and is not computed. Given before `IBAN`: seventeen such characters may pass its check, and no country's IBAN has seventeen (Wikipedia, International Bank Account Number, IBAN formats by country, read on 30 November 2026)",
        matches: &[("1FTEW1EP0LFC35936", "1FTEW1EP0LFC35936"), ("1J9RP1A36A1644345.", "1J9RP1A36A1644345"), ("WVWZZZ1JZXW000193 x", "WVWZZZ1JZXW000193"), ("JH12ABCDEFGHJ1235", "JH12ABCDEFGHJ1235"), ("JH12ABCDEFGHJ1234", "JH12ABCDEFGHJ1234")],
        rejects: &["1FTEW1EP0LFC3593", "1FTEW1EP0LFC359361", "1FTEW1EPOLFC35936", "1FTEW1EPILFC35936", "1FTEW1EPQLFC35936", "1ftew1ep0lfc35936", "1FTEW1EP0LFC3593X", "12345678901234567", "1FTEW1EP0LFC35936-1"],
        build: || {
            let letter = || Class::chars("ABCDEFGHJKLMNPRSTUVWXYZ");
            Box::new(
                Pattern::new(
                    VIN,
                    [
                        Step::exactly(13, letter() | digit()),
                        Step::exactly(4, digit()),
                        end_of_identifier(),
                    ],
                )
                .with_count(letter(), 1, 13),
            )
        },
    },
    Entry {
        kind: IBAN,
        group: Group::Finance,
        summary: "Two capital letters, two digits, and 11 to 30 capital letters and digits, together or in groups of up to four, with the check digits its other characters give",
        source: "ISO 13616 as summarised in Wikipedia, International Bank Account Number: up to 34 characters, 15 at the least, printed in groups of four. The two digits are check digits: with the first four characters moved to the end and each letter read as a number from 10 to 35, the whole number leaves 1 when divided by 97 (ISO 7064, MOD 97-10). The length each country gives its numbers is not checked",
        matches: &[
            ("GB29NWBK60161331926819", "GB29NWBK60161331926819"),
            ("GB29 NWBK 6016 1331 9268 19.", "GB29 NWBK 6016 1331 9268 19"),
            ("KZ17877780479W8988YS,", "KZ17877780479W8988YS"),
        ],
        rejects: &["GB29NWBK6016", "gb29nwbk60161331926819", "G129NWBK60161331926819", "GB29 NWBK 6016", "GB29NWBK60161331926818", "GB28 NWBK 6016 1331 9268 19"],
        build: || Box::new(iban_form(IBAN).with_check(iban_check)),
    },
    Entry {
        kind: CH_UID,
        group: Group::Finance,
        summary: "`CHE` and nine digits: together, or after a dash in three groups of three joined by full stops",
        source: "Federal Statistical Office, Allgemeines zur UID: the country's letters `CHE` and nine digits, written through (`CHE123456789`) or with a dash and full stops (`CHE-123.456.789`), and in no other way. What follows it (`MWST`, `HR`) is no part of it. The last digit is a check digit, which is not computed",
        matches: &[("CHE-123.456.788", "CHE-123.456.788"), ("CHE123456788.", "CHE123456788"), ("CHE-353.272.857 MWST", "CHE-353.272.857")],
        rejects: &["CHE-123.456.78", "CHE-123.456.7889", "CHE-123 456 788", "CHE-123456788", "CHE123.456.788", "che-123.456.788", "CHF-123.456.788", "CHE-123.456.788.1", "CHE1234567889"],
        build: || {
            pattern(
                CH_UID,
                [
                    text("CHE"),
                    Step::either([
                        vec![text("-"), digits(3), text("."), digits(3), text("."), digits(3)],
                        vec![digits(9)],
                    ]),
                    Step::not_before([text("."), Step::one(digit())]),
                    end(),
                ],
            )
        },
    },
    Entry {
        kind: ISIN,
        group: Group::Finance,
        summary: "Two capitals, nine capitals and digits with a digit among them, and the check digit they give",
        source: "ISO 6166 as summarised in Wikipedia, International Securities Identification Number: a country code, a national identifier of nine characters and a check digit, which is that of Luhn's formula over the digits, each letter read as a number from 10 to 35. The country code is not checked against ISO 3166",
        matches: &[("US0378331005", "US0378331005"), ("NL0000009165.", "NL0000009165"), ("GB00BH4HKS39 x", "GB00BH4HKS39")],
        rejects: &["US037833100", "US03783310055", "us0378331005", "US037833100A", "USABCDEFGHI5", "U50378331005", "US0378331004", "NL0000234567"],
        build: || {
            Box::new(
                Pattern::new(
                    ISIN,
                    [
                        Step::exactly(2, upper()),
                        Step::exactly(9, upper() | digit()),
                        Step::one(digit()),
                        end_of_identifier(),
                    ],
                )
                .with_count(digit(), 3, 10)
                .with_check(isin_check),
            )
        },
    },
    Entry {
        kind: LIKE_IBAN,
        group: Group::Finance,
        summary: "What is written as an IBAN, whatever its check digits: a number somebody made up or mistyped",
        source: "The form of `IBAN`, without the check of ISO 7064. Given after `IBAN`, it takes what fails that check, so that no shorter number is read out of it",
        matches: &[
            ("GB29NWBK60161331926818", "GB29NWBK60161331926818"),
            ("GB28 NWBK 6016 1331 9268 19.", "GB28 NWBK 6016 1331 9268 19"),
        ],
        rejects: &["GB29NWBK6016", "gb29nwbk60161331926818", "G129NWBK60161331926818", "GB29 NWBK 6016"],
        build: || Box::new(iban_form(LIKE_IBAN)),
    },
    Entry {
        kind: BITCOIN_ADDRESS,
        group: Group::Finance,
        summary: "`1` or `3` and 25 to 34 base58 characters, or `bc1` and 11 to 71 characters of the bech32 alphabet, in one case",
        source: "Bitcoin Wiki, Invoice address, for the 26 to 35 base58 characters; BIP 173 and BIP 350 for bech32",
        matches: &[
            ("1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa", "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa"),
            ("3dSL29y3ps7zv5AkQc5FSgCNS84S.", "3dSL29y3ps7zv5AkQc5FSgCNS84S"),
            (
                "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq",
                "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq",
            ),
            (
                "BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4.",
                "BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4",
            ),
        ],
        rejects: &[
            "1A1zP1eP5QGefi2DMPTf",
            "2A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa",
            "1A1zP1eP5QGefi2DMPTfTL5SLmv7Divf0l",
            "bc1short",
            "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdb",
            "bc1QAR0SRRR7XFKVY5L643LYDNW9RE59GTZZWF5MDQ",
        ],
        build: || {
            let base58 =
                Class::chars("123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz");
            pattern(
                BITCOIN_ADDRESS,
                [
                    Step::either([
                        vec![Step::one(Class::chars("13")), Step::between(25, 34, base58)],
                        vec![
                            text("bc1"),
                            Step::between(11, 71, Class::chars(BECH32)),
                        ],
                        vec![
                            text("BC1"),
                            Step::between(11, 71, Class::chars(&BECH32.to_uppercase())),
                        ],
                    ]),
                    end(),
                ],
            )
        },
    },
    Entry {
        kind: CASHTAG,
        group: Group::Finance,
        summary: "`$` and one to six capital letters, then a full stop or an underscore and one or two more, or not",
        source: "twitter-text, the cashtag rule. Twitter takes any case; capitals alone are taken here, since `$path` is more often a variable",
        matches: &[("$AAPL", "$AAPL"), ("$T,", "$T"), ("$BRK.A", "$BRK.A"), ("$GOOGL.", "$GOOGL")],
        rejects: &["$5", "$aapl", "$TOOLONG", "$AAPL1", "$BRK.ABC"],
        build: || {
            pattern(
                CASHTAG,
                [
                    text("$"),
                    Step::between(1, 6, upper()),
                    Step::optional([Step::one(Class::chars("._")), Step::between(1, 2, upper())]),
                    end_of_identifier(),
                ],
            )
        },
    },
    Entry {
        kind: COORDINATES,
        group: Group::Personal,
        summary: "A latitude up to 90 and a longitude up to 180 in decimal degrees with a comma between them: in square brackets, with four or more decimals each, or each with the letter of its hemisphere after it",
        source: "ISO 6709, decimal degrees, and its annex on how a person reads them: the degree sign and `N`, `S`, `E` or `W` after the number. The brackets, the count of decimals and the letters are what sets a pair apart from two numbers",
        matches: &[
            ("[39.6601,-36.8189]", "[39.6601,-36.8189]"),
            ("[43.6,75.94]", "[43.6,75.94]"),
            ("40.7128, -74.0060.", "40.7128, -74.0060"),
            ("51.1214° N, 0.1593° E.", "51.1214° N, 0.1593° E"),
            ("50.40°N, 30.52°E x", "50.40°N, 30.52°E"),
            ("40.7 N, 74.0 W", "40.7 N, 74.0 W"),
        ],
        rejects: &[
            "3.14, 2.72",
            "[39.6601,-36.8189",
            "40.7128,-74.00",
            "1234.5678, 1.2345",
            "91.0000, 10.0000",
            "10.0000, 181.0000",
            "51.1214° N, 0.1593° N",
            "51.1214° E, 0.1593° N",
            "51.1214° N, 0.1593° East",
            "95.1 N, 74.0 W",
        ],
        build: || {
            let pair = |fraction| {
                let [a, b, c, d] = degrees(90, fraction);
                let [e, f, g, h] = degrees(180, fraction);
                vec![a, b, c, d, text(","), Step::optional([text(" ")]), e, f, g, h]
            };
            let mut bracketed = vec![text("[")];
            bracketed.extend(pair(1));
            bracketed.push(text("]"));
            let mut bare = pair(4);
            bare.push(Step::not(digit()));
            let lettered = |most, letters: &'static str| {
                let [_, whole, point, decimals] = degrees(most, 1);
                [
                    whole,
                    point,
                    decimals,
                    Step::optional([text("°")]),
                    Step::optional([text(" ")]),
                    Step::one(Class::chars(letters)),
                ]
            };
            let mut compass = Vec::from(lettered(90, "NS"));
            compass.extend([text(","), Step::optional([text(" ")])]);
            compass.extend(lettered(180, "EW"));
            compass.push(end());
            pattern(COORDINATES, [Step::either([bracketed, bare, compass])])
        },
    },
    Entry {
        kind: RU_MOBILE_NUMBER,
        group: Group::Personal,
        summary: "`8`, a code of three digits that starts with `9`, in round brackets or not, and seven digits in groups of three, two and two, with single spaces or dashes between the parts or none",
        source: "The Russian system and plan of numbering (order 142 of the Ministry of Information Technologies and Communications, 2006): the prefix `8` for a call inside the country, a code `9XX` for the mobile networks and a subscriber's number of seven digits. The groups of three, two and two are usage. With `+7` for the `8` it is a `PHONE_NUMBER`. The codes of regions are not taken: `8` and ten digits are any number",
        matches: &[("8 916 777 55 44", "8 916 777 55 44"), ("8 (916) 777-55-44.", "8 (916) 777-55-44"), ("89167775544 x", "89167775544"), ("8-916-777-55-44", "8-916-777-55-44")],
        rejects: &["8 816 777 55 44", "8 916 777 55 4", "8 916 777 55 445", "7 916 777 55 44", "8 916  777 55 44", "8 (916 777 55 44", "891677755441"],
        build: || {
            let gap = || Step::optional([Step::one(Class::chars(" -"))]);
            pattern(
                RU_MOBILE_NUMBER,
                [
                    text("8"),
                    gap(),
                    Step::either([
                        vec![text("(9"), digits(2), text(")")],
                        vec![text("9"), digits(2)],
                    ]),
                    gap(),
                    digits(3),
                    gap(),
                    digits(2),
                    gap(),
                    digits(2),
                    end(),
                ],
            )
        },
    },
    // National numbers of a person. Those of digits alone come last, the
    // longer and the more closely checked first: what a shape and one check
    // digit say, any number says one time in ten.
    Entry {
        kind: ES_NIE,
        group: Group::Personal,
        summary: "`X`, `Y` or `Z`, seven digits and the check letter they give, with a dash after the first letter and before the last or not",
        source: "Ministerio del Interior, as summarised in Wikipedia, Número de identidad de extranjero: the letter stands for 0, 1 or 2, and the check letter is that of the DNI over the eight digits so read. The dashes are usage (checked against python-stdnum 2.2)",
        matches: &[("Z0030463Q", "Z0030463Q"), ("X-0729198-Y.", "X-0729198-Y")],
        rejects: &["Z0030463R", "W0030463Q", "Z003046Q", "z0030463q", "Z00304631Q"],
        build: || {
            checked(
                ES_NIE,
                [
                    Step::one(Class::chars("XYZ")),
                    dash(),
                    digits(7),
                    dash(),
                    Step::one(Class::chars(DNI_LETTERS)),
                    end(),
                ],
                es_nie_check,
            )
        },
    },
    Entry {
        kind: ES_DNI,
        group: Group::Personal,
        summary: "Eight digits and the check letter they give, with a dash between them or not",
        source: "Real Decreto 1553/2005, article 11, as summarised in Wikipedia, National identification number, Spain: `00000000-A`, the letter being that at the place of the number modulo 23 in `TRWAGMYFPDXBNJZSQVHLCKE` (checked against python-stdnum 2.2)",
        matches: &[("55150587Z", "55150587Z"), ("44834782-P,", "44834782-P")],
        rejects: &["55150587A", "5515058Z", "551505871Z", "55150587z", "55150587ZZ"],
        build: || {
            checked(
                ES_DNI,
                [
                    digits(8),
                    dash(),
                    Step::one(Class::chars(DNI_LETTERS)),
                    end(),
                ],
                es_dni_check,
            )
        },
    },
    Entry {
        kind: IT_CODICE_FISCALE,
        group: Group::Personal,
        summary: "Six capitals, two digits of a year, the letter of a month, two digits of a day, a capital and three digits of a place, and the check letter they give",
        source: "Decreto ministeriale 23 dicembre 1976, as summarised in Wikipedia, Codice fiscale: sixteen characters, the month one of `ABCDEHLMPRST`, the day with 40 added for a woman, and a check letter from the sum of the characters at odd and even places modulo 26. A digit may be one of `LMNPQRSTUV` where two persons would share a code. The code of eleven digits of a company is not taken (checked against python-stdnum 2.2)",
        matches: &[("SLTSRT91B03K320B", "SLTSRT91B03K320B"), ("PFTBPD61A52H405H.", "PFTBPD61A52H405H")],
        rejects: &["SLTSRT91B03K320C", "SLTSRT91F03K320B", "SLTSRT91B03K320", "sltsrt91b03k320b", "SLTSRT91B03K320BX", "SLTSRT91B33K320Z"],
        build: || {
            let omocodia = || digit() | Class::chars("LMNPQRSTUV");
            checked(
                IT_CODICE_FISCALE,
                [
                    Step::exactly(6, upper()),
                    Step::exactly(2, omocodia()),
                    Step::one(Class::chars(CF_MONTHS)),
                    Step::exactly(2, omocodia()),
                    Step::one(upper()),
                    Step::exactly(3, omocodia()),
                    Step::one(upper()),
                    end(),
                ],
                it_cf_check,
            )
        },
    },
    Entry {
        kind: FI_HETU,
        group: Group::Personal,
        summary: "Six digits of a date of birth, a sign of the century, three digits and the check character they give",
        source: "Digital and Population Data Services Agency, as summarised in Wikipedia, National identification number, Finland: `DDMMYYCZZZQ`, the century sign one of `+`, `-`, `U` to `Y` and `A` to `F`, the individual number 002 to 899, and the check character at the place of `DDMMYYZZZ` modulo 31 in `0123456789ABCDEFHJKLMNPRSTUVWXY` (checked against python-stdnum 2.2)",
        matches: &[("131052-308T", "131052-308T"), ("161270-586Y.", "161270-586Y")],
        rejects: &["131052-308U", "310252-308Y", "131052-000T", "131052G308T", "131052-308TT", "131052-9085"],
        build: || {
            checked(
                FI_HETU,
                [
                    digits(6),
                    Step::one(Class::chars("+-ABCDEFUVWXY")),
                    digits(3),
                    Step::one(Class::chars(HETU_CHECKS)),
                    end(),
                ],
                fi_hetu_check,
            )
        },
    },
    Entry {
        kind: SE_PERSONNUMMER,
        group: Group::Personal,
        summary: "Six or eight digits of a date of birth, a dash or a plus, three digits and the check digit they give",
        source: "Skatteverket, as summarised in Wikipedia, Personal identity number (Sweden): `YYMMDD-NNGC`, a plus for the dash from the age of 100, the year in four digits where a register writes it so, 60 added to the day for a coordination number, and the check digit of Luhn's formula over the ten digits. Written with nothing between its parts it is any number of ten digits and is not taken (checked against python-stdnum 2.2)",
        matches: &[("821024-0084", "821024-0084"), ("19720617-7474,", "19720617-7474"), ("480420+9049", "480420+9049")],
        rejects: &["821024-0085", "821324-0084", "821024 0084", "8210240084", "821024-00841", "821024-0084-1"],
        build: || {
            checked(
                SE_PERSONNUMMER,
                [
                    Step::either([[digits(8)], [digits(6)]]),
                    Step::one(Class::chars("-+")),
                    digits(4),
                    alone(),
                    end(),
                ],
                se_check,
            )
        },
    },
    Entry {
        kind: DK_CPR,
        group: Group::Personal,
        summary: "Six digits of a date of birth, a dash and four digits",
        source: "CPR-kontoret, as summarised in Wikipedia, Personal identification number (Denmark): `DDMMYY-SSSS`. The check digit of modulus 11 is not asked: numbers without it are issued since 2007. Nor is the century the seventh digit says: a date that is still to come is not refused. Without the dash it is any number of ten digits and is not taken (its date checked against python-stdnum 2.2)",
        matches: &[("160174-8515", "160174-8515"), ("120978-1032.", "120978-1032")],
        rejects: &["320174-8515", "161374-8515", "160174-851", "1601748515", "160174-85151", "160174-8515-2"],
        build: || {
            checked(
                DK_CPR,
                [
                    digits(6),
                    text("-"),
                    digits(4),
                    alone(),
                    end(),
                ],
                dk_check,
            )
        },
    },
    Entry {
        kind: CZ_RODNE_CISLO,
        group: Group::Personal,
        summary: "Six digits of a date of birth, a slash and three or four digits; with four, the number is one that eleven divides",
        source: "Zákon č. 133/2000 Sb., § 13, as summarised in Wikipedia, National identification number, Czech Republic: `YYMMDD/SSSC`, 50 added to the month for a woman and 20 where the numbers of a day ran out, and three digits after the slash for a person born before 1954, whose year is so none from 54 to 79. The first nine digits modulo 11, and 0 for 10, are the last. Without the slash it is any number and is not taken (checked against python-stdnum 2.2)",
        matches: &[("676107/4188", "676107/4188"), ("590405/8765.", "590405/8765"), ("476205/047 x", "476205/047")],
        rejects: &["676107/4189", "671307/4188", "676132/4188", "676107/418", "6761074188", "676107/41881", "67610/4188"],
        build: || {
            checked(
                CZ_RODNE_CISLO,
                [
                    digits(6),
                    text("/"),
                    Step::between(3, 4, digit()),
                    alone(),
                    end(),
                ],
                cz_check,
            )
        },
    },
    Entry {
        kind: RU_SNILS,
        group: Group::Personal,
        summary: "Digits in three groups of three joined by dashes, a space or a dash, and the two check digits they give",
        source: "Pension Fund of the Russian Federation, as summarised in Wikipedia, Контрольное число, СНИЛС: `XXX-XXX-XXX YY`, the check number being the sum of the nine digits, each times its place counted from the right, modulo 101, and 00 for 100. Written as eleven digits together it is any number and is not taken",
        matches: &[("112-233-445 95", "112-233-445 95"), ("160-956-978 07.", "160-956-978 07"), ("471-893-250-18", "471-893-250-18")],
        rejects: &["112-233-445 96", "112-233-445", "112 233 445 95", "11223344595", "112-233-445 951"],
        build: || {
            checked(
                RU_SNILS,
                [
                    digits(3),
                    text("-"),
                    digits(3),
                    text("-"),
                    digits(3),
                    Step::one(Class::chars(" -")),
                    digits(2),
                    alone(),
                    end(),
                ],
                ru_snils_check,
            )
        },
    },
    Entry {
        kind: US_ITIN,
        group: Group::Personal,
        summary: "`9` and two digits, a dash, two digits from 50 to 65, 70 to 88, 90 to 92 or 94 to 99, a dash and four digits",
        source: "Internal Revenue Service, Individual Taxpayer Identification Number: nine digits written as a social security number is, which start with 9 and have a fourth and fifth digit from 50 to 65, 70 to 88, 90 to 92 or 94 to 99 (IRS Publication 1915, as summarised in Wikipedia, Individual Taxpayer Identification Number). The service has widened the ranges and may again",
        matches: &[("972-78-4468", "972-78-4468"), ("950-78-7835.", "950-78-7835"), ("912-50-1234", "912-50-1234")],
        rejects: &["972-68-4468", "872-78-4468", "972-89-4468", "972-93-4468", "972-49-4468", "972784468", "972-78-44681", "972-78-4468-1"],
        build: || {
            checked(
                US_ITIN,
                [
                    text("9"),
                    digits(2),
                    text("-"),
                    digits(2),
                    text("-"),
                    digits(4),
                    alone(),
                    end(),
                ],
                us_itin_check,
            )
        },
    },
    Entry {
        kind: RO_CNP,
        group: Group::Personal,
        summary: "Thirteen digits: one from 1 to 9, six of a date of birth, two of a county, three, and the check digit they give",
        source: "Legea nr. 119/1996, as summarised in Wikipedia, National identification number, Romania: the digits times those of `279146358279`, summed, modulo 11, and 1 for 10, are the last. The county is not checked (checked against python-stdnum 2.2)",
        matches: &[("1800101221144", "1800101221144"), ("1610814352331.", "1610814352331")],
        rejects: &["1800101221145", "0800101221144", "1801301221144", "180010122114", "18001012211441"],
        build: || {
            checked(
                RO_CNP,
                [
                    Step::one(Class::range('1', '9')),
                    digits(12),
                    alone(),
                    end(),
                ],
                ro_cnp_check,
            )
        },
    },
    Entry {
        kind: RU_INN,
        group: Group::Personal,
        summary: "Twelve digits, of which the last two are the check digits the others give",
        source: "Federal Tax Service, order ММВ-7-6/435@ (2012), as summarised in python-stdnum 2.2, ru.inn: the first ten digits times 7, 2, 4, 10, 3, 5, 9, 4, 6 and 8, summed, modulo 11 and then 10, are the eleventh, and the first eleven times 3 and the same weights the twelfth. The number of ten digits of a company is not taken",
        matches: &[("123456789047", "123456789047"), ("422139244472,", "422139244472")],
        rejects: &["123456789037", "12345678904", "1234567890471", "1234567894"],
        build: || {
            checked(
                RU_INN,
                [
                    digits(12),
                    alone(),
                    end(),
                ],
                ru_inn_check,
            )
        },
    },
    Entry {
        kind: NO_FODSELSNUMMER,
        group: Group::Personal,
        summary: "Eleven digits, six of a date of birth and five, together or with a space between the two, of which the last two are the check digits the others give",
        source: "Skatteetaten, as summarised in Wikipedia, National identification number, Norway: `DDMMYY`, an individual number of three digits and two check digits, each from a weighted sum modulo 11. The individual number is in the range its year of birth has, and 40 is added to the day of a D-number and to the month of an H-number (checked against python-stdnum 2.2)",
        matches: &[("22128939605", "22128939605"), ("140548 25464.", "140548 25464")],
        rejects: &["22128939606", "32128939605", "22138939605", "2212893960", "221289396051"],
        build: || {
            checked(
                NO_FODSELSNUMMER,
                [
                    digits(6),
                    Step::optional([text(" ")]),
                    digits(5),
                    alone(),
                    end(),
                ],
                no_check,
            )
        },
    },
    Entry {
        kind: PL_PESEL,
        group: Group::Personal,
        summary: "Eleven digits: six of a date of birth, with the century in the month, four, and the check digit they give",
        source: "Ustawa o ewidencji ludności, as summarised in Wikipedia, PESEL: `YYMMDDZZZXQ`, 20, 40, 60 or 80 added to the month for the century, and a check digit from the digits times 1, 3, 7, 9 in turn (checked against python-stdnum 2.2)",
        matches: &[("44051401359", "44051401359"), ("86040925590.", "86040925590")],
        rejects: &["44051401358", "44131401359", "44053201359", "4405140135", "440514013591"],
        build: || {
            checked(
                PL_PESEL,
                [
                    digits(11),
                    alone(),
                    end(),
                ],
                pl_pesel_check,
            )
        },
    },
    Entry {
        kind: GR_AMKA,
        group: Group::Personal,
        summary: "Eleven digits: six of a date of birth, four, and the check digit they give",
        source: "ΗΔΙΚΑ, What is AMKA: `DDMMYY`, a serial number of four digits and a check digit, which is that of Luhn's formula (checked against python-stdnum 2.2)",
        matches: &[("12059363825", "12059363825"), ("02127244123,", "02127244123")],
        rejects: &["12059363826", "32059363825", "12139363825", "1205936382", "120593638251"],
        build: || {
            checked(
                GR_AMKA,
                [
                    digits(11),
                    alone(),
                    end(),
                ],
                gr_amka_check,
            )
        },
    },
    Entry {
        kind: BR_CPF,
        group: Group::Personal,
        summary: "Eleven digits, together or as three groups of three joined by full stops, a dash and two, of which the last two are the check digits the others give",
        source: "Receita Federal, as summarised in Wikipedia, Cadastro de Pessoas Físicas: `000.000.000-00`, each check digit from a weighted sum modulo 11 (checked against python-stdnum 2.2)",
        matches: &[("682.300.412-61", "682.300.412-61"), ("38655008036.", "38655008036")],
        rejects: &["682.300.412-62", "682.300.412.61", "682.300.41-261", "3865500803", "386550080361"],
        build: || {
            checked(
                BR_CPF,
                [
                    Step::either([vec![digits(3), text("."), digits(3), text("."), digits(3), text("-"), digits(2)], vec![digits(11)]]),
                    alone(),
                    end(),
                ],
                br_cpf_check,
            )
        },
    },
    Entry {
        kind: TR_KIMLIK,
        group: Group::Personal,
        summary: "Eleven digits, the first no zero, of which the last two are the check digits the others give",
        source: "Nüfus ve Vatandaşlık İşleri Genel Müdürlüğü, as summarised in Wikipedia, Turkish Identification Number: eleven digits with two trailing check digits (checked against python-stdnum 2.2, tr.tckimlik)",
        matches: &[("94619245044", "94619245044"), ("63065525024.", "63065525024")],
        rejects: &["94619245045", "04619245044", "9461924504", "946192450441"],
        build: || {
            checked(
                TR_KIMLIK,
                [
                    Step::one(Class::range('1', '9')),
                    digits(10),
                    alone(),
                    end(),
                ],
                tr_kimlik_check,
            )
        },
    },
    Entry {
        kind: DE_STEUER_ID,
        group: Group::Personal,
        summary: "Eleven digits, the first no zero, together or in groups of two, three, three and three with spaces, of which one digit stands twice or three times among the first ten and the last is the check digit they give",
        source: "§ 139b Abgabenordnung and the Bundeszentralamt für Steuern, as summarised in Wikipedia, Steuerliche Identifikationsnummer: among the first ten digits exactly one stands twice or three times, and the eleventh is the check digit of ISO 7064, MOD 11,10. The groups are how the office prints it (checked against python-stdnum 2.2)",
        matches: &[("51407825691", "51407825691"), ("47 194 360 424.", "47 194 360 424")],
        rejects: &["51407825692", "01407825691", "5140782569", "514078256911", "12345678903"],
        build: || {
            checked(
                DE_STEUER_ID,
                [
                    Step::not_before([text("0")]),
                    Step::either([vec![digits(11)], vec![digits(2), text(" "), digits(3), text(" "), digits(3), text(" "), digits(3)]]),
                    alone(),
                    end(),
                ],
                de_steuer_id_check,
            )
        },
    },
    Entry {
        kind: HU_ADOAZONOSITO,
        group: Group::Personal,
        summary: "`8` and nine digits, of which the last is the check digit the others give",
        source: "1996. évi XX. törvény, as summarised in Wikipedia, Adóazonosító jel: ten digits, the first an 8 for a private person, five for the day of birth counted from 1867 and three of a serial number; the digits, each times its place, summed, modulo 11 are the tenth",
        matches: &[("8989180333", "8989180333"), ("8733979723.", "8733979723")],
        rejects: &["8989180334", "7989180333", "898918033", "89891803331"],
        build: || {
            checked(
                HU_ADOAZONOSITO,
                [
                    text("8"),
                    digits(9),
                    alone(),
                    end(),
                ],
                hu_check,
            )
        },
    },
    Entry {
        kind: UA_RNOKPP,
        group: Group::Personal,
        summary: "Ten digits, of which the last is the check digit the others give",
        source: "Law of Ukraine 320/94-ВР, as summarised in Wikipedia, РНОКПП: ten digits, five for the day of birth counted from 1900, four of a serial number and a check digit from the digits times -1, 5, 7, 9, 4, 6, 10, 5 and 7, summed, modulo 11 and then 10 (checked against python-stdnum 2.2)",
        matches: &[("2352772645", "2352772645"), ("3308323456.", "3308323456")],
        rejects: &["2352772646", "235277264", "23527726451"],
        build: || {
            checked(
                UA_RNOKPP,
                [
                    digits(10),
                    alone(),
                    end(),
                ],
                ua_check,
            )
        },
    },
    Entry {
        kind: GB_NHS,
        group: Group::Personal,
        summary: "Ten digits, together or in groups of three, three and four with spaces, of which the last is the check digit the others give",
        source: "NHS England, NHS number, as summarised in Wikipedia, NHS number: ten digits shown as `3 3 4`, the tenth a check digit of modulus 11 over the first nine times 10 down to 2; a number whose check would be 10 is not issued (checked against python-stdnum 2.2)",
        matches: &[("7860417804", "7860417804"), ("128 159 8763.", "128 159 8763")],
        rejects: &["7860417805", "786041780", "78604178041", "786 0417 804"],
        build: || {
            checked(
                GB_NHS,
                [
                    Step::either([vec![digits(3), text(" "), digits(3), text(" "), digits(4)], vec![digits(10)]]),
                    alone(),
                    end(),
                ],
                gb_nhs_check,
            )
        },
    },
    Entry {
        kind: NL_BSN,
        group: Group::Personal,
        summary: "Nine digits, of which the last is the check digit the others give",
        source: "Wet algemene bepalingen burgerservicenummer, as summarised in Wikipedia, Burgerservicenummer: nine digits that pass the elfproef, the first eight times 9 down to 2 less the ninth being one that eleven divides. A number written with eight digits, its first zero left out, is not taken (checked against python-stdnum 2.2)",
        matches: &[("782987928", "782987928"), ("607431155.", "607431155")],
        rejects: &["782987929", "78298792", "7829879281", "000000000"],
        build: || {
            checked(
                NL_BSN,
                [
                    digits(9),
                    alone(),
                    end(),
                ],
                nl_bsn_check,
            )
        },
    },
    Entry {
        kind: PT_NIF,
        group: Group::Personal,
        summary: "Nine digits, the first no zero, of which the last is the check digit the others give",
        source: "Decreto-Lei n.º 14/2013, as summarised in python-stdnum 2.2, pt.nif: nine digits, the first eight times 9 down to 2, summed, give the ninth by modulus 11. What the first digit says of the taxpayer is not checked",
        matches: &[("158695356", "158695356"), ("501964843.", "501964843")],
        rejects: &["158695357", "058695356", "15869535", "1586953561"],
        build: || {
            checked(
                PT_NIF,
                [
                    Step::one(Class::range('1', '9')),
                    digits(8),
                    alone(),
                    end(),
                ],
                pt_nif_check,
            )
        },
    },
    Entry {
        kind: IL_ID,
        group: Group::Personal,
        summary: "Nine digits, of which the last is the check digit the others give",
        source: "Population and Immigration Authority, as summarised in Wikipedia, National identification number, Israel: a prefix of one digit, seven digits and a check digit, which is that of Luhn's formula. A number written with fewer digits, its first zeros left out, is not taken (checked against python-stdnum 2.2)",
        matches: &[("609234133", "609234133"), ("659658637.", "659658637")],
        rejects: &["609234134", "60923413", "6092341331", "000000000"],
        build: || {
            checked(
                IL_ID,
                [
                    digits(9),
                    alone(),
                    end(),
                ],
                il_id_check,
            )
        },
    },
    Entry {
        kind: GR_AFM,
        group: Group::Personal,
        summary: "Nine digits, of which the last is the check digit the others give",
        source: "Ανεξάρτητη Αρχή Δημοσίων Εσόδων, as summarised in python-stdnum 2.2, gr.vat: nine digits, the first eight each times a power of two from 256 down to 2, summed, modulo 11 and then 10, are the ninth",
        matches: &[("692332159", "692332159"), ("094259216.", "094259216")],
        rejects: &["692332150", "69233215", "6923321591", "000000000"],
        build: || {
            checked(
                GR_AFM,
                [
                    digits(9),
                    alone(),
                    end(),
                ],
                gr_afm_check,
            )
        },
    },
    Entry {
        kind: PHONE_NUMBER,
        group: Group::Personal,
        summary: "7 to 15 digits after a `+` or after an area code in brackets, or 9 to 15 in groups joined by dashes or full stops, and an extension of two to five digits after `ext`, `ext.`, `extension` or `x`, or none",
        source: "ITU-T E.164 for the 15 digits at the most, and E.123, section 2.7, for an extension: the word for it or its short form after the number, and then its digits. The grouping is usage, not a standard, and so is `x`",
        matches: &[
            ("+1 (555) 010-9999", "+1 (555) 010-9999"),
            ("+44 20 7946 0958.", "+44 20 7946 0958"),
            ("+543.242-863.5663", "+543.242-863.5663"),
            ("(541) 893-1940", "(541) 893-1940"),
            ("(541)-8931940", "(541)-8931940"),
            ("555-010-9999", "555-010-9999"),
            ("03.3122.2995", "03.3122.2995"),
            ("0178 67860239 x", "0178 67860239"),
            ("+869 90-680.6120: or", "+869 90-680.6120"),
            ("226-492-2074 x082.", "226-492-2074 x082"),
            ("+1 202 555 0137 ext 11037,", "+1 202 555 0137 ext 11037"),
            ("+1-587-756-7808 ext. 627 a", "+1-587-756-7808 ext. 627"),
            ("555-010-9999, extension 12", "555-010-9999, extension 12"),
            ("555-010-9999 ext 1", "555-010-9999"),
            ("555-010-9999 x082a", "555-010-9999"),
            ("555-010-9999 extra 12", "555-010-9999"),
        ],
        rejects: &[
            "+1 555",
            "(541)",
            "17.02.2009",
            "2009-02-17",
            "1,000.50",
            "12345.6789",
            "01.02.2009 10:30",
            "+1234567890123456",
            "192.168.1.20",
            "(2009) and",
            "555-010-9999/2",
        ],
        build: || Box::new(PhoneNumber),
    },
    // Text.
    Entry {
        kind: ORDINAL,
        group: Group::Text,
        summary: "Digits and `st`, `nd`, `rd` or `th`, unless a month name follows",
        source: "English usage",
        matches: &[("1st", "1st"), ("22nd place", "22nd"), ("103RD.", "103RD")],
        rejects: &["1", "st", "1sts", "17th Feb 2009", "3rd, May 2009", "12345th"],
        build: || {
            pattern(
                ORDINAL,
                [
                    Step::between(1, 4, digit()),
                    Step::words(Trie::from_words_in_common_cases(["st", "nd", "rd", "th"])),
                    end(),
                    // A date takes a day with its ending.
                    Step::not_before([
                        Step::between(0, 3, Class::chars(" ,.-_/")),
                        Step::words(Trie::from_words_in_common_cases(MONTH_NAMES)),
                    ]),
                ],
            )
        },
    },
    Entry {
        kind: FRACTION,
        group: Group::Text,
        summary: "Two numbers of up to three digits, neither starting with a zero, with a slash between them",
        source: "English usage",
        matches: &[("3/4", "3/4"), ("1/20.", "1/20"), ("24/7 support", "24/7")],
        rejects: &["17/02/2009", "1/", "/2", "1/2a", "1234/5", "682/02", "01/2"],
        build: || {
            pattern(
                FRACTION,
                [
                    Step::one(Class::range('1', '9')),
                    Step::between(0, 2, digit()),
                    text("/"),
                    Step::one(Class::range('1', '9')),
                    Step::between(0, 2, digit()),
                    end(),
                    Step::not_before([text("/")]),
                ],
            )
        },
    },
    Entry {
        kind: DURATION,
        group: Group::Text,
        summary: "A number and a unit of time, with a space between them or not: `90 minutes`, `5ms`, `2 hrs`",
        source: "English usage, and the SI symbols `s`, `ms`, `min` and `h`",
        matches: &[
            ("90 minutes", "90 minutes"),
            ("5ms", "5ms"),
            ("2.5 hrs.", "2.5 hrs"),
            ("85 years old", "85 years"),
            ("1 Day", "1 Day"),
            ("30s", "30s"),
            ("2h.", "2h"),
        ],
        rejects: &["5 m", "5 May", "5 mins2", "minutes", "5  minutes", "2008 s", "22 h"],
        build: || {
            let mut units = Trie::from_words_in_common_cases([
                "second", "seconds", "minute", "minutes", "hour", "hours", "day", "days", "week",
                "weeks", "month", "months", "year", "years",
            ]);
            for unit in ["ms", "sec", "secs", "min", "mins", "hr", "hrs", "yr", "yrs"] {
                units.insert(unit);
            }
            let [a, b] = amount();
            pattern(
                DURATION,
                [
                    a,
                    b,
                    // A unit of one letter stands against its number:
                    // after a space it is too often something else.
                    Step::either([
                        vec![Step::optional([text(" ")]), Step::words(units)],
                        vec![words(&["s", "h"])],
                    ]),
                    end(),
                ],
            )
        },
    },
    Entry {
        kind: MEASUREMENT,
        group: Group::Text,
        summary: "A number and a unit of length, mass, volume, speed, temperature, data, power or frequency",
        source: "The SI Brochure for the metric symbols; English usage for the names and the other units",
        matches: &[
            ("5 km", "5 km"),
            ("162cm", "162cm"),
            ("1,000.5 kg.", "1,000.5 kg"),
            ("100 km/h", "100 km/h"),
            ("37.5 °C", "37.5 °C"),
            ("16 GB of", "16 GB"),
            ("111 centimeters", "111 centimeters"),
        ],
        rejects: &["5", "km", "5 kms", "5 kmx", "5 in", "5 USD"],
        build: || {
            let mut units = Trie::from_words_in_common_cases([
                "millimeter", "millimeters", "millimetre", "millimetres", "centimeter",
                "centimeters", "centimetre", "centimetres", "meter", "meters", "metre", "metres",
                "kilometer", "kilometers", "kilometre", "kilometres", "inch", "inches", "foot",
                "feet", "yard", "yards", "mile", "miles", "gram", "grams", "kilogram",
                "kilograms", "pound", "pounds", "ounce", "ounces", "liter", "liters", "litre",
                "litres", "milliliter", "milliliters", "millilitre", "millilitres", "byte",
                "bytes", "watt", "watts", "hertz",
            ]);
            for unit in [
                "mm", "cm", "m", "km", "ft", "yd", "mi", "mg", "g", "kg", "lb", "lbs", "oz", "ml",
                "mL", "L", "km/h", "kph", "mph", "m/s", "°C", "°F", "KB", "kB", "MB", "GB", "TB",
                "PB", "kW", "MW", "GW", "kWh", "MWh", "Hz", "kHz", "MHz", "GHz", "px", "dB",
            ] {
                units.insert(unit);
            }
            let [a, b] = amount();
            pattern(
                MEASUREMENT,
                [a, b, Step::optional([text(" ")]), Step::words(units), end()],
            )
        },
    },
    Entry {
        kind: ABBREVIATION,
        group: Group::Text,
        summary: "Two to six single letters, each with a full stop after it",
        source: "English usage",
        matches: &[("e.g.", "e.g."), ("U.S.A. and", "U.S.A."), ("i.e., that", "i.e.")],
        rejects: &["e.g", "eg.", "a.", "e.g.x", "a.b@c.de", "x.y.z@example.com"],
        build: || {
            let letter = || [Step::one(Class::letter()), text(".")];
            let [a, b] = letter();
            let [c, d] = letter();
            pattern(
                ABBREVIATION,
                [a, b, c, d, Step::repeat(4, letter()), end()],
            )
        },
    },
    Entry {
        kind: EMOTICON,
        group: Group::Text,
        summary: "A face or a heart made of marks: `:-)`, `;)`, `:D`, `<3`, `^_^`",
        source: "Wikipedia, List of emoticons, the Western ones",
        matches: &[(":-)", ":-)"), (":) ok", ":)"), (":D", ":D"), ("<3", "<3"), ("^_^.", "^_^")],
        // Marks that markdown, code and ratios are written with are left
        // out: `:*`, `:|`, `=(`, `:3`.
        rejects: &[":", ":Data", ":p5", "<", "^", ":*", ":|", "=(", ":3"],
        build: || {
            pattern(
                EMOTICON,
                [
                    words(&[
                        ":-)", ":)", ":-(", ":(", ";-)", ";)", ":-D", ":D", ":-P", ":P", ":-p",
                        ":p", ":'(", ":-O", ":-o", "<3", "</3", "^_^", "-_-", ">:(",
                    ]),
                    end(),
                ],
            )
        },
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Lexer;

    #[test]
    fn every_matcher_does_what_its_entry_says() {
        for entry in entries() {
            let matcher = entry.matcher();
            assert_eq!(matcher.kind(), entry.kind);
            assert!(!entry.matches.is_empty(), "{} has no example", entry.kind);
            assert!(!entry.rejects.is_empty(), "{} refuses nothing", entry.kind);
            for (text, token) in entry.matches {
                assert_eq!(
                    matcher.match_prefix(text),
                    Some(*token),
                    "{}: {text:?}",
                    entry.kind
                );
            }
            for text in entry.rejects {
                assert_eq!(matcher.match_prefix(text), None, "{}: {text:?}", entry.kind);
            }
        }
    }

    /// In a lexer, in the order of the catalog, every example is a token
    /// of its kind: no matcher before it takes its text.
    #[test]
    fn every_example_is_a_token_of_its_kind_with_the_whole_catalog() {
        let lexer = Lexer::with(all()).unwrap();
        for entry in entries() {
            for (text, token) in entry.matches {
                let first = lexer.tokens(text).next().expect("a token");
                assert_eq!((first.kind, first.text), (entry.kind, *token), "{text:?}");
            }
        }
    }

    #[test]
    fn kinds_are_distinct_and_found_by_name_and_by_group() {
        let kinds: Vec<_> = entries().iter().map(|entry| entry.kind).collect();
        for (index, kind) in kinds.iter().enumerate() {
            assert!(!kinds[..index].contains(kind), "{kind} twice");
            assert_eq!(named(kind).map(|matcher| matcher.kind()), Some(*kind));
        }
        assert!(named("WORD").is_none());
        let grouped: usize = Group::ALL.iter().map(|&g| group(g).len()).sum();
        assert_eq!(grouped, kinds.len());
        assert_eq!(all().len(), kinds.len());
        for of in Group::ALL {
            assert!(!group(of).is_empty(), "{} is empty", of.name());
        }
    }

    /// The table of the README has a row for every matcher, with its
    /// group, its summary and its first example, in the order of the
    /// groups.
    #[test]
    fn the_readme_lists_the_catalog() {
        let readme = include_str!("../../README.md");
        let mut rows = Vec::new();
        for of in Group::ALL {
            for entry in entries().iter().filter(|entry| entry.group == of) {
                let example = entry.matches[0].1.replace('|', "\\|");
                rows.push(format!(
                    "| `{}` | {} | {} | `{example}` |",
                    entry.kind,
                    of.name(),
                    entry.summary
                ));
            }
        }
        assert!(
            readme.contains(&rows.join("\n")),
            "the catalog table of the README is not:\n{}",
            rows.join("\n")
        );
    }

    /// `docs/catalog.md` has a row for every matcher with its source, in
    /// the order of the catalog.
    #[test]
    fn the_docs_give_the_source_of_every_matcher() {
        let docs = include_str!("../../docs/catalog.md");
        let rows: Vec<_> = entries()
            .iter()
            .map(|entry| format!("| `{}` | {} |", entry.kind, entry.source))
            .collect();
        assert!(
            docs.contains(&rows.join("\n")),
            "the table of docs/catalog.md is not:\n{}",
            rows.join("\n")
        );
    }

    /// What the built-in matchers find is left to them.
    #[test]
    fn the_catalog_leaves_dates_times_and_amounts_alone() {
        let lexer = Lexer::with(all()).unwrap();
        let plain = Lexer::default();
        for text in [
            "Feb 17, 2009",
            "17th Feb 2009",
            "17.02.2009",
            "02/17/2009",
            "2022-01-06T08:42:27.549090+02:00",
            "2022-01-06 08:42",
            "10:30:15 PM",
            "4 PM",
            "$1,250.50",
            "5 USD",
            "dana@acme.com",
            "https://acme.com/inv?id=7",
            "#paid",
            "@bob",
            "1,000,000",
            "3.14",
            "100%",
            "don't",
            "well-known",
        ] {
            let with: Vec<_> = lexer.tokens(text).map(|t| (t.kind, t.text)).collect();
            let without: Vec<_> = plain.tokens(text).map(|t| (t.kind, t.text)).collect();
            assert_eq!(with, without, "{text:?}");
        }
    }

    /// A matcher that reads far and then fails is asked again at the next
    /// token. Each text is a run some matcher of the catalog reads into.
    #[test]
    fn long_runs_are_lexed_in_linear_time_with_the_whole_catalog() {
        const UNITS: &[&str] = &[
            "1 ",
            "12-",
            "1111 ",
            "1.",
            "10.0.",
            "1d:",
            "1:",
            "::",
            "ab:",
            "a.",
            "a.b.",
            "1/",
            "+1 ",
            "(1) ",
            "0 1 ",
            "01.",
            "1e",
            "0x",
            "#f",
            "v1.",
            "./",
            "~/a",
            "AB12 ",
            "GB29",
            "eyJ.",
            "-----",
            "5 k",
            "1st ",
            ":-",
            "$A",
            "13",
            "3a",
            "bc1",
            "ssh://",
            "C:\\",
            "1,",
            "UTC+",
            "d4",
            "a=",
            "a=b;",
            "a=1; ",
            "ab://",
            "ab://a:",
            "756.",
            "65 ",
            "1 84 ",
            "AB 12 ",
            "SW1A ",
            "BD51 ",
            "12345-",
            "US12",
            "123456789 ",
            "12345678901 ",
            "123456-",
            "123456/",
            "123-456-789 ",
            "12 345 678 ",
            "123 456 ",
            "123.456.789-",
            "X1234567",
            "ABCDEF12A12A123",
        ];
        let lexer = Lexer::with(all()).unwrap();
        for unit in UNITS {
            let text = unit.repeat(20_000 / unit.len());
            let started = std::time::Instant::now();
            let end = lexer.tokens(&text).map(|token| token.end).last();
            assert_eq!(end, Some(text.len()));
            let elapsed = started.elapsed();
            assert!(elapsed.as_secs() < 2, "a run of {unit:?} took {elapsed:?}");
        }
    }
}
