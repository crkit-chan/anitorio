#![allow(clippy::unwrap_used, reason = "Should throw")]
#![allow(unused, reason = "API")]

use crate::prelude::*;

pub struct CountingWriter<W> {
    count: usize,
    inner: Option<W>,
}
impl<W> CountingWriter<W> {
    #[inline]
    #[must_use]
    pub const fn new(inner: W) -> Self {
        Self { inner: Some(inner), count: 0 }
    }

    #[inline]
    #[must_use]
    pub const fn count(&self) -> usize {
        self.count
    }

    /// Runs the destructor of [`Self::inner`], returning the amount after the destructor runs.
    ///
    /// Use if the [`drop()`] of the destructor may call [`io::Write::write()`].
    pub fn into_count(mut self) -> usize {
        drop(self.inner.take());
        self.count
    }

    pub fn into_inner(self) -> W {
        self.inner.unwrap()
    }
}
impl<W: io::Write> io::Write for CountingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let count = self.inner.as_mut().unwrap().write(buf)?;
        self.count += count;
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.as_mut().unwrap().flush()
    }
}
