use base64::engine::GeneralPurpose;
use base64::engine::general_purpose::STANDARD;
use base64::write::EncoderWriter;
use flate2::Compression;
use flate2::write::ZlibEncoder;
#[cfg(feature = "threads")]
use {
    alloc::sync::Arc,
    async_channel::{Receiver, Sender},
    core::sync::atomic::{AtomicU64, Ordering},
    gzp::{ZWriter as _, deflate::Zlib, par::compress::ParCompressBuilder},
    rayon::spawn,
};

use super::generator::BlueprintGenerator;
use crate::constants::FACTORIO_VERSION_PREFIX;
use crate::ioutil::CountingWriter;
use crate::prelude::*;

#[cfg(feature = "threads")]
enum CompressionMode {
    Blueprint,
    RawCompressed,
}

#[cfg(feature = "threads")]
#[derive(Default)]
struct CompressionState {
    amount: AtomicU64,
}

#[cfg(feature = "threads")]
struct ChannelWriter {
    tx: Sender<Result<bytes::Bytes, String>>,
}
#[cfg(feature = "threads")]
impl io::Write for ChannelWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if !buf.is_empty() {
            let chunk = bytes::Bytes::copy_from_slice(buf);

            futures_lite::future::block_on(self.tx.send(Ok(chunk)))
                .map_err(|e| io::Error::new(io::ErrorKind::BrokenPipe, e))?;
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(feature = "threads")]
fn compress(
    mode: &CompressionMode, n_threads: u8, input: &Receiver<Vec<u8>>,
    output: &Sender<Result<bytes::Bytes, String>>, state: &CompressionState,
) -> io::Result<()> {
    #[inline]
    fn encoder_write<W: io::Write>(
        encoder: ParCompressBuilder<Zlib>, writer: W, input: &Receiver<Vec<u8>>,
        state: &CompressionState,
    ) -> io::Result<W> {
        let mut encoder = encoder.from_writer(writer);
        while let Ok(chunk) = futures_lite::future::block_on(input.recv()) {
            encoder.write_all(&chunk)?;
            state.amount.store(encoder.amount(), Ordering::Relaxed);
        }
        encoder.finish().map_err(|e| io::Error::other(e.to_string()))
    }

    let writer = ChannelWriter { tx: output.clone() };
    let writer = io::BufWriter::with_capacity(64 * 1024, writer);
    let encoder = ParCompressBuilder::<Zlib>::new()
        .num_threads(usize::from(n_threads))
        .map_err(|e| io::Error::other(e.to_string()))?
        .compression_level(Compression::best());

    let mut writer = match *mode {
        CompressionMode::Blueprint => {
            let writer = EncoderWriter::new(writer, &STANDARD);
            encoder_write(encoder, writer, input, state)?.finish()?
        },
        CompressionMode::RawCompressed => encoder_write(encoder, writer, input, state)?,
    };
    writer.flush()
}

#[cfg(feature = "threads")]
struct Compressor {
    input:  Option<Sender<Vec<u8>>>,
    output: Receiver<Result<bytes::Bytes, String>>,
    state:  Arc<CompressionState>,
}
#[cfg(feature = "threads")]
impl Compressor {
    pub fn new(mode: CompressionMode, n_threads: u8) -> Self {
        let (input_tx, input_rx) = async_channel::bounded(4);
        let (output_tx, output_rx) = async_channel::unbounded();
        let state = Arc::new(CompressionState::default());
        let worker_state = Arc::clone(&state);

        spawn(move || {
            if let Err(e) = compress(&mode, n_threads, &input_rx, &output_tx, &worker_state) {
                _ = futures_lite::future::block_on(output_tx.send(Err(e.to_string())));
            }
        });
        Self { input: Some(input_tx), output: output_rx, state }
    }
    #[inline]
    pub async fn next_chunk(&self) -> Option<Result<bytes::Bytes, String>> {
        self.output.recv().await.ok()
    }
    #[inline]
    pub fn try_next_chunk(&self) -> Option<Result<bytes::Bytes, String>> {
        self.output.try_recv().ok()
    }
    #[inline]
    pub fn finish(&mut self) {
        self.input.take();
    }
}
#[cfg(feature = "threads")]
impl io::Write for Compressor {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if !buf.is_empty() {
            let input = (self.input.as_ref())
                .ok_or_else(|| io::Error::new(io::ErrorKind::BrokenPipe, "Compressor finished"))?;
            futures_lite::future::block_on(input.send(buf.to_vec()))
                .map_err(|e| io::Error::new(io::ErrorKind::BrokenPipe, e.to_string()))?;
        }
        Ok(buf.len())
    }
    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

