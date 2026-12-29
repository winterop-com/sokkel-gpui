//! Frames as the video decoder of macOS gives them, made here by hand.

use std::ptr::{self, NonNull};
use std::sync::Arc;

use gpui::{Div, Pixels, RenderImage, div, prelude::*, px, rgb};
use image::{Frame, Rgba, RgbaImage};
use objc2_core_foundation::{CFDictionary, CFRetained, CFType};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    kCVPixelBufferIOSurfacePropertiesKey, kCVPixelFormatType_32BGRA, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
    kCVReturnSuccess,
};
use sokkel_gpui_media::{PictureRegion, VideoPicture, VideoPlayer, VideoSurface};
use sokkel_gpui_testkit::{Stage, stage};

const WIDTH: usize = 320;
const HEIGHT: usize = 180;

/// Four fields: red, green, blue and light gray.
fn color(x: usize, y: usize) -> [u8; 3] {
    match (x < WIDTH / 2, y < HEIGHT / 2) {
        (true, true) => [200, 40, 40],
        (false, true) => [40, 160, 60],
        (true, false) => [40, 80, 200],
        (false, false) => [220, 220, 220],
    }
}

fn buffer(width: usize, format: u32, shared: bool) -> CFRetained<CVPixelBuffer> {
    let mut made = ptr::null_mut();
    // SAFETY: the key is a constant of the system, the attributes have the types that it asks for,
    // and the frame that is made is ours.
    unsafe {
        let none = CFDictionary::<CFType, CFType>::empty();
        let shares = CFDictionary::from_slices(&[kCVPixelBufferIOSurfacePropertiesKey], &[&*none]);
        let shares = shared.then(|| shares.as_opaque());
        let status = CVPixelBufferCreate(None, width, HEIGHT, format, shares, NonNull::from(&mut made));
        assert_eq!(status, kCVReturnSuccess);
        CFRetained::from_raw(NonNull::new(made).expect("a frame"))
    }
}

/// The four fields as light and color apart, by the rules of BT.601.
fn decoded() -> VideoSurface {
    let frame = buffer(WIDTH, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange, true);
    let parts = |x: usize, y: usize| {
        let [r, g, b] = color(x, y).map(f32::from);
        let light = 0.299 * r + 0.587 * g + 0.114 * b;
        [light, 128.0 + (b - light) / 1.772, 128.0 + (r - light) / 1.402].map(|part| part.round() as u8)
    };
    // SAFETY: the frame is locked while its two planes are written, each within its rows.
    unsafe {
        let whole = CVPixelBufferLockFlags::empty();
        assert_eq!(CVPixelBufferLockBaseAddress(&frame, whole), kCVReturnSuccess);
        let row = |plane: usize, y: usize| {
            let start = CVPixelBufferGetBaseAddressOfPlane(&frame, plane).cast::<u8>();
            start.add(y * CVPixelBufferGetBytesPerRowOfPlane(&frame, plane))
        };
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                row(0, y).add(x).write(parts(x, y)[0]);
            }
        }
        for y in 0..HEIGHT / 2 {
            for x in 0..WIDTH / 2 {
                let [_, blue, red] = parts(x * 2, y * 2);
                row(1, y).add(x * 2).write(blue);
                row(1, y).add(x * 2 + 1).write(red);
            }
        }
        assert_eq!(CVPixelBufferUnlockBaseAddress(&frame, whole), kCVReturnSuccess);
    }
    VideoSurface::new(frame).expect("a frame that can be drawn")
}

fn image() -> Arc<RenderImage> {
    // gpui keeps blue first
    let pixels = RgbaImage::from_fn(WIDTH as u32, HEIGHT as u32, |x, y| {
        let [r, g, b] = color(x as usize, y as usize);
        Rgba([b, g, r, 255])
    });
    Arc::new(RenderImage::new([Frame::new(pixels)]))
}

/// The picture in a player: the whole of it, or a part, with a mark on top of the frame.
fn player(picture: VideoPicture, part: bool, width: Pixels) -> Div {
    let mark = div()
        .absolute()
        .left(px(200.0))
        .top(px(20.0))
        .size(px(16.0))
        .bg(rgb(0xffff00));
    let corner = PictureRegion {
        x: 0.4,
        y: 0.4,
        w: 0.5,
        h: 0.5,
    };
    let picture = picture.layer(mark).view(part.then_some(corner));
    let player = VideoPlayer::new("player", picture)
        .title("Quay")
        .started(true)
        .playing(false)
        .position(4.0, 60.0);
    div().w(width).h(width * 9.0 / 16.0).child(player)
}

fn drawn(surface: bool, part: bool) -> RgbaImage {
    let frames = surface.then(decoded);
    let (mut stage, _): (Stage, _) = stage(frames, move |frames, _, _| {
        let picture = match frames {
            Some(frame) => VideoPicture::surface("picture", frame.clone()),
            None => VideoPicture::new("picture", image()),
        };
        div()
            .size_full()
            .p(px(16.0))
            .bg(rgb(0xffffff))
            .child(player(picture, part, px(480.0)))
    });
    stage.image()
}

pub fn is_drawn_as_an_image_is() {
    let far = |ours: &Rgba<u8>, meant: &Rgba<u8>| {
        let each = ours.0.iter().zip(&meant.0);
        each.map(|(ours, meant)| ours.abs_diff(*meant)).max() > Some(4)
    };
    for part in [false, true] {
        let (ours, meant) = (drawn(true, part), drawn(false, part));
        assert_eq!(ours.dimensions(), meant.dimensions());
        // the player is from 16 to 496 and to 286, at two pixels each: a place in every field, and
        // the mark on top
        for (x, y) in [(100, 90), (900, 90), (60, 320), (900, 320), (448, 88)] {
            let (ours, meant) = (ours.get_pixel(x, y), meant.get_pixel(x, y));
            assert!(!far(ours, meant), "at {x}, {y}: {ours:?}, not {meant:?}");
        }
        let white = Rgba([255; 4]);
        for (x, y) in [(32, 32), (991, 32), (32, 571), (991, 571)] {
            assert_eq!(*meant.get_pixel(x, y), white, "a round corner");
            assert_ne!(*ours.get_pixel(x, y), white, "a square one");
        }
        for (x, y) in [(31, 300), (992, 300), (500, 31), (500, 572)] {
            assert_eq!(*ours.get_pixel(x, y), white, "nothing is outside of the player");
        }
        // the edges between the fields are softer: a frame has half the pixels for its colors
        let apart = ours
            .pixels()
            .zip(meant.pixels())
            .filter(|(ours, meant)| far(ours, meant));
        let share = apart.count() as f64 / (960.0 * 540.0);
        assert!(share < 0.04, "{:.1} % of the player differs", share * 100.0);
    }
}

pub fn is_refused() {
    let full = kCVPixelFormatType_420YpCbCr8BiPlanarFullRange;
    assert!(VideoSurface::new(buffer(WIDTH, full, true)).is_some());
    assert!(VideoSurface::new(buffer(WIDTH, full, false)).is_none(), "not shared");
    assert!(
        VideoSurface::new(buffer(WIDTH, kCVPixelFormatType_32BGRA, true)).is_none(),
        "other colors"
    );
}
