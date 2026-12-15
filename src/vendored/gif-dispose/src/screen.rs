use std::collections::HashMap;
use std::io;

use imgref::{Img, ImgRef, ImgRefMut, ImgVec};
use rgb::{RGB8, RGBA8, bytemuck};

use super::Error;
use crate::disposal::{Disposal, SavedState};
use crate::hash::U32Hasher;

/// Combined GIF frames forming a "virtual screen". See [`Screen::new_decoder`].
///
/// Pixel type can be `RGB8` or `RGBA8`. The size is overall GIF size (grater or
/// equal individual frame sizes).
pub struct Screen {
    /// Result of combining all frames so far. It's in RGB/RGBA.
    internal_pixels: ImgVec<RGBA8>,

    global_pal:    Option<[RGB8; 256]>,
    next_disposal: Disposal,
}

impl Screen {
    /// Create an new [`Screen`]
    ///
    /// Make sure Reader is set to use [`Indexed`][`gif::ColorOutput::Indexed`]
    /// color. `options.set_color_output(gif::ColorOutput::Indexed);`
    #[must_use]
    pub fn new_decoder<T: io::Read>(reader: &gif::Decoder<T>) -> Self {
        let w = reader.width();
        let h = reader.height();
        let pal = reader.global_palette().map(bytemuck::cast_slice);
        Self::new(w.into(), h.into(), pal)
    }

    /// Manual setup of the canvas. You probably should use `new_decoder`
    /// instead.
    ///
    /// Use `rgb` crate's `as_rgb()` if you have palette as `&[u8]`.
    #[inline]
    #[must_use]
    pub fn new(width: usize, height: usize, global_pal: Option<&[RGB8]>) -> Self {
        Screen {
            internal_pixels: Img::new(vec![RGBA8::default(); width * height], width, height),
            global_pal:      global_pal.map(|g| std::array::from_fn(move |i| g.get(i).copied().unwrap_or_default())),
            next_disposal:   Disposal::default(),
        }
    }

    /// Advance the screen by one frame.
    ///
    /// Use [`Self::pixels_rgba()`] to get pixels afterwards
    pub fn blit_frame(&mut self, frame: &gif::Frame<'_>) -> Result<(), Error> {
        let local_pal = frame.palette.as_deref().map(bytemuck::cast_slice);
        let buffer = ImgRef::new(&frame.buffer, frame.width.into(), frame.height.into());
        self.blit(local_pal, frame.dispose, frame.left, frame.top, buffer, frame.transparent)
    }

    /// Low-level version of [`Self::blit_frame()`]
    pub fn blit(
        &mut self, local_pal: Option<&[RGB8]>, method: gif::DisposalMethod, left: u16, top: u16, buffer: ImgRef<'_, u8>,
        transparent: Option<u8>,
    ) -> Result<(), Error> {
        (self.dispose_only()).then_blit(local_pal, method, left, top, buffer, transparent)?;
        Ok(())
    }

    fn blit_without_dispose(
        &mut self, local_pal: Option<&[RGB8]>, method: gif::DisposalMethod, left: u16, top: u16, buffer: ImgRef<'_, u8>,
        transparent: Option<u8>,
    ) -> Result<(), Error> {
        self.next_disposal = Disposal::new(method, left, top, buffer.width() as u16, buffer.height() as u16, self.internal_pixels.as_ref());

        let pal_slice = local_pal.or(self.global_pal.as_ref().map(|p| &p[..])).ok_or(Error::NoPalette)?;
        let pal: [_; 256] = std::array::from_fn(|i| pal_slice.get(i).copied().unwrap_or_default());
        let mut sub = (self.internal_pixels).sub_image_mut(left.into(), top.into(), buffer.width(), buffer.height());

        for (dst, src) in sub.pixels_mut().zip(buffer.pixels()) {
            if Some(src) == transparent {
                continue;
            }
            *dst = pal[src as usize].with_alpha(255);
        }
        Ok(())
    }

    /// Access the currently rendered pixels
    #[inline(always)]
    pub fn pixels_rgba(&mut self) -> ImgRef<'_, RGBA8> { self.internal_pixels.as_ref() }

