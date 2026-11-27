//! Hashtags and mentions.

use super::{LikeEmail, BASE_AND_NUMBER};
use crate::chars::{is_letter, is_letter_or_digit};
use crate::cursor::Cursor;
use crate::matcher::Matcher;

/// Kind of [`Hashtag`] tokens.
pub const HASHTAG: &str = "HASHTAG";
/// Kind of [`Mention`] tokens.
pub const MENTION: &str = "MENTION";

/// `sigil`, then letters, digits and underscores. Returns how many of them
/// are letters and how many are digits, or `None` without the sigil.
fn tag(cur: &mut Cursor<'_>, sigil: char) -> Option<(usize, usize)> {
    if !cur.advance_if(|c| c == sigil) {
        return None;
    }
    let mut letters = 0;
    let mut digits = 0;
    while let Some(c) = cur.peek() {
        if is_letter(c) {
            letters += 1;
        } else if is_letter_or_digit(c) {
            digits += 1;
        } else if c != '_' {
            break;
        }
        cur.advance();
    }
    Some((letters, digits))
}

/// `#hashtag`: `#`, then letters, digits and underscores with a letter
/// among them. `#21355871` is a number sign and a number, so that the
/// number starts a token of its own.
pub struct Hashtag;

impl Matcher for Hashtag {
    fn kind(&self) -> &'static str {
        HASHTAG
    }

    fn overrides(&self) -> &'static [&'static str] {
        BASE_AND_NUMBER
    }

    fn can_start(&self, first: char) -> bool {
        first == '#'
    }

    fn matches(&self, cur: &mut Cursor<'_>) -> bool {
        tag(cur, '#').is_some_and(|(letters, _)| letters > 0)
    }
}

/// `@mention`: `@`, then letters, digits and underscores with a letter or
/// a digit among them. Where an email address starts right after the `@`,
/// as in `@dana@acme.com`, the `@` is a mark and the address a token of its
/// own.
pub struct Mention;

impl Matcher for Mention {
    fn kind(&self) -> &'static str {
        MENTION
    }

    fn overrides(&self) -> &'static [&'static str] {
        BASE_AND_NUMBER
    }

    fn can_start(&self, first: char) -> bool {
        first == '@'
    }

    fn matches(&self, cur: &mut Cursor<'_>) -> bool {
        let mut address = cur.clone();
        address.advance();
        if LikeEmail.can_start(address.peek().unwrap_or(' ')) && LikeEmail.matches(&mut address) {
            return false;
        }
        tag(cur, '@').is_some_and(|(letters, digits)| letters + digits > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashtag() {
        assert_eq!(Hashtag.match_prefix("#hashtag"), Some("#hashtag"));
        assert_eq!(Hashtag.match_prefix("#hash_tag"), Some("#hash_tag"));
        assert_eq!(Hashtag.match_prefix("@mention"), None);
        assert_eq!(Hashtag.match_prefix("#Hashtag#Hashtag"), Some("#Hashtag"));
        assert_eq!(Hashtag.match_prefix("#Hashtag #Hashtag"), Some("#Hashtag"));
        assert_eq!(Hashtag.match_prefix("#Hashtag!!"), Some("#Hashtag"));
        assert_eq!(Hashtag.match_prefix("#Hashtag123!!"), Some("#Hashtag123"));
        assert_eq!(Hashtag.match_prefix("#Hash...tag123!!"), Some("#Hash"));
        assert_eq!(Hashtag.match_prefix("#"), None);
        assert_eq!(Hashtag.match_prefix("#_"), None);
        assert_eq!(Hashtag.match_prefix("#21355871"), None);
        assert_eq!(Hashtag.match_prefix("#1_"), None);
        assert_eq!(Hashtag.match_prefix("#1a"), Some("#1a"));
        assert_eq!(Hashtag.match_prefix("# tag"), None);
    }

    #[test]
    fn mention() {
        assert_eq!(Mention.match_prefix("@mention"), Some("@mention"));
        assert_eq!(Mention.match_prefix("@men_tion"), Some("@men_tion"));
        assert_eq!(Mention.match_prefix("#hashtag"), None);
        assert_eq!(Mention.match_prefix("@mention@mention"), Some("@mention"));
        assert_eq!(Mention.match_prefix("@mention @mention"), Some("@mention"));
        assert_eq!(Mention.match_prefix("@mention!!"), Some("@mention"));
        assert_eq!(Mention.match_prefix("@mention123!!"), Some("@mention123"));
        assert_eq!(Mention.match_prefix("@ment...ion123!!"), Some("@ment"));
        assert_eq!(Mention.match_prefix("@"), None);
        assert_eq!(Mention.match_prefix("@42"), Some("@42"));
        assert_eq!(Mention.match_prefix("@dana@acme.com"), None);
        assert_eq!(Mention.match_prefix("@dana.lee@acme.com"), None);
        assert_eq!(
            Mention.match_prefix("@dana. Then bob@acme.com"),
            Some("@dana")
        );
    }
}
