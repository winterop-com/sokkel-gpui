//! A frame of a video as the decoder of macOS gives it, which gpui draws from where it is.

use objc2_core_foundation::CFRetained;
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetHeight, CVPixelBufferGetIOSurface, CVPixelBufferGetPixelFormatType,
    CVPixelBufferGetWidth, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
};

/// A frame in the memory of the video decoder, for [`VideoPicture::surface`](crate::VideoPicture).
/// The graphics processor reads it there, so no copy is made. Only on macOS.
///
/// gpui reads the colors by the rules of BT.601. Most video in high definition is made by those of
/// BT.709, and its colors are a little wrong here until the app converts them.
#[derive(Clone)]
pub struct VideoSurface(CFRetained<CVPixelBuffer>);

impl VideoSurface {
    /// The result is `None` for a frame that gpui cannot draw, because one such frame stops the
    /// drawing of the full window. Ask the decoder for the pixel format
    /// `kCVPixelFormatType_420YpCbCr8BiPlanarFullRange`, and for an `IOSurface`
    /// (`kCVPixelBufferIOSurfacePropertiesKey`).
    pub fn new(buffer: CFRetained<CVPixelBuffer>) -> Option<Self> {
        let drawn = CVPixelBufferGetPixelFormatType(&buffer) == kCVPixelFormatType_420YpCbCr8BiPlanarFullRange
            && CVPixelBufferGetIOSurface(Some(&buffer)).is_some()
            && CVPixelBufferGetWidth(&buffer) > 0
            && CVPixelBufferGetHeight(&buffer) > 0;
        drawn.then_some(Self(buffer))
    }

    /// Its width over its height.
    pub(crate) fn aspect(&self) -> f32 {
        CVPixelBufferGetWidth(&self.0) as f32 / CVPixelBufferGetHeight(&self.0) as f32
    }

    pub(crate) fn buffer(self) -> CFRetained<CVPixelBuffer> {
        self.0
    }
}
