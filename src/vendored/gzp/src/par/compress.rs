//! Parallel compression.
//!
//! # Examples
//!
//! ```
//! # #[cfg(feature = "deflate")] {
//! use std::env;
//! use std::fs::File;
//! use std::io::Write;
//!
//! use gzp::ZWriter;
//! use gzp::deflate::Gzip;
//! use gzp::par::compress::{ParCompress, ParCompressBuilder};
//!
//! let mut writer = vec![];
//! let mut parz: ParCompress<Gzip, _> = ParCompressBuilder::new().from_writer(writer);
//! parz.write_all(b"This is a first test line\n").unwrap();
//! parz.write_all(b"This is a second test line\n").unwrap();
//! parz.finish().unwrap();
//! # }
//! ```
use std::collections::VecDeque;
use std::io::{self, Write};

use bytes::{Bytes, BytesMut};
pub use flate2::Compression;
use flume::Receiver;
use log::warn;
use rayon::spawn;

use crate::check::Check;
use crate::{CompressResult, DICT_SIZE, FormatSpec, GzpError, Message, ZWriter};

/// The [`ParCompress`] builder.
#[derive(Debug)]
pub struct ParCompressBuilder<F: FormatSpec> {
    /// The buffersize accumulate before trying to compress it. Defaults to `F::DEFAULT_BUFSIZE`.
    buffer_size:       usize,
    /// The number of threads to use for compression. Defaults to all available threads.
    num_threads:       usize,
    /// The compression level of the output, see [`Compression`].
    compression_level: Compression,
    /// The out file format to use.
    format:            F,
    /// Whether or not to pin threads to specific cpus and what core to start pins at
    pin_threads:       Option<usize>,
}

impl<F: FormatSpec> ParCompressBuilder<F> {
    /// Create a new [`ParCompressBuilder`] object.
    pub fn new() -> Self {
        Self {
            buffer_size:       F::DEFAULT_BUFSIZE,
            num_threads:       num_cpus::get(),
            compression_level: Compression::new(3),
            format:            F::new(),
            pin_threads:       None,
        }
    }

    /// Set the [`buffer_size`](`ParCompressBuilder#structfield.buffer_size`). Must be >= [`DICT_SIZE`].
    ///
    /// # Errors
    /// - [`GzpError::BufferSize`] error if selected buffer size is less than [`DICT_SIZE`].
    pub fn buffer_size(mut self, buffer_size: usize) -> Result<Self, GzpError> {
        if buffer_size < DICT_SIZE {
            return Err(GzpError::BufferSize(buffer_size, DICT_SIZE));
        }
        self.buffer_size = buffer_size;
        Ok(self)
    }

    /// Set the [`num_threads`](ParCompressBuilder.num_threads) that will be used for compression.
    ///
    /// Note that one additional thread will be used for writing. Threads equal to `num_threads`
    /// will be spun up in the background and will remain blocking and waiting for blocks to
    /// compress until ['finish`](ParCompress.finish) is called.
    ///
    /// # Errors
    /// - [`GzpError::NumThreads`] error if 0 threads selected.
    pub fn num_threads(mut self, num_threads: usize) -> Result<Self, GzpError> {
        if num_threads == 0 {
            return Err(GzpError::NumThreads(num_threads));
        }
        self.num_threads = num_threads;
        Ok(self)
    }

    /// Set the [`compression_level`](ParCompressBuilder.compression_level).
    pub fn compression_level(mut self, compression_level: Compression) -> Self {
        self.compression_level = compression_level;
        self
    }

    /// Set the [`pin_threads`](ParCompressBuilder.pin_threads).
    pub fn pin_threads(mut self, pin_threads: Option<usize>) -> Self {
        if core_affinity::get_core_ids().is_none() {
            warn!(
                "Pinning threads is not supported on your platform. Please see core_affinity_rs. \
                 No threads will be pinned, but everything will work."
            );
            self.pin_threads = None;
        } else {
            self.pin_threads = pin_threads;
        }
        self
    }

    /// Create a configured [`ParCompress`] object.
    pub fn from_writer<W: Write>(self, writer: W) -> ParCompress<F, W> {
        let max_pending = self.num_threads.saturating_mul(2);
        ParCompress {
            buffer_size: self.buffer_size,
            buffer: BytesMut::with_capacity(self.buffer_size),
            compression_level: self.compression_level,
            dictionary: None,
            format: self.format,
            header_written: false,
            max_pending,
            pending: VecDeque::new(),
            running_check: F::create_check(),
            writer: Some(writer),
        }
    }
}

impl<F: FormatSpec> Default for ParCompressBuilder<F> {
    fn default() -> Self {
        Self::new()
    }
}

