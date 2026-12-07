use std::collections::HashMap;
use std::io;
use std::pin::Pin;
use std::rc::Rc;
use std::time::Duration;

use glam::{DVec2, UVec2, uvec2};
use image::imageops;
use wasm_bindgen::JsValue;

use super::image_util;
use crate::constants::DEFAULT_FRAME_DELAY;
use crate::hash::IdentityHasherBuilder;
use crate::image_processing::image_util::LzwHistogramGenerator;
use crate::palette::ColorPalettePixelSlice;
use crate::prelude::*;
use crate::util::{format_duration, wasm_shared_memory};
use crate::{GetNextFrameArgs, constants, ts};

const MAX_PREVIEW_FPS: f64 = 65.536; // idk

pub type FrameCallback = dyn for<'a> Fn(
    &'a image::DynamicImage,
) -> Pin<Box<dyn Future<Output = Result<(), JsError>> + 'a>>;

pub type GetJsFrameCallback =
    js_sys::Function<fn(ts::TsIntoRust<GetNextFrameArgs>) -> ts::TsFut<JsValue>>;

#[derive(Default)]
pub struct FrameData<'a> {
    args:                ImageArgs,
    curr_n_us:           u64,
    decoder:             FrameDecoder<'a>,
    for_palette:         bool,
    fps_timer:           f64,
    histogram_generator: Option<Box<LzwHistogramGenerator>>,
    in_dim:              UVec2,
    in_frame_i:          usize,
    is_first:            bool,
    last_preview_time:   f64,
    latest_indices:      Option<Box<[u8]>>,
    on_frame:            Option<Rc<FrameCallback>>,
    out_dim_raw:         DVec2,
    out_frame_i:         usize,
    out_n_frames:        usize,
    palette:             Option<ColorPalette>,
    prev_img:            Option<(RC<image::DynamicImage>, u64)>,
    progress_msg:        String,
}
impl<'a> FrameData<'a> {
    /// Decodes the provided image data into a vector of frames based on the
    /// image type.
    ///
    /// Supported types: "gif" and "webp".
    ///
    /// # Arguments
    ///
    /// * `image_data` - A byte slice containing the image data.
    /// * `image_type` - The type of the image ("gif" or "webp").
    ///
    /// # Returns
    ///
    /// An iterator of `Frame` objects or a JavaScript error.
    pub fn new<R: BufReadSeek + 'a>(
        mut reader: R, args: &ImageArgs, js_next_frame: Option<GetJsFrameCallback>,
        on_frame: Option<Rc<FrameCallback>>, for_palette: bool,
    ) -> Result<Self, JsError> {
        #[inline]
        #[must_use]
        const fn expected_output_frames(n_ms: u64, fps: u32) -> usize {
            1 + ((n_ms * fps as u64).div_euclid(1000)) as usize
        }

        let mut args = args.clone();
        let state = match args.mime_type.as_str() {
            "image/gif" => {
                let mut options = gif::DecodeOptions::new();
                options.set_color_output(gif::ColorOutput::Indexed);
                options.skip_frame_decoding(for_palette && !args.spatial_palette);

                let decoder = options.read_info(Box::new(reader) as Box<dyn BufReadSeek>)?;
                let screen = gif_dispose::Screen::new_decoder(&decoder);

                FrameDecoderState::Gif(Box::new(GifData { decoder, screen }))
            },
            "image/webp" => {
                struct FramesInner<R: BufReadSeek> {
                    decoder: image_webp::WebPDecoder<R>,
                    current: u32,
                }
                impl<R: BufReadSeek> Iterator for FramesInner<R> {
                    type Item = Result<DynamicFrame, JsError>;

                    fn next(&mut self) -> Option<Self::Item> {
                        if self.current == self.decoder.num_frames() {
                            return None;
                        }

                        self.current += 1;
                        let (width, height) = self.decoder.dimensions();
                        let (img, delay) = if self.decoder.has_alpha() {
                            let mut img = image::RgbaImage::new(width, height);
                            match self.decoder.read_frame(&mut img) {
                                Ok(delay) => (image::DynamicImage::ImageRgba8(img), delay),
                                Err(image_webp::DecodingError::NoMoreFrames) => return None,
                                Err(e) => return Some(Err(js_err!("{e}"))),
                            }
                        } else {
                            let mut img = image::RgbImage::new(width, height);
                            match self.decoder.read_frame(&mut img) {
                                Ok(delay) => (image::DynamicImage::ImageRgb8(img), delay),
                                Err(image_webp::DecodingError::NoMoreFrames) => return None,
                                Err(e) => return Some(Err(js_err!("{e}"))),
                            }
                        };
                        let delay = image::Delay::from_numer_denom_ms(delay, 1);
                        Some(Ok(DynamicFrame::new(img, delay)))
                    }
                }

                let decoder = image_webp::WebPDecoder::new(reader)?;
                let frames = DynamicFrames::new(Box::new(FramesInner { decoder, current: 0 }));
                FrameDecoderState::Frames(frames)
            },
            t if t.starts_with("image/") || matches!(args.mode, Mode::Static { .. }) => {
                let use_combs = matches!(args.mode, Mode::Static { combs: true, .. });
                args.duration = Some(1000.0 * f64::from(use_combs));
                args.n_frames = Some(1);

                let dim = args.dimensions.ok_or_js_err("No image size")?;
                let mut data = Vec::new();
                reader.read_to_end(&mut data)?;

                let img = image::RgbaImage::from_raw(dim.x, dim.y, data)
                    .ok_or_js_err("buffer length must be width * height * 4")?;
                let frames = DynamicFrames::new(Box::new(std::iter::once(Ok(DynamicFrame::new(
                    image::DynamicImage::ImageRgba8(img),
                    image::Delay::from_numer_denom_ms(0, 1),
                ))))); // bruh
                FrameDecoderState::Frames(frames)
            },
            t if t.starts_with("video/") => {
                args.n_frames = None;
                FrameDecoderState::JsFrames(
                    js_next_frame.ok_or_js_err("JS next frame must be provided for videos")?,
                )
            },
            t => err_js!("Unsupported image type: '{t}'"),
        };

        let mut decoder =
            FrameDecoder::new(state, args.dimensions.ok_or_js_err("Missing dimensions!")?);

        decoder.target_fps = Some(u32::from(args.target_fps));
        decoder.high_quality_resampling = Some(!for_palette);
        decoder.use_sparse_decoding = (args.target_fps <= 10).then_some(true);

        let in_dim = args.dimensions.ok_or_js_err("Missing dimensions!")?;
        let scale_factor = (f64::from(args.max_size) / f64::from(in_dim.x))
            .min(f64::from(args.max_size) / f64::from(in_dim.y))
            .min(1.0);

        let mut obj = Self {
            out_n_frames: match args.mode {
                Mode::Static { .. } => 1,
                _ => expected_output_frames(
                    (args.duration.ok_or_js_err("FrameData missing 'duration' field")? * 1000.0)
                        as u64,
                    u32::from(args.target_fps.max(1)),
                ),
            },
            args,
            for_palette,
            fps_timer: now_ms(),
            decoder,
            histogram_generator: for_palette.then(|| Box::new(LzwHistogramGenerator::new())),
            in_dim,
            is_first: true,
            on_frame,
            out_dim_raw: scale_factor * DVec2::from(in_dim),
            ..Default::default()
        };
        obj.decoder.dim = obj.out_dim_raw();

        Ok(obj)
    }

    /// Returns the dimensions of the output frames.
    ///
    /// Note: This is truncated from the raw dimensions instead of rounded.
    #[inline]
    #[must_use]
    pub const fn out_dim(&self) -> UVec2 {
        let dim = self.out_dim_raw();
        if self.args.rotate.swaps_dimensions() {
            uvec2(dim.y, dim.x)
        } else {
            dim
        }
    }

    #[inline]
    #[must_use]
    const fn out_dim_raw(&self) -> UVec2 {
        let (w, h) = image_util::resize_dimensions(
            self.in_dim.x,
            self.in_dim.y,
            self.out_dim_raw.x.round() as u32,
            self.out_dim_raw.y.round() as u32,
            false,
        );
        uvec2(w, h)
    }

    #[inline]
    #[must_use]
    pub const fn curr_total_frames(&self) -> usize {
        self.in_frame_i
    }

    #[inline]
    #[must_use]
    pub const fn total_frames(&self) -> usize {
        self.out_n_frames
    }

    #[inline]
    #[must_use]
    pub fn with_progress_message(mut self, msg: impl Into<String>) -> Self {
        self.progress_msg = msg.into();
        self
    }

    #[crate::perf("FrameData::next()")]
    pub async fn next(&mut self) -> Result<Option<RC<image::DynamicImage>>, JsError> {
        let mut img: Option<RC<image::DynamicImage>> = None;
        let use_js_decode = matches!(self.decoder.state, FrameDecoderState::JsFrames { .. });

        if std::hint::unlikely(matches!(self.args.mode, Mode::Static { .. })) {
            let Some(FrameWithTime(f, timestamp)) = self.decoder.next_frame().await? else {
                return Ok(None);
            };
            img = Some(RC::new({
                let mut img = f.into_buffer();
                self.convert_frame(&mut img)?;
                img
            }));

            self.curr_n_us = timestamp;
        } else if std::hint::unlikely(self.out_frame_i == 0) {
            self.fps_timer = now_ms();
        }

        loop {
            if self.out_t_us() <= self.curr_n_us
                && let Some(ref prev) = self.prev_img
            {
                img = Some(RC::clone(&prev.0)); // Emit duplicate frames if necessary
                self.out_frame_i += 1;
            }

            // Flush any remaining frames
            if let Some(frame) = img {
                if let Some(callback) = self.on_frame.clone()
                    && now_ms() - self.last_preview_time >= 1000.0 / MAX_PREVIEW_FPS
                {
                    callback(frame.as_ref()).await?;
                    self.last_preview_time = now_ms();
                }

                return Ok(Some(frame));
            } else if self.out_t_us() >= self.curr_n_us {
                // If decoder is finished, we're done
                if std::hint::unlikely(self.decoder.is_finished()) {
                    return Ok(None);
                }

                let Some(FrameWithTime(frame, timestamp)) = self.decoder.next_frame().await? else {
                    continue; // On last input frame, continue in case there are remaining output frames
                };
                self.curr_n_us = timestamp + Duration::from(frame.delay()).as_micros() as u64;

                let img = {
                    let mut img = frame.into_buffer();
                    self.convert_frame(&mut img)?;
                    img
                };
                self.prev_img = Some((RC::new(img), self.curr_n_us));
                self.in_frame_i += 1;
            }

            if std::hint::unlikely(self.is_first) {
                self.is_first = false;
            } else {
                let (duration, progress): (f64, f64);
                let args = &self.args;

                if use_js_decode {
                    duration = args.duration.ok_or_js_err("Duration must be provided")?;
                    progress = (self.out_frame_i as f64 / f64::from(args.target_fps)) / duration;
                } else {
                    duration = self.out_n_frames as f64 / f64::from(args.target_fps);
                    progress = self.out_frame_i as f64 / self.out_n_frames as f64;
                }

                if std::hint::likely(!self.progress_msg.is_empty()) {
                    set_progress(
                        0.10,
                        0.90,
                        progress,
                        &format!(
                            "{} {}, {} / {}  ({:.1} FPS)",
                            self.progress_msg,
                            self.out_frame_i,
                            format_duration((progress * duration * 1000.0) as u128),
                            format_duration((duration * 1000.0) as u128),
                            1000.0 * self.out_frame_i as f64 / (now_ms() - self.fps_timer)
                        ),
                    );
                }
            }
        }
    }

    #[inline]
    #[must_use]
    pub fn with_palette(mut self, palette: Option<ColorPalette>) -> Self {
        self.palette = palette;
        self
    }

    #[inline]
    #[must_use]
    pub fn get_palette_colors(&self) -> Option<&ColorPalettePixelSlice> {
        self.palette.as_ref().map(ColorPalette::get_colors)
    }

    /// Returns the current output time in microseconds.
    #[inline]
    #[must_use]
    const fn out_t_us(&self) -> u64 {
        (self.out_frame_i as u64 * 1000 * 1000).div_euclid(u64::from(self.args.target_fps))
    }

    /// Converts the input frame to the target output using the specified
    /// settings.
    #[crate::perf("", false)]
    pub fn convert_frame(&mut self, img: &mut image::DynamicImage) -> Result<(), JsError> {
        let out_dim = self.out_dim_raw.round().as_uvec2();

        // 1. Apply custom filters.
        for f in &self.args.filters {
            *img = match *f {
                ImageFilter::Blur(sigma) => img.blur(sigma),
                ImageFilter::Brightness(value) => img.brighten(value),
                ImageFilter::Contrast(c) => img.adjust_contrast(c),
                ImageFilter::HueRotate(value) => img.huerotate(value),
                ImageFilter::Unsharpen(sigma, threshold) => img.unsharpen(sigma, threshold),
            };
        }

        // 2. Resample after filters, but before grayscale to preserve detail.
        *img = match self.args.resampling_filter {
            ResamplingFilter::Thumbnail => img.thumbnail(out_dim.x, out_dim.y),
            filter => img.resize(out_dim.x, out_dim.y, match filter {
                ResamplingFilter::Catrom => image::imageops::CatmullRom,
                ResamplingFilter::Gaussian => image::imageops::Gaussian,
                ResamplingFilter::Lanczos3 => image::imageops::Lanczos3,
                ResamplingFilter::Nearest => image::imageops::Nearest,
                ResamplingFilter::Triangle => image::imageops::Triangle,
                _ => err_js!("Invalid image filter '{filter:?}'"),
            }),
        };

        // 3. Grayscale after resampling
        if self.args.grayscale_bits > 0 {
            let mut luma = img.to_luma8(); // Luma after resize
            match self.args.grayscale_bits {
                1 => {
                    for p in luma.iter_mut() {
                        *p = 255 * u8::from(*p >= constants::GRAYSCALE_THRESH);
                    }
                },
                4 => {
                    for p in luma.iter_mut() {
                        *p &= 0xF0;
                    }
                },
                8 => {},
                _ => unreachable!(),
            }
            *img = image::DynamicImage::ImageLuma8(luma);
        }

        // 4. Lossless operations
        if self.args.flip.x() {
            imageops::flip_horizontal_in_place(img);
        }
        if self.args.flip.y() {
            imageops::flip_vertical_in_place(img);
        }
        match self.args.rotate as u16 {
            90 => *img = img.rotate90(),
            180 => imageops::rotate180_in_place(img),
            270 => *img = img.rotate270(),
            _ => (),
        }

        // 5. Palette at the very end
        if let Some(ref mut palette) = self.palette {
            let indices = palette.quantize_frame(img)?;
            let colors = palette.get_colors();

            self.latest_indices = Some(indices.iter().copied().collect());

            match *img {
                image::DynamicImage::ImageRgb8(ref mut inner) => {
                    for (pixel, v) in inner.as_chunks_mut::<3>().0.iter_mut().zip(indices) {
                        *pixel = colors[v as usize];
                    }
                },
                image::DynamicImage::ImageRgba8(ref mut inner) => {
                    for (pixel, v) in inner.as_chunks_mut::<4>().0.iter_mut().zip(indices) {
                        let [r, g, b] = colors[v as usize];
                        *pixel = [r, g, b, 255];
                    }
                },
                image::DynamicImage::ImageLuma8(ref mut inner) => {
                    for (pixel, v) in inner.iter_mut().zip(indices) {
                        *pixel = colors[v as usize][0];
                    }
                },
                _ => err_js!("Expected Rgba8 or Luma8, got '{:?}'", img.color()),
            }
        }

        Ok(())
    }

    /// Packs palette frames into output signals by bit-packing palette indices.
    ///
    /// A single output represents the palette indices of a single pixel across
    /// multiple frames.
    ///
    /// Each palette index uses the minimum number of bits required to represent
    /// the palette.
    ///
    /// # Arguments
    ///
    /// * `frames` - A slice of image frames.
    /// * `palette` - The RGBA palette used to identify pixel indices.
    ///
    /// # Returns
    ///
    /// A vector of packed palette indices. Each group of frames produces
    /// `width * height` outputs, in row-major order.
    #[inline]
    pub fn palette_frames_to_outputs(
        &self, frames: &[Box<[u8]>], width: usize, height: usize,
    ) -> Result<Box<[i32]>, JsError> {
        let Some(ref palette) = self.palette else {
            err_js!("palette_frames_to_outputs() called without a palette!");
        };
        image_util::palette_frames_to_outputs(palette, frames, width, height)
    }

    #[inline]
    #[must_use]
    #[allow(clippy::missing_const_for_fn, reason = "bug")]
    pub fn get_last_indices(&self) -> Option<&[u8]> {
        self.latest_indices.as_deref()
    }

    /// Picks one palette of `size` colors for all frames. Index 0 is always
    /// black, since black pixels are left out of the blueprint entirely.
    ///
    /// # Arguments
    ///
    /// * `frames` - The processed frames.
    /// * `size` - Number of palette entries, including black.
    ///
    /// # Returns
    ///
    /// The palette colors as RGB triples.
    pub async fn into_palette(mut self, size: u32, speed: i32) -> Result<ColorPalette, JsError> {
        let mut attr = imagequant::Attributes::new();
        attr.set_max_colors(size)?;
        attr.set_speed(speed)?;
        attr.set_swap_darkest_with_black(true); // function from our custom vendored

        if self.args.spatial_palette {
            let mut hist = imagequant::Histogram::new(&attr);

            while let Some(frame) = self.next().await? {
                let (width, height) = (frame.width() as usize, frame.height() as usize);
                let pixels: Vec<imagequant::RGBA> = match RC::unwrap_or_clone(frame) {
                    image::DynamicImage::ImageRgba8(rgba) => bytemuck::cast_vec(rgba.into_raw()),
                    image::DynamicImage::ImageLuma8(luma) => bytemuck::cast_vec(
                        luma.into_raw().into_iter().map(|l| [l, l, l, 255]).collect(),
                    ),
                    _ => unreachable!("Expected RGBA8 or LumaA8"),
                };
                let mut image = attr.new_image(pixels, width, height, 0.0)?;
                image.set_skip_alpha_check(true); // custom function from vendored imagequant

                #[crate::perf("add_image")]
                hist.add_image(&attr, &mut image)?;
            }

            let mut quant = hist.quantize(&attr)?;
            quant.set_dithering_level(1.0)?;

            return ColorPalette::new_spatial(quant, attr);
        }

        let mut result = if let Ok(p) = (self.to_gif_color_count_map())
            .and_then(|c| image_util::color_counts_to_histogram(c, size, speed))
        {
            p
        } else {
            let mut colors: ColorCountMap = HashMap::with_hasher(IdentityHasherBuilder::default());

            while let Some(frame) = self.next().await? {
                match RC::unwrap_or_clone(frame) {
                    image::DynamicImage::ImageRgba8(rgba) => {
                        for &pixel in rgba.into_raw().as_chunks::<4>().0 {
                            (colors.entry(pixel))
                                .and_modify(|c| *c = c.saturating_add(1))
                                .or_insert(1);
                        }
                    },
                    image::DynamicImage::ImageLuma8(luma) => {
                        for l in luma.into_raw() {
                            (colors.entry([l, l, l, 255]))
                                .and_modify(|c| *c = c.saturating_add(1))
                                .or_insert(1);
                        }
                    },
                    _ => unreachable!("Expected RGBA8 or LumaA8"),
                }
            }

            let mut hist = imagequant::Histogram::new(&attr);
            let color_counts_iter = normalize_color_count_map_iter(colors).map(|(color, count)| {
                imagequant::HistogramEntry { color: bytemuck::cast(color), count }
            });
            hist.add_colors(&color_counts_iter.collect::<Box<_>>(), 0.0)?;
            hist.quantize(&attr)?
        };

        ColorPalette::new_linear(result.palette().iter().map(|c| [c.r, c.g, c.b]).collect())
    }

    #[crate::perf("")]
    pub fn to_gif_color_count_map(&mut self) -> Result<ColorCountMap, JsError> {
        let FrameDecoderState::Gif(ref mut decoder) = self.decoder.state else {
            err_js!("Expected self.decoder to be a GIF decoder!");
        };
        let total_duration = self.args.duration;

        let mut colors: ColorCountMap = HashMap::with_hasher(IdentityHasherBuilder::default());
        let mut curr_total_duration = 0_u64;
        let mut frame_i = 0_usize;

        while let Some(frame) = decoder.decoder.read_next_frame()? {
            let duration_ms = u64::from(frame.delay) * 10; // `frame.delay` is in units of 10ms
            let transparent = frame.transparent;

            if frame_i.is_multiple_of(10)
                && let Some(total_duration) = total_duration
            {
                set_progress(
                    0.0,
                    1.0,
                    curr_total_duration as f64 / (1000.0 * total_duration),
                    "Finding GIF color palette...",
                );
            }

            // Efficiently compute the number of occurences of each colour index
            let counts = if self.for_palette
                && let Some(ref mut histogram) = self.histogram_generator
            {
                // Decode the rest of the chunks
                (histogram.decode_bytes(&frame.buffer))
                    .map_err(|e| js_err!("GIF LZW decoding failed: {e:?}"))?
            } else {
                crate::util::u8_histogram_8chunks(&frame.buffer)
            };
            let palette = decoder.decoder.palette()?;

            for (i, count) in counts.into_iter().enumerate() {
                if count == 0 || transparent == Some(i as u8) {
                    continue;
                }
                let i = i * 3;
                let rgba = [palette[i], palette[i + 1], palette[i + 2], 255];

                *colors.entry(rgba).or_default() += u128::from(count);
            }

            curr_total_duration += duration_ms;
            frame_i += 1;
        }

        Ok(colors)
    }
}

