//! tolkien turns text into tokens.
//!
//! It is a lexer for natural text. One pass over a `&str` yields a stream of
//! [`Token`]s, each a slice of the text with a kind: a word, a number, a
//! date, a time, an email address, a URL, an amount of money, and so on.
//!
//! ```
//! use tolkien::Lexer;
//!
//! let lexer = Lexer::default();
//! for token in lexer.tokens("Call at 10:30 AM, or mail dana@acme.com") {
//!     println!("{:<14} {:?}", token.kind, token.text);
//! }
//! ```
//!
//! The design has three parts:
//!
//! - A [`Matcher`] recognises one kind of token. Each is a small recogniser
//!   that reads characters from a [`Cursor`], written by hand or described
//!   as a [`pattern::Pattern`]. There are no regular expressions.
//! - A [`Lexer`] holds an ordered list of matchers. At each position it takes
//!   the first one that matches. The order is the order they are given in,
//!   and a matcher that [overrides](Matcher::overrides) another moves up to
//!   stand before it.
//! - The tokens cover the whole text: every byte belongs to exactly one
//!   token.
//!
//! The built-in matchers are in [`matchers`], and more are in the
//! [`catalog`]. Add your own with [`Lexer::with`]: describe it as a
//! [`pattern::Pattern`], or implement [`Matcher`].

#![deny(clippy::all)]
#![warn(missing_docs)]

#[cfg(feature = "napi")]
mod bindings;
pub mod catalog;
pub mod chars;
mod cursor;
// Without a binding nothing calls it, and it is built for its tests.
#[cfg(feature = "describe")]
#[cfg_attr(not(any(feature = "napi", feature = "wasm")), allow(dead_code))]
mod describe;
mod lexer;
mod matcher;
pub mod matchers;
pub mod pattern;
mod shortcuts;
mod trie;
pub mod value;
#[cfg(feature = "wasm")]
mod wasm;
// Generated: its layout is the generator's.
#[rustfmt::skip]
mod unicode_tables;

pub use cursor::Cursor;
pub use lexer::{Error, Lexer, Token, Tokens, OTHER};
pub use matcher::Matcher;
pub use trie::Trie;

/// Compiles and runs the Rust examples in the README as tests.
#[cfg(doctest)]
#[doc = include_str!("../../README.md")]
struct ReadmeExamples;