fn spawn_compression<F: FormatSpec>(
    message: Message<F::C>, compression_level: Compression, format: F,
) {
    spawn(move || {
        let result = (|| -> Result<(F::C, Vec<u8>), GzpError> {
            let mut compressor = format.create_compressor(compression_level)?;
            let mut check = F::create_check();
            check.update(&message.buffer);

            let compressed = format.encode(
                &message.buffer,
                &mut compressor,
                compression_level,
                message.dictionary.as_ref(),
                message.is_last,
            )?;

            Ok((check, compressed))
        })();

        let _ = message.oneshot.send(result);
    });
}

#[allow(unused)]
pub struct ParCompress<F: FormatSpec, W: Write> {
    buffer_size:       usize,
    buffer:            BytesMut,
    compression_level: Compression,
    dictionary:        Option<Bytes>,
    format:            F,
    header_written:    bool,
    max_pending:       usize,
    pending:           VecDeque<Receiver<CompressResult<F::C>>>,
    running_check:     F::C,
    writer:            Option<W>,
}
impl<F: FormatSpec, W: Write> ParCompress<F, W> {
    #[must_use]
    pub fn amount(&self) -> u64 {
        self.running_check.amount()
    }

    #[must_use]
    pub fn dictionary(&self) -> Option<&Bytes> {
        self.dictionary.as_ref()
    }

    fn ensure_header(&mut self) -> io::Result<()> {
        if !self.header_written {
            (self.writer.as_mut().unwrap())
                .write_all(&self.format.header(self.compression_level))?;

            self.header_written = true;
        }

        Ok(())
    }

    fn write_next(&mut self) -> io::Result<()> {
        let receiver = self.pending.pop_front().unwrap();
        let (check, compressed) = receiver.recv().unwrap().unwrap();

        self.running_check.combine(&check);
        self.writer.as_mut().unwrap().write_all(&compressed)?;

        Ok(())
    }

    fn submit(&mut self, buffer: Bytes, is_last: bool) -> io::Result<()> {
        self.ensure_header()?;

        // Keep the number of outstanding jobs bounded.
        while self.pending.len() >= self.max_pending {
            self.write_next()?;
        }

        let (mut message, receiver) = Message::new_parts(buffer, self.dictionary.take());

        message.is_last = is_last;

        // Preserve the previous chunk as the dictionary for the next chunk.
        if !is_last && self.format.needs_dict() {
            let buffer = &message.buffer;

            self.dictionary = Some(if buffer.len() >= DICT_SIZE {
                buffer.slice(buffer.len() - DICT_SIZE..)
            } else if let Some(ref previous) = message.dictionary {
                let mut dictionary = BytesMut::with_capacity(DICT_SIZE);
                let previous_start = previous.len().saturating_sub(DICT_SIZE - buffer.len());
                dictionary.extend_from_slice(&previous[previous_start..]);
                dictionary.extend_from_slice(buffer);
                dictionary.freeze()
            } else {
                buffer.clone()
            });
        }

        self.pending.push_back(receiver);

        spawn_compression(message, self.compression_level, self.format);

        Ok(())
    }

    fn flush_last(&mut self, is_last: bool) -> io::Result<()> {
        loop {
            let length = self.buffer.len().min(self.buffer_size);
            let buffer = self.buffer.split_to(length).freeze();
            let final_chunk = is_last && self.buffer.is_empty();

            self.submit(buffer, final_chunk)?;

            if self.buffer.is_empty() {
                break;
            }
        }

        Ok(())
    }
}

impl<F: FormatSpec, W: Write> Write for ParCompress<F, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.buffer.extend_from_slice(buf);

        while self.buffer.len() > self.buffer_size {
            let buffer = self.buffer.split_to(self.buffer_size).freeze();

            self.submit(buffer, false)?;
            self.buffer.reserve(self.buffer_size.saturating_sub(self.buffer.len()));
        }

        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flush_last(false)
    }
}

impl<F: FormatSpec, W: Write> ZWriter<W> for ParCompress<F, W> {
    fn finish(&mut self) -> Result<W, GzpError> {
        self.flush_last(true)?;

        // Drain outstanding jobs in submission order.
        while !self.pending.is_empty() {
            self.write_next()?;
        }

        let footer = self.format.footer(&self.running_check);
        let mut writer = self.writer.take().unwrap();

        writer.write_all(&footer)?;
        writer.flush()?;

        Ok(writer)
    }
}

impl<F: FormatSpec, W: Write> Drop for ParCompress<F, W> {
    fn drop(&mut self) {
        if self.writer.is_some() {
            self.finish().unwrap();
        }
    }
}

#[cfg(all(test, feature = "deflate"))]
mod tests {
    use std::io::{self, Write};
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::{MaybeScopedJoinHandle, ParCompress, ParCompressBuilder};
    use crate::deflate::Gzip;
    use crate::{GzpError, ZWriter};

    #[derive(Debug)]
    struct FailingWriter {
        write_attempted: mpsc::Sender<()>,
    }