pub trait BufReadSeek: io::BufRead + io::Seek {}
impl<T: io::BufRead + io::Seek> BufReadSeek for T {}

enum FrameDecoderState<'a> {
    Frames(DynamicFrames<'a>),
    Gif(Box<GifData<'a>>),
    JsFrames(GetJsFrameCallback),
}
impl Default for FrameDecoderState<'_> {
    fn default() -> Self {
        Self::Frames(DynamicFrames { iterator: Box::new(std::iter::empty()) })
    }
}

/// A single animation frame
#[derive(Clone)]
pub struct DynamicFrame {
    buffer: image::DynamicImage,
    /// Delay between the frames in milliseconds
    delay:  image::Delay,
}
impl DynamicFrame {
    #[inline]
    #[must_use]
    pub const fn new(buffer: image::DynamicImage, delay: image::Delay) -> Self {
        Self { buffer, delay }
    }

    #[inline]
    #[must_use]
    pub fn into_buffer(self) -> image::DynamicImage {
        self.buffer
    }

    #[inline]
    #[must_use]
    pub const fn delay(&self) -> image::Delay {
        self.delay
    }
}

pub struct DynamicFrames<'a> {
    /// Delay between the frames in milliseconds
    iterator: Box<dyn Iterator<Item = Result<DynamicFrame, JsError>> + 'a>,
}
impl<'a> DynamicFrames<'a> {
    #[inline]
    #[must_use]
    pub const fn new(
        iterator: Box<dyn Iterator<Item = Result<DynamicFrame, JsError>> + 'a>,
    ) -> Self {
        Self { iterator }
    }
}
impl std::iter::Iterator for DynamicFrames<'_> {
    type Item = Result<DynamicFrame, JsError>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.iterator.next()
    }
}

