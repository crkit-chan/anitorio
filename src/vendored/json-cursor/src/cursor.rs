//! The cursor: a position in the input, moved forward one token at a time.

use alloc::string::String;
use core::str;

use crate::number::{self, Number};
use crate::scan::Scan;
use crate::{Error, ErrorKind, skip, text};

/// What kind of value is next, from its first byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `{`
    Object,
    /// `[`
    Array,
    /// `"`
    String,
    /// `-` or a digit
    Number,
    /// `t` or `f`
    Bool,
    /// `n`
    Null,
}

/// The next value, as [`Cursor::value`] reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value<'s> {
    /// A string, borrowed from the input or decoded into the caller's buffer.
    String(&'s str),
    /// A number: its exact text, and its value as an `i64` or an `f64`.
    Number(Number<'s>),
    /// `true` or `false`.
    Bool(bool),
    /// `null`.
    Null,
    /// An array starts here: read it with [`Cursor::first_item`].
    Array,
    /// An object starts here: read it with [`Cursor::first_key`].
    Object,
}

/// How deep [`Cursor::skip`] goes into arrays and objects, unless set with
/// [`Cursor::with_depth_limit`]: [`serde_json`]'s limit.
pub const DEFAULT_DEPTH_LIMIT: usize = 128;

pub mod opts {
    /// Assumes all input is valid and skips validation checks wherever possible.
    ///
    /// This option can improve decoding performance by eliminating redundant
    /// checks when the input is known to be valid.
    ///
    /// # Examples
    ///
    /// - **Expected delimiters:** When parsing a value followed by either `','` or
    ///   `'}'`, the decoder normally checks for both characters and returns an error
    ///   if neither is found. With [`NO_CHECK`], it checks only for `','` and assumes
    ///   that any other character must be `'}'`.
    ///
    /// - **Object keys:** When matching a key against `"foo"`, the decoder normally
    ///   validates that the key matches. With [`NO_CHECK`], it skips this comparison
    ///   and advances past the key, assuming it is `"foo"`.
    ///
    /// # Safety
    ///
    /// Enabling this option disables validation checks and makes the decoder
    /// blindly assume that the input is valid. As a result, malformed JSON may
    /// be accepted and parsed incorrectly, potentially producing unexpected or
    /// inconsistent results. Depending on the parsing operation, this may also
    /// lead to undefined behavior.
    ///
    /// Only enable this option when you can guarantee that the input is valid JSON
    /// and conforms to the structure expected by the decoder.
    ///
    /// It is recommended to first decode with validation enabled, and only enable
    /// [`NO_CHECK`] once you have verified that the input is valid and that all
    /// decoding operations are used correctly.
    #[cfg(feature = "unsafe")]
    pub const NO_CHECK: u128 = 1 << 1;

    pub const NO_WHITESPACE: u128 = 1 << 2;
    pub const NO_WHITESPACE_BEFORE_COLON: u128 = 1 << 3;
    pub const NO_WHITESPACE_BEFORE_COMMA: u128 = 1 << 4;
    pub const ONE_SPACE_BEFORE_FIRST_KEY: u128 = 1 << 5;

    /// Assume one space between the current cursor position and the start of the next key.
    ///
    /// Example: `{ "firstKey": 1, "secondKey": true }` - This expects exactly one character
    /// between the `,` and `"`.
    pub const ONE_SPACE_BEFORE_NEXT_KEY: u128 = 1 << 6;

    #[macro_export]
    macro_rules! checked {
        () => {
            OPTS & $crate::opts::NO_CHECK == 0
        };
    }

    pub(crate) use checked;
}

/// A strict JSON pull cursor over text.
///
/// Make one from text with [`new`](Self::new), or from bytes with [`from_bytes`](Self::from_bytes),
/// which checks their UTF-8 once, in one pass. Every key, string and number is then a slice of the
/// text, with no further check.
///
/// Read the next value with [`value`](Self::value), or with the call for its kind:
/// [`string`](Self::string), [`number`](Self::number), [`bool`](Self::bool), [`null`](Self::null), an
/// object's keys with [`first_key`](Self::first_key) and [`next_key`](Self::next_key), an array's
/// items with [`first_item`](Self::first_item) and [`next_item`](Self::next_item), or any value with
/// [`skip`](Self::skip). [`peek`](Self::peek) says which kind is next. [`finish`](Self::finish)
/// checks that nothing follows.
///
/// Every byte read is checked against RFC 8259, skipped values included: a call returns an
/// [`Error`] at the first byte that is not JSON. After an error, the cursor's position is
/// unspecified, so start again from the input.
#[derive(Clone, Debug)]
pub struct Cursor<'a> {
    text:        &'a str,
    scan:        Scan<'a>,
    depth_limit: usize,
}