    /// Advanced usage. You do not need to call this. It exposes an
    /// incompletely-drawn screen.
    ///
    /// Call to this method must always be followed by `.then_blit()` to fix the
    /// incomplete state.
    ///
    /// The state is after previous frame has been disposed, but before the next
    /// frame has been drawn. This state is never visible on screen.
    ///
    /// This method is for GIF encoders to help find minimal difference between
    /// frames, especially when transparency is involved ("background"
    /// disposal method).
    ///
    /// ```rust
    /// # fn example(buffer: imgref::ImgRef<u8>) -> Result<(), gif_dispose::Error> {
    /// use gif_dispose::*;
    /// let mut screen = Screen::new(320, 200, None);
    /// let mut tmp_screen = screen.dispose_only();
    /// let incomplete_pixels = tmp_screen.pixels();
    /// tmp_screen.then_blit(None, gif::DisposalMethod::Keep, 0, 0, buffer, None)?;
    /// # Ok(()) }
    /// ```
    #[inline]
    pub fn dispose_only(&mut self) -> TempDisposedStateScreen<'_> {
        self.next_disposal.dispose(self.internal_pixels.as_mut());
        TempDisposedStateScreen(self)
    }

    #[must_use]
    pub fn width(&self) -> usize { self.internal_pixels.width() }

    #[must_use]
    pub fn height(&self) -> usize { self.internal_pixels.height() }
}

/// Screen that has a temporary state between frames
#[must_use]
pub struct TempDisposedStateScreen<'screen>(&'screen mut Screen);

/// Extends borrow to the end of scope, reminding to use `then_blit`
impl Drop for TempDisposedStateScreen<'_> {
    fn drop(&mut self) {}
}

impl<'s> TempDisposedStateScreen<'s> {
    #[inline(always)]
    pub fn then_blit(
        self, local_pal: Option<&[RGB8]>, method: gif::DisposalMethod, left: u16, top: u16, buffer: ImgRef<'_, u8>, transparent: Option<u8>,
    ) -> Result<(), Error> {
        self.0.blit_without_dispose(local_pal, method, left, top, buffer, transparent)
    }

    /// Access pixels in the in-between state
    #[inline(always)]
    pub fn pixels_rgba(&mut self) -> ImgRef<'_, RGBA8> { self.0.internal_pixels.as_ref() }

    /// Use [`pixels_rgba`]
    #[deprecated(note = "use pixels_rgba() instead. This method will return a different type in the next version")]
    pub fn pixels(&mut self) -> ImgRef<'_, RGBA8> { self.pixels_rgba() }
}

pub struct IndexedScreen {
    /// (colour, timestamp when the colour became visible).
    pixels:        ImgVec<(RGBA8, u32)>,
    /// Total displayed duration per colour, in 10ms units.
    indices:       HashMap<u32, u128, U32Hasher>,
    global_pal:    Option<[RGB8; 256]>,
    next_disposal: IndexedDisposal,
    /// Absolute timestamp of the next frame, in 10ms units.
    timestamp:     u32,
}
impl IndexedScreen {
    #[must_use]
    pub fn new_decoder<T: io::Read>(reader: &gif::Decoder<T>) -> Self {
        let w = reader.width();
        let h = reader.height();
        let pal = reader.global_palette().map(bytemuck::cast_slice);

        Self::new(w.into(), h.into(), pal)
    }

    #[must_use]
    pub fn new(width: usize, height: usize, global_pal: Option<&[RGB8]>) -> Self {
        Self {
            pixels:        Img::new(vec![(RGBA8::default(), 0); width * height], width, height),
            indices:       HashMap::default(),
            global_pal:    global_pal.map(|g| std::array::from_fn(|i| g.get(i).copied().unwrap_or_default())),
            next_disposal: IndexedDisposal::default(),
            timestamp:     0,
        }
    }

    /// Draw a frame and advance the internal clock by its GIF delay.
    pub fn blit_frame(&mut self, frame: &gif::Frame<'_>) -> Result<(), Error> {
        let local_pal = frame.palette.as_deref().map(bytemuck::cast_slice);

        let buffer = ImgRef::new(&frame.buffer, frame.width.into(), frame.height.into());

        self.blit(local_pal, frame.dispose, frame.left, frame.top, buffer, frame.transparent, frame.delay)
    }

