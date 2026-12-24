//! The stories: every part in its states, drawn by the storybook app and by the snapshot test.

pub mod gallery;
pub mod stories;

use gpui::{AnyElement, AnyView, App, Context, IntoElement, Render, Window, prelude::*, px};
use sokkel_gpui::{TextExt, TextRole, col, row, tokens};
use sokkel_gpui_testkit::Stage;

pub type Build = fn(&mut Window, &mut App) -> AnyView;
pub type Act = fn(&mut Stage);

/// One part, or one set of its states, on a page of its own.
#[derive(Clone)]
pub struct Story {
    /// The folder it and its pictures stand in; the list of stories fills it in.
    pub family: &'static str,
    /// The heading in the sidebar, usually the part's name.
    pub group: &'static str,
    pub name: &'static str,
    /// The window its picture is taken in.
    pub size: (f32, f32),
    pub build: Build,
    /// Pictures after something was done: `("hover", |stage| stage.hover("Save"))`.
    pub acts: Vec<(&'static str, Act)>,
    pub dark: bool,
    pub phone: bool,
}

impl Story {
    pub fn new(group: &'static str, name: &'static str, size: (f32, f32), build: Build) -> Self {
        Self {
            family: "",
            group,
            name,
            size,
            build,
            acts: Vec::new(),
            dark: true,
            phone: false,
        }
    }

    /// One more picture, taken after `act`.
    pub fn act(mut self, name: &'static str, act: Act) -> Self {
        self.acts.push((name, act));
        self
    }

    /// Pictured in light only, for one whose colors other stories already show in dark.
    pub fn light_only(mut self) -> Self {
        self.dark = false;
        self
    }

    /// Drawn as on a phone. Without it a story is drawn as on a desktop, however small its window.
    pub fn phone(mut self) -> Self {
        self.phone = true;
        self
    }

    /// The picture's file name without its ending: `button_variants`.
    pub fn slug(&self) -> String {
        let words = format!("{} {}", self.group, self.name).to_lowercase();
        let clean: String = words
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        clean.split('_').filter(|w| !w.is_empty()).collect::<Vec<_>>().join("_")
    }
}

/// A story that holds nothing: drawn anew from `draw` each frame, on the page's padding.
pub fn still<E: IntoElement>(cx: &mut App, draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> AnyView {
    cx.new(|_| Still {
        draw: Box::new(move |window, cx| draw(window, cx).into_any_element()),
    })
    .into()
}

struct Still {
    draw: Box<dyn Fn(&mut Window, &mut App) -> AnyElement>,
}

impl Render for Still {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        page().child((self.draw)(window, cx))
    }
}

/// The padding every story stands in.
pub fn page() -> gpui::Div {
    col().size_full().p(px(24.0)).gap(px(24.0)).items_start()
}

/// A line of parts beside each other under a small caption.
pub fn shelf(caption: &str, window: &Window, cx: &App) -> gpui::Div {
    let t = tokens(window, cx);
    let caption = gpui::div()
        .w(px(96.0))
        .flex_none()
        .text_role(&t, TextRole::Help)
        .text_color(t.color("muted-foreground"))
        .child(caption.to_owned());
    row().gap(px(12.0)).flex_wrap().child(caption)
}
