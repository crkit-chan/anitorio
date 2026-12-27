use serde::Serialize;
use serde::de::DeserializeOwned;
use tsify::Tsify;
use wasm_bindgen::ErasableGeneric;
use wasm_bindgen::convert::UpcastFrom;
use wasm_bindgen::describe::WasmDescribe;
use wasm_bindgen::prelude::*;

use crate::prelude::*;

/// Typed as `bigint` in TypeScript
pub type TsBigInt = js_sys::BigInt;

/// Typed as `boolean` in TypeScript
pub type TsBool = js_sys::Boolean;

/// Typed as `type TsFn<T> = T` in TypeScript (wrapper type).
pub type TsFn<T> = js_sys::Function<T>;

/// Typed as `Promise<T>` in TypeScript. Generic `E` is discarded in TypeScript.
pub type TsFut<T = (), E = JsError> = js_sys::Promise<T, E>;

/// Typed as `number` in TypeScript
pub type TsNum = js_sys::Number;

/// Typed as `string` in TypeScript
pub type TsStr = js_sys::JsString;

/// Typed as `void` in TypeScript.
pub type TsVoid = js_sys::Undefined;

#[repr(transparent)]
pub struct TsIntoRust<T: DeserializeOwned> {
    value:   JsValue,
    _marker: core::marker::PhantomData<fn() -> T>,
}
impl<T: DeserializeOwned> TsIntoRust<T> {
    #[inline]
    #[must_use]
    pub fn new(value: JsValue) -> Self {
        Self { value, _marker: core::marker::PhantomData }
    }

    #[inline]
    #[expect(clippy::wrong_self_convention, reason = "Matches `tsify` API")]
    pub fn to_rust(self) -> Result<T, serde_wasm_bindgen::Error> {
        serde_wasm_bindgen::from_value(self.value)
    }

    #[inline]
    pub fn try_from_rust(value: &(impl Tsify + Serialize)) -> JsResult<Self> {
        Ok(Self::new(serde_wasm_bindgen::to_value(value)?))
    }
}

#[allow(clippy::unwrap_used, reason = "Util")]
#[allow(clippy::fallible_impl_from, reason = "Cannot implement TryFrom")]
impl<T: DeserializeOwned + Tsify + Serialize> From<T> for TsIntoRust<T> {
    #[inline]
    fn from(value: T) -> Self {
        Self::try_from_rust(&value).unwrap()
    }
}
impl<T: DeserializeOwned> From<TsIntoRust<T>> for JsValue {
    fn from(value: TsIntoRust<T>) -> Self {
        value.value
    }
}
impl<T: DeserializeOwned> WasmDescribe for TsIntoRust<T> {
    fn describe() {
        <JsValue as WasmDescribe>::describe();
    }
}
// SAFETY: `TsIntoRust<T>` is `#[repr(transparent)]` over `JsValue`.
// Its only additional field is `PhantomData`, which has no runtime representation.
unsafe impl<T: DeserializeOwned> ErasableGeneric for TsIntoRust<T> {
    type Repr = JsValue;
}

#[allow(clippy::use_self, reason = "clippy bug")]
impl<T: DeserializeOwned> UpcastFrom<TsIntoRust<T>> for TsIntoRust<T> {} // A wrapper can upcast to itself.
impl<T: DeserializeOwned> UpcastFrom<TsIntoRust<T>> for JsValue {} // A wrapper can upcast to JsValue.

// JsValue access.
const impl<T: DeserializeOwned> AsRef<JsValue> for TsIntoRust<T> {
    fn as_ref(&self) -> &JsValue {
        &self.value
    }
}

// JsCast implementation.
impl<T: DeserializeOwned> JsCast for TsIntoRust<T> {
    fn instanceof(_value: &JsValue) -> bool {
        true
    }

    fn unchecked_from_js(val: JsValue) -> Self {
        Self { value: val, _marker: core::marker::PhantomData }
    }

    fn unchecked_from_js_ref(val: &JsValue) -> &Self {
        // SAFETY: `TsIntoRust<T>` is `#[repr(transparent)]` over `JsValue`.
        // The `PhantomData` field has no runtime representation, so both types
        // have identical layouts and alignment. The returned reference cannot
        // outlive the input reference.
        unsafe { &*core::ptr::from_ref::<JsValue>(val).cast::<Self>() }
    }
}

#[wasm_bindgen(typescript_custom_section)]
const TS_TYPES: &str = r#"
export type TsBigInt = bigint;
export type TsBool = boolean;
export type TsFn<T extends (...args: readonly any[]) => any> = T;
export type TsFut<Ret = void, Err = any> = Promise<Ret>;
export type TsIntoRust<T> = T;
export type TsNum = number;
export type TsStr = string;
export type TsVoid = void;
"#;