struct GifData<'a> {
    decoder: gif::Decoder<Box<dyn BufReadSeek + 'a>>,
    screen:  gif_dispose::Screen,
}

pub type ColorCountMap = HashMap<[u8; 4], u128, IdentityHasherBuilder>;

pub fn normalize_color_count_map_iter(
    counts: ColorCountMap,
) -> impl Iterator<Item = ([u8; 4], u32)> {
    let max = counts.values().copied().max().unwrap_or(0);
    let scale_factor = f64::from(u32::MAX) / max.min(u128::from(u32::MAX)) as f64;
    counts.into_iter().map(move |(col, n)| (col, (scale_factor * n as f64) as u32))
}

#[derive(Clone)]
struct FrameWithTime(DynamicFrame, u64);

#[derive(Default)]
struct FrameDecoder<'a> {
    /// Current time in microseconds
    curr_n_us:               u64,
    /// Target dimensions to output
    dim:                     UVec2,
    /// `true` if finished
    finished:                bool,
    /// (Optional) - For JS frames only - indicates whether to request higher quality for frame resizing.
    /// E.g. for generating the palette, high quality is unecessary.
    high_quality_resampling: Option<bool>,
    state:                   FrameDecoderState<'a>,
    target_fps:              Option<u32>,
    use_sparse_decoding:     Option<bool>,
}
impl<'a> FrameDecoder<'a> {
    #[inline]
    #[must_use]
    const fn new(state: FrameDecoderState<'a>, dim: UVec2) -> Self {
        FrameDecoder {
            curr_n_us: 0,
            dim,
            finished: false,
            high_quality_resampling: None,
            state,
            target_fps: None,
            use_sparse_decoding: None,
        }
    }