enum OutputWriter<'a, W: io::Write> {
    Blueprint(Box<ZlibEncoder<EncoderWriter<'a, GeneralPurpose, W>>>),
    RawCompressed(ZlibEncoder<W>),
    #[cfg(feature = "threads")]
    ThreadedCompressed {
        compressor: Compressor,
        writer:     W,
    },
    Json(CountingWriter<W>),
}
impl<W: io::Write> io::Write for OutputWriter<'_, W> {
    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        match *self {
            Self::Blueprint(ref mut w) => w.flush(),
            Self::Json(ref mut w) => w.flush(),
            Self::RawCompressed(ref mut w) => w.flush(),
            #[cfg(feature = "threads")]
            Self::ThreadedCompressed { compressor: ref mut w, .. } => w.flush(),
        }
    }
    #[inline]
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match *self {
            Self::Blueprint(ref mut w) => w.write(buf),
            Self::Json(ref mut w) => w.write(buf),
            Self::RawCompressed(ref mut w) => w.write(buf),
            #[cfg(feature = "threads")]
            Self::ThreadedCompressed { compressor: ref mut w, .. } => w.write(buf),
        }
    }
}
impl<W: io::Write> OutputWriter<'_, W> {
    #[cfg(feature = "threads")]
    pub fn new_threaded(mode: CompressionMode, writer: W, n_threads: u8) -> Self {
        let compressor = Compressor::new(mode, n_threads);
        Self::ThreadedCompressed { compressor, writer }
    }

    #[cfg(feature = "threads")]
    pub async fn drain(&mut self) -> JsResult {
        if let Self::ThreadedCompressed { ref mut compressor, ref mut writer } = *self {
            while let Some(chunk) = compressor.next_chunk().await {
                writer.write_all(&chunk.map_js_err("Write error")?)?;
            }
        }
        Ok(())
    }
    #[cfg(feature = "threads")]
    pub fn drain_available(&mut self) -> JsResult {
        if let Self::ThreadedCompressed { ref mut compressor, ref mut writer } = *self {
            while let Some(chunk) = compressor.try_next_chunk() {
                writer.write_all(&chunk.map_js_err("Write error")?)?;
            }
        }
        Ok(())
    }
    pub fn finish(self) -> JsResult<W> {
        Ok(match self {
            Self::Blueprint(z) => z.finish()?.finish()?,
            Self::Json(mut w) => {
                w.flush()?;
                w.into_inner()
            },
            Self::RawCompressed(z) => z.finish()?,
            #[cfg(feature = "threads")]
            Self::ThreadedCompressed { compressor, writer } => {
                drop(compressor);
                writer
            },
        })
    }
}

pub struct BlueprintEncoder<'a, W: io::Write> {
    generator: BlueprintGenerator<'a>,
    writer:    OutputWriter<'a, W>,
}
impl<'a, W: io::Write> BlueprintEncoder<'a, W> {
    pub fn new(
        generator: BlueprintGenerator<'a>, args: &BlueprintArgs, mut writer: W,
    ) -> JsResult<Self> {
        if args.output_format == OutputFormat::Blueprint {
            let prefix = FACTORIO_VERSION_PREFIX.as_bytes();
            writer.write_all(prefix)?;
        }
        let writer = match args.output_format {
            #[cfg(feature = "threads")]
            OutputFormat::Blueprint if args.uses_threads() => {
                OutputWriter::new_threaded(CompressionMode::Blueprint, writer, args.n_threads)
            },
            OutputFormat::Blueprint => OutputWriter::Blueprint(Box::new(ZlibEncoder::new(
                EncoderWriter::new(writer, &STANDARD),
                Compression::best(),
            ))),
            #[cfg(feature = "threads")]
            OutputFormat::RawCompressed if args.uses_threads() => {
                OutputWriter::new_threaded(CompressionMode::RawCompressed, writer, args.n_threads)
            },
            OutputFormat::RawCompressed => {
                OutputWriter::RawCompressed(ZlibEncoder::new(writer, Compression::best()))
            },
            _ => OutputWriter::Json(CountingWriter::new(writer)),
        };
        Ok(Self { generator, writer })
    }

    pub fn amount(&self) -> u64 {
        match self.writer {
            OutputWriter::Blueprint(ref compressor) => compressor.total_in(),
            OutputWriter::RawCompressed(ref compressor) => compressor.total_in(),
            OutputWriter::Json(ref writer) => writer.amount(),
            OutputWriter::ThreadedCompressed { ref compressor, .. } => {
                compressor.state.amount.load(Ordering::Relaxed)
            },
        }
    }

    #[inline]
    pub async fn next(&mut self) -> JsResult<Option<()>> {
        if core::hint::unlikely(self.generator.done()) {
            return Ok(None);
        }
        self.generator.next_chunk(&mut self.writer).await?;

        #[cfg(feature = "threads")]
        {
            self.writer.drain_available()?;
        };

        Ok(Some(()))
    }

    #[allow(clippy::unused_async, unused_mut, reason = "Only enabled with threads")]
    pub async fn finish(mut self) -> JsResult<W> {
        set_progress("Finishing...", 1, 1)?;

        #[cfg(feature = "threads")]
        {
            if let OutputWriter::ThreadedCompressed { ref mut compressor, .. } = self.writer {
                compressor.finish();
            }
            self.writer.drain().await?;
        };

        self.writer.finish()
    }
}
