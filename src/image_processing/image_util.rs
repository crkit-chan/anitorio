use core::time::Duration;

use crate::image_processing::frame_data::{ColorCountMap, GetJsFrameCallback};
use crate::prelude::*;
use crate::{GetNextFrameArgs, constants, ts};

pub fn color_counts_to_histogram(
    color_counts: ColorCountMap, size: u32, speed: i32,
) -> JsResult<imagequant::QuantizationResult> {
    let mut attr = imagequant::Attributes::new();
    attr.set_max_colors(size)?;
    attr.set_speed(speed)?;

    Ok({
        let mut hist = imagequant::Histogram::new(&attr);
        let color_counts =
            bytemuck::cast_vec(super::frame_data::normalize_color_count_map(color_counts));
        hist.add_colors(&color_counts, 0.0)?;
        hist.quantize(&attr)?
    })
}

/// Converts an RGB pixel to an integer using a utility function.
///
/// # Arguments
///
/// * `r` - Red channel.
/// * `g` - Green channel.
/// * `b` - Blue channel.
///
/// # Returns
///
/// A vector of ``CombinatorOutputs`` for the frame
#[cfg_attr(target_arch = "wasm32", target_feature(enable = "simd128"))]
pub fn color_frame_to_outputs(
    img: &image::DynamicImage, offset: UVec2, dim: UVec2,
) -> JsResult<Box<[i32]>> {
    #[cfg(target_arch = "wasm32")]
    {
        use core::arch::wasm32::{i8x16_shuffle, i8x16_splat, v128, v128_load, v128_store};

        let rgba =
            (img.as_rgba8()).ok_or_else(|| js_err!("Expected RGBA8, got '{:?}'", img.color()))?;

        let offset = offset.as_usizevec2();
        let dim = dim.as_usizevec2();
        let mut output: Vec<i32> = Vec::with_capacity(dim.element_product());

        let stride = rgba.width() as usize * 4;
        let raw = rgba.as_raw();
        let zero = i8x16_splat(0);

        for row in 0..dim.y {
            let start = (offset.y + row) * stride + offset.x * 4;
            let bytes = &raw[start..start + dim.x * 4];

            let mut i = 0;

            // SAFETY: `output` has capacity for `width * height` elements. Since
            // `row < height`, `row * width` is within that allocation.
            let output_ptr = unsafe { output.as_mut_ptr().add(row * dim.x) };

            #[expect(clippy::cast_ptr_alignment, reason = "v128_load uses unaligned memory")]
            #[expect(clippy::ptr_as_ptr, reason = "Cast to pass byte buf to v128_load")]
            while i + 4 <= dim.x {
                // SAFETY: `i + 4 <= width` guarantees at least 16 bytes remain in `bytes`.
                let input_ptr = unsafe { bytes.as_ptr().add(i * 4) as *const v128 };

                // SAFETY: WebAssembly SIMD loads permit unaligned memory accesses.
                let input = unsafe { v128_load(input_ptr) };
                let packed = i8x16_shuffle::<2, 1, 0, 16, 6, 5, 4, 16, 10, 9, 8, 16, 14, 13, 12, 16>(
                    input, zero,
                );

                // SAFETY: `i + 4 <= width` guarantees four remaining output elements.
                let output_ptr = unsafe { output_ptr.add(i) as *mut v128 };

                // SAFETY: WebAssembly SIMD stores permit unaligned memory accesses.
                unsafe { v128_store(output_ptr, packed) };

                i += 4;
            }
            while i < dim.x {
                let j = i * 4;

                // SAFETY: `i < width` guarantees the pointer is within the allocated output
                // capacity.
                let pixel_ptr = unsafe { output_ptr.add(i) };
                let value = rgb_to_int(bytes[j], bytes[j + 1], bytes[j + 2]).cast_signed();

                // SAFETY: `pixel_ptr` points to a valid, properly aligned, writable
                // `i32` slot within `output`'s allocated capacity. This slot has not
                // yet been initialized, and the assignment initializes it.
                unsafe { *pixel_ptr = value };
                i += 1;
            }

            // SAFETY: Every element in the current row has been initialized by
            // the SIMD and scalar loops. All previous rows were initialized
            // before their lengths were committed. `(row + 1) * width` does
            // not exceed the vector's allocated capacity.
            unsafe { output.set_len((row + 1) * dim.x) }; // Mark this row's output as initialized.
        }

        Ok(output.into_boxed_slice())
    }

    #[cfg(not(target_arch = "wasm32"))] // scalar fallback
    {
        Ok((view.to_image().into_raw().as_chunks::<4>().0.iter())
            .map(|&[r, g, b, ..]| super::image_util::rgb_to_int(r, g, b).cast_signed())
            .collect())
    }
}

