use std::sync::Arc;

use gpui::{prelude::*, px};
use sokkel_gpui::{AvatarSize, PersonAvatar, Presence, PresenceDot, col};

use crate::{Story, shelf, still};

/// A made-up picture: a sun over hills.
fn picture() -> gpui::ImageSource {
    let pixels = image::RgbaImage::from_fn(96, 96, |x, y| {
        let sun = (x as f32 - 60.0).hypot(y as f32 - 34.0) < 14.0;
        let hill = y as f32 > 62.0 + 10.0 * (x as f32 / 15.0).sin();
        // the renderer takes blue first
        image::Rgba(match (sun, hill) {
            (true, _) => [90, 200, 250, 255],
            (_, true) => [90, 120, 60, 255],
            _ => [230, 200, 160, 255],
        })
    });
    Arc::new(gpui::RenderImage::new(vec![image::Frame::new(pixels)])).into()
}

const SIZES: [AvatarSize; 7] = [
    AvatarSize::Xxs,
    AvatarSize::Xs,
    AvatarSize::Sm,
    AvatarSize::Md,
    AvatarSize::Lg,
    AvatarSize::Xl,
    AvatarSize::Xxl,
];

pub fn stories() -> Vec<Story> {
    vec![Story::new("Person avatar", "Sizes", (640.0, 480.0), |_, cx| {
        let image = picture();
        still(cx, move |window, cx| {
            let sizes = |name: &'static str, presence: Presence| {
                SIZES.map(|size| PersonAvatar::new(name).size(size).presence(presence))
            };
            col()
                .gap(px(20.0))
                .child(shelf("sizes", window, cx).children(sizes("Ada Berg", Presence::Active)))
                .child(
                    shelf("square", window, cx).children(sizes("Grace Lind", Presence::Away).map(PersonAvatar::square)),
                )
                .child(
                    shelf("picture", window, cx)
                        .children(sizes("Margaret Holm", Presence::Offline).map(|avatar| avatar.image(image.clone()))),
                )
                .child(shelf("colors", window, cx).children(
                    ["ada", "grace", "linus", "margaret", "harbor", "juniper", "larkspur"].map(PersonAvatar::new),
                ))
                .child(
                    shelf("presence", window, cx)
                        .children([Presence::Active, Presence::Away, Presence::Offline].map(PresenceDot::new)),
                )
        })
    })]
}
