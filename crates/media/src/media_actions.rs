//! The actions of the viewer on a video or an episode: like and dislike in one group, then the
//! actions of the app.

use std::rc::Rc;

use gpui::{App, ElementId, Pixels, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ButtonVariant, ControlSize, Icon, IconButton, MenuItem, Side, TextRole, Toolbar, ToolbarItem, icons,
    phrase, row, text_width, tokens, word,
};

/// The rating of the viewer. No rating is `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaRating {
    Like,
    Dislike,
}

type Rate = Rc<dyn Fn(&Option<MediaRating>, &mut Window, &mut App)>;

/// A row of actions. If there is not sufficient room, the last actions move into the More menu.
/// They come back when the row becomes wider.
#[derive(IntoElement)]
pub struct MediaActions {
    id: ElementId,
    actions: Vec<ToolbarItem>,
    menu: Vec<MenuItem>,
    rating: Option<MediaRating>,
    likes: Option<f64>,
    end: bool,
    open: bool,
    rate: Option<Rate>,
}

impl MediaActions {
    pub fn new(id: impl Into<ElementId>, actions: impl IntoIterator<Item = ToolbarItem>) -> Self {
        Self {
            id: id.into(),
            actions: actions.into_iter().collect(),
            menu: Vec::new(),
            rating: None,
            likes: None,
            end: false,
            open: false,
            rate: None,
        }
    }

    pub fn rating(mut self, rating: impl Into<Option<MediaRating>>) -> Self {
        self.rating = rating.into();
        self
    }

    /// The number of likes. It shows as a short number on the like button.
    pub fn likes(mut self, count: impl Into<Option<f64>>) -> Self {
        self.likes = count.into();
        self
    }

    /// Items that are always in the More menu, after the actions that moved there.
    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.menu = items.into_iter().collect();
        self
    }

    /// At the end of the room rather than its start, as beside a channel.
    pub(crate) fn at_end(mut self) -> Self {
        self.end = true;
        self
    }

    /// Whether the More menu is open when the row is first drawn.
    pub fn default_more_open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Adds like and dislike. The function is called with the new rating, or with `None` when the
    /// user presses the current one again.
    pub fn on_rating(mut self, rate: impl Fn(&Option<MediaRating>, &mut Window, &mut App) + 'static) -> Self {
        self.rate = Some(Rc::new(rate));
        self
    }
}

impl RenderOnce for MediaActions {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let row = Toolbar::new((self.id.clone(), "actions"), self.actions)
            .outline()
            .menu(self.menu)
            .default_more_open(self.open);
        let row = if self.end { row.at_end() } else { row };
        let row = match self.rate {
            Some(rate) => {
                let (pair, width) = pair(self.id, self.rating, self.likes, rate, window, cx);
                row.lead(pair, width)
            }
            None => row,
        };
        div().flex().flex_1().w_full().min_w_0().child(row)
    }
}

/// Like and dislike with no gap between them, and how wide they stand.
fn pair(
    id: ElementId,
    rating: Option<MediaRating>,
    likes: Option<f64>,
    rate: Rate,
    window: &mut Window,
    cx: &mut App,
) -> (impl IntoElement + use<>, Pixels) {
    let t = tokens(window, cx);
    let square = t.target(ControlSize::Sm.height(&t));
    let turns = |one: MediaRating| {
        let rate = rate.clone();
        let next = (rating != Some(one)).then_some(one);
        move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| rate(&next, window, cx)
    };
    let face = |icon: Icon, one| if rating == Some(one) { icon.filled() } else { icon };
    let (like, dislike) = (word(cx, "mediaActions.like"), word(cx, "mediaActions.dislike"));
    let (first, width) = match likes {
        Some(count) => {
            let count = phrase(cx, "mediaActions.count", &[("count", count.into())]);
            // the icon, the gap after it, the pads and the edges
            let width = text_width(&count, TextRole::Badge, &t, window) + px(6.0 + 14.0 + 4.0 + 10.0 + 2.0);
            let button = Button::new((id.clone(), "like"), count.clone())
                .named(format!("{like}: {count}"))
                .variant(ButtonVariant::Outline)
                .size(ControlSize::Sm)
                .icon(face(icons::THUMBS_UP, MediaRating::Like))
                .pressed(rating == Some(MediaRating::Like))
                .joined(Side::Right)
                .on_click(turns(MediaRating::Like));
            (button.into_any_element(), width)
        }
        None => {
            let button = IconButton::new((id.clone(), "like"), face(icons::THUMBS_UP, MediaRating::Like), like)
                .variant(ButtonVariant::Outline)
                .pressed(rating == Some(MediaRating::Like))
                .joined(Side::Right)
                .on_click(turns(MediaRating::Like));
            (button.into_any_element(), square)
        }
    };
    let second = IconButton::new((id, "dislike"), face(icons::THUMBS_DOWN, MediaRating::Dislike), dislike)
        .variant(ButtonVariant::Outline)
        .pressed(rating == Some(MediaRating::Dislike))
        .joined(Side::Left)
        .on_click(turns(MediaRating::Dislike));
    // one line between the two
    let pair = row().flex_none().child(first).child(div().ml(px(-1.0)).child(second));
    (pair, width + square - px(1.0))
}
