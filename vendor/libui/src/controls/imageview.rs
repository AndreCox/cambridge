use super::Control;
use std::mem;
use std::os::raw::c_void;
use libui_ffi::{self, uiControl, uiImageView};

define_control! {
    /// A control that displays a raster image.
    ///
    /// CamBridge addition to the vendored libui (Linux/GTK3 backend only),
    /// used for the live camera preview.
    rust_type: ImageView,
    sys_type: uiImageView
}

impl ImageView {
    /// Create a new image view.
    pub fn new() -> ImageView {
        unsafe { ImageView::from_raw(libui_ffi::uiNewImageView()) }
    }

    /// Set the image from raw RGBA pixels (4 bytes per pixel, row-major).
    ///
    /// `stride` is the number of bytes per row of pixel data; the data is
    /// copied internally, so the slice may be a temporary.
    pub fn set_pixels(&mut self, pixels: &[u8], pixel_width: i32, pixel_height: i32, stride: i32) {
        unsafe {
            libui_ffi::uiImageViewSetPixels(
                self.uiImageView,
                pixels.as_ptr() as *mut c_void,
                pixel_width,
                pixel_height,
                stride,
            )
        }
    }
}