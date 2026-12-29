//! Limine GOP framebuffer driver. Requests a linear framebuffer from the bootloader
//! and provides bounds-checked pixel, rectangle, and clear operations on it.

use core::ptr;
use limine::request::FramebufferRequest;

/// Framebuffer request tag. The bootloader fills in a response if a GOP framebuffer exists.
#[used]
#[link_section = ".requests"]
static FRAMEBUFFER_REQUEST: FramebufferRequest = FramebufferRequest::new();

/// A linear framebuffer handed over by Limine.
///
/// Pixels are written as 0x00RRGGBB using the channel shifts reported by the bootloader.
/// Only 24 and 32 bits per pixel are supported.
pub struct Framebuffer {
    base: *mut u8,
    width: usize,
    height: usize,
    pitch: usize,
    bytes_per_pixel: usize,
    red_shift: u8,
    green_shift: u8,
    blue_shift: u8,
}

// The framebuffer is a hardware-owned memory region with no thread affinity. The kernel is
// single-core and only reaches it through the console's spin lock, so moving it is sound.
unsafe impl Send for Framebuffer {}

impl Framebuffer {
    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// Encodes 8-bit channels into a native pixel value for this framebuffer.
    fn encode(&self, color: u32) -> u32 {
        let r = (color >> 16) & 0xFF;
        let g = (color >> 8) & 0xFF;
        let b = color & 0xFF;
        (r << self.red_shift) | (g << self.green_shift) | (b << self.blue_shift)
    }

    /// Writes one pixel. Out-of-bounds coordinates are ignored.
    pub fn put_pixel(&mut self, x: usize, y: usize, color: u32) {
        if x >= self.width || y >= self.height {
            return;
        }
        let value = self.encode(color);
        let offset = y * self.pitch + x * self.bytes_per_pixel;
        unsafe {
            let dst = self.base.add(offset);
            // Write the pixel little-endian, one byte at a time, using volatile stores.
            for i in 0..self.bytes_per_pixel {
                ptr::write_volatile(dst.add(i), (value >> (8 * i)) as u8);
            }
        }
    }

    /// Fills a rectangle, clipped to the framebuffer bounds.
    pub fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32) {
        let x_end = x.saturating_add(w).min(self.width);
        let y_end = y.saturating_add(h).min(self.height);
        for py in y..y_end {
            for px in x..x_end {
                self.put_pixel(px, py, color);
            }
        }
    }

    /// Fills the entire framebuffer with one color.
    pub fn clear(&mut self, color: u32) {
        self.fill_rect(0, 0, self.width, self.height, color);
    }

    /// Moves the picture up by `px` rows and fills the freed bottom rows with `color`.
    pub fn scroll_up(&mut self, px: usize, color: u32) {
        let px = px.min(self.height);
        let shift = px * self.pitch;
        let remaining = (self.height - px) * self.pitch;
        unsafe {
            // ptr::copy handles the overlapping source and destination ranges.
            ptr::copy(self.base.add(shift), self.base, remaining);
        }
        let h = self.height;
        self.fill_rect(0, h - px, self.width, px, color);
    }
}

/// Requests the bootloader's first GOP framebuffer and returns a driver for it.
///
/// Returns None if Limine provided no framebuffer or its pixel format is unsupported.
pub fn init() -> Option<Framebuffer> {
    let response = FRAMEBUFFER_REQUEST.get_response()?;
    let fb = response.framebuffers().next()?;

    let bpp = fb.bpp() as usize;
    if bpp != 24 && bpp != 32 {
        return None;
    }

    Some(Framebuffer {
        base: fb.addr(),
        width: fb.width() as usize,
        height: fb.height() as usize,
        pitch: fb.pitch() as usize,
        bytes_per_pixel: bpp / 8,
        red_shift: fb.red_mask_shift(),
        green_shift: fb.green_mask_shift(),
        blue_shift: fb.blue_mask_shift(),
    })
}
