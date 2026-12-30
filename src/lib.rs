#![feature(
    alloc_io,
    const_cmp,
    const_convert,
    const_default,
    const_destruct,
    const_index,
    const_ops,
    const_trait_impl,
    likely_unlikely,
    proc_macro_hygiene,
    stmt_expr_attributes,
    thread_local
)]
#![warn(clippy::all)]
#![warn(clippy::pedantic)]
#![warn(clippy::nursery)]
// Specific overrides
#![allow(clippy::cast_possible_truncation, reason = "util")]
#![allow(clippy::cast_precision_loss, reason = "util")]
#![allow(clippy::cast_sign_loss, reason = "util")]
#![allow(clippy::future_not_send, reason = "Used a lot due to WASM / JS code")]
#![allow(clippy::match_wildcard_for_single_variants, reason = "I do this quite a lot")]
#![allow(clippy::missing_errors_doc, reason = "util")]
#![allow(clippy::redundant_closure_for_method_calls, reason = "Annoying")]
#![allow(clippy::too_many_lines, reason = "Ya")]
// General Warnings
#![warn(clippy::alloc_instead_of_core, reason = "Util")]
#![warn(clippy::allow_attributes_without_reason)]
#![warn(clippy::big_endian_bytes)]
#![warn(clippy::bool_to_int_with_if, reason = "More concise")]
#![warn(clippy::decimal_literal_representation)]
#![warn(clippy::deref_by_slicing)]
#![warn(clippy::empty_enum_variants_with_brackets, reason = "Utility")]
#![warn(clippy::empty_structs_with_brackets)]
#![warn(clippy::expect_used, reason = "Yes, I want clean errors")]
#![warn(clippy::get_unwrap)]
#![warn(clippy::host_endian_bytes)]
#![warn(clippy::if_then_some_else_none)]
#![warn(clippy::infinite_loop, reason = "Cool")]
#![warn(clippy::integer_division_remainder_used)]
#![warn(clippy::let_underscore_must_use, reason = "Utility")]
#![warn(clippy::let_underscore_untyped, reason = "Utility")]
#![warn(clippy::lossy_float_literal, reason = "Useful")]
#![warn(clippy::map_err_ignore)]
#![warn(clippy::map_with_unused_argument_over_ranges)]
#![warn(clippy::missing_assert_message, reason = "Debugging utility")]
#![warn(clippy::mixed_read_write_in_expression)]
#![warn(clippy::modulo_arithmetic)]
#![warn(clippy::multiple_inherent_impl)]
#![warn(clippy::multiple_unsafe_ops_per_block, reason = "Useful but in SIMD 💀")]
#![warn(clippy::mutex_atomic, reason = "Utility")]
#![warn(clippy::mutex_integer, reason = "Utility")]
#![warn(clippy::non_ascii_literal, reason = "Utility lint")]
#![warn(clippy::panic, reason = "All functions should return error instead of panicking")]
#![warn(clippy::pattern_type_mismatch, reason = "Utility")]
#![warn(clippy::precedence_bits)]
#![warn(clippy::redundant_test_prefix, reason = "Yes")]
#![warn(clippy::renamed_function_params)]
#![warn(clippy::return_and_then, reason = "Cool")]
#![warn(clippy::semicolon_outside_block, reason = "Allows more compact code")]
#![warn(clippy::std_instead_of_alloc, reason = "Util")]
#![warn(clippy::std_instead_of_core, reason = "Util")]
#![warn(clippy::str_to_string, reason = "I prefer String::to_owned()")]
#![warn(clippy::string_lit_chars_any, reason = "Stylistic preference")]
#![warn(clippy::todo, reason = "Utility")]
#![warn(clippy::try_err, reason = "Readability")]
#![warn(clippy::undocumented_unsafe_blocks, reason = "Give a good reason to use unsafe blocks")]
#![warn(clippy::unimplemented, reason = "Useful")]
#![warn(clippy::unneeded_field_pattern, reason = "Clarity / brevity")]
#![warn(clippy::unseparated_literal_suffix, reason = "Readability")]
#![warn(clippy::unused_trait_names, reason = "Clarify intent")]
#![warn(clippy::unwrap_used, reason = "WE WANT ERRORS")]
#![cfg_attr(feature = "no_std", no_std)]

