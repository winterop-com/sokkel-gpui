//! The storybook as an app: a part to a page, its stories one under another, in any theme.

use gpui::{AnyView, App, Context, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Appearance, ControlSize, Icon, PageHeader, PaintExt, Rail, RailEntry, RailGroup, Scheme, Segment, Segmented,
    Select, SelectOption, Shell, ShellPage, TextExt, TextRole, TopBar, appearance, col, densities, desktop, icons,
    place_commands, row, set_appearance, themes, tokens,
};

use crate::{Story, stories};

/// Every story but those drawn as on a phone: a window is a phone as a whole or not at all, so make
/// this one narrow to see them.
fn shown_here() -> Vec<Story> {
    stories::all()
        .into_iter()
        .filter(|s| !s.phone && s.group != "Gallery")
        .collect()
}

fn family_icon(family: &str) -> Icon {
    match family {
        "base" => icons::BLOCKS,
        "values" => icons::SLIDERS_HORIZONTAL,
        "forms" => icons::TEXT_CURSOR_INPUT,
        "frame" => icons::PANELS_TOP_LEFT,
        "data" => icons::TABLE_2,
        "chat" => icons::MESSAGE_SQUARE,
        "charts" => icons::CHART_COLUMN,
        "maps" => icons::MAP,
        "media" => icons::CLAPPERBOARD,
        "dock" => icons::LAYOUT_PANEL_LEFT,
        "scene" => icons::BOX,
        "deck" => icons::PRESENTATION,
        "graph" => icons::WAYPOINTS,
        _ => icons::COMPONENT,
    }
}

pub struct Gallery {
    stories: Vec<Story>,
    /// The part on the page, as `<family>/<part>`.
    part: SharedString,
    views: Vec<(Story, AnyView)>,
    collapsed: bool,
}

fn place(story: &Story) -> SharedString {
    format!("{}/{}", story.family, story.group).into()
}

impl Gallery {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        Self::of(shown_here(), window, cx)
    }

    /// One family alone, for a picture that stays the same as the others grow.
    pub fn family(family: &str, window: &mut Window, cx: &mut App) -> Self {
        let mut stories = shown_here();
        stories.retain(|s| s.family == family);
        Self::of(stories, window, cx)
    }

    fn of(stories: Vec<Story>, window: &mut Window, cx: &mut App) -> Self {
        let mut gallery = Self {
            part: place(&stories[0]),
            stories,
            views: Vec::new(),
            collapsed: false,
        };
        gallery.go(gallery.part.clone(), window, cx);
        gallery
    }

    fn go(&mut self, part: SharedString, window: &mut Window, cx: &mut App) {
        let here = self.stories.iter().filter(|s| place(s) == part).cloned();
        self.views = here
            .map(|story| {
                let view = (story.build)(window, cx);
                (story, view)
            })
            .collect();
        self.part = part;
    }

    fn places(&self, cx: &mut Context<Self>) -> Vec<RailGroup> {
        let mut families: Vec<(&str, Vec<&str>)> = Vec::new();
        for story in &self.stories {
            if families.last().is_none_or(|(family, _)| *family != story.family) {
                families.push((story.family, Vec::new()));
            }
            let parts = &mut families.last_mut().expect("a family was just added").1;
            if !parts.contains(&story.group) {
                parts.push(story.group);
            }
        }
        let entries = families.into_iter().map(|(family, parts)| {
            let mut name = family.to_owned();
            name[..1].make_ascii_uppercase();
            let count = parts.len();
            let parts = parts.into_iter().map(|part| {
                let id: SharedString = format!("{family}/{part}").into();
                RailEntry::new(id.clone(), part.to_owned())
                    .active(id == self.part)
                    .on_go(cx.listener(move |this, _, window, cx| {
                        this.go(id.clone(), window, cx);
                        cx.notify();
                    }))
            });
            RailEntry::new(family.to_owned(), name)
                .icon(family_icon(family))
                .count(count)
                .entries(parts.collect::<Vec<_>>())
        });
        vec![RailGroup::new("parts", entries.collect::<Vec<_>>())]
    }
}

/// Changes one thing about how the app looks.
fn dress(change: impl Fn(&mut Appearance, &SharedString) + 'static) -> impl Fn(&SharedString, &mut Window, &mut App) {
    move |to, window, cx| {
        let mut look = appearance(cx).clone();
        change(&mut look, to);
        set_appearance(look, cx);
        window.refresh();
    }
}

fn look_controls(cx: &App) -> impl IntoElement + use<> {
    let look = appearance(cx).clone();
    let scheme = match look.scheme {
        Scheme::Light => "light",
        Scheme::Dark => "dark",
        Scheme::System => "system",
    };
    let named = |name: &str| {
        let mut label = name.to_owned();
        label[..1].make_ascii_uppercase();
        SelectOption::new(name.to_owned(), label)
    };
    row()
        .gap(px(8.0))
        .child(
            Select::new(
                "theme",
                "Theme",
                themes().map(|t| SelectOption::new(t.name.clone(), t.label.clone()).theme(t.name.clone())),
            )
            .value(SharedString::from(look.theme.clone()))
            .size(ControlSize::Sm)
            .on_change(dress(|look, to| look.theme = to.to_string())),
        )
        .child(
            Select::new("density", "Density", densities().into_iter().map(named))
                .value(SharedString::from(look.density.clone()))
                .size(ControlSize::Sm)
                .on_change(dress(|look, to| look.density = to.to_string())),
        )
        .child(
            Segmented::new(
                "scheme",
                "Scheme",
                [
                    Segment::icon_alone("light", icons::SUN, "Light"),
                    Segment::icon_alone("dark", icons::MOON, "Dark"),
                    Segment::icon_alone("system", icons::MONITOR, "As the system"),
                ],
            )
            .value(SharedString::from(scheme))
            .on_change(dress(|look, to| {
                look.scheme = match to.as_ref() {
                    "light" => Scheme::Light,
                    "dark" => Scheme::Dark,
                    _ => Scheme::System,
                }
            })),
        )
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let places = self.places(cx);
        let commands = place_commands(&places, cx);
        let family = self.part.split('/').next().unwrap_or_default().to_owned();
        let part = self.part.rsplit('/').next().unwrap_or_default().to_owned();
        let count = self.views.len();
        let stories = self.views.iter().map(|(story, view)| {
            let (width, height) = story.size;
            col()
                .gap(px(8.0))
                .child(div().text_role(&t, TextRole::Label).child(story.name))
                .child(
                    div()
                        .id(story.name)
                        .w(px(width + 2.0))
                        .h(px(height + 2.0))
                        .max_w_full()
                        .flex_none()
                        .overflow_scroll()
                        .corner(&t, "surface")
                        .border_1()
                        .border_color(t.color("border"))
                        .bg(t.color("background"))
                        .child(
                            div()
                                .w(px(width))
                                .h(px(height))
                                .child(desktop::buttons(false, view.clone())),
                        ),
                )
        });
        let rail = Rail::new("rail", "sokkel-gpui", places)
            .mark("S")
            .default_unfolded([family.clone()])
            .collapsed(self.collapsed)
            .on_collapsed_change(cx.listener(|this, to: &bool, _, cx| {
                this.collapsed = *to;
                cx.notify();
            }));
        Shell::new("gallery")
            .rail(rail)
            .top(TopBar::new("top").action(look_controls(cx)))
            .route(self.part.clone())
            .commands(commands)
            .child(
                ShellPage::new()
                    .child(PageHeader::new("header", part).count(count.to_string()))
                    .child(col().gap(px(32.0)).children(stories)),
            )
    }
}
