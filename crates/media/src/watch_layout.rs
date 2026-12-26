//! A page for a video: the player, the content below it, and the next items beside both.

use gpui::{AnyElement, ElementId, Pixels, Window, div, prelude::*, px, relative};
use sokkel_gpui::parts::own_width;
use sokkel_gpui::tokens;

/// The page's width from which the aside stands beside the player.
const BESIDE_FROM: Pixels = px(896.0);
/// How wide the aside is, at least and at most, and the gap before it.
const ASIDE: (Pixels, Pixels) = (px(256.0), px(352.0));
const GAP: Pixels = px(24.0);
/// What the window keeps for the rest of the page over a player that spans it.
const KEPT: Pixels = px(144.0);

/// The layout of the page. On a narrow page, the three parts are stacked, with the aside last.
#[derive(IntoElement)]
pub struct WatchLayout {
    id: ElementId,
    player: AnyElement,
    under: Option<AnyElement>,
    aside: Option<AnyElement>,
    theater: bool,
}

impl WatchLayout {
    pub fn new(id: impl Into<ElementId>, player: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            player: player.into_any_element(),
            under: None,
            aside: None,
            theater: false,
        }
    }

    /// The content below the player: the title, the channel, the description and the comments.
    pub fn under(mut self, under: impl IntoElement) -> Self {
        self.under = Some(under.into_any_element());
        self
    }

    /// The content beside them, such as the next items.
    pub fn aside(mut self, aside: impl IntoElement) -> Self {
        self.aside = Some(aside.into_any_element());
        self
    }

    /// Whether the player also fills the column of the aside. It is not taller than the window, and
    /// the aside starts below it.
    pub fn theater(mut self, theater: bool) -> Self {
        self.theater = theater;
        self
    }
}

/// How wide the aside is on a page `width` wide: a track of `minmax(16rem, 22rem)` beside one that
/// takes the rest gets its most.
fn aside_width(width: Pixels) -> Pixels {
    (width - GAP).clamp(ASIDE.0, ASIDE.1)
}

impl RenderOnce for WatchLayout {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let phone = tokens(window, cx).phone;
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let wide = width.map_or(!phone, |width| width >= BESIDE_FROM);
        let beside = wide && self.aside.is_some();
        // the player is one child in every arrangement, so what it keeps lives through a change
        let player = div().id("player").min_w_0().w_full().child(self.player);
        let player = match self.theater && wide {
            true => player
                .max_w((window.viewport_size().height - KEPT) * (16.0 / 9.0))
                .mx_auto(),
            false => player,
        };
        let under = div().min_w_0().w_full().children(self.under);
        let page = div()
            .id(self.id)
            .relative()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(ruler);
        if !beside {
            return page.child(player).child(under).children(self.aside);
        }
        let aside = div()
            .flex_none()
            .w(aside_width(width.unwrap_or(BESIDE_FROM)))
            .children(self.aside);
        let line = div().flex().items_start().gap(GAP);
        if self.theater {
            return page.child(player).child(line.child(under.flex_1()).child(aside));
        }
        let first = div()
            .flex_1()
            .w(relative(0.0))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(player)
            .child(under);
        page.child(line.child(first).child(aside))
    }
}
