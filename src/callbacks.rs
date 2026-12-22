use core::cell::{OnceCell, RefCell};

use wasm_bindgen::prelude::*;

use crate::prelude::*;
use crate::ts;

/// Color count: packed RGBA8 + count as String
#[derive(tsify::Tsify, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetColorCountsArgs {
    #[serde(with = "serde_wasm_bindgen::preserve")]
    /// Packed Vec<[u8; 4]>
    colors:      js_sys::DataView,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    /// Packed Vec<u128>
    counts:      js_sys::DataView,
    is_final:    bool,
    total_count: String,
}

#[derive(tsify::Tsify, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Callbacks {
    #[serde(with = "serde_wasm_bindgen::preserve")]
    on_lamp_group:     ts::TsFn<fn(ts::TsNum) -> ts::TsVoid>,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    on_progress:       ts::TsFn<fn(ts::TsNum, ts::TsStr) -> ts::TsVoid>,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    set_download_size: ts::TsFn<fn(ts::TsNum) -> ts::TsVoid>,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    set_is_preview:    ts::TsFn<fn(ts::TsBool) -> ts::TsVoid>,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    set_color_counts:  ts::TsFn<fn(ts::TsIntoRust<SetColorCountsArgs>) -> ts::TsVoid>,
}

#[thread_local]
static CALLBACKS: RefCell<Option<Callbacks>> = RefCell::new(None);

#[cfg(feature = "perf_timing")]
#[thread_local]
static WEB_SYS_PERFORMANCE: OnceCell<web_sys::Performance> = OnceCell::new();

/// Sets the static callbacks to be used during blueprint generation.
///
/// # Arguments
///
/// * `callbacks` - An object of JS functions that will be called during the generation process.
#[wasm_bindgen]
pub fn set_callbacks(callbacks: &tsify::Ts<Callbacks>) -> Result<(), JsError> {
    let callbacks = callbacks.to_rust().map_js_err("Could not convert to Rust")?;
    CALLBACKS.replace(Some(callbacks));
    Ok(())
}

#[inline]
#[allow(clippy::expect_used, reason = "Utility, should throw")]
pub fn with_callbacks<R>(f: impl FnOnce(&Callbacks) -> R) -> R {
    let data = CALLBACKS.borrow();
    f(data.as_ref().expect("Callbacks not initialized yet!"))
}

/// Reports progress by calling the registered progress callback.
///
/// # Arguments
///
/// * `percentage` - A value between 0 and 1 representing the progress.
/// * `status` - A status message indicating the current stage.
#[inline]
pub fn report_progress<P: Into<f64>, S: Into<String>>(
    percentage: P, status: S,
) -> Result<(), JsError> {
    let pct = 100.0 * percentage.into();
    with_callbacks(|cbs| cbs.on_progress.call_n((&pct.into(), &status.into().into())))?;
    Ok(())
}

#[inline]
pub fn report_lamp_group<T: Into<f64>>(percentage: T) -> Result<(), JsError> {
    let pct = 100.0 * percentage.into();
    with_callbacks(|cbs| cbs.on_lamp_group.call_n((&pct.into(),)))?;
    Ok(())
}

#[inline]
pub fn set_is_preview(is_preview: bool) -> Result<(), JsError> {
    with_callbacks(|cbs| cbs.set_is_preview.call_n((&is_preview.into(),)))?;
    Ok(())
}

#[inline]
pub fn set_download_size(size: u32) -> Result<(), JsError> {
    with_callbacks(|cbs| cbs.set_download_size.call_n((&size.into(),)))?;
    Ok(())
}

#[inline]
pub fn set_progress<S: Into<String>>(
    start: f64, end: f64, progress: f64, msg: S,
) -> Result<(), JsError> {
    report_progress(progress.mul_add(end - start, start), msg)
}

#[inline]
pub fn set_color_counts(
    mut counts: Vec<(u32, u128)>, total: u128, is_final: bool,
) -> Result<(), JsError> {
    counts.sort_unstable_by_key(|c| u128::MAX - c.1);
    counts.truncate(100); // Keep only first 100 elements

    let (colors, counts): (Vec<_>, Vec<_>) = counts.into_iter().unzip();
    let js_args = SetColorCountsArgs {
        //
        colors: wasm_slice(colors), // Little endian
        counts: wasm_slice(counts), // Little endian
        is_final,
        total_count: itoa::Buffer::new().format(total).to_owned(), /* pass as string, converted
                                                                    * to BigInt in JS */
    };
    with_callbacks(|cbs| cbs.set_color_counts.call_n((&js_args.into(),)))?;

    Ok(())
}

#[inline]
#[must_use]
#[allow(dead_code, reason = "api")]
pub fn perf_now() -> f64 {
    #[cfg(feature = "perf_timing")]
    {
        (WEB_SYS_PERFORMANCE.get_or_try_init(|| {
            (js_sys::global().dyn_into::<web_sys::WorkerGlobalScope>().ok())
                .and_then(|g| g.performance())
                .or_else(|| web_sys::window()?.performance())
                .ok_or_js_err("Could not find performance() on globalThis or window")
        }))
        .ok()
        .map_or_else(js_sys::Date::now, |p| p.now())
    }

    #[cfg(not(feature = "perf_timing"))]
    {
        js_sys::Date::now()
    }
}
