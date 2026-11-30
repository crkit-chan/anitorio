//! Single threaded compression that mimics the [`crate::par::compress::ParCompress`] API and implements
//! [`crate::ZWriter`].
use std::io::{self, Write};
use std::marker::PhantomData;

use flate2::Compression;

use crate::{FormatSpec, SyncWriter};

/// Builder for [`SyncZ`] synchronous compressor.
pub struct SyncZBuilder<F: FormatSpec + SyncWriter<W>, W: Write> {
    compression_level: Compression,
    format:            PhantomData<F>,
    phantom:           PhantomData<W>,
}

impl<F: FormatSpec + SyncWriter<W>, W: Write> SyncZBuilder<F, W> {
    /// Create a new builder.
    pub fn new() -> Self {
        Self {
            compression_level: Compression::new(3),
            format:            PhantomData,
            phantom:           PhantomData,
        }
    }

    /// Set the compression level.
    pub fn compression_level(mut self, compression_level: Compression) -> Self {
        self.compression_level = compression_level;
        self
    }

    /// Create from a writer.
    pub fn from_writer(self, writer: W) -> SyncZ<F::OutputWriter> {
        SyncZ {
            inner: Some(F::sync_writer(writer, self.compression_level)),
        }
    }
}

impl<F: FormatSpec + SyncWriter<W>, W: Write> Default for SyncZBuilder<F, W> {
    fn default() -> Self {
        Self::new()
    }
}

/// The single threaded writer.
pub struct SyncZ<W: Write> {
    pub(crate) inner: Option<W>,
}

impl<W: Write> SyncZ<W> {
    /// Create a [`SyncZBuilder`].
    pub fn builder<InnerW: Write, F: FormatSpec + SyncWriter<InnerW>>() -> SyncZBuilder<F, InnerW> {
        SyncZBuilder::new()
    }
}

impl<W: Write> Write for SyncZ<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.as_mut().unwrap().write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.as_mut().unwrap().flush()
    }
}