    /// Low-level frame drawing.
    ///
    /// `delay` is in GIF centiseconds (10ms units).
    pub fn blit(
        &mut self, local_pal: Option<&[RGB8]>, method: gif::DisposalMethod, left: u16, top: u16, buffer: ImgRef<'_, u8>,
        transparent: Option<u8>, delay: u16,
    ) -> Result<(), Error> {
        let palette = local_pal.or(self.global_pal.as_ref().map(|p| &p[..])).ok_or(Error::NoPalette)?;
        let next_timestamp = self.timestamp.checked_add(u32::from(delay)).ok_or(Error::TimestampOverflow)?;
        let timestamp = self.timestamp;

        // 1. Dispose the previous frame.
        self.next_disposal.dispose(self.pixels.as_mut(), timestamp, &mut self.indices);

        // 2. Save the underlying pixels for the new frame's disposal.
        self.next_disposal = IndexedDisposal::new(method, left, top, buffer.width() as u16, buffer.height() as u16, self.pixels.as_ref());

        // 3. Draw the new frame.
        let mut sub = (self.pixels).sub_image_mut(left.into(), top.into(), buffer.width(), buffer.height());

        for (dst, src) in sub.pixels_mut().zip(buffer.pixels()) {
            if Some(src) == transparent {
                continue;
            }
            let colour = palette.get(src as usize).copied().unwrap_or_default().with_alpha(255);
            set_pixel(dst, colour, timestamp, &mut self.indices);
        }

        // 4. Advance the clock.
        self.timestamp = next_timestamp;

        Ok(())
    }

    /// Finalise duration accounting after the last frame.
    pub fn finish(self) -> HashMap<u32, u128, U32Hasher> {
        let mut indices = self.indices;

        for (colour, start) in self.pixels.as_ref().pixels() {
            let duration = self.timestamp - start;

            if duration != 0 {
                *indices.entry(bytemuck::cast(colour)).or_default() += u128::from(duration);
            }
        }

        indices
    }

    #[inline]
    #[must_use]
    pub fn indices(&self) -> &HashMap<u32, u128, U32Hasher> { &self.indices }

    #[inline]
    #[must_use]
    pub fn into_indices(self) -> HashMap<u32, u128, U32Hasher> { self.indices }

    #[inline]
    #[must_use]
    pub const fn timestamp(&self) -> u32 { self.timestamp }

    #[inline]
    #[must_use]
    pub const fn width(&self) -> usize { self.pixels.width() }

    #[inline]
    #[must_use]
    pub const fn height(&self) -> usize { self.pixels.height() }
}

#[inline(always)]
fn set_pixel(pixel: &mut (RGBA8, u32), new_colour: RGBA8, timestamp: u32, indices: &mut HashMap<u32, u128, U32Hasher>) {
    let (old_colour, start) = pixel;

    if *old_colour != new_colour {
        let duration = timestamp - *start;

        if duration != 0 {
            *indices.entry(bytemuck::cast(*old_colour)).or_default() += u128::from(duration);
        }

        *pixel = (new_colour, timestamp);
    }
}

pub struct IndexedDisposal {
    saved:  SavedState,
    left:   u16,
    top:    u16,
    width:  u16,
    height: u16,
}
const impl Default for IndexedDisposal {
    fn default() -> Self { Self { saved: SavedState::Keep, left: 0, top: 0, width: 0, height: 0 } }
}

impl IndexedDisposal {
    pub fn dispose(&self, mut pixels: ImgRefMut<'_, (RGBA8, u32)>, timestamp: u32, indices: &mut HashMap<u32, u128, U32Hasher>) {
        if self.width == 0 || self.height == 0 {
            return;
        }

        let mut dest = pixels.sub_image_mut(self.left.into(), self.top.into(), self.width.into(), self.height.into());

        match &self.saved {
            SavedState::Background => {
                for pixel in dest.pixels_mut() {
                    set_pixel(pixel, RGBA8::default(), timestamp, indices);
                }
            },
            SavedState::Previous(saved) => {
                for (pixel, &colour) in dest.pixels_mut().zip(saved.iter()) {
                    set_pixel(pixel, colour, timestamp, indices);
                }
            },
            SavedState::Keep => {},
        }
    }

    pub fn new(method: gif::DisposalMethod, left: u16, top: u16, width: u16, height: u16, pixels: ImgRef<'_, (RGBA8, u32)>) -> Self {
        let saved = match method {
            gif::DisposalMethod::Previous => SavedState::Previous({
                let sub = pixels.sub_image(left.into(), top.into(), width.into(), height.into());
                sub.pixels().map(|pixel| pixel.0).collect()
            }),
            gif::DisposalMethod::Background => SavedState::Background,
            _ => SavedState::Keep,
        };

        Self { saved, left, top, width, height }
    }
}
