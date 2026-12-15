//! A position in the input's bytes, and the reads every value starts with.

use crate::{Error, ErrorKind, opts};

/// The input's bytes, and the offset of the next one to read.
#[derive(Clone, Debug)]
pub struct Scan<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) at:    usize,
}

impl<'a> Scan<'a> {
    #[inline]
    pub(crate) const fn new(bytes: &'a [u8]) -> Self {
        Scan { bytes, at: 0 }
    }

    #[inline]
    pub(crate) const fn err(&self, kind: ErrorKind) -> Error {
        Error::new(kind, self.at)
    }

    #[inline]
    pub(crate) const fn whitespace(&mut self) {
        self.at = whitespace(self.bytes, self.at);
    }

    #[inline]
    #[cfg(feature = "unsafe")]
    pub(crate) const fn whitespace_unchecked<const OPTS: u128>(&mut self) {
        if const { OPTS & opts::NO_WHITESPACE == 0 } {
            self.at = whitespace(self.bytes, self.at);
        }
    }

    /// The next byte after any whitespace, not consumed.
    #[inline]
    pub(crate) const fn next_byte(&mut self) -> Result<u8, Error> {
        self.whitespace();

        if self.at < self.bytes.len() {
            Ok(self.bytes[self.at])
        } else {
            Err(self.err(ErrorKind::End))
        }
    }

    /// The next byte after any whitespace, not consumed.
    #[inline]
    #[cfg(feature = "unsafe")]
    pub(crate) unsafe fn next_byte_unchecked<const OPTS: u128>(&mut self) -> u8 {
        self.whitespace_unchecked::<OPTS>();
        *self.bytes.get_unchecked(self.at)
    }

    #[inline]
    pub(crate) const fn expect(&mut self, byte: u8, what: &'static str) -> Result<(), Error> {
        if match self.next_byte() {
            Ok(byte) => byte,
            Err(err) => return Err(err),
        } == byte
        {
            self.at += 1;
            Ok(())
        } else {
            Err(self.err(ErrorKind::Expected(what)))
        }
    }

    #[inline]
    #[cfg(feature = "unsafe")]
    /// Skips whitespace and advances the next character by 1.
    pub(crate) unsafe fn expect_unchecked<const OPTS: u128>(
        &mut self, byte: u8, what: &'static str,
    ) {
        self.whitespace_unchecked::<OPTS>();

        if opts::checked!() {
            assert!(
                *self.bytes.get_unchecked(self.at) == byte,
                "{}",
                self.err(ErrorKind::Expected(what))
            );
        }

        self.at += 1;
    }

    /// The literal `word` at the cursor, named `what` in an error.
    #[inline]
    pub(crate) fn literal(&mut self, word: &[u8], what: &'static str) -> Result<(), Error> {
        self.at = literal(self.bytes, self.at, word, what)?;
        Ok(())
    }

    /// Checks that only whitespace follows.
    #[inline]
    pub(crate) const fn finish(&mut self) -> Result<(), Error> {
        self.whitespace();
        if self.at == self.bytes.len() {
            Ok(())
        } else {
            Err(self.err(ErrorKind::Trailing))
        }
    }
}

/// From `at`, the offset of the first byte that is not whitespace.
#[inline]
pub const fn whitespace(bytes: &[u8], mut at: usize) -> usize {
    while at < bytes.len() {
        match bytes[at] {
            b' ' | b'\t' | b'\n' | b'\r' => at += 1,
            _ => break,
        }
    }
    at
}
/// The literal `word` at `at`, named `what` in an error: the offset after it.
#[inline]
pub fn literal(bytes: &[u8], at: usize, word: &[u8], what: &'static str) -> Result<usize, Error> {
    let rest = bytes.get(at..).unwrap_or_default();
    if rest.starts_with(word) {
        Ok(at + word.len())
    } else if word.starts_with(rest) {
        Err(Error::new(ErrorKind::End, bytes.len()))
    } else {
        Err(Error::new(ErrorKind::Expected(what), at))
    }
}

/// The byte at `at`, or the error for the input's end there.
#[inline(always)]
pub fn byte(bytes: &[u8], at: usize) -> Result<u8, Error> {
    bytes.get(at).copied().ok_or_else(|| Error::new(ErrorKind::End, at))
}

/// Eight bytes from the start of `bytes`, the first in the lowest: the word that the bit tricks for
/// strings and for digits work on.
#[inline(always)]
pub const fn word(bytes: &[u8]) -> u64 {
    u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ])
}
