//! The tokens, themes and parts of sokkel-ui for gpui.
//!
//! ```no_run
//! gpui_platform::application().with_assets(sokkel_gpui::Assets::new()).run(|cx| {
//!     sokkel_gpui::init(cx);
//!     // open a window whose view is `sokkel_gpui::root(view, window, cx)`
//! });
//! ```

pub mod ansi;
mod assets;
mod awake;
mod clock;
pub mod cron;
pub mod dates;
mod day;
pub mod desktop;
pub mod detections;
pub mod emoji;
pub mod files;
mod icon;
pub mod icons;
mod keeper;
mod links;
pub mod memory;
pub mod mentions;
pub mod money;
mod motion;
pub mod numbers;
pub mod overlay;
#[doc(hidden)]
pub mod parts;
pub mod periods;
pub mod plugins;
pub mod reactions;
pub mod search;
pub mod seconds;
mod sideways;
mod spoken;
mod status;
mod style;
mod text;
mod theme;
mod time_axis;
mod tokens;
mod tongue;
mod widgets;
pub mod wiki_links;
mod within;
pub mod words;
#[cfg(test)]
mod work;

pub use assets::Assets;
pub use awake::{Awake, keep_awake};
pub use clock::{clock, millis, now, now_ms, set_now, set_today, set_zone, today, zone};
pub use dates::{TimeFormat, Zone};
pub use day::Day;
pub use detections::{Detection, DetectionSample, TrackAffiliation};
pub use files::{BroughtFile, FileKind};
pub use icon::{Icon, IconElement, dot, progress_ring, spinner};
pub use links::{open_link, set_link_opener};
pub use memory::set_memory;
pub use money::{MoneyDisplay, MoneyFormat, MoneySign};
pub use motion::eased;
pub use overlay::{
    Align, Attach, Layer, Place, Popover, PopoverHandle, Room, Side, Tooltip, attach, fade_in, focus_inside,
    hangs_open, held_focus, over_window, popover_state,
};
pub use reactions::{Reaction, toggle_reaction};
pub use search::{
    KIND_FACET, SearchChosen, SearchFacet, SearchFacetValue, SearchGroup, SearchHit, SearchResult, count_facets,
    filter_groups, query_words,
};
pub use sideways::sideways;
pub use spoken::{Heard, Spoken, noted, spoken};
pub use status::{StatusColor, StatusLook, live, set_statuses, status_dot, status_look};
pub use style::{Focus, PaintExt, Probe, col, focus, focus_outline, probe, ring, row};
pub use text::{
    TextExt, TextRole, Tracked, Weight, code_width, literal_ranges, marked_text, marked_words, one_line, text_lines,
    text_width, tracked,
};
pub use theme::{
    Theme, Themed, appearance, in_the_dark, set_appearance, set_phone, set_window_phone, themed, tokens, zoomed,
};
pub use time_axis::{TimeAxis, code_line, paint_line};
pub use tokens::{
    Appearance, Motion, Outline, Paint, Scheme, Swatch, TextSpec, ThemeInfo, Tokens, densities, hex, mix_oklab,
    parse_hex, swatch, text_sizes, themes,
};
pub use widgets::*;
pub use within::{Within, innermost, within};
pub use words::{Arg, Catalog, locale, phrase, word};

use gpui::{AnyView, App, AppContext as _, Context, Entity, IntoElement, Render, Window, prelude::*};

/// Loads the fonts, sets the default appearance and binds the keys. Call it one time, before the
/// first window.
pub fn init(cx: &mut App) {
    gpui_base::init(cx);
    assets::add_fonts(cx);
    clock::init(cx);
    theme::init(cx);
    overlay::init(cx);
    widgets::init_keys(cx);
}

/// The root of a window around the app's own view. It gives the background, the text color and the
/// font of the page, Tab between the controls, and the layers that open above the page. When the
/// element with the focus goes away, a control near it gets the focus.
pub fn root(view: impl Into<AnyView>, window: &mut Window, cx: &mut App) -> Entity<gpui_base::Root> {
    // a change of the system's scheme reaches what gpui-base paints too
    window
        .observe_window_appearance(|window, cx| theme::dress_base(window.appearance(), cx))
        .detach();
    let page = cx.new(|cx| Page {
        view: view.into(),
        rest: cx.focus_handle(),
        keeper: keeper::Keeper::new(window, cx),
    });
    cx.new(|cx| gpui_base::Root::new(page, window, cx))
}

struct Page {
    view: AnyView,
    /// Has the focus once a key was pressed and nothing else has it.
    rest: gpui::FocusHandle,
    keeper: Entity<keeper::Keeper>,
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let focused = window.focused(cx);
        self.keeper.update(cx, |keeper, _| keeper.hold(focused));
        let keeper = self.keeper.clone();
        widgets::note_held(gpui::div(), &self.rest, window, cx)
            .capture_key_down(move |event, _, cx| {
                if keeper.update(cx, |keeper, _| keeper.repeats(event)) {
                    cx.stop_propagation();
                }
            })
            .size_full()
            .bg(t.color("background"))
            .text_color(t.color("foreground"))
            .text_role(&t, TextRole::Body)
            .child(self.view.clone())
    }
}