    impl Write for FailingWriter {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            let _ = self.write_attempted.send(());
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "sink is gone"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[derive(Debug)]
    struct PanickingWriter {
        write_attempted: mpsc::Sender<()>,
    }

    impl Write for PanickingWriter {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            let _ = self.write_attempted.send(());
            panic!("sink panicked");
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn wait_for_writer_thread<W: Write>(compressor: &ParCompress<'_, Gzip, W>) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let is_finished = match compressor.handle.as_ref().unwrap() {
                MaybeScopedJoinHandle::Static(handle) => handle.is_finished(),
                MaybeScopedJoinHandle::Scoped(handle) => handle.is_finished(),
            };
            if is_finished {
                return;
            }
            assert!(Instant::now() < deadline, "writer thread did not finish");
            std::thread::yield_now();
        }
    }

    fn compressor_with_failed_writer() -> ParCompress<'static, Gzip, FailingWriter> {
        let (write_attempted, write_attempted_rx) = mpsc::channel();
        let compressor = ParCompressBuilder::new()
            .num_threads(1)
            .unwrap()
            .from_writer(FailingWriter { write_attempted });

        write_attempted_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("writer did not attempt the gzip header");
        wait_for_writer_thread(&compressor);
        compressor
    }

    fn assert_pipeline_closed<W: Write>(compressor: &ParCompress<'_, Gzip, W>) {
        assert!(compressor.handle.is_none());
        assert!(compressor.tx_compressor.is_none());
        assert!(compressor.tx_writer.is_none());
    }

    fn assert_sink_error(error: GzpError) {
        match error {
            GzpError::Io(error) => {
                assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
                assert_eq!(error.to_string(), "sink is gone");
            },
            error => panic!("expected the sink's I/O error, got {:?}", error),
        }
    }

    #[test]
    fn finish_error_is_not_retried_by_drop() {
        let mut compressor = compressor_with_failed_writer();
        let result = catch_unwind(AssertUnwindSafe(move || {
            let result = compressor.finish();
            assert_pipeline_closed(&compressor);
            drop(compressor);
            result
        }));

        let error = result
            .expect("dropping after a failed finish must not panic")
            .expect_err("finish should report the sink error");
        assert_sink_error(error);
    }

    #[test]
    fn flush_error_is_not_retried_by_drop() {
        let mut compressor = compressor_with_failed_writer();
        let result = catch_unwind(AssertUnwindSafe(move || {
            let result = compressor.flush();
            assert_pipeline_closed(&compressor);
            drop(compressor);
            result
        }));

        let error = result
            .expect("dropping after a failed flush must not panic")
            .expect_err("flush should report the sink error");
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(error.to_string(), "sink is gone");
    }

    #[test]
    fn write_error_still_recovers_the_sink_error() {
        let mut compressor = compressor_with_failed_writer();
        let input = vec![0; compressor.buffer_size + 1];
        let result = catch_unwind(AssertUnwindSafe(move || {
            let result = compressor.write(&input);
            assert_pipeline_closed(&compressor);
            drop(compressor);
            result
        }));

        let error = result
            .expect("dropping after a failed write must not panic")
            .expect_err("write should report the sink error");
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(error.to_string(), "sink is gone");
    }

    #[test]
    fn scoped_finish_error_is_not_retried_by_drop() {
        let result = catch_unwind(AssertUnwindSafe(|| {
            std::thread::scope(|scope| {
                let (write_attempted, write_attempted_rx) = mpsc::channel();
                let mut compressor = ParCompressBuilder::new()
                    .num_threads(1)
                    .unwrap()
                    .from_borrowed_writer(FailingWriter { write_attempted }, scope);

                write_attempted_rx
                    .recv_timeout(Duration::from_secs(5))
                    .expect("writer did not attempt the gzip header");
                wait_for_writer_thread(&compressor);

                let error = compressor.finish().expect_err("finish should report the sink error");
                assert_pipeline_closed(&compressor);
                assert_sink_error(error);
                drop(compressor);
            });
        }));

        result.expect("dropping a failed scoped compressor must not panic");
    }

    #[test]
    fn writer_panic_is_resumed_only_once() {
        let (write_attempted, write_attempted_rx) = mpsc::channel();
        let mut compressor = ParCompressBuilder::new()
            .num_threads(1)
            .unwrap()
            .from_writer(PanickingWriter { write_attempted });
        write_attempted_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("writer did not attempt the gzip header");
        wait_for_writer_thread(&compressor);

        let result = catch_unwind(AssertUnwindSafe(move || {
            let panic = catch_unwind(AssertUnwindSafe(|| compressor.finish()));
            assert_pipeline_closed(&compressor);
            drop(compressor);
            panic
        }))
        .expect("dropping after resuming the writer panic must not panic again");

        let panic = result.expect_err("the writer panic should be resumed");
        let message = panic
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| panic.downcast_ref::<String>().map(String::as_str));
        assert_eq!(message, Some("sink panicked"));
    }
}
