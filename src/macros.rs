// Note: I am very pedantic, I want ALL types to be fully pathed. Hence we shall
// always specify the full path, prefixed with `::` so that there is zero
// possibility of the macro accidentally misinterpreting a type.

/// Logs a message to the web console.
#[allow(unused_macros, reason = "Might not necessarily be used")]
#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { ::web_sys::console::log_1(&::std::format!($($arg)*).into()) };
}

/// Utility wrapper around the existing
#[macro_export]
macro_rules! boxed_slice {
    ($elem:expr; $n:expr) => { ::std::vec![$elem; $n].into_boxed_slice() };
    ($($elem:expr),* $(,)?) => { ::std::vec![$($elem),*].into_boxed_slice() };
}

/// Same as [`debug_assert!`][`::std::debug_assert!`] but returns
/// [`JsError`][`::wasm_bindgen::JsError`] instead of [`panic!`][`::std::panic!`]ing.
///
/// Has no effect if `debug_assertions` is disabled.
#[macro_export]
macro_rules! debug_ensure {
    ($condition:expr, $($arg:tt)*) => {
        #[cfg(debug_assertions)]
        if !$condition {
            return ::std::result::Result::Err(::wasm_bindgen::JsError::new(&format!($($arg)*)));
        }
    };
}

/// Same as [`assert!`][`::std::assert!`] but returns [`JsError`][`::wasm_bindgen::JsError`] instead
/// of [`panic!`][`::std::panic!`]ing.
#[macro_export]
macro_rules! ensure {
    ($condition:expr, $($arg:tt)*) => {
        if !$condition {
            return ::std::result::Result::Err(::wasm_bindgen::JsError::new(&format!($($arg)*)));
        }
    };
}

/// Utility with similar signature to [`panic!`][`::std::panic!`].
///
/// Supports variable interpolation using `{}` syntax.
#[macro_export]
macro_rules! err_js {
    ($($arg:tt)*) => { return ::std::result::Result::Err(::wasm_bindgen::JsError::new(&::std::format!($($arg)*))) };
}

#[macro_export]
macro_rules! impl_auto_partial_ord {
    ($ty:ty) => {
        impl ::std::cmp::PartialOrd for $ty {
            fn partial_cmp(&self, other: &Self) -> ::std::option::Option<::std::cmp::Ordering> {
                ::std::option::Option::Some(self.cmp(other))
            }
        }
    };
}

#[macro_export]
macro_rules! into {
    [$ty:ty; $value:expr] => {{
        let value: $ty = $value.into();
        value
    }};
}
/// Creates a new [`JsError`][`::wasm_bindgen::JsError`].
///
/// Supports variable interpolation using `{}` syntax.
#[macro_export]
macro_rules! js_err {
    ($($arg:tt)*) => { ::wasm_bindgen::JsError::new(&::std::format!($($arg)*)) };
}

#[macro_export]
macro_rules! write_json_trimmed_to {
    ($writer:expr, $buf:expr) => {{
        let json_bytes = ::serde_json::to_vec($buf)
            .map_err(|e| ::wasm_bindgen::JsError::new(&::std::format!("Write error: {e:?}")))?;
        $crate::macros::write_to!($writer, &json_bytes[1..json_bytes.len() - 1]) // Remove braces
    }};
}

#[macro_export]
macro_rules! write_to {
    ($writer:expr, $buf:expr) => {{
        ($writer.write_all($buf))
            .map_err(|e| ::wasm_bindgen::JsError::new(&::std::format!("Write error: {e:?}")))
    }};
}

pub use boxed_slice;
pub use debug_ensure;
pub use ensure;
pub use err_js;
pub use impl_auto_partial_ord;
pub use into;
pub use js_err;
#[allow(unused_imports, reason = "Might not necessarily be used")]
pub use log;
pub use write_json_trimmed_to;
pub use write_to;