extern crate alloc;

pub use anitorio_macros::{json_literal, perf};
#[cfg(feature = "perf_timing")]
pub use util::perf_now;
use wasm_bindgen::prelude::*;

mod blueprint;
mod callbacks;
mod constants;
mod hash;
mod image_processing;
mod ioutil;
mod macros;
mod models;
mod palette;
mod prelude;
#[cfg(all(target_arch = "wasm32", feature = "alloc_stats"))]
mod tracking_alloc;
mod ts;
mod util;

#[cfg(all(target_arch = "wasm32", feature = "threads"))]
const N_SHARDS: usize = 32;

#[cfg(all(target_arch = "wasm32", feature = "threads", not(feature = "alloc_stats")))]
#[global_allocator]
static ALLOC: orx_parallel_wasm_allocator::WasmParallelAllocator<N_SHARDS> =
    orx_parallel_wasm_allocator::WasmParallelAllocator::new();

#[cfg(all(target_arch = "wasm32", feature = "alloc_stats"))]
#[global_allocator]
static ALLOC: tracking_alloc::TrackingAlloc<N_SHARDS> = tracking_alloc::TrackingAlloc::new();

#[derive(tsify::Tsify, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetNextFrameArgs {
    dimensions:              Option<glam::UVec2>,
    high_quality_resampling: Option<bool>,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    in_buffer:               js_sys::DataView,
    target_fps:              Option<core::num::NonZeroU32>,
    use_sparse_decoding:     Option<bool>,
}

#[derive(tsify::Tsify, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnFrameArgs {
    dimensions: glam::UVec2,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    frame:      js_sys::DataView,
}

#[derive(tsify::Tsify, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunBlueprintCallbacks {
    #[serde(with = "serde_wasm_bindgen::preserve")]
    pub get_data:        ts::TsFn<fn(ts::TsNum, ts::TsNum) -> js_sys::Uint8Array>,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    pub get_data_len:    ts::TsFn<fn() -> ts::TsNum>,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    pub get_next_frame:  ts::TsFn<fn(ts::TsIntoRust<GetNextFrameArgs>) -> ts::TsFut<JsValue>>,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    pub on_chunk:        ts::TsFn<fn(js_sys::Uint8Array) -> ts::TsFut>,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    pub on_frame:        ts::TsFn<fn(ts::TsIntoRust<OnFrameArgs>) -> ts::TsFut>,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    pub reset_generator: ts::TsFn<fn() -> ts::TsFut>,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    pub should_preview:  ts::TsFn<fn() -> ts::TsBool>,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    pub finish:          ts::TsFn<fn() -> ts::TsFut>,
}

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}

/// .
///
/// # Errors
///
/// This function will return an error if [`rayon`] fails to initialize.
#[wasm_bindgen]
#[allow(
    clippy::unused_async,
    unused,
    reason = "n_threads only used when threads feature is enabled"
)]
pub async fn init_rayon(n_threads: Option<usize>) -> Result<bool, JsError> {
    #[cfg(feature = "threads")]
    {
        use crate::prelude::*;
        wasm_bindgen_rayon::init_thread_pool(n_threads.unwrap_or(4))
            .await
            .map_js_err("Could not init thread pool")?;
        Ok(true)
    }

    #[cfg(not(feature = "threads"))]
    {
        Ok(false)
    }
}

#[wasm_bindgen]
pub fn set_signal_data_args(
    args: &tsify::Ts<blueprint::data::SignalDataCacheArgs>,
) -> Result<(), JsError> {
    blueprint::data::init_signal_data(args.to_rust()?)
}

