//! Read JSON one value at a time: fast, strict, and with every number exact.
//!
//! A [`Cursor`] walks through a JSON document from start to end. You ask for the next key, string
//! or number, and it hands it to you straight from your bytes, so you can build your own types
//! with no tree in between.
//!
//! ```
//! use json_cursor::Cursor;
//!
//! let mut cursor = Cursor::new(r#"{"name": "Ada", "born": 1815, "languages": ["English"]}"#);
//! let mut buf = String::new(); // used only when a key or string has escapes
//!
//! let mut next = cursor.first_key(&mut buf)?;
//! while let Some(key) = next {
//!     match key {
//!         "name" => assert_eq!(cursor.string(&mut buf)?, "Ada"),
//!         "born" => assert_eq!(cursor.number()?.as_i64(), Some(1815)),
//!         _ => cursor.skip()?, // anything else is checked, then passed over
//!     }
//!     next = cursor.next_key(&mut buf)?;
//! }
//! cursor.finish()?; // only whitespace may follow
//! # Ok::<(), json_cursor::Error>(())
//! ```
//!
//! - [`Cursor`] reads a document one value at a time.
//! - [`Number`] keeps a number's text exactly, and gives its value as an `i64` or an `f64`.
//! - [`validate`] checks a whole document in one call.
//! - [`Error`] says what went wrong, and at which byte.
//!
//! The [README](https://github.com/FusionVault/json-cursor) has a guide, and the benchmarks against
//! other parsers.

#![warn(clippy::all)]
#![warn(clippy::pedantic)]
#![warn(clippy::nursery)]
// Custom
#![allow(clippy::cast_possible_truncation, reason = "util")]
#![allow(clippy::cast_precision_loss, reason = "util")]
#![allow(clippy::cast_sign_loss, reason = "util")]
#![allow(clippy::future_not_send, reason = "Used a lot due to WASM / JS code")]
#![allow(clippy::inline_always, reason = "We test performance")]
#![allow(clippy::match_wildcard_for_single_variants, reason = "I do this quite a lot")]
#![allow(clippy::missing_errors_doc, reason = "util")]
#![allow(clippy::panic, reason = "Unsafe functions can use panic instead of error handling")]
#![allow(clippy::redundant_closure_for_method_calls, reason = "Annoying")]
#![allow(clippy::too_many_lines, reason = "Ya")]
#![allow(clippy::undocumented_unsafe_blocks, reason = "Uses a lot of unsafe code")]
#![warn(clippy::allow_attributes_without_reason)]
#![warn(clippy::big_endian_bytes)]
#![warn(clippy::bool_to_int_with_if, reason = "More concise")]
#![warn(clippy::decimal_literal_representation)]
#![warn(clippy::deref_by_slicing)]
#![warn(clippy::empty_enum_variants_with_brackets, reason = "Utility")]
#![warn(clippy::empty_structs_with_brackets)]
#![warn(clippy::expect_used, reason = "Yes, I want clean errors")]
#![warn(clippy::get_unwrap)]
#![warn(clippy::host_endian_bytes)]
#![warn(clippy::if_then_some_else_none)]
#![warn(clippy::infinite_loop, reason = "Cool")]
#![warn(clippy::let_underscore_must_use, reason = "Utility")]
#![warn(clippy::let_underscore_untyped, reason = "Utility")]
#![warn(clippy::lossy_float_literal, reason = "Useful")]
#![warn(clippy::map_err_ignore)]
#![warn(clippy::map_with_unused_argument_over_ranges)]
#![warn(clippy::missing_assert_message, reason = "Debugging utility")]
#![warn(clippy::mixed_read_write_in_expression)]
#![warn(clippy::modulo_arithmetic)]
#![warn(clippy::multiple_inherent_impl)]
#![warn(clippy::mutex_atomic, reason = "Utility")]
#![warn(clippy::mutex_integer, reason = "Utility")]
#![warn(clippy::non_ascii_literal, reason = "Utility lint")]
#![warn(clippy::pattern_type_mismatch, reason = "Utility")]
#![warn(clippy::precedence_bits)]
#![warn(clippy::redundant_test_prefix, reason = "Yes")]
#![warn(clippy::renamed_function_params)]
#![warn(clippy::return_and_then, reason = "Cool")]
#![warn(clippy::semicolon_outside_block, reason = "Allows more compact code")]
#![warn(clippy::str_to_string, reason = "I prefer String::to_owned()")]
#![warn(clippy::string_lit_chars_any, reason = "Stylistic preference")]
#![warn(clippy::todo, reason = "Utility")]
#![warn(clippy::try_err, reason = "Readability")]
#![warn(clippy::unimplemented, reason = "Useful")]
#![warn(clippy::unneeded_field_pattern, reason = "Clarity / brevity")]
#![warn(clippy::unseparated_literal_suffix, reason = "Readability")]
#![warn(clippy::unused_trait_names, reason = "Clarify intent")]
// Attrs
#![cfg_attr(not(feature = "unsafe"), forbid(unsafe_code))]
#![cfg_attr(feature = "unsafe", allow(unsafe_op_in_unsafe_fn, reason = ""))]
#![no_std]
// Temporary, remove once public API
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::missing_panics_doc)]

extern crate alloc;

/// Every Rust code block in the README is compiled and run as a doctest.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

// One part of JSON in each module. `cursor` is the public API, on top of the rest.
mod cursor; // the cursor: reads values one at a time
mod error; // what went wrong, and at which byte
mod number; // numbers: their grammar, their digits, their exact values
mod scan; // the position in the input: whitespace, literals, eight bytes at a time
mod skip; // passing over a value of any kind, checked, on a stack of its own
mod text; // strings: plain runs, escapes, UTF-8

// What the unit tests share.
#[cfg(test)]
mod testing;

pub use cursor::{Cursor, DEFAULT_DEPTH_LIMIT, Kind, Value, opts};
pub use error::{Error, ErrorKind};
pub use number::Number;

/// Checks that `bytes` hold one JSON value, with nothing but whitespace around it.
///
/// It reads them once. Their UTF-8 is checked inside strings, and only where a string has a byte
/// that is not ASCII: outside strings, the grammar admits ASCII alone.
///
/// ```
/// assert!(json_cursor::validate(br#"{"a": [1, 2.5, "x"]}"#).is_ok());
/// assert!(json_cursor::validate(br#"{"a": 1,}"#).is_err());
/// ```
pub fn validate(bytes: &[u8]) -> Result<(), Error> {
    let mut scan = scan::Scan::new(bytes);
    skip::skip::<true>(&mut scan, DEFAULT_DEPTH_LIMIT)?;
    scan.finish()
}
