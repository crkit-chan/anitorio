// Note: I am very pedantic, I want ALL types to be fully pathed. Hence we shall
// always specify the full path, prefixed with `::` so that there is zero
// possibility of the macro accidentally misinterpreting a type.

/// Prints a message to the JavaScript console. Supports [`format!()`][`::alloc::format!`] arguments
#[allow(unused_macros, reason = "Might not necessarily be used")]
#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => {
        ::web_sys::console::log_1(&::alloc::format!($($arg)*).into())
    };
}

#[macro_export]
macro_rules! log_custom_timed {
    (fn, $name:expr, $dt:expr) => {
        let name = ::wasm_bindgen::intern($name);
        $crate::util::log_custom_timed(name, $dt, ::core::file!(), ::core::line!(), true);
    };
    ($name:expr, $dt:expr) => {
        let name = ::wasm_bindgen::intern($name);
        $crate::util::log_custom_timed(name, $dt, ::core::file!(), ::core::line!(), false);
    };
}

/// Utility wrapper around the existing
#[macro_export]
macro_rules! boxed_slice {
    ($elem:expr; $n:expr) => { ::alloc::vec![$elem; $n].into_boxed_slice() };
    ($($elem:expr),* $(,)?) => { ::alloc::vec![$($elem),*].into_boxed_slice() };
}

/// Same as [`debug_assert!`][`::core::debug_assert!`] but returns
/// [`JsError`][`::wasm_bindgen::JsError`] instead of [`panic!`][`::core::panic!`]ing.
///
/// Has no effect if `debug_assertions` is disabled.
#[macro_export]
macro_rules! debug_ensure {
    ($condition:expr, $($arg:tt)*) => {
        #[cfg(debug_assertions)]
        if !$condition {
            return ::core::result::Result::Err(::wasm_bindgen::JsError::new(&::alloc::format!($($arg)*)));
        }
    };
}

/// Same as [`assert!`][`::core::assert!`] but returns [`JsError`][`::wasm_bindgen::JsError`]
/// instead of [`panic!`][`::core::panic!`]ing.
#[macro_export]
macro_rules! ensure {
    ($condition:expr, $($arg:tt)*) => {
        if !$condition {
            ::core::result::Result::Err(::wasm_bindgen::JsError::new(&::alloc::format!($($arg)*)))
        } else {
            ::core::result::Result::Ok(())
        }
    };
}

/// Utility with similar signature to [`panic!`][`::core::panic!`].
///
/// Supports variable interpolation using `{}` syntax.
#[macro_export]
macro_rules! err_js {
    ($($arg:tt)*) => { return ::core::result::Result::Err(::wasm_bindgen::JsError::new(&::alloc::format!($($arg)*))) };
}

#[macro_export]
macro_rules! impl_auto_partial_ord {
    ($ty:ty) => {
        impl ::core::cmp::PartialOrd for $ty {
            fn partial_cmp(&self, other: &Self) -> ::core::option::Option<::core::cmp::Ordering> {
                ::core::option::Option::Some(self.cmp(other))
            }
        }
    };
}

/// Creates a new [`JsError`][`::wasm_bindgen::JsError`].
///
/// Supports variable interpolation using `{}` syntax.
#[macro_export]
macro_rules! js_err {
    ($($arg:tt)*) => { ::wasm_bindgen::JsError::new(&::alloc::format!($($arg)*)) };
}

#[macro_export]
macro_rules! write_json_trimmed_to {
    ($writer:expr, $buf:expr) => {{
        let json_bytes = ::serde_json::to_vec($buf)
            .map_err(|e| ::wasm_bindgen::JsError::new(&::alloc::format!("Write error: {e:?}")))?;
        $crate::macros::write_to!($writer, &json_bytes[1..json_bytes.len() - 1]) // Remove braces
    }};
}

#[macro_export]
macro_rules! write_to {
    ($writer:expr, $buf:expr) => {{
        ($writer.write_all($buf))
            .map_err(|e| ::wasm_bindgen::JsError::new(&::alloc::format!("Write error: {e:?}")))
    }};
}

pub use boxed_slice;
pub use debug_ensure;
pub use ensure;
pub use err_js;
pub use impl_auto_partial_ord;
pub use js_err;
#[allow(unused_imports, reason = "Might not necessarily be used")]
pub use log;
#[allow(unused_imports, reason = "Might not necessarily be used")]
pub use log_custom_timed;
pub use write_json_trimmed_to;
pub use write_to;