impl<'a> Cursor<'a> {
    /// A cursor at the start of `text`.
    #[inline]
    #[must_use]
    pub const fn new(text: &'a str) -> Self {
        let scan = Scan::new(text.as_bytes());
        Self { text, scan, depth_limit: DEFAULT_DEPTH_LIMIT }
    }

    /// A cursor at the start of `bytes`, once they are checked as UTF-8, in one pass. `Err` with
    /// [`ErrorKind::Utf8`] at the first byte that is not.
    #[inline]
    pub fn from_bytes(bytes: &'a [u8]) -> Result<Self, Error> {
        (str::from_utf8(bytes).map(Self::new))
            .map_err(|e| Error::new(ErrorKind::Utf8, e.valid_up_to()))
    }

    /// A cursor at the start of `bytes`, once they are checked as UTF-8, in one pass. `Err` with
    /// [`ErrorKind::Utf8`] at the first byte that is not.
    ///
    /// # Safety
    /// Assumes all input to be valid utf8. Uses [`str::from_utf8_unchecked()`].
    #[inline]
    #[must_use]
    #[cfg(feature = "unsafe")]
    pub const unsafe fn from_bytes_unchecked(bytes: &'a [u8]) -> Self {
        // SAFETY: Unsafe, unchecked UTF-8
        Self::new(unsafe { str::from_utf8_unchecked(bytes) })
    }

    /// How deep [`skip`](Self::skip) goes into arrays and objects before it returns
    /// [`ErrorKind::TooDeep`]. The skip keeps its own stack, so no limit can overflow the call
    /// stack. [`DEFAULT_DEPTH_LIMIT`] when not set.
    #[inline]
    #[must_use]
    pub const fn with_depth_limit(mut self, limit: usize) -> Self {
        self.depth_limit = limit;
        self
    }

    /// The offset of the next byte to read.
    #[inline]
    #[must_use]
    pub const fn position(&self) -> usize {
        self.scan.at
    }

    /// The kind of the next value, after any whitespace. Nothing is consumed.
    #[inline]
    pub fn peek(&mut self) -> Result<Kind, Error> {
        Ok(match self.scan.next_byte()? {
            b'{' => Kind::Object,
            b'[' => Kind::Array,
            b'"' => Kind::String,
            b'-' | b'0'..=b'9' => Kind::Number,
            b't' | b'f' => Kind::Bool,
            b'n' => Kind::Null,
            _ => return Err(self.scan.err(ErrorKind::Expected("a value"))),
        })
    }

