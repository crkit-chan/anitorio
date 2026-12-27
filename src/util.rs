use wasm_bindgen::prelude::*;

use crate::prelude::*;

#[wasm_bindgen(module = "/src/bindings.ts")]
extern "C" {
    pub async fn js_yield();
    pub(crate) fn log_custom_timed(name: &str, delta: f64, file: &str, line: u32, is_fn: bool);
    fn new_data_view(buffer: &JsValue, offset: usize, length: usize) -> js_sys::DataView;
    pub fn perf_now() -> f64;
}

#[inline]
#[must_use]
pub fn wasm_memory_buffer() -> JsValue {
    let mem: js_sys::WebAssembly::Memory = wasm_bindgen::memory().unchecked_into();
    mem.buffer()
}

#[inline]
#[must_use]
pub fn wasm_slice<T>(data: impl AsRef<[T]>) -> js_sys::DataView {
    let data = data.as_ref();
    // SAFETY: Safe if slice is safe
    unsafe { wasm_slice_raw(data.as_ptr(), size_of_val(data)) }
}

/// Creates a [`DataView`][`js_sys::DataView`] over [`WebAssembly`][`js_sys::WebAssembly`] linear
/// memory.
///
/// # Safety
/// - `ptr` must point into the current [`WebAssembly`][`js_sys::WebAssembly`] memory allocation.
/// - `len` bytes starting at `ptr` must be within the allocated memory.
/// - The caller must ensure accesses through the returned [`DataView`][`js_sys::DataView`] do not
///   violate Rust's aliasing or memory validity requirements.
#[inline]
#[must_use]
pub unsafe fn wasm_slice_raw<T>(ptr: *const T, len: usize) -> js_sys::DataView {
    new_data_view(&wasm_memory_buffer(), ptr as usize, len)
}

#[must_use]
pub fn format_duration<T: Into<u128>>(ms: T) -> String {
    let ms = ms.into();
    let total_seconds = ms.div_euclid(1000);

    let hours = total_seconds.div_euclid(3600);
    let minutes = (total_seconds.rem_euclid(3600)).div_euclid(60);
    let seconds = total_seconds.rem_euclid(60);
    let milliseconds = ms.rem_euclid(1000);

    match hours {
        0 => format!("{minutes:02}:{seconds:02}:{milliseconds:03}"),
        _ => format!("{hours:02}:{minutes:02}:{seconds:02}"),
    }
}

/// Checks if the value is the default value for the type.
#[inline]
#[must_use]
pub const fn is_default<T>(value: &T) -> bool
where T: [const] Default + [const] PartialEq + [const] core::marker::Destruct {
    value == &T::default()
}

/// Checks if an Option is None or the default value for the type.
#[inline]
#[must_use]
#[allow(clippy::ref_option, reason = "serde")]
pub const fn is_none_or_default<T>(value: &Option<T>) -> bool
where T: [const] Default + [const] PartialEq + [const] core::marker::Destruct {
    if let Some(value) = value.as_ref() {
        return value == &T::default();
    }
    true
}

#[inline]
#[must_use]
pub fn now_ms() -> f64 {
    js_sys::Date::now()
}

/// Utility that allows parsing either one value or a list of values.
#[derive(
    Clone, Debug, Hash, Eq, Ord, PartialEq, PartialOrd, serde::Deserialize, serde::Serialize,
)]
#[serde(untagged)]
pub enum OneOrMany<T> {
    One(T),
    Many(Box<[T]>),
}
impl<T> OneOrMany<T> {
    /// Consumes the value, returning a new [`Box`].
    ///
    /// If the input was originally a single value, wraps it in a box.
    #[inline]
    #[must_use]
    pub fn into_box(self) -> Box<[T]> {
        match self {
            Self::One(v) => Box::new([v]),
            Self::Many(v) => v,
        }
    }
}
const impl<T> AsRef<[T]> for OneOrMany<T> {
    #[inline]
    fn as_ref(&self) -> &[T] {
        match *self {
            Self::One(ref value) => core::slice::from_ref(value),
            Self::Many(ref values) => values,
        }
    }
}
const impl<T> core::ops::Deref for OneOrMany<T> {
    type Target = [T];
    fn deref(&self) -> &Self::Target {
        self.as_ref()
    }
}
impl<T> Default for OneOrMany<T> {
    fn default() -> Self {
        Self::Many(Box::default())
    }
}
impl<T> IntoIterator for OneOrMany<T> {
    type Item = T;
    type IntoIter = alloc::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.into_box().into_iter()
    }
}
impl<T> IntoExactSizeIterator for OneOrMany<T> {}

