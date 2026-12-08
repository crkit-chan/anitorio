//! Based on `gif-dispose` by Kornel Lesiński.
//! Original source: https://github.com/kornelski/image-gif-dispose
//! Copyright (c) Kornel Lesiński
//! Licensed under either the MIT License or Apache License, Version 2.0,
//! at your option.
//!
//! Implements GIF disposal method for the [gif crate](https://lib.rs/crates/gif).
//!
//! The gif crate only exposes raw frame data that is not sufficient
//! to render GIFs properly. GIF requires special composing of frames
//! which, as this crate shows, is non-trivial.
//!
//! ```rust,no_run
//! let file = std::fs::File::open("example.gif")?;
//!
//! let mut gif_opts = gif::DecodeOptions::new();
//! // Important:
//! gif_opts.set_color_output(gif::ColorOutput::Indexed);
//!
//! let mut decoder = gif_opts.read_info(file)?;
//! let mut screen = gif_dispose::Screen::new_decoder(&decoder);
//!
//! while let Some(frame) = decoder.read_next_frame()? {
//!     screen.blit_frame(&frame)?;
//!     let _ = screen.pixels_rgba().clone(); // that's the frame now in RGBA format
//!     let _ = screen.pixels_rgba().to_contiguous_buf(); // that works too
//! }
//! # Ok::<_, Box<dyn std::error::Error>>(())
//! ```
#![feature(const_default, const_trait_impl)]

mod disposal;
mod hash;
mod screen;

use std::error::Error as StdError;
use std::fmt;

pub use imgref::ImgRef;
pub use rgb::{RGB8, RGBA8};

pub use crate::screen::{IndexedDisposal, IndexedScreen, Screen, TempDisposedStateScreen};

#[derive(Eq, PartialEq, Copy, Clone, Debug)]
#[non_exhaustive]
pub enum Error {
    /// GIF must have either a global palette set, or per-frame palette set. If
    /// there is none, it's not possible to render.
    NoPalette,
    TimestampOverflow,
}
impl fmt::Display for Error {
    #[cold]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoPalette => "No palette",
            Self::TimestampOverflow => "Timestamp overflow",
        })
    }
}

impl StdError for Error {}
