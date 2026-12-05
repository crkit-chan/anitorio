use indexmap::IndexSet;
#[cfg(feature = "kiddo")] use kiddo::{ImmutableKdTree, SquaredEuclidean};

use crate::hash::IdentityHasherBuilder;
use crate::prelude::*;

pub type ColorPalettePixel = [u8; 3];
pub type ColorPalettePixelSlice = indexmap::set::Slice<ColorPalettePixel>;

pub enum ColorPalette {
    Linear {
        colors: IndexSet<ColorPalettePixel, IdentityHasherBuilder>,
        #[cfg(feature = "kiddo")]
        tree:   ImmutableKdTree<u8, 3>,
    },
    Spatial {
        attr:   imagequant::Attributes,
        colors: IndexSet<ColorPalettePixel, IdentityHasherBuilder>,
        quant:  Box<imagequant::QuantizationResult>,
    },
}
impl ColorPalette {
    #[allow(clippy::unnecessary_wraps, reason = "Result<> used for 'kiddo'")]
    pub fn new_linear(mut colors: Box<[ColorPalettePixel]>) -> Result<Self, JsError> {
        colors.sort_unstable(); // Allows better compression

        Ok(Self::Linear {
            #[cfg(feature = "kiddo")]
            tree: ImmutableKdTree::new_from_slice(&colors)?,
            colors: colors.into_iter().collect(),
        })
    }

    #[allow(clippy::unnecessary_wraps, reason = "Result<> used for 'kiddo'")]
    pub fn new_spatial(
        mut quant: imagequant::QuantizationResult, attr: imagequant::Attributes,
    ) -> Result<Self, JsError> {
        Ok(Self::Spatial {
            attr,
            colors: quant.palette().iter().map(|&c| [c.r, c.g, c.b]).collect(),
            quant: Box::new(quant),
        })
    }

    #[inline]
    pub fn get_colors(&self) -> &ColorPalettePixelSlice {
        match *self {
            Self::Linear { ref colors, .. } | Self::Spatial { ref colors, .. } => colors.as_slice(),
        }
    }

    /// Finds the palette entry closest to a color.
    ///
    /// # Arguments
    ///
    /// * `frame` - The frame to find the palette entries for.
    ///
    /// # Returns
    ///
    /// The index of the closest palette entry.
    pub fn quantize_frame(&mut self, img: &image::DynamicImage) -> Result<Vec<u8>, JsError> {
        let (width, height) = (img.width() as usize, img.height() as usize);
        let mut indices = Vec::<u8>::with_capacity(width * height);

        match *img {
            image::DynamicImage::ImageRgba8(ref img) => {
                match *self {
                    Self::Linear { ref tree, .. } => {
                        let rgba: &[u8] = img.as_raw();

                        #[cfg(feature = "kiddo")]
                        {
                            let mut rgb = Vec::with_capacity(img.as_raw().len().div_euclid(4) * 3);

                            for &[r, g, b, ..] in rgba.as_chunks::<4>().0 {
                                rgb.push([r, g, b]);
                            }

                            let q = tree.query_batch(&rgb).nearest_one::<SquaredEuclidean<f32>>();
                            let query = q.without_distances().without_points();

                            indices.extend(query.execute().into_iter().map(|v| v.item as u8));
                        }

                        #[cfg(not(feature = "kiddo"))]
                        {
                            todo!();
                        }
                    },
                    Self::Spatial { ref mut quant, ref attr, .. } => {
                        let pixels: &[imagequant::RGBA] = bytemuck::cast_slice(img.as_raw());
                        let mut image = attr.new_image_borrowed(pixels, width, height, 0.0)?;

                        // Note: palette generated using histogram is static
                        quant.remap_into_vec(&mut image, &mut indices)?;
                    },
                }
            },
            image::DynamicImage::ImageLuma8(ref img) => {
                match *self {
                    Self::Linear { ref tree, .. } => {
                        let targets = img.as_raw().iter().map(|&l| [l, l, l]).collect::<Vec<_>>();

                        #[cfg(feature = "kiddo")]
                        {
                            let query =
                                tree.query_batch(&targets).nearest_one::<SquaredEuclidean<f32>>();
                            let query = query.without_distances().without_points();

                            indices.extend(query.execute().into_iter().map(|v| v.item as u8));
                        }

                        #[cfg(not(feature = "kiddo"))]
                        {
                            todo!();
                        }
                    },
                    Self::Spatial { ref mut quant, ref attr, .. } => {
                        let pixels: &[imagequant::RGBA] = bytemuck::cast_slice(img.as_raw());
                        let mut image = attr.new_image_borrowed(pixels, width, height, 0.0)?;

                        // Note: palette generated using histogram is static
                        quant.remap_into_vec(&mut image, &mut indices)?;
                    },
                }
            },
            _ => unreachable!("Expected RGBA8 or Luma8"),
        }

        Ok(indices)
    }
}
