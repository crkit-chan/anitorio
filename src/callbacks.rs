use core::cell::RefCell;

use wasm_bindgen::prelude::*;

use crate::prelude::*;
use crate::ts;

#[derive(tsify::Tsify, serde::Deserialize, serde::Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Callback {
    /// Color count: packed RGBA8 + count as String
    #[serde(rename_all = "camelCase")]
    ColorCounts {
        /// Packed Vec<[u8; 4]>
        #[serde(with = "serde_wasm_bindgen::preserve")]
        colors:      js_sys::Uint8Array,
        /// Packed Vec<u128>
        #[serde(with = "serde_wasm_bindgen::preserve")]
        counts:      js_sys::Uint8Array,
        is_final:    bool,
        total_count: u128,
    },
    #[serde(rename_all = "camelCase")]
    DownloadSize { in_bytes: u128, out_bytes: u128 },
    #[serde(rename_all = "camelCase")]
    IsPreview { is_preview: bool },
    #[serde(rename_all = "camelCase")]
    LampGroup { current: u128, total: u128 },
    #[serde(rename_all = "camelCase")]
    Progress {
        current: u128,
        status:  String,
        total:   u128,
    },
}

#[derive(serde::Deserialize, serde::Serialize, tsify::Tsify)]
#[serde(rename_all = "camelCase")]
pub struct SetCallbacksArgs {
    #[serde(with = "serde_wasm_bindgen::preserve")]
    on_callback: ts::TsFn<fn(ts::TsIntoRust<Callback>) -> ts::TsVoid>,
}

#[thread_local]
static CALLBACKS: RefCell<Option<SetCallbacksArgs>> = RefCell::new(None);

/// Sets the static callbacks to be used during blueprint generation.
///
/// # Arguments
///
/// * `callbacks` - An object of JS functions that will be called during the generation process.
#[wasm_bindgen]
pub fn set_callbacks(args: &tsify::Ts<SetCallbacksArgs>) -> JsResult {
    CALLBACKS.replace(Some(args.to_rust()?));
    Ok(())
}

#[inline]
#[allow(clippy::expect_used, reason = "Utility, should throw")]
pub fn invoke_callback(value: Callback) -> JsResult {
    let callbacks = CALLBACKS.borrow();
    let callbacks = callbacks.as_ref().expect("Callbacks not initialized yet!");
    callbacks.on_callback.call_n((&value.into(),))?;
    Ok(())
}

#[inline]
pub fn report_lamp_group<
    C: TryInto<u128, Error: core::error::Error>,
    T: TryInto<u128, Error: core::error::Error>,
>(
    current: C, total: T,
) -> JsResult {
    let (current, total) = (current.try_into()?, total.try_into()?);
    invoke_callback(Callback::LampGroup { current, total })
}

#[inline]
pub fn set_is_preview(is_preview: bool) -> JsResult {
    invoke_callback(Callback::IsPreview { is_preview })
}

#[inline]
pub fn set_download_size<
    I: TryInto<u128, Error: core::error::Error>,
    O: TryInto<u128, Error: core::error::Error>,
>(
    in_bytes: I, out_bytes: O,
) -> JsResult {
    let (in_bytes, out_bytes) = (in_bytes.try_into()?, out_bytes.try_into()?);
    invoke_callback(Callback::DownloadSize { in_bytes, out_bytes })
}

/// Reports progress back to JS.
#[inline]
pub fn set_progress<
    S: Into<String>,
    C: TryInto<u128, Error: core::error::Error>,
    T: TryInto<u128, Error: core::error::Error>,
>(
    status: S, current: C, total: T,
) -> JsResult {
    let (status, current, total) = (status.into(), current.try_into()?, total.try_into()?);
    wasm_bindgen::intern(&status);
    invoke_callback(Callback::Progress { status, current, total })
}

#[inline]
pub fn set_color_counts(mut counts: Vec<(u32, u128)>, total: u128, is_final: bool) -> JsResult {
    counts.sort_unstable_by_key(|c| u128::MAX - c.1);
    counts.truncate(100); // Keep only first 100 elements

    let (colors, counts): (Vec<_>, Vec<_>) = counts.into_iter().unzip();
    invoke_callback(Callback::ColorCounts {
        colors: js_sys::Uint8Array::from(bytemuck::cast_slice(&colors)),
        counts: js_sys::Uint8Array::from(bytemuck::cast_slice(&counts)),
        is_final,
        total_count: total,
    })
}