    /// The next value, after any whitespace, in one look at its first byte: a string, a number, a
    /// boolean or `null`, read; or the start of an array or an object, not consumed, to be read with
    /// [`first_item`](Self::first_item) or [`first_key`](Self::first_key). A string is borrowed
    /// or decoded as in [`string`](Self::string).
    #[inline]
    pub fn value<'s>(&mut self, buf: &'s mut String) -> Result<Value<'s>, Error>
    where 'a: 's {
        Ok(match self.scan.next_byte()? {
            b'"' => Value::String(self.string_at(buf)?),
            b'-' | b'0'..=b'9' => Value::Number(self.number_at()?),
            b'{' => Value::Object,
            b'[' => Value::Array,
            b't' => self.scan.literal(b"true", "`true`").map(|()| Value::Bool(true))?,
            b'f' => self.scan.literal(b"false", "`false`").map(|()| Value::Bool(false))?,
            b'n' => self.scan.literal(b"null", "`null`").map(|()| Value::Null)?,
            _ => return Err(self.scan.err(ErrorKind::Expected("a value"))),
        })
    }

    /// The next value, after any whitespace, in one look at its first byte: a string, a number, a
    /// boolean or `null`, read; or the start of an array or an object, not consumed, to be read with
    /// [`first_item`](Self::first_item) or [`first_key`](Self::first_key). A string is borrowed
    /// or decoded as in [`string`](Self::string).
    #[inline]
    #[cfg(feature = "unsafe")]
    pub unsafe fn value_unchecked<'s, const OPTS: u128>(
        &mut self, buf: &'s mut String,
    ) -> Value<'s>
    where 'a: 's {
        match self.scan.next_byte_unchecked::<OPTS>() {
            b'"' => Value::String(self.string_at_unchecked::<OPTS>(buf)),
            b'-' | b'0'..=b'9' => Value::Number(self.number_at_unchecked::<OPTS>()),
            b'{' => Value::Object,
            b'[' => Value::Array,
            b't' => {
                self.scan.at += const { "true".len() };
                Value::Bool(true)
            },
            b'f' => {
                self.scan.at += const { "false".len() };
                Value::Bool(false)
            },
            b'n' => {
                self.scan.at += const { "null".len() };
                Value::Null
            },
            _ if !opts::checked!() => core::hint::unreachable_unchecked(),
            _ => panic!("{}", self.scan.err(ErrorKind::Expected("a value"))),
        }
    }

    /// Enters the object at the cursor and reads its first key and colon, or `None` when the object
    /// is empty. Read the key's value next. The key is borrowed from the input when it has no
    /// escapes, else decoded into `buf`, which it then borrows.
    #[inline]
    pub fn first_key<'s>(&mut self, buf: &'s mut String) -> Result<Option<&'s str>, Error>
    where 'a: 's {
        self.scan.expect(b'{', "`{`")?;
        match self.scan.next_byte()? {
            b'}' => {
                self.scan.at += 1;
                Ok(None)
            },
            b'"' => self.key(buf).map(Some),
            _ => Err(self.scan.err(ErrorKind::Expected("a key or `}`"))),
        }
    }

    /// Enters the object at the cursor and reads its first key and colon, or `None` when the object
    /// is empty. Read the key's value next. The key is borrowed from the input when it has no
    /// escapes, else decoded into `buf`, which it then borrows.
    #[inline]
    #[cfg(feature = "unsafe")]
    pub unsafe fn first_key_unchecked<'s, const OPTS: u128>(
        &mut self, buf: &'s mut String,
    ) -> Option<&'s str>
    where 'a: 's {
        self.scan.expect_unchecked::<OPTS>(b'{', "`{`");

        match self.scan.next_byte_unchecked::<OPTS>() {
            b'}' => {
                self.scan.at += 1;
                None
            },
            b'"' => Some(self.key_unchecked::<OPTS>(buf)),
            _ if !opts::checked!() => core::hint::unreachable_unchecked(),
            _ => panic!("{}", self.scan.err(ErrorKind::Expected("a key or `}`"))),
        }
    }

    #[inline]
    #[cfg(feature = "unsafe")]
    pub unsafe fn expect_first_key_raw_unchecked<const OPTS: u128>(&mut self, key: &'static str) {
        if opts::checked!() {
            self.scan.expect(b'{', "{").unwrap();
            self.scan.expect(b'"', "\"").unwrap();

            let start = self.scan.at;
            self.scan.at += key.len();

            assert!(
                &self.scan.bytes[start..self.scan.at] == key.as_bytes(),
                "{}",
                self.scan.err(ErrorKind::Expected(key))
            );

            self.scan.at += 1;

            self.scan.expect(b':', ":").unwrap();
        } else {
            self.scan.expect_unchecked::<OPTS>(b'{', "`{`");
            self.scan.expect_unchecked::<OPTS>(b'"', "`\"`");
            self.scan.at += key.len() + 1; // expect `${key}"`, but unchecked
            self.scan.expect_unchecked::<OPTS>(b':', "`:`");
        }
    }

    #[inline]
    #[cfg(feature = "unsafe")]
    pub unsafe fn expect_first_key_length_unchecked<const OPTS: u128>(&mut self, length: usize) {
        if opts::checked!() {
            self.scan.expect(b'{', "{").unwrap();
            self.scan.expect(b'"', "\"").unwrap();
            self.scan.at += length + 1;
            self.scan.expect(b':', ":").unwrap();
        } else if const { OPTS & opts::NO_WHITESPACE != 0 } {
            self.scan.at += length + 4; // `{"${name}":`
        } else {
            self.scan.expect_unchecked::<OPTS>(b'{', "`{`");

            if const { OPTS & opts::ONE_SPACE_BEFORE_FIRST_KEY != 0 } {
                self.scan.at += 2;
            } else {
                self.scan.expect_unchecked::<OPTS>(b'"', "`\"`");
            }
            self.scan.at += length + 1; // expect `${key}"`, but unchecked

            if const { OPTS & opts::NO_WHITESPACE_BEFORE_COLON != 0 } {
                self.scan.at += 1;
            } else {
                self.scan.expect_unchecked::<OPTS>(b':', "`:`");
            }
        }
    }

    /// After a value in an object: the next key and colon, or `None` at the object's end, which is
    /// consumed. The key is borrowed as in [`first_key`](Self::first_key).
    #[inline]
    pub fn next_key<'s>(&mut self, buf: &'s mut String) -> Result<Option<&'s str>, Error>
    where 'a: 's {
        match self.scan.next_byte()? {
            b',' => {
                self.scan.at += 1;
                match self.scan.next_byte()? {
                    b'"' => self.key(buf).map(Some),
                    _ => Err(self.scan.err(ErrorKind::Expected("a key"))),
                }
            },
            b'}' => {
                self.scan.at += 1;
                Ok(None)
            },
            _ => Err(self.scan.err(ErrorKind::Expected("`,` or `}`"))),
        }
    }

    /// After a value in an object: the next key and colon, or `None` at the object's end, which is
    /// consumed. The key is borrowed as in [`first_key`](Self::first_key).
    #[inline]
    #[cfg(feature = "unsafe")]
    pub unsafe fn next_key_unchecked<'s, const OPTS: u128>(
        &mut self, buf: &'s mut String,
    ) -> Option<&'s str>
    where 'a: 's {
        match self.scan.next_byte_unchecked::<OPTS>() {
            b',' => {
                self.scan.at += 1;
                if opts::checked!() {
                    match self.scan.next_byte_unchecked::<OPTS>() {
                        b'"' => Some(self.key_unchecked::<OPTS>(buf)),
                        _ => panic!("{}", self.scan.err(ErrorKind::Expected("a key"))),
                    }
                } else {
                    self.scan.whitespace();
                    Some(self.key_unchecked::<OPTS>(buf))
                }
            },
            b'}' => {
                self.scan.at += 1;
                None
            },
            _ if !opts::checked!() => core::hint::unreachable_unchecked(),
            _ => panic!("{}", self.scan.err(ErrorKind::Expected("`,` or `}`"))),
        }
    }

    #[inline]
    #[cfg(feature = "unsafe")]
    /// Expects a key of length
    pub unsafe fn expect_next_key_length_unchecked<const OPTS: u128>(&mut self, length: usize) {
        if opts::checked!() {
            self.scan.expect(b',', ",").unwrap();
            self.scan.expect(b'"', "\"").unwrap();
            self.scan.at += length + 1;
            self.scan.expect(b':', ":").unwrap();
        } else if const { OPTS & opts::NO_WHITESPACE != 0 } {
            self.scan.at += length + 4; // `,"${key}":`
        } else {
            if const { OPTS & opts::NO_WHITESPACE_BEFORE_COMMA != 0 } {
                self.scan.at += 1;
            } else {
                self.scan.expect_unchecked::<OPTS>(b',', "`,`");
            }
            self.scan.expect_unchecked::<OPTS>(b'"', "`\"`");
            self.scan.at += length + 1; // expect `${key}"`, but unchecked

            if const { OPTS & opts::NO_WHITESPACE_BEFORE_COLON != 0 } {
                self.scan.at += 1; // expect `:`, but unchecked
            } else {
                self.scan.expect_unchecked::<OPTS>(b':', "`:`");
            }
        }
    }

    #[inline]
    #[cfg(feature = "unsafe")]
    pub unsafe fn expect_next_key_raw_unchecked<const OPTS: u128>(&mut self, key: &'static str) {
        if opts::checked!() {
            self.scan.expect(b',', ",").unwrap();
            self.scan.expect(b'"', "\"").unwrap();
            let start = self.scan.at;
            self.scan.at += key.len();

            assert!(
                &self.scan.bytes[start..self.scan.at] == key.as_bytes(),
                "{}",
                self.scan.err(ErrorKind::Expected(key))
            );

            self.scan.expect(b':', ":").unwrap();
        } else {
            if const { OPTS & opts::NO_WHITESPACE_BEFORE_COMMA != 0 } {
                self.scan.at += 2;
            } else {
                self.scan.expect_unchecked::<OPTS>(b',', "`,`");
            }

            if const { OPTS & opts::ONE_SPACE_BEFORE_FIRST_KEY != 0 } {
                self.scan.at += 2;
            } else {
                self.scan.expect_unchecked::<OPTS>(b'"', "`\"`");
            }
            self.scan.at += key.len() + 1; // expect `${key}"`, but unchecked

            if const { OPTS & opts::NO_WHITESPACE_BEFORE_COLON != 0 } {
                self.scan.at += 1;
            } else {
                self.scan.expect_unchecked::<OPTS>(b':', "`:`");
            }
        }
    }

    #[inline]
    #[cfg(feature = "unsafe")]
    pub unsafe fn expect_end_key_unchecked<const OPTS: u128>(&mut self) {
        if opts::checked!() {
            self.scan.expect(b'}', "}").unwrap();
        } else if const { OPTS & opts::NO_WHITESPACE != 0 } {
            self.scan.at += 1;
        } else {
            self.scan.expect_unchecked::<OPTS>(b'}', "`}`");
        }
    }

    /// Enters the array at the cursor: `true` when it has a first item, which is read next, and
    /// `false` when it is empty.
    #[inline]
    pub fn first_item(&mut self) -> Result<bool, Error> {
        self.scan.expect(b'[', "`[`")?;
        if self.scan.next_byte()? == b']' {
            self.scan.at += 1;
            return Ok(false);
        }
        Ok(true)
    }

    /// Enters the array at the cursor: `true` when it has a first item, which is read next, and
    /// `false` when it is empty.
    #[inline]
    #[cfg(feature = "unsafe")]
    pub unsafe fn first_item_unchecked<const OPTS: u128>(&mut self) -> bool {
        self.scan.expect_unchecked::<OPTS>(b'[', "`[`");
        if self.scan.next_byte_unchecked::<OPTS>() == b']' {
            self.scan.at += 1;
            return false;
        }
        true
    }

    /// After an item in an array: `true` when another follows, which is read next, and `false` at
    /// the array's end, which is consumed.
    #[inline]
    pub fn next_item(&mut self) -> Result<bool, Error> {
        match self.scan.next_byte()? {
            b',' => {
                self.scan.at += 1;
                Ok(true)
            },
            b']' => {
                self.scan.at += 1;
                Ok(false)
            },
            _ => Err(self.scan.err(ErrorKind::Expected("`,` or `]`"))),
        }
    }

    /// After an item in an array: `true` when another follows, which is read next, and `false` at
    /// the array's end, which is consumed.
    #[inline]
    #[cfg(feature = "unsafe")]
    pub unsafe fn next_item_unchecked<const OPTS: u128>(&mut self) -> bool {
        match self.scan.next_byte_unchecked::<OPTS>() {
            b',' => {
                self.scan.at += 1;
                true
            },
            b']' => {
                self.scan.at += 1;
                false
            },
            _ if !opts::checked!() => core::hint::unreachable_unchecked(),
            _ => panic!("{}", self.scan.err(ErrorKind::Expected("`,` or `]`"))),
        }
    }

    /// The string at the cursor: borrowed from the input when it has no escapes, else decoded into
    /// `buf`, which it then borrows.
    #[inline]
    pub fn string<'s>(&mut self, buf: &'s mut String) -> Result<&'s str, Error>
    where 'a: 's {
        if self.scan.next_byte()? != b'"' {
            return Err(self.scan.err(ErrorKind::Expected("a string")));
        }
        self.string_at(buf)
    }

    /// The string at the cursor: borrowed from the input when it has no escapes, else decoded into
    /// `buf`, which it then borrows.
    #[inline(always)]
    #[cfg(feature = "unsafe")]
    pub unsafe fn string_unchecked<'s, const OPTS: u128>(
        &mut self, buf: &'s mut String,
    ) -> &'s str
    where 'a: 's {
        self.scan.next_byte_unchecked::<OPTS>();
        self.string_at_unchecked::<OPTS>(buf)
    }

    /// NOTE: Does not check for escape sequences such as `\"`, `\n`, or special UTF encoding.
    /// Internally this returns a slice up until the next `"` character.
    ///
    /// Returns a slice of owned data of the string up until the next `"` character in the input,
    /// without normalising / checking for delimiters or special characters.
    #[inline(always)]
    #[cfg(feature = "unsafe")]
    pub unsafe fn string_ascii_unchecked<'s, const OPTS: u128>(&mut self) -> &'s str
    where 'a: 's {
        self.scan.next_byte_unchecked::<OPTS>();
        self.string_at_ascii_unchecked::<OPTS>()
    }

    /// The number at the cursor: its exact text, and its value as an `i64` or an `f64`. Its grammar
    /// is checked; its size is not limited, since the text keeps every digit.
    #[inline]
    pub fn number(&mut self) -> Result<Number<'a>, Error> {
        match self.scan.next_byte()? {
            b'-' | b'0'..=b'9' => self.number_at(),
            _ => Err(self.scan.err(ErrorKind::Expected("a number"))),
        }
    }

    /// The number at the cursor: its exact text, and its value as an `i64` or an `f64`. Its grammar
    /// is checked; its size is not limited, since the text keeps every digit.
    #[inline(always)]
    #[cfg(feature = "unsafe")]
    pub unsafe fn number_unchecked<const OPTS: u128>(&mut self) -> Number<'a> {
        self.scan.next_byte_unchecked::<OPTS>();
        self.number_at_unchecked::<OPTS>()
    }

    /// The `true` or `false` at the cursor.
    #[inline]
    pub fn bool(&mut self) -> Result<bool, Error> {
        match self.scan.next_byte()? {
            b't' => self.scan.literal(b"true", "`true`").map(|()| true),
            b'f' => self.scan.literal(b"false", "`false`").map(|()| false),
            _ => Err(self.scan.err(ErrorKind::Expected("`true` or `false`"))),
        }
    }

    /// The `null` at the cursor.
    #[inline]
    pub fn null(&mut self) -> Result<(), Error> {
        if self.scan.next_byte()? != b'n' {
            return Err(self.scan.err(ErrorKind::Expected("`null`")));
        }
        self.scan.literal(b"null", "`null`")
    }

    /// Reads past the value at the cursor, of any kind, checking every byte of it: its grammar, its
    /// strings' escapes, and its depth. Numbers are checked but not read.
    #[inline]
    pub fn skip(&mut self) -> Result<(), Error> {
        skip::skip::<false>(&mut self.scan, self.depth_limit)
    }

    /// Reads past the value at the cursor, of any kind, checking every byte of it: its grammar, its
    /// strings' escapes, and its depth. Numbers are checked but not read.
    #[inline]
    #[cfg(feature = "unsafe")]
    pub unsafe fn skip_unchecked<const OPTS: u128>(&mut self) {
        skip::skip_unchecked::<OPTS, false>(&mut self.scan, self.depth_limit);
    }

    /// Checks that only whitespace follows.
    #[inline]
    pub const fn finish(&mut self) -> Result<(), Error> {
        self.scan.finish()
    }

    /// At a number's first byte: the number. Inlined, so a value is not returned through memory.
    #[inline(always)]
    fn number_at(&mut self) -> Result<Number<'a>, Error> {
        let start = self.scan.at;
        let (end, parts) = number::read::<true>(self.scan.bytes, start)?;
        self.scan.at = end;
        Ok(Number::new(self.text, start, end, parts))
    }

    /// At a number's first byte: the number. Inlined, so a value is not returned through memory.
    #[inline(always)]
    #[cfg(feature = "unsafe")]
    unsafe fn number_at_unchecked<const OPTS: u128>(&mut self) -> Number<'a> {
        let start = self.scan.at;
        let (end, parts) = number::read_unchecked::<OPTS, true>(self.scan.bytes, start);
        self.scan.at = end;
        Number::new(self.text, start, end, parts)
    }

    /// At a string's opening quote: the string, borrowed or decoded into `buf`.
    #[inline(always)]
    fn string_at<'s>(&mut self, buf: &'s mut String) -> Result<&'s str, Error>
    where 'a: 's {
        let (end, borrowed) = text::read(self.text, self.scan.at, buf)?;
        self.scan.at = end;

        Ok(borrowed.unwrap_or(buf.as_str()))
    }

    /// At a string's opening quote: the string, borrowed or decoded into `buf`.
    #[inline(always)]
    #[cfg(feature = "unsafe")]
    unsafe fn string_at_unchecked<'s, const OPTS: u128>(&mut self, buf: &'s mut String) -> &'s str
    where 'a: 's {
        let (end, borrowed) = text::read_unchecked::<OPTS>(self.text, self.scan.at, buf);
        self.scan.at = end;

        borrowed.unwrap_or(buf.as_str())
    }

    /// Decodes an unescaped, fully-ASCII string sequence.
    ///
    /// NOTE: Does not check for escape sequences such as `\"`, `\n`, or special UTF encoding.
    /// Internally this manually returns a slice up until the next `"` character.
    #[inline(always)]
    #[cfg(feature = "unsafe")]
    unsafe fn string_at_ascii_unchecked<'s, const OPTS: u128>(&mut self) -> &'s str
    where 'a: 's {
        let (end, borrowed) = text::read_ascii_unchecked::<OPTS>(self.text, self.scan.at);
        self.scan.at = end;
        borrowed
    }

    /// At a key's opening quote: the key, then its colon.
    #[inline]
    fn key<'s>(&mut self, buf: &'s mut String) -> Result<&'s str, Error>
    where 'a: 's {
        let key = self.string_at(buf)?;
        self.scan.expect(b':', "`:`")?;
        Ok(key)
    }

    /// At a key's opening quote: the key, then its colon.
    #[inline]
    #[cfg(feature = "unsafe")]
    unsafe fn key_unchecked<'s, const OPTS: u128>(&mut self, buf: &'s mut String) -> &'s str
    where 'a: 's {
        let key = self.string_at_unchecked::<OPTS>(buf);
        self.scan.expect_unchecked::<OPTS>(b':', "`:`");
        key
    }
}
