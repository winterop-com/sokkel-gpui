//! Picture slide (sokkel-design `parts/picture-slide`): a picture with a lower third on it.

use gpui::{AnyElement, App, ImageSource, ObjectFit, Role, SharedString, Window, div, img, prelude::*};
use sokkel_gpui::VideoOverlayTone;

use crate::{LowerThird, SlideView, VideoOverlaySize};

/// How a picture fills the slide when its shape is different.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PictureFit {
    /// Fills the slide, and cuts the edges of the picture.
    #[default]
    Cover,
    /// Shows the full picture, on the background of the stage.
    Contain,
}

enum Picture {
    Image(ImageSource),
    Drawn(AnyElement),
}

#[derive(IntoElement)]
pub struct PictureSlide {
    picture: Picture,
    alt: SharedString,
    fit: PictureFit,
    kicker: Option<SharedString>,
    headline: Option<SharedString>,
    tone: VideoOverlayTone,
    size: VideoOverlaySize,
    open: Option<bool>,
}

impl PictureSlide {
    pub fn new(picture: impl Into<ImageSource>) -> Self {
        Self::of(Picture::Image(picture.into()))
    }

    /// The app's own drawing in place of the picture, in a box as large as the slide. Content that
    /// touches the corners of the slide must round itself by [`SlideView::corner`].
    pub fn drawn(picture: impl IntoElement) -> Self {
        Self::of(Picture::Drawn(picture.into_any_element()))
    }

    fn of(picture: Picture) -> Self {
        Self {
            picture,
            alt: SharedString::default(),
            fit: PictureFit::default(),
            kicker: None,
            headline: None,
            tone: VideoOverlayTone::default(),
            size: VideoOverlaySize::default(),
            open: None,
        }
    }

    /// Sets the description of the picture, for a screen reader. Leave it out when the headline
    /// gives the same information.
    pub fn alt(mut self, alt: impl Into<SharedString>) -> Self {
        self.alt = alt.into();
        self
    }

    pub fn fit(mut self, fit: PictureFit) -> Self {
        self.fit = fit;
        self
    }

    pub fn kicker(mut self, kicker: impl Into<SharedString>) -> Self {
        self.kicker = Some(kicker.into());
        self
    }

    /// Sets the large line of the lower third. Without it, there is no lower third.
    pub fn headline(mut self, headline: impl Into<SharedString>) -> Self {
        self.headline = Some(headline.into());
        self
    }

    pub fn tone(mut self, tone: VideoOverlayTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn size(mut self, size: VideoOverlaySize) -> Self {
        self.size = size;
        self
    }

    /// Whether the lower third shows. It replaces the second step of the deck slide.
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }
}

impl RenderOnce for PictureSlide {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let view = SlideView::of(cx);
        let picture = match self.picture {
            Picture::Drawn(drawn) => drawn,
            Picture::Image(source) => img(source)
                .size_full()
                .rounded(view.corner)
                .object_fit(match self.fit {
                    PictureFit::Cover => ObjectFit::Cover,
                    PictureFit::Contain => ObjectFit::Contain,
                })
                .into_any_element(),
        };
        let shown = div().size_full().child(picture);
        let shown = if self.alt.is_empty() {
            shown.into_any_element()
        } else {
            view.read("picture", Role::Image, &self.alt, shown).into_any_element()
        };
        let open = self.open.unwrap_or_else(|| view.second_step_shown());
        let (tone, size, kicker) = (self.tone, self.size, self.kicker);
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(shown)
            .children(self.headline.map(|headline| {
                LowerThird::new("lower-third", headline)
                    .kicker(kicker)
                    .tone(tone)
                    .size(size)
                    .open(open)
            }))
    }
}
