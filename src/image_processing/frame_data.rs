use alloc::rc::Rc;
use core::pin::Pin;
use core::time::Duration;

use super::image_util;
use crate::hash::U32Hasher;
use crate::palette::ColorPalettePixelSlice;
use crate::prelude::*;
use crate::util::format_duration;
use crate::{GetNextFrameArgs, constants, ts};

const MAX_PREVIEW_FPS: f64 = 65.536; // idk

pub type FrameCallback =
    dyn for<'a> Fn(&'a image::DynamicImage) -> Pin<Box<dyn Future<Output = JsResult> + 'a>>;

pub type GetJsFrameCallback =
    js_sys::Function<fn(ts::TsIntoRust<GetNextFrameArgs>) -> ts::TsFut<JsValue>>;

#[derive(Default)]
pub struct FrameData<'a> {
    args:              ImageArgs,
    curr_n_us:         u64,
    decoder:           FrameDecoder<'a>,
    for_palette:       bool,
    fps_timer:         f64,
    in_frame_i:        usize,
    is_first:          bool,
    last_preview_time: f64,
    latest_indices:    Option<Box<[u8]>>,
    on_frame:          Option<Rc<FrameCallback>>,
    out_frame_i:       usize,
    out_n_frames:      usize,
    palette:           Option<ColorPalette>,
    prev_img:          Option<(RC<image::DynamicImage>, u64)>,
    progress_msg:      String,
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
    ) -> JsResult<Self> {
        let &ImageArgs { allow_js_resize, .. } = args;

        let mut args = args.clone();
        let in_dim = args.in_dim.ok_or_js_err("Missing dimensions!")?;
        let state = match args.mime_type.as_str() {
            "image/gif" => {
                let mut options = gif::DecodeOptions::new();
                options.set_color_output(gif::ColorOutput::Indexed);
                // options.skip_frame_decoding(for_palette);

                let decoder = options.read_info(Box::new(reader) as Box<_>)?;
                let screen = gif_dispose::Screen::new_decoder(&decoder);
                let gif_data = GifData { decoder: Some(decoder), screen };

                FrameDecoderState::Gif(Box::new(gif_data))
            },
            "image/webp" => {
                struct FramesInner<R: BufReadSeek> {
                    current: u32,
                    decoder: image_webp::WebPDecoder<R>,
                }
                impl<R: BufReadSeek> Iterator for FramesInner<R> {
                    type Item = JsResult<DynamicFrame>;
                    fn next(&mut self) -> Option<Self::Item> {
                        if self.current >= self.decoder.num_frames() {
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
                args.n_frames = 1.try_into().ok();

                let mut data = Vec::new();
                reader.read_to_end(&mut data)?;

                let img = image::RgbaImage::from_raw(in_dim.x, in_dim.y, data)
                    .ok_or_js_err("buffer length must be width * height * 4")?;
                let frames = DynamicFrames::new(Box::new(core::iter::once(Ok(DynamicFrame::new(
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

        let mut decoder = FrameDecoder::new(state);

        decoder.high_quality_resampling = Some(!for_palette);
        decoder.target_fps = Some(u32::from(args.target_fps));
        decoder.use_sparse_decoding = (args.target_fps <= 10).then_some(true);

        let mut result = Self {
            out_n_frames: if let Mode::Static { .. } = args.mode {
                1
            } else {
                let duration = args.duration.ok_or_js_err("Missing 'duration' in imageArgs")?;
                let fps = f64::from(args.target_fps.max(1));
                1 + (duration * fps) as usize
            },
            args,
            decoder,
            for_palette,
            is_first: true,
            on_frame,
            ..Default::default()
        };

        if allow_js_resize && result.decoder.uses_js_decode() {
            result.decoder.dim = result.out_dim_raw();
            result.decoder.out_dim = result.out_dim();
        } else {
            result.decoder.dim = in_dim;
            result.decoder.out_dim = in_dim;
        }

        Ok(result)
    }

    #[inline]
    #[must_use]
    pub const fn fps(&self) -> u8 {
        self.args.target_fps
    }

    /// Returns the dimensions of the output frames.
    ///
    /// Note: This is truncated from the raw dimensions instead of rounded.
    #[inline]
    #[must_use]
    pub fn out_dim(&self) -> UVec2 {
        let d = self.out_dim_raw();
        if self.args.rotate.swaps_dimensions() { d.yx() } else { d }
    }

    /// Returns the raw output dimensions, before accounting for image rotation.
    #[inline]
    #[must_use]
    #[allow(clippy::expect_used, reason = "Should throw")]
    pub const fn out_dim_raw(&self) -> UVec2 {
        self.args.out_dim.expect("Missing 'out_dim' in imageArgs!")
    }

    #[inline]
    #[must_use]
    pub const fn total_frames(&self) -> usize {
        self.out_n_frames
    }

    #[inline]
    #[must_use]
    #[allow(clippy::expect_used, reason = "Should throw")]
    pub const fn total_duration(&self) -> f64 {
        self.args.duration.expect("Missing 'duration' in imageArgs!")
    }

    #[inline]
    #[must_use]
    pub fn with_progress_message<S: Into<String>>(mut self, msg: S) -> Self {
        self.progress_msg = msg.into();
        self
    }

    #[crate::perf("__ FrameData::next()")]
    pub async fn next(&mut self) -> JsResult<Option<RC<image::DynamicImage>>> {
        let mut img: Option<RC<image::DynamicImage>> = None;

        if core::hint::unlikely(matches!(self.args.mode, Mode::Static { .. })) {
            let Some((f, timestamp)) = self.decoder.next_frame().await? else {
                return Ok(None);
            };
            img = Some(RC::new(self.convert_frame(f.into_buffer())?));

            self.curr_n_us = timestamp;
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
                if core::hint::unlikely(self.fps_timer == 0.0) {
                    self.fps_timer = now_ms();
                }

                if let Some(callback) = self.on_frame.clone()
                    && now_ms() - self.last_preview_time >= 1000.0 / MAX_PREVIEW_FPS
                {
                    callback(frame.as_ref()).await?;
                    self.last_preview_time = now_ms();
                }

                return Ok(Some(frame));
            } else if self.out_t_us() >= self.curr_n_us {
                // If decoder is finished, we're done
                if core::hint::unlikely(self.decoder.is_finished()) {
                    return Ok(None);
                }

                let Some((frame, timestamp)) = self.decoder.next_frame().await? else {
                    continue; // On last input frame, continue in case there are remaining output frames
                };
                self.curr_n_us = timestamp + Duration::from(frame.delay()).as_micros() as u64;

                let img = self.convert_frame(frame.into_buffer())?;
                self.prev_img = Some((RC::new(img), self.curr_n_us));
                self.in_frame_i += 1;
            }

            if core::hint::unlikely(self.is_first) {
                self.is_first = false;
            } else {
                let (duration, progress): (f64, f64);

                if self.decoder.uses_js_decode() {
                    duration = self.total_duration();
                    progress = (self.out_frame_i as f64 / f64::from(self.fps())) / duration;
                } else {
                    duration = self.out_n_frames as f64 / f64::from(self.fps());
                    progress = self.out_frame_i as f64 / self.out_n_frames as f64;
                }

                if core::hint::likely(!self.progress_msg.is_empty()) {
                    set_progress(
                        0.10,
                        0.90,
                        progress,
                        format!(
                            "{} {}, {} / {}  ({:.1} FPS)",
                            self.progress_msg,
                            self.out_frame_i,
                            format_duration((progress * duration * 1000.0) as u128),
                            format_duration((duration * 1000.0) as u128),
                            1000.0 * self.out_frame_i as f64 / (now_ms() - self.fps_timer)
                        ),
                    )?;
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
        (self.out_frame_i as u64 * 1000 * 1000).div_euclid(u64::from(self.fps()))
    }

    pub fn apply_filters(&self, img: &mut image::DynamicImage) {
        use image::imageops::colorops;

        for f in &self.args.filters {
            match *f {
                ImageFilter::Blur { sigma } => *img = img.blur(sigma),
                ImageFilter::Brightness { value } => colorops::brighten_in_place(img, value),
                ImageFilter::Contrast { value } => colorops::contrast_in_place(img, value),
                ImageFilter::HueRotate { value } => colorops::huerotate_in_place(img, value),
                ImageFilter::Unsharpen { sigma, threshold } => {
                    *img = img.unsharpen(sigma, threshold);
                },
            }
        }
    }

    /// Converts the input frame to the target output using the specified
    /// settings.
    #[crate::perf("")]
    pub fn convert_frame(&mut self, mut img: image::DynamicImage) -> JsResult<image::DynamicImage> {
        use image::imageops;

        let out_dim = if self.decoder.uses_js_decode() {
            self.out_dim()
        } else {
            self.out_dim_raw()
        };

        // 1. Apply custom filters.
        self.apply_filters(&mut img);

        // 2. Resample after filters, but before grayscale to preserve detail.
        if UVec2::from(img.dimensions()) != out_dim {
            img = #[crate::perf("Resize image (Rust)")]
            match self.args.resampling_filter {
                ResamplingFilter::Thumbnail => img.thumbnail_exact(out_dim.x, out_dim.y),
                filter => img.resize_exact(out_dim.x, out_dim.y, match filter {
                    ResamplingFilter::Catrom => imageops::CatmullRom,
                    ResamplingFilter::Gaussian => imageops::Gaussian,
                    ResamplingFilter::Lanczos3 => imageops::Lanczos3,
                    ResamplingFilter::Nearest => imageops::Nearest,
                    ResamplingFilter::Triangle => imageops::Triangle,
                    _ => err_js!("Invalid image filter '{filter:?}'"),
                }),
            };
        }

        // 3. Grayscale after resampling
        if self.args.grayscale_bits > 0 {
            #[inline]
            fn quantize_luma(p: u8, bits: u8) -> u8 {
                match bits {
                    1 => 0xFF * u8::from(p >= constants::GRAYSCALE_THRESH),
                    4 => p & 0xF0,
                    8 => p,
                    _ => unreachable!(),
                }
            }

            let mut buf = image::ImageBuffer::new(img.width(), img.height());
            buf.set_color_space(img.color_space())?;

            match img {
                image::DynamicImage::ImageRgba8(rgba) => {
                    for (dst, &v) in buf.iter_mut().zip(rgba.into_raw().as_chunks::<4>().0) {
                        let grayscale = image_util::rgb_to_luma_bt709([v[0], v[1], v[2]]);
                        *dst = quantize_luma(grayscale, self.args.grayscale_bits);
                    }
                },
                image::DynamicImage::ImageRgb8(rgb) => {
                    for (dst, &v) in buf.iter_mut().zip(rgb.into_raw().as_chunks::<3>().0) {
                        let grayscale = image_util::rgb_to_luma_bt709(v);
                        *dst = quantize_luma(grayscale, self.args.grayscale_bits);
                    }
                },
                image::DynamicImage::ImageLuma8(luma) => {
                    for (dst, grayscale) in buf.iter_mut().zip(luma.into_raw().into_iter()) {
                        *dst = quantize_luma(grayscale, self.args.grayscale_bits);
                    }
                },
                _ => unreachable!(),
            }

            img = image::DynamicImage::ImageLuma8(buf);
        }

        // 4. Lossless operations
        if !self.decoder.uses_js_decode() {
            match self.args.flip {
                f if f.x() => imageops::flip_horizontal_in_place(&mut img),
                f if f.y() => imageops::flip_vertical_in_place(&mut img),
                _ => {},
            }
            match self.args.rotate as u16 {
                90 => img = img.rotate90(),
                180 => imageops::rotate180_in_place(&mut img),
                270 => img = img.rotate270(),
                _ => {},
            }
        }

        // 5. Palette at the very end
        #[crate::perf("Palette")]
        if let Some(ref mut palette) = self.palette {
            let indices = palette.quantize_frame(&img)?;
            let colors: Box<[[u8; 4]]> =
                palette.get_colors().iter().copied().map(bytemuck::cast).collect();

            self.latest_indices = Some(indices.iter().copied().collect());

            match img {
                image::DynamicImage::ImageRgb8(ref mut inner) => {
                    for (pixel, v) in inner.as_chunks_mut::<3>().0.iter_mut().zip(indices) {
                        // SAFETY: must be a valid palette index
                        #[cfg(feature = "unsafe")]
                        unsafe {
                            core::hint::assert_unchecked((v as usize) < colors.len());
                        };
                        let [r, g, b, ..] = colors[v as usize];
                        *pixel = [r, g, b];
                    }
                },
                image::DynamicImage::ImageRgba8(ref mut inner) => {
                    for (pixel, v) in inner.as_chunks_mut::<4>().0.iter_mut().zip(indices) {
                        // SAFETY: must be a valid palette index
                        #[cfg(feature = "unsafe")]
                        unsafe {
                            core::hint::assert_unchecked((v as usize) < colors.len());
                        };
                        *pixel = colors[v as usize];
                    }
                },
                image::DynamicImage::ImageLuma8(ref mut inner) => {
                    let colors: Box<[u8]> = colors.into_iter().map(|v| v[0]).collect();

                    for (pixel, v) in inner.iter_mut().zip(indices) {
                        // SAFETY: must be a valid palette index
                        #[cfg(feature = "unsafe")]
                        unsafe {
                            core::hint::assert_unchecked((v as usize) < colors.len());
                        };
                        *pixel = colors[v as usize];
                    }
                },
                _ => err_js!("Expected Rgba8 or Luma8, got '{:?}'", img.color()),
            }
        }

        Ok(img)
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
        &self, frames: Box<[image::GrayImage]>, dim: USizeVec2,
    ) -> JsResult<Box<[i32]>> {
        let palette = (self.palette.as_ref())
            .ok_or_js_err("palette_frames_to_outputs() called without a palette!")?;
        image_util::palette_frames_to_outputs(palette, frames, dim)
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
    /// * `size` - Number of palette entries, including black.
    /// * `speed` - Quality control.
    ///
    /// # Returns
    ///
    /// The palette colors as RGB triples.
    pub async fn into_palette(mut self, size: u32, speed: i32) -> JsResult<ColorPalette> {
        // Capture use_spatial_palette beforehand since we consume self later
        let ImageArgs { use_spatial_palette, .. } = self.args;
        let mut attr = imagequant::Attributes::new();
        attr.set_max_colors(size)?;
        attr.set_speed(speed)?;

        let mut result = if use_spatial_palette {
            let mut hist = imagequant::Histogram::new(&attr);

            while let Some(frame) = self.next().await? {
                let dim = UVec2::from(frame.dimensions()).as_usizevec2();
                let pixels: Vec<imagequant::RGBA> = match RC::unwrap_or_clone(frame) {
                    image::DynamicImage::ImageRgba8(rgba) => bytemuck::cast_vec(rgba.into_raw()),
                    image::DynamicImage::ImageLuma8(luma) => bytemuck::cast_vec(
                        luma.into_raw().into_iter().map(|l| [l, l, l, 255]).collect(),
                    ),
                    _ => unreachable!("Expected RGBA8 or LumaA8"),
                };
                let mut img = attr.new_image(pixels, dim.x, dim.y, 0.0)?;
                img.set_skip_alpha_check(true); // custom function from vendored imagequant
                hist.add_image(&attr, &mut img)?;
            }
            let mut quant = hist.quantize(&attr)?;
            quant.set_dithering_level(1.0)?;
            quant
        } else if matches!(self.decoder.state, FrameDecoderState::Gif(..)) {
            let counts = self.into_gif_color_count_map().await?;
            image_util::color_counts_to_histogram(counts, size, speed)?
        } else {
            let mut i = 0_u128;
            let mut out_dim: Option<u128> = None;
            let mut colors: ColorCountMap = HashMap::with_hasher(<_>::default());

            while let Some(frame) = self.next().await? {
                let out_dim = *out_dim
                    .get_or_insert_with(|| u128::from(frame.width()) * u128::from(frame.height()));

                match RC::unwrap_or_clone(frame) {
                    image::DynamicImage::ImageRgba8(rgba) => {
                        for &pixel in rgba.into_raw().as_chunks::<4>().0 {
                            let pixel = bytemuck::cast(pixel);
                            colors.entry(pixel).and_modify(|c| *c += 1).or_insert(1);
                        }
                    },
                    image::DynamicImage::ImageLuma8(luma) => {
                        for l in luma.into_raw() {
                            let pixel = bytemuck::cast([l, l, l, 255]);
                            colors.entry(pixel).and_modify(|c| *c += 1).or_insert(1);
                        }
                    },
                    _ => unreachable!("Expected RGBA8 or LumaA8"),
                }

                if i.is_multiple_of(16) {
                    let counts = colors.iter().map(|(&c, &n)| (bytemuck::cast(c), n)).collect();
                    crate::callbacks::set_color_counts(counts, (i + 1) * out_dim, false)?;
                }

                i += 1;
            }

            let mut hist = imagequant::Histogram::new(&attr);
            let color_counts = bytemuck::cast_vec(normalize_color_count_map(colors));
            hist.add_colors(&color_counts, 0.0)?;
            hist.quantize(&attr)?
        };

        let counts = result.palette().iter().map(|&c| (bytemuck::cast(c), 1)).collect();
        crate::callbacks::set_color_counts(counts, u128::from(size), true)?;

        if use_spatial_palette {
            ColorPalette::new_spatial(result, attr)
        } else {
            ColorPalette::new_linear(bytemuck::cast_slice(result.palette()).into())
        }
    }

    #[crate::perf("")]
    async fn into_gif_color_count_map(mut self) -> JsResult<ColorCountMap> {
        assert!(
            self.for_palette,
            "into_gif_color_count_map() requires self.for_palette"
        );

        let total_duration = self.args.duration;
        let FrameDecoderState::Gif(ref mut decoder) = self.decoder.state else {
            err_js!("Expected self.decoder to be a GIF decoder!");
        };

        let decoder = decoder.decoder.take().ok_or_js_err("No GIF decoder!")?;
        let mut curr_total_duration = 0_u128;
        let mut screen = gif_dispose::IndexedScreen::new_decoder(&decoder);
        let count_per_frame = u128::from(decoder.width()) * u128::from(decoder.height());

        for (frame_i, frame) in decoder.into_iter().enumerate() {
            let frame = frame?;
            let delay = u128::from(frame.delay);
            let duration_ms = delay * 10; // `frame.delay` is in units of 10ms

            screen.blit_frame(&frame)?;

            if frame_i.is_multiple_of(16)
                && let Some(total_duration) = total_duration
            {
                set_progress(
                    0.0,
                    1.0,
                    curr_total_duration as f64 / (1000.0 * total_duration),
                    "Finding GIF color palette...",
                )?;
                let counts = screen.indices().iter().map(|(&a, &b)| (a, b)).collect();
                let total = curr_total_duration.div_euclid(10) * count_per_frame;

                crate::callbacks::set_color_counts(counts, total, false)?;
            }

            curr_total_duration += duration_ms;
        }

        let colour_durations = screen.finish();
        Ok(colour_durations.into_iter().map(|(c, n)| (bytemuck::cast(c), n)).collect())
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
        Self::Frames(DynamicFrames { iterator: Box::new(core::iter::empty()) })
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
    pub const fn into_buffer(self) -> image::DynamicImage {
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
    iterator: Box<dyn Iterator<Item = JsResult<DynamicFrame>> + 'a>,
}
impl<'a> DynamicFrames<'a> {
    #[inline]
    #[must_use]
    pub const fn new(iterator: Box<dyn Iterator<Item = JsResult<DynamicFrame>> + 'a>) -> Self {
        Self { iterator }
    }
}
impl core::iter::Iterator for DynamicFrames<'_> {
    type Item = JsResult<DynamicFrame>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.iterator.next()
    }
}

struct GifData<'a> {
    decoder: Option<gif::Decoder<Box<dyn BufReadSeek + 'a>>>,
    screen:  gif_dispose::Screen,
}

pub type ColorCountMap = HashMap<u32, u128, U32Hasher>;

pub fn normalize_color_count_map(counts: ColorCountMap) -> Vec<ColorCountEntry> {
    let max = counts.values().copied().max().unwrap_or(0);
    let scale = f64::from(u32::MAX) / max.min(u128::from(u32::MAX)) as f64;
    (counts.into_iter().map(|(color, count)| ColorCountEntry {
        color: bytemuck::cast(color),
        count: (scale * count as f64) as u32,
    }))
    .collect()
}

#[repr(C)]
#[derive(Debug, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ColorCountEntry {
    pub color: [u8; 4],
    pub count: u32,
}

type FrameWithTime = (DynamicFrame, u64);

#[derive(Default)]
struct FrameDecoder<'a> {
    /// Current time in microseconds
    curr_n_us:               u64,
    /// Target dimensions to output
    dim:                     UVec2,
    /// `true` if finished
    finished:                bool,
    /// (Optional) - For JS frames only - indicates whether to request higher quality for frame
    /// resizing. E.g. for generating the palette, high quality is unecessary.
    high_quality_resampling: Option<bool>,
    out_dim:                 UVec2,
    state:                   FrameDecoderState<'a>,
    target_fps:              Option<u32>,
    use_sparse_decoding:     Option<bool>,
}
impl<'a> FrameDecoder<'a> {
    #[inline]
    #[must_use]
    fn new(state: FrameDecoderState<'a>) -> Self {
        Self { state, ..Default::default() }
    }

    #[inline]
    #[must_use]
    const fn is_finished(&self) -> bool {
        self.finished
    }

    #[inline]
    #[must_use]
    const fn uses_js_decode(&self) -> bool {
        matches!(self.state, FrameDecoderState::JsFrames { .. })
    }

    async fn next_frame(&mut self) -> JsResult<Option<FrameWithTime>> {
        Ok(match self.state {
            FrameDecoderState::Frames(ref mut frames) => {
                let frame = frames.next().transpose()?.map(|f| {
                    let delay = f.delay();
                    let output = (f, self.curr_n_us);
                    let delay = if core::hint::unlikely(delay.numer_denom_ms().0 == 0) {
                        constants::DEFAULT_FRAME_DELAY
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
                let Some(frame) = (data.decoder.as_mut())
                    .ok_or_js_err("Decoder already consumed")?
                    .read_next_frame()?
                else {
                    self.finished = true;
                    return Ok(None);
                };

                data.screen.blit_frame(frame)?; // Advance the screen by 1 frame

                let (pixels, width, height) = data.screen.pixels_rgba().to_contiguous_buf();
                let bytes: &[u8] = bytemuck::cast_slice(&pixels);
                let img = image::RgbaImage::from_raw(width as u32, height as u32, bytes.to_vec())
                    .ok_or_js_err("Invalid RGBA frame dimensions")?;

                let duration_millis = u32::from(frame.delay) * 10; // frame.delay is in units of 10ms
                let duration = image::Delay::from_numer_denom_ms(duration_millis, 1);
                let frame = DynamicFrame::new(image::DynamicImage::ImageRgba8(img), duration);
                let output = (frame, self.curr_n_us);
                self.curr_n_us += u64::from(duration_millis) * 1000;

                Some(output)
            },
            FrameDecoderState::JsFrames(ref mut get_next_frame) => {
                let &mut Self { dim, out_dim, .. } = self;
                let target_len = dim.element_product() as usize * 4;

                // NOTE: Do not read from this Vec until after the JS write
                let mut in_buf = Vec::with_capacity(target_len);
                let js_args = GetNextFrameArgs {
                    dimensions:              Some(dim),
                    high_quality_resampling: self.high_quality_resampling,
                    // SAFETY: Passes uninitialised memory. Safe as long as JS does not read the
                    // memory.
                    in_buffer:               unsafe {
                        wasm_slice_raw(in_buf.as_mut_ptr(), target_len)
                    },
                    use_sparse_decoding:     self.use_sparse_decoding,
                    target_fps:              self.target_fps,
                };

                #[crate::perf("next frame")]
                let result = get_next_frame.call_n((&js_args.into(),))?.await?;
                let info: JsVideoFrameData = serde_wasm_bindgen::from_value(result)?;

                // SAFETY: Safe, JS has now written to it
                unsafe { in_buf.set_len(target_len) };

                if core::hint::unlikely(info.is_finished) {
                    self.finished = true;
                    return Ok(None);
                }

                let duration =
                    Duration::from_secs_f64(info.duration.ok_or_js_err("Missing duration")?);
                let delay = image::Delay::from_saturating_duration(duration);
                let img = image::RgbaImage::from_raw(out_dim.x, out_dim.y, in_buf)
                    .ok_or_js_err("Invalid RGBA frame dimensions")?;

                Some((
                    DynamicFrame::new(image::DynamicImage::ImageRgba8(img), delay),
                    (info.timestamp.ok_or_js_err("Missing timestamp")? * 1000.0 * 1000.0) as u64,
                ))
            },
        })
    }
}