    #[inline]
    #[must_use]
    const fn is_finished(&self) -> bool {
        self.finished
    }

    #[crate::perf("", false)]
    async fn next_frame(&mut self) -> Result<Option<FrameWithTime>, JsError> {
        Ok(match self.state {
            FrameDecoderState::Frames(ref mut frames) => {
                let frame = frames.next().transpose()?.map(|f| {
                    let delay = f.delay();
                    let output = FrameWithTime(f, self.curr_n_us);
                    let delay = if std::hint::unlikely(delay.numer_denom_ms().0 == 0) {
                        DEFAULT_FRAME_DELAY
                    } else {
                        delay.into()
                    };
                    self.curr_n_us += delay.as_micros() as u64;
                    output
                });
                self.finished = frame.is_none();
                frame
            },
            FrameDecoderState::Gif(ref mut data) => {
                let Some(frame) = data.decoder.read_next_frame()? else {
                    self.finished = true;
                    return Ok(None);
                };

                let duration_ms = u32::from(frame.delay) * 10; // frame.delay is in units of 10ms
                let duration_microseconds = u64::from(duration_ms) * 1000;
                data.screen.blit_frame(frame)?; // Advance the screen by 1 frame

                let (pixels, width, height) = data.screen.pixels_rgba().to_contiguous_buf();
                let bytes: &[u8] = bytemuck::cast_slice(&pixels);
                let img = image::RgbaImage::from_raw(width as u32, height as u32, bytes.to_vec())
                    .ok_or_js_err("Invalid RGBA frame dimensions")?;

                let img = image::DynamicImage::ImageRgba8(img);
                let duration = image::Delay::from_numer_denom_ms(duration_ms, 1);
                let frame = DynamicFrame::new(img, duration);
                let output = FrameWithTime(frame, self.curr_n_us);
                self.curr_n_us += duration_microseconds;

                Some(output)
            },
            FrameDecoderState::JsFrames(ref mut get_next_frame) => {
                let in_buf = vec![0_u8; self.dim.element_product() as usize * 4];
                let js_args = ts::TsIntoRust::new(&GetNextFrameArgs {
                    dimensions:              Some(self.dim),
                    high_quality_resampling: self.high_quality_resampling,
                    in_buffer:               wasm_shared_memory(&in_buf)?,
                    use_sparse_decoding:     self.use_sparse_decoding,
                    target_fps:              self.target_fps,
                })?;
                let result = get_next_frame.call_n((&js_args,))?.await?;
                let info: JsVideoFrameData = serde_wasm_bindgen::from_value(result)?;

                if std::hint::unlikely(info.is_finished) {
                    self.finished = true;
                    return Ok(None);
                }

                let duration =
                    Duration::from_secs_f64(info.duration.ok_or_js_err("Missing duration")?);
                let delay = image::Delay::from_saturating_duration(duration);
                let img = image::RgbaImage::from_raw(self.dim.x, self.dim.y, in_buf)
                    .ok_or_js_err("Invalid RGBA frame dimensions")?;

                Some(FrameWithTime(
                    DynamicFrame::new(image::DynamicImage::ImageRgba8(img), delay),
                    (info.timestamp.ok_or_js_err("Missing timestamp")? * 1000.0 * 1000.0) as u64,
                ))
            },
        })
    }
}