pub async fn encode_gif(
    get_next_frame: GetJsFrameCallback,
    on_chunk: js_sys::Function<fn(js_sys::Uint8Array) -> ts::TsFut>, args: &EncodeGifArgs,
) -> JsResult {
    use alloc::rc::Rc;
    use core::cell::RefCell;

    use image::codecs::gif::{GifEncoder, Repeat};

    use crate::ioutil::CallbackWriter;

    let promises = Rc::new(const { RefCell::new(Vec::<ts::TsFut>::new()) });
    let promise_q = Rc::clone(&promises);

    // Custom writer that invokes a callback whenever chunk size is reached.
    let writer = CallbackWriter::new(|chunk| {
        let js_promise = on_chunk.call_n((&(&*chunk).into(),));
        promise_q.borrow_mut().push(js_promise?);
        Ok(())
    });
    let mut writer = io::BufWriter::with_capacity(1024 * 1024, writer);
    let mut encoder = GifEncoder::new_with_speed(&mut writer, i32::from(args.speed));
    (encoder.set_repeat(Repeat::Infinite))?;

    let in_buf = vec![0_u8; args.dim.element_product() as usize * 4];
    let flush = async || -> JsResult {
        let pending = core::mem::take(&mut *promises.borrow_mut());
        for promise in pending {
            promise.await?;
        }
        Ok(())
    };

    loop {
        let info: JsVideoFrameData = serde_wasm_bindgen::from_value({
            let js_args = GetNextFrameArgs {
                in_buffer:               wasm_slice(in_buf.as_slice()),
                dimensions:              None,
                high_quality_resampling: None,
                target_fps:              None,
                use_sparse_decoding:     None,
            };
            get_next_frame.call_n((&js_args.into(),))?.await?
        })?;
        if core::hint::unlikely(info.is_finished) {
            break;
        }

        let duration = Duration::from_secs_f64(info.duration.ok_or_js_err("Missing duration")?);
        let duration = image::Delay::from_saturating_duration(duration);
        let img = image::RgbaImage::from_raw(args.dim.x, args.dim.y, in_buf.clone())
            .ok_or_js_err("Invalid RGBA frame dimensions")?;
        let f = image::Frame::from_parts(img, 0, 0, duration);
        encoder.encode_frame(f)?;

        flush().await?;
    }

    Ok(())
}