/// Sets the list of signals and qualities available for use in the blueprint.
///
/// # Arguments
///
/// * `data_json` - The raw JSON data as a [`Uint8Array`][`js_sys::Uint8Array`].
///
/// # Returns
/// Nothing.
///
/// # Errors
///
/// [`JsError`] if any error occurs.
#[wasm_bindgen]
pub fn set_signal_data(data_json: &[u8]) -> Result<(), JsError> {
    blueprint::data::load_data(data_json)
}

///
///
/// # Errors
///
/// [`JsError`] if any error occurs.
#[wasm_bindgen]
pub fn set_comb_pos_data(data_json: &[u8]) -> Result<(), JsError> {
    blueprint::combinator::load_comb_pos_json(data_json)
}

/// Public entry point for WebAssembly.
///
/// # Parameters
///
/// - `options`: Options dict passed in
/// - `image_data`: A [`Uint8Array`][`js_sys::Uint8Array`] passed in from JS. May be empty if `mode`
///   (specified in ``options``) is not `"full"`.
///
/// # Returns
///
/// A Factorio blueprint string on success.
///
/// # Panics
///
/// Throws [`JsError`] if any error occurs.
///
/// # Errors
///
/// Returns [`JsError`] if any error occurs.
#[wasm_bindgen]
pub async fn run_blueprint(
    args: tsify::Ts<models::BlueprintArgs>, callbacks: tsify::Ts<RunBlueprintCallbacks>,
) -> Result<JsValue, JsError> {
    use alloc::borrow::Cow;
    use alloc::rc::Rc;
    use core::cell::{Cell, RefCell};

    use blueprint::encoder::BlueprintEncoder;
    use blueprint::generator::BlueprintGenerator;
    use blueprint::models::SignalID;
    use image_processing::frame_data::{FrameCallback, FrameData};
    use ioutil::JsFileReader;
    use models::BlueprintArgs;

    use crate::prelude::*;

    const SYNC_TIME_MS: f64 = 1000.0;

    async fn flush(promises: Vec<js_sys::Promise<(), JsError>>) -> Result<(), JsError> {
        let js_promises = js_sys::Array::from(&promises.into());
        (js_sys::Promise::all(&js_promises).await).map_js_err("Could not wait for write")?;
        Ok(())
    }

    let download_hasher = Rc::new(RefCell::new(blake3::Hasher::new()));
    let mut args: BlueprintArgs = args.to_rust()?;
    let callbacks: RunBlueprintCallbacks = callbacks.to_rust()?;
    let on_frame = Rc::new(callbacks.on_frame);
    let should_show_preview = Rc::new(callbacks.should_preview);

    args.timing_signals = (args.timing_signals.into_iter())
        .map(|(k, sig)| Ok((k, SignalID::intern(sig.type_.as_ref(), sig.name.as_ref())?)))
        .collect::<Result<_, JsError>>()?;

    if let Some(ref name) = args.power_pole_name {
        let ref_sig =
            SignalID::intern_with_quality("entity", name, args.power_pole_quality.as_deref())?;

        args.power_pole_name = Some(RC::clone(&ref_sig.name));
        args.power_pole_quality = Some(RC::clone(&ref_sig.quality));
    }

    let mut frame_data: Option<FrameData> = None;
    let promises = Rc::new(const { RefCell::new(Vec::<ts::TsFut>::new()) });
    let promise_q = Rc::clone(&promises);
    let next_yield_time = Rc::new(Cell::new(now_ms() + SYNC_TIME_MS));

    if matches!(args.image_args.mode, Mode::Static { .. }) {
        args.signal_compression = None;
        args.image_args.target_fps = 1;
    }
    if matches!(args.image_args.mode, Mode::Full | Mode::Static { .. }) {
        let on_frame: Option<Rc<FrameCallback>> = Some(Rc::new(move |img| {
            let on_frame = Rc::clone(&on_frame);
            let should_show_preview = Rc::clone(&should_show_preview);
            let next_yield_time = Rc::clone(&next_yield_time);

            Box::pin(async move {
                let show_preview = should_show_preview.call_n(())?;
                let show_preview = show_preview.as_bool() == Some(true);
                let now = now_ms();

                // yield to js so preview can be updated
                if show_preview || (now > next_yield_time.get()) {
                    next_yield_time.set(now + SYNC_TIME_MS);
                    util::js_yield().await;
                }
                if !show_preview {
                    return Ok(());
                }

                let dimensions = img.dimensions().into();
                let rgba = img.as_rgba8().map_or_else(|| Cow::Owned(img.to_rgba8()), Cow::Borrowed);
                let frame = wasm_slice(rgba.as_raw());
                let js_args = OnFrameArgs { dimensions, frame };
                on_frame.call_n((&js_args.into(),))?.await?;

                Ok(())
            })
        }));

        let mut palette: Option<ColorPalette> = None;
        let palette_size = args.image_args.palette_size;
        let shading_speed = i32::from(args.image_args.shading_speed);

        let data_len = {
            let l = callbacks.get_data_len.call_n(())?;
            l.as_f64().ok_or_else(|| js_err!("getDataLen() did not return a f64: '{l}'"))?
        };
        let get_next_frame = (args.image_args.mime_type)
            .starts_with("video/")
            .then(|| callbacks.get_next_frame.clone());

        let data_len = data_len as u32;
        let chunk_size = (1 << (usize::BITS - 1 - data_len.max(1).leading_zeros()))
            // Set chunk size to the largest power of 2 <= data_len, clamped between 16 KiB - 1 MiB
            .clamp(16 * 1024, 16 * 1024 * 1024);

        if palette_size > 0 {
            callbacks::set_is_preview(true)?;

            // GIFs are stored with each pixel in a frame referring to an index in a 8-bit
            // list of colors. Using indexed decode will always be faster, since
            // decoding to RGBA would require decoding the indexes anyway.

            // For generating the palette (first pass), we reduce resolution and FPS
            let mut image_args = args.image_args.clone();

            if !args.image_args.full_quality_scan {
                if let Some(duration) = image_args.duration {
                    /// Above this number of seconds, start reducing FPS for performance.
                    const SECS_THRESHOLD: f64 = 5.0;

                    let fps = f64::from(image_args.target_fps);

                    // Gradually reduce the FPS in proportion to how long the video is
                    image_args.target_fps =
                        fps.min(((SECS_THRESHOLD * fps) / duration).ceil()).max(1.0) as u8;
                }

                if let Some(dimensions) = image_args.in_dim {
                    const DIM_THRESHOLD: u16 = 32;

                    let max_size = (image_args.max_size)
                        .min(dimensions.min_element() as u16)
                        .min(DIM_THRESHOLD);

                    if let Some(ref mut out_dim) = image_args.out_dim {
                        let dim = out_dim.as_dvec2();
                        let ratio = (f64::from(max_size) / dim.max_element()).min(1.0);
                        *out_dim = (dim * ratio).round().max(DVec2::ONE).as_uvec2();
                    }

                    image_args.max_size = max_size;
                }
            }

            let reader = JsFileReader::new(callbacks.get_data.clone(), u64::from(data_len));
            let reader = io::BufReader::with_capacity(chunk_size, reader);
            let generator = FrameData::new(
                reader,
                &image_args,
                get_next_frame.clone(),
                on_frame.clone(),
                true,
            )?
            .with_progress_message("Scanning colors");

            palette = Some(generator.into_palette(palette_size, shading_speed).await?);
            callbacks.reset_generator.call_n(())?.await?;
        }

        let reader = JsFileReader::new(callbacks.get_data.clone(), u64::from(data_len));
        let reader = io::BufReader::with_capacity(chunk_size, reader);
        let generator = FrameData::new(
            reader,
            &args.image_args,
            get_next_frame.clone(),
            on_frame.clone(),
            false,
        )?
        .with_progress_message("Processing Frame");

        frame_data = Some(generator.with_palette(palette));
    }

    let mut total_in_bytes = 0_usize;
    callbacks::set_is_preview(false)?;

    // Yields JSON or compressed blueprint in chunks
    {
        let hasher_clone = Rc::clone(&download_hasher);

        // Custom writer that invokes a callback whenever chunk size is reached.
        let writer = ioutil::BufWriter::new(1024 * 1024, !args.low_mem_usage, move |chunk| {
            // Update hash
            let mut hasher = hasher_clone.borrow_mut();
            hasher.update(&chunk);
            callbacks::set_download_size(total_in_bytes, hasher.count())?;

            // Add chunk to buffer
            let promise = callbacks.on_chunk.call_n((&(&*chunk).into(),))?;
            promise_q.borrow_mut().push(promise);

            Ok(())
        });
        let generator = BlueprintGenerator::new(frame_data, &args).await?;
        let mut encoder = BlueprintEncoder::new(generator, &args, writer)?;

        while let Some(n_bytes) = encoder.next().await? {
            flush(promises.take()).await?; // Wait for all those chunks to be sent
            total_in_bytes += n_bytes;
            callbacks::set_download_size(total_in_bytes, download_hasher.borrow().count())?;
        }

        encoder.finish().await?.finish()
    }?;

    flush(promises.take()).await?; // Flush tail
    callbacks.finish.call_n(())?.await?;

    // Finalize hasher
    let (downloaded_size, hash) = {
        let hasher = download_hasher.borrow();
        let hex = hasher.finalize().to_hex();
        (hasher.count(), hex)
    };
    callbacks::set_download_size(total_in_bytes, downloaded_size)?;

    // Extra metadata
    let obj = js_sys::Object::new();
    obj.reflect_set("downloadSize", downloaded_size as f64)?;
    obj.reflect_set("hash", hash.as_str())?;
    Ok(JsValue::from(obj))
}