pub trait JsReflectGetSet: Into<JsValue> + Clone {
    #[inline]
    fn reflect_get<T: JsCast>(&self, k: impl Into<JsValue>) -> JsResult<T> {
        let result = js_sys::Reflect::get(&self.clone().into(), &k.into())
            .map_js_err("Error whilst getting key on Object");
        (result?.dyn_into()).map_js_err("Error whilst getting key on Object")
    }

    #[inline]
    fn reflect_set(&self, k: impl Into<JsValue>, v: impl Into<JsValue>) -> JsResult<bool> {
        js_sys::Reflect::set(&self.clone().into(), &k.into(), &v.into())
            .map_js_err("Error whilst setting key on Object")
    }
}
impl<T: Into<JsValue> + Clone> JsReflectGetSet for T {}

pub trait JsCallExt<T: js_sys::JsFunction>: Into<js_sys::Function<T>> + Clone {
    #[inline]
    fn call_n<Args: js_sys::JsArgs<T>>(&self, args: Args) -> JsResult<T::Ret> {
        args.apply_call(&self.clone().into(), &JsValue::NULL).map_js_err("Call error")
    }
}
impl<T: js_sys::JsFunction, S: Into<js_sys::Function<T>> + Clone> JsCallExt<T> for S {}

pub trait OptionJsExt<T> {
    /// Unwraps the [`Option<T>`], returning a [`JsResult<T>`] with the
    /// specified error message,
    fn ok_or_js_err(self, prefix: &str) -> JsResult<T>;
}
impl<T> OptionJsExt<T> for Option<T> {
    #[inline]
    fn ok_or_js_err(self, prefix: &str) -> JsResult<T> {
        self.ok_or_else(|| JsError::new(prefix))
    }
}

#[allow(unused, reason = "api")]
pub trait RangeExt<T> {
    /// Expands the range so it fits inside other
    fn expand(&mut self, other: &Self) -> &mut Self;

    /// Returns a new Range that includes both `self` and `other`.
    #[must_use]
    fn expanded(&self, other: &Self) -> Self;

    /// Shrinks the range so it fits inside other
    fn shrink(&mut self, other: &Self) -> &mut Self;

    /// Returns a new Range such that both `self` and `other` include it.
    #[must_use]
    fn shrunk(&self, other: &Self) -> Self;
}
impl<T: PartialOrd + Copy> RangeExt<T> for core::ops::Range<T> {
    #[inline]
    fn expand(&mut self, &Self { start, end }: &Self) -> &mut Self {
        if start < self.start {
            self.start = start;
        }
        if end > self.end {
            self.end = end;
        }
        self
    }

    #[inline]
    fn expanded(&self, &Self { start, end }: &Self) -> Self {
        let start = if start < self.start { start } else { self.start };
        let end = if end > self.end { end } else { self.end };
        start..end
    }

    #[inline]
    fn shrink(&mut self, &Self { start, end }: &Self) -> &mut Self {
        if start > self.start {
            self.start = start;
        }
        if end < self.end {
            self.end = end;
        }
        self
    }

    #[inline]
    fn shrunk(&self, &Self { start, end }: &Self) -> Self {
        let start = if start > self.start { start } else { self.start };
        let end = if end < self.end { end } else { self.end };
        start..end
    }
}

pub const trait RangeAbsDiffExt<T> {
    #[must_use]
    fn abs_diff(&self) -> T;
}
const impl<T> RangeAbsDiffExt<T> for core::ops::Range<T>
where T: Copy + [const] core::ops::Sub<Output = T> + [const] core::cmp::PartialOrd
{
    #[inline]
    fn abs_diff(&self) -> T {
        if self.end > self.start {
            self.end - self.start
        } else {
            self.start - self.end
        }
    }
}

#[allow(unused, reason = "api")]
pub trait RangeGlamExt<T> {
    /// Expands the range so it fits inside other
    fn expand(&mut self, other: &Self) -> &mut Self;

    /// Returns a new Range that includes both `self` and `other`.
    #[must_use]
    fn expanded(&self, other: &Self) -> Self;

    /// Shrinks the range so it fits inside other
    fn shrink(&mut self, other: &Self) -> &mut Self;

    /// Returns a new Range such that both `self` and `other` include it.
    #[must_use]
    fn shrunk(&self, other: &Self) -> Self;
}

