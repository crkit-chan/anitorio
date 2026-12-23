use std::sync::atomic::{AtomicUsize, Ordering};

use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::{ToTokens as _, format_ident, quote};
use syn::{Expr, ItemFn, LitByteStr, Stmt, parse_macro_input};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A custom macro that ensures the JSON inside is valid.
#[proc_macro]
pub fn json_literal(input: TokenStream) -> TokenStream {
    let lit = parse_macro_input!(input as LitByteStr);

    if let Err(err) = serde_json::from_slice::<serde_json::Value>(&lit.value()) {
        return syn::Error::new(lit.span(), format!("invalid JSON literal: {err}"))
            .to_compile_error()
            .into();
    }

    lit.into_token_stream().into() // Return the original literal unchanged.
}

/// A custom timing macro for Anitorio.
///
/// Usage:
///
/// ```rust
/// #[crate::perf("Possibly heavy computation")]
/// {
///     for i in 0..65_536 {
///         some_heavy_computation();
///     }
/// }
///
/// #[crate::perf("Doing some stuff...")]
/// async fn foo(bar: Baz) -> Qux {
///     // some heavy computation
/// }
///
/// let value =
/// #[crate::perf("Calling some_function()")]
/// {
///     some_function().map(|v| v.as_ref())
/// }
///
///
/// // This will not show performance logs
/// #[crate::perf("Some computation", false)]
/// fn another_fn() {
///     // heavy computations...
/// }
/// ```
///
/// Uses the JavaScript ``performance.now()`` API to measure performance timings
/// for WASM code.
///
/// This is only enabled if the --perf_timing feature flag is set during
/// compilation. If the flag is disabled, this has no effect.
#[proc_macro_attribute]
pub fn perf(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr with syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated);
    let label = match args.first() {
        Some(Expr::Lit(expr)) => match &expr.lit {
            syn::Lit::Str(lit) => lit.clone(),
            _ => {
                return syn::Error::new_spanned(expr, "expected a string literal")
                    .to_compile_error()
                    .into();
            },
        },
        Some(expr) => {
            return syn::Error::new_spanned(expr, "expected a string literal")
                .to_compile_error()
                .into();
        },
        None => {
            return syn::Error::new(Span::call_site(), "expected a label")
                .to_compile_error()
                .into();
        },
    };

    let enabled = match args.get(1) {
        Some(Expr::Lit(expr)) => match &expr.lit {
            syn::Lit::Bool(value) => value.value(),
            _ => {
                return syn::Error::new_spanned(expr, "expected a boolean literal")
                    .to_compile_error()
                    .into();
            },
        },
        Some(expr) => {
            return syn::Error::new_spanned(expr, "expected a boolean literal")
                .to_compile_error()
                .into();
        },
        None => true,
    };

    if args.len() > 2 {
        return syn::Error::new(Span::call_site(), "expected at most two arguments")
            .to_compile_error()
            .into();
    }

    if !enabled {
        return item;
    }

    let id = COUNTER.fetch_add(1, Ordering::Relaxed);

    let start = format_ident!("__perf_start_{id}", span = Span::mixed_site());
    let result = format_ident!("__perf_result_{id}", span = Span::mixed_site());
    let elapsed = format_ident!("__perf_elapsed_{id}", span = Span::mixed_site());

    // Function-level timing
    if let Ok(mut func) = syn::parse::<ItemFn>(item.clone()) {
        let fn_name = &func.sig.ident;
        let block = func.block;

        let timing = if func.sig.asyncness.is_some() {
            quote! {
                let #start = crate::perf_now();
                let #result = (async move #block).await;
                let #elapsed = crate::perf_now() - #start;


                if #label.is_empty() {
                    crate::log_custom_timed!(fn, stringify!(#fn_name), #elapsed);
                } else {
                    crate::log_custom_timed!(#label, #elapsed);
                }

                #result
            }
        } else {
            quote! {
                let #start = crate::perf_now();
                let #result = #block;
                let #elapsed = crate::perf_now() - #start;

                if #label.is_empty() {
                    crate::log_custom_timed!(fn, stringify!(#fn_name), #elapsed);
                } else {
                    crate::log_custom_timed!(#label, #elapsed);
                }

                #result
            }
        };

        func.block = Box::new(syn::parse_quote!({
            #[cfg(feature = "perf_timing")]
            { #timing }

            #[cfg(not(feature = "perf_timing"))]
            #block
        }));
        func.attrs.push(syn::parse_quote! {
            #[allow(rust_analyzer::inactive_code)]
        });

        return quote!(#func).into();
    }

    // Local let statement: wrap only the initializer
    if let Ok(mut stmt @ Stmt::Local(_)) = syn::parse::<Stmt>(item.clone()) {
        if let Stmt::Local(local) = &mut stmt
            && let Some(init) = &mut local.init
        {
            let expr = &init.expr;

            init.expr = syn::parse_quote!({
                #[cfg(feature = "perf_timing")]
                {
                    let #start = crate::perf_now();
                    let #result = #expr;
                    let #elapsed = crate::perf_now() - #start;
                    crate::log_custom_timed!(#label, #elapsed);
                    #result
                }

                #[cfg(not(feature = "perf_timing"))]
                { #expr }
            });
        }

        return quote!(#stmt).into();
    }

    // Expression/block-level timing
    let expr = syn::parse_macro_input!(item as Expr);

    quote! {{
        #[cfg(feature = "perf_timing")]
        {
            let #start = crate::perf_now();
            let #result = #expr;
            let #elapsed = crate::perf_now() - #start;

            crate::log_custom_timed!(#label, #elapsed);

            #result
        }

        #[cfg(not(feature = "perf_timing"))]
        { #expr }
    }}
    .into()
}