/// Packs grayscale frames into output signals by bit-packing pixel values.
///
/// A single output represents the value of a single pixel across multiple
/// frames.
///
/// # Arguments
///
/// * `frames` - A slice of grayscale image frames.
/// * `prev_outputs` - Previous output values, for delta compression.
/// * `grayscale_bits` - Number of bits for grayscale conversion.
///
/// # Returns
///
/// A vector of JSON objects representing output filters.
pub fn grayscale_frames_to_outputs(
    frames: Box<[&image::DynamicImage]>, offset: UVec2, dim: UVec2, bits: u32,
) -> JsResult<Box<[i32]>> {
    assert!(!frames.is_empty(), "No frames provided for packing");
    assert!(
        matches!(bits, 1 | 4 | 8),
        "Unsupported grayscale bit depth '{bits}'"
    );

    let (offset, dim) = (offset.as_usizevec2(), dim.as_usizevec2());
    let n_pixels = dim.element_product();
    let base_dim = UVec2::from(frames[0].dimensions()).as_usizevec2();
    let mut outputs = Vec::with_capacity(n_pixels);
    let frames = (frames.into_iter().map(|img| {
        let curr_dim = UVec2::from(img.dimensions()).as_usizevec2();
        ensure!(
            curr_dim == base_dim,
            "Expected all frames to have the dimensions {base_dim}, but the current frame has \
             dimensions {curr_dim}",
        )?;

        let image::DynamicImage::ImageLuma8(ref v) = *img else {
            err_js!("All frames must be ImageLuma8, got '{:?}'", img.color());
        };

        Ok(v.as_raw())
    }))
    .collect::<JsResult<Box<_>>>()?;

    let get_target_i = |i: usize| {
        let x = offset.x + i.rem_euclid(dim.x);
        let y = offset.y + i.div_euclid(dim.x);
        x + y * base_dim.x
    };

    assert!(
        get_target_i(n_pixels - 1) < frames[0].len(),
        "Bad input offsets / dimensions"
    );

    for i in 0..n_pixels {
        let mut packed = 0_u32;
        let target_i = get_target_i(i);

        for (j, &raw) in frames.iter().enumerate() {
            #[cfg(feature = "unsafe")]
            {
                // SAFETY: Safe, we verified this before
                unsafe { core::hint::assert_unchecked(target_i < raw.len()) };
            };

            let pixel = raw[target_i];
            let value = match bits {
                1 => u32::from(pixel >= constants::GRAYSCALE_THRESH),
                4 => u32::from(pixel >> 4),
                8 => u32::from(pixel),
                _ => unreachable!(),
            };

            packed |= value << (j as u32 * bits);
        }

        outputs.push(packed.cast_signed());
    }

    Ok(outputs.into_boxed_slice())
}

pub fn palette_frames_to_outputs(
    palette: &ColorPalette, frames: Box<[image::GrayImage]>, dim: UVec2,
) -> JsResult<Box<[i32]>> {
    let dim = dim.as_usizevec2();
    let colors = palette.get_colors();

    ensure!(!frames.is_empty(), "No frames provided for packing")?;
    ensure!(!colors.is_empty(), "Palette cannot be empty")?;

    let bits_per_index = (colors.len() - 1).bit_width().max(1);
    ensure!(bits_per_index <= 32, "Palette too large to pack into i32")?;

    let frames_per_output = (32_u32.div_euclid(bits_per_index)) as usize;
    let n_groups = frames.len().div_ceil(frames_per_output);
    let n_pixels = dim.element_product();

    ensure!(
        frames.iter().all(|f| f.len() == n_pixels),
        "All frames must have identical dimensions, expected {n_pixels} but got {:?}. Target \
         dimensions: {dim}",
        frames.iter().map(|f| f.len()).collect::<Vec<_>>()
    )?;

    let mut outputs = boxed_slice![0_i32; n_pixels * n_groups];

    for (frame_i, frame) in frames.into_iter().enumerate() {
        let group_i = frame_i.div_euclid(frames_per_output);
        let frame_i = frame_i.rem_euclid(frames_per_output);

        let group_offset = group_i * n_pixels;
        let shift = frame_i as u32 * bits_per_index;

        for (pixel_i, &palette_i) in frame.iter().enumerate() {
            debug_ensure!(
                (palette_i as usize) < colors.len(),
                "palette_i ({palette_i}) was < than palette size ({})",
                colors.len()
            );
            outputs[group_offset + pixel_i] |= (u32::from(palette_i) << shift).cast_signed();
        }
    }

    Ok(outputs)
}

#[inline]
#[must_use]
pub const fn rgb_to_int(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

#[inline]
#[must_use]
pub const fn rgb_to_luma_bt709([r, g, b]: [u8; 3]) -> u8 {
    (2126 * r as u32 + 7152 * g as u32 + 722 * b as u32).div_euclid(10_000) as u8
}