macro_rules! range_glam_ext_impl {
    ($typ:ty) => {
        impl $crate::util::RangeGlamExt<$typ> for ::core::ops::Range<$typ> {
            #[inline]
            fn expand(&mut self, &Self { start, end }: &Self) -> &mut Self {
                self.start = self.start.min(start);
                self.end = self.end.max(end);
                self
            }

            #[inline]
            fn expanded(&self, &Self { start, end }: &Self) -> Self {
                self.start.min(start)..self.end.max(end)
            }

            #[inline]
            fn shrink(&mut self, &Self { start, end }: &Self) -> &mut Self {
                self.start = self.start.max(start);
                self.end = self.end.min(end);
                self
            }

            #[inline]
            fn shrunk(&self, &Self { start, end }: &Self) -> Self {
                self.start.max(start)..self.end.min(end)
            }
        }
    };
}
macro_rules! range_glam_ext_impls {
    ($typ:ident) => {
        ::paste::paste! {
            range_glam_ext_impl!([<$typ 2>]);
            range_glam_ext_impl!([<$typ 3>]);
            range_glam_ext_impl!([<$typ 4>]);
        }
    };
}

range_glam_ext_impls!(DVec);
range_glam_ext_impls!(I16Vec);
range_glam_ext_impls!(I64Vec);
range_glam_ext_impls!(I8Vec);
range_glam_ext_impls!(ISizeVec);
range_glam_ext_impls!(UVec);
range_glam_ext_impls!(U16Vec);
range_glam_ext_impls!(U64Vec);
range_glam_ext_impls!(U8Vec);
range_glam_ext_impls!(USizeVec);
range_glam_ext_impls!(Vec);

pub trait ResultJsExt<T, E> {
    fn map_js_err(self, prefix: &str) -> JsResult<T>;
}
impl<T, E: core::fmt::Debug> ResultJsExt<T, E> for Result<T, E> {
    #[inline]
    fn map_js_err(self, prefix: &str) -> JsResult<T> {
        self.map_err(|e| JsError::new(&format!("{prefix}: {e:?}")))
    }
}

#[inline]
pub fn hash_f64<H: core::hash::Hasher>(value: f64, state: &mut H) {
    use core::hash::Hash as _;

    let bits = if value.is_nan() {
        const { f64::NAN.to_bits() }
    } else if value == 0.0 {
        0
    } else {
        value.to_bits()
    };

    bits.hash(state);
}

/// Creates a [`RawValue`][`serde_json::value::RawValue`] by reinterpreting a `&[u8]` buffer.
///
/// This operation is essentially free.
#[inline]
#[must_use]
pub const unsafe fn raw_value_from_buf(buf: &[u8]) -> &serde_json::value::RawValue {
    // Note: In optimised builds this should compile to the same code as:
    // unsafe { &*(std::ptr::from_ref::<[u8]>(buf) as *const serde_json::value::RawValue) }

    // SAFETY:
    // - buf contains valid UTF-8.
    // - buf contains exactly one valid JSON value.
    let json = unsafe { str::from_utf8_unchecked(buf) };

    // SAFETY: RawValue is #[repr(transparent)] over str.
    unsafe { &*(core::ptr::from_ref::<str>(json) as *const serde_json::value::RawValue) }
}

#[inline]
#[must_use]
pub fn u8_histogram_8chunks(data: &[u8]) -> [u32; 256] {
    let mut h = [[0_u32; 256]; 8];
    let (chunks, remainder) = data.as_chunks::<8>();

    for chunk in chunks {
        h[0][chunk[0] as usize] += 1;
        h[1][chunk[1] as usize] += 1;
        h[2][chunk[2] as usize] += 1;
        h[3][chunk[3] as usize] += 1;
        h[4][chunk[4] as usize] += 1;
        h[5][chunk[5] as usize] += 1;
        h[6][chunk[6] as usize] += 1;
        h[7][chunk[7] as usize] += 1;
    }

    #[allow(clippy::needless_range_loop, reason = "more concise")]
    for i in 0..256 {
        h[0][i] += h[1][i] + h[2][i] + h[3][i] + h[4][i] + h[5][i] + h[6][i] + h[7][i];
    }

    for &byte in remainder {
        h[0][byte as usize] += 1;
    }

    h[0]
}

pub trait IntoExactSizeIterator: IntoIterator
where Self::IntoIter: ExactSizeIterator
{
}

/// Represents a [`Result`] that may return a [`JsError`]. Most [`Err`] types can be auto-cast to
/// [`JsError`].
///
/// For convenience, [`T`] defaults to `()`.
pub type JsResult<T = ()> = Result<T, JsError>;