#[derive(tsify::Tsify, serde::Deserialize)]
pub struct EncodeGifCallbacks {
    #[serde(with = "serde_wasm_bindgen::preserve")]
    pub get_next_frame: image_processing::frame_data::GetJsFrameCallback,

    #[serde(with = "serde_wasm_bindgen::preserve")]
    pub on_chunk: ts::TsFn<fn(js_sys::Uint8Array) -> ts::TsFut>,
}

/// # Errors
///
/// [`JsError`] if any error occurs.
#[wasm_bindgen]
pub async fn encode_gif(
    args: JsValue, callbacks: tsify::Ts<EncodeGifCallbacks>,
) -> Result<(), JsError> {
    use image_processing::frame_data::GetJsFrameCallback;
    use util::JsReflectGetSet as _;

    let args: models::EncodeGifArgs = serde_wasm_bindgen::from_value(args)?;
    let get_next_frame = callbacks.reflect_get::<GetJsFrameCallback>("getFrameData")?;
    let on_chunk = callbacks
        .reflect_get::<js_sys::Function<fn(js_sys::Uint8Array) -> ts::TsFut>>("onChunk")?;

    image_processing::image_util::encode_gif(get_next_frame, on_chunk, &args).await?;

    Ok(())
}

#[cfg(all(target_arch = "wasm32", feature = "threads", not(feature = "alloc_stats")))]
#[allow(clippy::missing_const_for_fn, reason = "wasm_bindgen does not support const")]
#[wasm_bindgen]
pub fn alloc_stats() -> JsValue {
    JsValue::NULL
}

#[cfg(all(target_arch = "wasm32", feature = "threads", feature = "alloc_stats"))]
#[wasm_bindgen]
pub fn alloc_stats() -> Result<Option<tsify::Ts<tracking_alloc::AllocStats>>, JsError> {
    use tsify::Tsify as _;
    Ok(Some(ALLOC.stats().into_ts()?))
}
