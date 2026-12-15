use core::cell::RefCell;
use std::sync::LazyLock;

use wasm_bindgen::prelude::*;

use crate::prelude::*;
use crate::ts;
use crate::util::wasm_data_view;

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
static INNER_CALLBACKS: RefCell<Option<Callbacks>> = RefCell::new(None);

#[thread_local]
static CALLBACKS: LazyLock<Callbacks> = LazyLock::new(|| {
    #[allow(clippy::expect_used, reason = "Utility")]
    INNER_CALLBACKS.take().expect("Callbacks not initialised yet!!!")
});

#[cfg(feature = "perf_timing")]
#[thread_local]
static WEB_SYS_PERFORMANCE: LazyLock<web_sys::Performance> = LazyLock::new(|| {
    fn init() -> Result<web_sys::Performance, JsError> {
        (if let Ok(js_global) = js_sys::global().dyn_into::<web_sys::WorkerGlobalScope>() {
            js_global.performance()
        } else if let Some(window) = web_sys::window() {
            window.performance()
        } else {
            err_js!("Could not access 'global' field on JS");
        })
        .ok_or_else(|| js_err!("No 'performance' field!"))
    }

    #[expect(
        clippy::unwrap_used,
        reason = "For performance-critical access, this returns the value directly instead of \
                  wrapping in a Result<>"
    )]
    init().map_js_err("Could not initialize performance object").unwrap()
});

/// Sets the static callbacks to be used during blueprint generation.
///
/// # Arguments
///
/// * `callbacks` - An object of JS functions that will be called during the
///   generation process.
#[wasm_bindgen]
pub fn set_callbacks(callbacks: &tsify::Ts<Callbacks>) -> Result<(), JsError> {
    let callbacks = callbacks.to_rust().map_js_err("Could not convert to Rust")?;
    INNER_CALLBACKS.replace(Some(callbacks));
    Ok(())
}

/// Reports progress by calling the registered progress callback.
///
/// # Arguments
///
/// * `percentage` - A value between 0 and 1 representing the progress.
/// * `status` - A status message indicating the current stage.
#[inline]
pub fn report_progress<T: Into<f64>>(percentage: T, status: &str) {
    let pct = 100.0 * percentage.into();
    _ = CALLBACKS.on_progress.call_n((&pct.into(), &status.into()));
}

#[inline]
pub fn report_lamp_group<T: Into<f64>>(percentage: T) {
    let pct = 100.0 * percentage.into();
    _ = CALLBACKS.on_lamp_group.call_n((&pct.into(),));
}

#[inline]
pub fn set_is_preview(is_preview: bool) {
    _ = CALLBACKS.set_is_preview.call_n((&is_preview.into(),));
}

#[inline]
pub fn set_download_size(size: u32) {
    _ = CALLBACKS.set_download_size.call_n((&size.into(),));
}

#[inline]
pub fn set_progress(start: f64, end: f64, progress: f64, msg: &str) {
    report_progress(progress.mul_add(end - start, start), msg);
}

#[inline]
pub fn set_color_counts(
    mut counts: Vec<(u32, u128)>, total: u128, is_final: bool,
) -> Result<(), JsError> {
    counts.sort_unstable_by_key(|c| u128::MAX - c.1);
    counts.truncate(100); // Keep only first 100 elements

    let (colors, counts): (Vec<_>, Vec<_>) = counts.into_iter().unzip();
    let js_args = ts::TsIntoRust::new(&SetColorCountsArgs {
        //
        colors: wasm_data_view(&colors), // Little endian
        counts: wasm_data_view(&counts), // Little endian
        is_final,
        total_count: itoa::Buffer::new().format(total).to_owned(),
    })?;
    CALLBACKS.set_color_counts.call_n((&js_args,))?;

    Ok(())
}

#[inline]
#[must_use]
#[allow(dead_code, reason = "api")]
pub fn perf_now() -> f64 {
    #[cfg(feature = "perf_timing")]
    {
        WEB_SYS_PERFORMANCE.now()
    }

    #[cfg(not(feature = "perf_timing"))]
    {
        js_sys::Date::now()
    }
}
