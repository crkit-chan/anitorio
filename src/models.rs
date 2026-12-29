use serde::{Deserialize, Serialize};
use tsify::Tsify;
use wasm_bindgen::prelude::*;

use crate::blueprint::models::SignalID;
use crate::prelude::*;

// Switch backends based on selected flags
#[cfg(not(feature = "arc_blueprint_generator"))]
pub type RC<T> = alloc::rc::Rc<T>;
#[cfg(feature = "arc_blueprint_generator")]
pub type RC<T> = alloc::sync::Arc<T>;

#[allow(clippy::struct_excessive_bools, reason = "API may change in the future")]
#[derive(Tsify, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueprintArgs {
    pub custom_dim:              Option<UVec2>,
    pub detailed_descriptions:   bool,
    pub display_margin_y:        u8,
    pub dry_run:                 bool,
    #[serde(flatten)]
    pub image_args:              ImageArgs,
    pub include_power_poles:     bool,
    pub low_mem_usage:           bool,
    pub max_group_size:          Option<core::num::NonZeroU8>,
    pub n_threads:               u8,
    pub name:                    String,
    pub output_format:           OutputFormat,
    pub power_pole_name:         Option<RC<str>>,
    pub power_pole_quality:      Option<RC<str>>,
    pub prefer_green_wires:      bool,
    pub prefer_horizontal_wires: bool,
    pub signal_compression:      Option<SignalCompression>,
    pub signal_sorting:          SignalSorting,
    pub streaming_download:      bool,
    #[tsify(type = "Record<string, SignalID>")]
    pub timing_signals:          TimingSignals,
}
impl BlueprintArgs {
    pub const fn uses_threads(&self) -> bool {
        self.n_threads > 1
    }
}

pub type TimingSignals = HashMap<String, RC<SignalID>>;

#[derive(Tsify, Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageArgs {
    /// Allow JS to resize instead of forcing Rust resize. Note that enabling this prevents the
    /// [`resampling_filter`][Self::resampling_filter] from being used.
    pub allow_js_resize:     bool,
    /// The total duration of the input video. Can be `None` for a static image.
    pub duration:            Option<f64>,
    pub filters:             Box<[ImageFilter]>,
    pub flip:                ImageFlip,
    pub full_quality_scan:   bool,
    pub grayscale_bits:      u8,
    pub in_dim:              Option<UVec2>,
    pub max_size:            u16,
    /// The MIME type of the input image. Use `"image/*"` if unsure.
    pub mime_type:           String,
    pub mode:                Mode,
    pub n_frames:            Option<core::num::NonZeroU32>,
    pub out_dim:             Option<UVec2>,
    pub palette_size:        u32,
    pub resampling_filter:   ResamplingFilter,
    pub rotate:              ImageRotate,
    pub shading_speed:       u8,
    /// Optionally enables nearest-neighbour contrast maps, for higher quality palette outputs +
    /// weighted frame quantisation.
    ///
    /// If disabled, uses basic colour counts + Euclidean distance squared for quantisation
    pub use_spatial_palette: bool,
    pub target_fps:          u8,
}
impl ImageArgs {
    #[must_use]
    pub const fn bits(&self) -> u32 {
        if self.grayscale_bits > 0 {
            self.grayscale_bits as u32
        } else if self.palette_size > 0 {
            let bits = (self.palette_size - 1).bit_width();
            if bits == 0 { 1 } else { bits }
        } else {
            0
        }
    }
}

#[derive(Tsify, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ImageFilter {
    Blur { sigma: f32 },
    Brightness { value: i32 },
    Contrast { value: f32 },
    HueRotate { value: i32 },
    Unsharpen { sigma: f32, threshold: i32 },
}
impl ImageFilter {
    /// Returns `true` if the given [`ImageFilter`] is a *point operation* - that is, the operation
    /// transforms each pixel independently, using only that pixel's original value, without
    /// considering neighbouring pixels.
    ///
    /// If `true` this means that palette generation can apply all the filters in one go on the
    /// final cumulative palete, instead of filtering each image individually during generation.
    pub const fn is_point_filter(self) -> bool {
        matches!(
            self,
            Self::Brightness { .. } | Self::Contrast { .. } | Self::HueRotate { .. }
        )
    }
}

#[derive(Tsify, Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[repr(u16)]
pub enum ImageRotate {
    #[default]
    #[serde(rename = "none")]
    Deg0 = 0,
    Deg90 = 90,
    Deg180 = 180,
    Deg270 = 270,
}
impl ImageRotate {
    /// Returns `true` if `self` is `90` or `270`, otherwise `false`.
    #[inline]
    #[must_use]
    pub const fn swaps_dimensions(self) -> bool {
        matches!(self, Self::Deg90 | Self::Deg270)
    }
}

#[derive(Tsify, Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ImageFlip {
    #[default]
    None = 0,
    X = 1,
    Y = 2,
    Both = 3,
}
impl ImageFlip {
    #[inline]
    #[must_use]
    pub const fn x(self) -> bool {
        matches!(self, Self::X | Self::Both)
    }

    #[inline]
    #[must_use]
    pub const fn y(self) -> bool {
        matches!(self, Self::Y | Self::Both)
    }
}

#[derive(Tsify, Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Mode {
    #[default]
    Full,
    Lamps,
    LampGrid,
    #[serde(rename = "staticImage")]
    Static {
        #[serde(default, rename = "useConstantCombinators")]
        const_cb: bool,
        #[serde(default, rename = "useCombinators")]
        combs:    bool,
        #[serde(default, rename = "useTimer")]
        timer:    bool,
    },
}

#[derive(Tsify, Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SignalSorting {
    #[default]
    None,
    Compression,
    Json,
}

#[derive(Tsify, Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResamplingFilter {
    Catrom,
    Gaussian,
    Lanczos3,
    Nearest,
    Thumbnail,
    #[default]
    Triangle,
}

#[derive(Tsify, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum SignalCompression {
    Delta,
    Temporal { window: u32 },
}

#[derive(Tsify, Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OutputFormat {
    #[default]
    Blueprint,
    Json,
    RawCompressed,
}

#[derive(Tsify, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsVideoFrameData {
    #[serde(default)]
    pub is_finished: bool,
    #[serde(default)]
    pub timestamp:   Option<f64>,
    #[serde(default)]
    pub duration:    Option<f64>,
}

#[derive(Tsify, Deserialize)]
pub struct EncodeGifArgs {
    pub dim:   UVec2,
    pub speed: u8,
}

#[wasm_bindgen(typescript_custom_section)]
const TS_TYPES: &str = r#"
export type DVec2 = [number, number];
export type UVec2 = [number, number];
export type RC<T> = T;
"#;
