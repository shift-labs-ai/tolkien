//! Email addresses.

use super::BASE;
use crate::chars::is_letter_or_digit;
use crate::cursor::Cursor;
use crate::matcher::Matcher;

/// Kind of [`LikeEmail`] tokens.
pub const LIKE_EMAIL: &str = "LIKE_EMAIL";

/// Something shaped like an email address: `local@domain.tld`.
///
/// The rules are simple ones, not the full grammar of RFC 5322. The local
/// part is letters and digits of any script and `_ - . + '`; it starts
/// with a letter or a digit and has at most 64 characters. The domain is
/// ASCII letters, digits and `-`, and after its first dot come parts of
/// ASCII letters and digits with one dot or dash between two of them. So an
/// address that ends a sentence does not take the full stop, and
/// `dana@acme.com...` ends at `com`.
pub struct LikeEmail;

/// The longest local part RFC 5321 allows. The limit also bounds the work on
/// a long run of local-part characters that holds no `@`.
const MAX_LOCAL_PART: usize = 64;

/// An ASCII byte of the local part after its first: a letter or a digit,
/// or one of `_ - . + '`.
pub(crate) fn is_local_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b'+' | b'\'')
}

/// The length in bytes of the local part at the start of `text`, when one
/// stands there and an `@` follows it.
pub(crate) fn local_part(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    if !text.chars().next().is_some_and(is_letter_or_digit) {
        return None;
    }
    let mut len = 0;
    for _ in 0..MAX_LOCAL_PART {
        match bytes.get(len) {
            Some(&byte) if byte.is_ascii() => {
                if !is_local_byte(byte) {
                    break;
                }
                len += 1;
            }
            // A letter or a digit outside ASCII: `jerom.bjönness@acme.com`.
            Some(_) => match text[len..].chars().next() {
                Some(c) if is_letter_or_digit(c) => len += c.len_utf8(),
                _ => break,
            },
            None => break,
        }
    }
    (bytes.get(len) == Some(&b'@')).then_some(len)
}

fn is_tld_symbol(c: char) -> bool {
    matches!(c, '-' | '.')
}

fn is_ascii_letter_or_digit(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

impl Matcher for LikeEmail {
    fn kind(&self) -> &'static str {
        LIKE_EMAIL
    }

    fn overrides(&self) -> &'static [&'static str] {
        BASE
    }

    fn can_start(&self, first: char) -> bool {
        is_letter_or_digit(first)
    }

    fn matches(&self, cur: &mut Cursor<'_>) -> bool {
        // Every word of a text comes through here, and almost none is an
        // address: the local part is read on bytes where it is ASCII.
        let Some(local) = local_part(cur.rest()) else {
            return false;
        };
        cur.set_pos(cur.pos() + local + 1);
        let (_, domain) = cur.advance_while2(|c| c == '-', is_ascii_letter_or_digit);
        if domain == 0 || !cur.advance_if(|c| c == '.') {
            return false;
        }
        if cur.advance_while(is_ascii_letter_or_digit) == 0 {
            return false;
        }
        while cur.followed_by(is_tld_symbol, is_ascii_letter_or_digit) {
            cur.advance();
            cur.advance_while(is_ascii_letter_or_digit);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_addresses() {
        for address in [
            "prettyandsimple@example.com",
            "PRETTYANDSIMPLE@EXAMPLE.COM",
            "very.common@example.com",
            "disposable.style.email.with+symbol@example.com",
            "other.email-with-dash@example.com",
            "other.email_with-dash@example.com",
            "other.email_with-dash@exa-mple.com",
            "x@example.com",
            "example-indeed@strange-example.com",
            "dana@mail.example.co.uk",
            "jerom.bjönness@protonmail.com",
            "ÁMV1941@outlook.com",
            "mary-pierre.d'altilia@hotmail.com",
            "٣dana@acme.com",
        ] {
            assert_eq!(LikeEmail.match_prefix(address), Some(address));
        }
        assert_eq!(
            LikeEmail.match_prefix("prettyandsimple@example.com "),
            Some("prettyandsimple@example.com")
        );
    }

    #[test]
    fn leaves_out_the_punctuation_after_an_address() {
        assert_eq!(
            LikeEmail.match_prefix("dana@acme.com."),
            Some("dana@acme.com")
        );
        assert_eq!(
            LikeEmail.match_prefix("dana@acme.com, and"),
            Some("dana@acme.com")
        );
        assert_eq!(
            LikeEmail.match_prefix("dana@acme.com..."),
            Some("dana@acme.com")
        );
        assert_eq!(
            LikeEmail.match_prefix("dana@acme.com...S, 30"),
            Some("dana@acme.com")
        );
        assert_eq!(
            LikeEmail.match_prefix("dana@acme.co--uk"),
            Some("dana@acme.co")
        );
        assert_eq!(
            LikeEmail.match_prefix("dana@acme.co.uk-"),
            Some("dana@acme.co.uk")
        );
    }

    #[test]
    fn local_part_has_at_most_64_characters() {
        let longest = format!("{}@example.com", "a".repeat(64));
        assert_eq!(LikeEmail.match_prefix(&longest), Some(longest.as_str()));
        let too_long = format!("{}@example.com", "a".repeat(65));
        assert_eq!(LikeEmail.match_prefix(&too_long), None);
        // Characters, not bytes.
        let longest = format!("{}@example.com", "é".repeat(64));
        assert_eq!(LikeEmail.match_prefix(&longest), Some(longest.as_str()));
        let too_long = format!("{}@example.com", "é".repeat(65));
        assert_eq!(LikeEmail.match_prefix(&too_long), None);
    }

    #[test]
    fn rejects_text_that_is_not_an_address() {
        for text in [
            "\"prettyandsimple@example.com",
            "prettyandsimple.@example",
            "prettyandsimple@example",
            "prettyandsimple@example...",
            "prettyand",
            "prettyandsimple@examp_le.c",
            "prettyandsimple\"@example.com",
            "prettyand\"simple@example.com",
            "prettyandsimple.example.co_m",
            "@example.com",
            ".dana@example.com",
            "_@example.com",
            "'dana@example.com",
            "dana@example.-com",
            "dana@exämple.com",
            "",
        ] {
            assert_eq!(LikeEmail.match_prefix(text), None, "{text:?}");
        }
    }
}
