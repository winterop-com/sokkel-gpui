//! A thing in a short list (after sokkel-ui's `Item`, which has no spec). It has a picture or an icon, a title above a
//! line about it, and controls at its end.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, ElementId, Role, SharedString, Window, div, prelude::*, px};

use crate::widgets::button::Click;
use crate::{Icon, TextExt, TextRole, Weight, col, focus, focus_outline, probe, ring, row, tokens};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ItemVariant {
    /// On the background of the page.
    #[default]
    Plain,
    Outline,
    Muted,
}

#[derive(IntoElement)]
pub struct Item {
    id: ElementId,
    title: SharedString,
    title_element: Option<AnyElement>,
    description: Option<AnyElement>,
    media: Option<AnyElement>,
    actions: Vec<AnyElement>,
    variant: ItemVariant,
    small: bool,
    click: Option<Click>,
}

impl Item {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            title_element: None,
            description: None,
            media: None,
            actions: Vec::new(),
            variant: ItemVariant::default(),
            small: false,
            click: None,
        }
    }

    /// An element in place of the title, such as the title with marked words.
    pub fn title_element(mut self, title: impl IntoElement) -> Self {
        self.title_element = Some(title.into_any_element());
        self
    }

    /// The words below the title, in two lines at most.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(
            div()
                .line_clamp(2)
                .text_ellipsis()
                .child(words.into())
                .into_any_element(),
        );
        self
    }

    /// An element below the title, as high as it needs.
    pub fn description_element(mut self, words: impl IntoElement) -> Self {
        self.description = Some(words.into_any_element());
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.media = icon.into().map(|icon| icon.size(px(16.0)).into_any_element());
        self
    }

    /// A picture in place of the icon, at its own size.
    pub fn media(mut self, picture: impl IntoElement) -> Self {
        self.media = Some(picture.into_any_element());
        self
    }

    /// A control at its end.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    pub fn variant(mut self, variant: ItemVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Less space between the parts, for a side panel.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// Opens the item, on a press at any place on it except its controls.
    pub fn on_click(mut self, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(click));
        self
    }
}

impl RenderOnce for Item {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let own = focus(self.id.clone(), window, cx);
        let radius = t.length("radius-lg");
        let described = self.description.is_some();
        let hover = t.color("hover");
        let (gap, across, down) = if self.small {
            (8.0, 10.0, 8.0)
        } else {
            (10.0, 12.0, 10.0)
        };
        let actions = (!self.actions.is_empty()).then(|| {
            row()
                .id("actions")
                .flex_none()
                .gap(px(8.0))
                .on_click(|_, _, cx| cx.stop_propagation())
                .children(self.actions)
        });
        let title = match self.title_element {
            Some(title) => title,
            None => self.title.clone().into_any_element(),
        };
        row()
            .id(self.id)
            .role(if self.click.is_some() {
                Role::Link
            } else {
                Role::ListItem
            })
            .aria_label(self.title.clone())
            .relative()
            .w_full()
            .min_w_0()
            .gap(px(gap))
            .px(px(across))
            .py(px(down))
            .border_1()
            .border_color(match self.variant {
                ItemVariant::Outline => t.color("border"),
                _ => gpui::transparent_black(),
            })
            .when(self.variant == ItemVariant::Muted, |item| {
                item.bg(t.color_at("muted", 0.5))
            })
            .rounded(radius)
            .text_role(&t, TextRole::Body)
            .when_some(self.click, |item, click| {
                item.cursor_pointer()
                    .track_focus(&own.handle.clone().tab_stop(true))
                    .hover(move |item| item.bg(hover))
                    .on_click(move |event, window, cx| click(event, window, cx))
                    .when(own.visible, |item| item.child(ring(focus_outline(&t), radius, px(1.0))))
                    .child(probe(self.title))
            })
            .children(self.media.map(|media| {
                // level with the title where there is a line under it
                row()
                    .flex_none()
                    .justify_center()
                    .when(described, |place| place.self_start().mt(px(2.0)))
                    .child(media)
            }))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .when(!self.small, |words| words.gap(px(4.0)))
                    .child(div().truncate().weight(&t, Weight::Medium).child(title))
                    .children(self.description.map(|words| {
                        div()
                            .min_w_0()
                            .text_role(&t, if self.small { TextRole::Xs } else { TextRole::Body })
                            .text_color(t.color("muted-foreground"))
                            .child(words)
                    })),
            )
            .children(actions)
    }
}
