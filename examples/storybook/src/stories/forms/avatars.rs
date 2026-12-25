use std::sync::Arc;

use gpui::{Context, Render, SharedString, Window, prelude::*, px};
use sokkel_gpui::{AvatarSize, FilterPerson, PeopleFilter, PersonAvatar, Presence, PresenceDot, col};

use crate::{Story, page, shelf, still};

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

struct Board {
    shown: Vec<SharedString>,
}

impl Render for Board {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let people = ["Ada Berg", "Grace Lind", "Margaret Holm", "Linus Dahl"].map(|name| {
            let person = FilterPerson::new(name);
            if name == "Margaret Holm" {
                person.image(picture())
            } else {
                person
            }
        });
        page().child(PeopleFilter::new("everyone", people.clone())).child(
            PeopleFilter::new("some", people)
                .label("On the harbor board")
                .selected(self.shown.clone())
                .on_select(cx.listener(|this, names: &[SharedString], _, cx| {
                    this.shown = names.to_vec();
                    cx.notify();
                })),
        )
    }
}

fn filter() -> Story {
    Story::new("People filter", "Everyone and one", (320.0, 150.0), |_, cx| {
        let shown = vec!["Grace Lind".into()];
        cx.new(|_| Board { shown }).into()
    })
    .act("hover", |stage| {
        let last = stage
            .names()
            .into_iter()
            .rfind(|(name, _)| name == "Show Margaret Holm's items");
        stage.move_to(last.expect("a person").1.center());
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        filter(),
        Story::new("Person avatar", "Sizes", (640.0, 480.0), |_, cx| {
            let image = picture();
            still(cx, move |window, cx| {
                let sizes = |name: &'static str, presence: Presence| {
                    SIZES.map(|size| PersonAvatar::new(name).size(size).presence(presence))
                };
                col()
                    .gap(px(20.0))
                    .child(shelf("sizes", window, cx).children(sizes("Ada Berg", Presence::Active)))
                    .child(
                        shelf("square", window, cx)
                            .children(sizes("Grace Lind", Presence::Away).map(PersonAvatar::square)),
                    )
                    .child(
                        shelf("picture", window, cx).children(
                            sizes("Margaret Holm", Presence::Offline).map(|avatar| avatar.image(image.clone())),
                        ),
                    )
                    .child(shelf("colors", window, cx).children(
                        ["ada", "grace", "linus", "margaret", "harbor", "juniper", "larkspur"].map(PersonAvatar::new),
                    ))
                    .child(
                        shelf("presence", window, cx)
                            .children([Presence::Active, Presence::Away, Presence::Offline].map(PresenceDot::new)),
                    )
            })
        }),
    ]
}
