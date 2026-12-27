use crate::prelude::*;

pub struct CountingWriter<W> {
    inner:  W,
    amount: u64,
}
impl<W> CountingWriter<W> {
    #[inline]
    #[must_use]
    pub const fn new(inner: W) -> Self {
        Self { inner, amount: 0 }
    }

    #[inline]
    #[must_use]
    pub const fn amount(&self) -> u64 {
        self.amount
    }

    #[inline]
    #[must_use]
    pub fn into_inner(self) -> W {
        self.inner
    }
}
impl<W: io::Write> io::Write for CountingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let written = self.inner.write(buf)?;
        self.amount += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
