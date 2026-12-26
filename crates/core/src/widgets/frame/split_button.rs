//! Split button (sokkel-ui `SplitButton`): the main action, and a menu with other ways to do it, joined as one control.

use std::rc::Rc;

use gpui::{App, ClickEvent, ElementId, SharedString, Window, div, prelude::*, px};

use crate::{
    Align, Button, ButtonVariant, ControlSize, Icon, IconButton, Menu, MenuItem, Side, icons, row, tokens,
    widgets::{button::Click, values::Change},
    word,
};

/// An example is Run now, with Run with options and Run from a step in the menu. A press on the words does the main
/// action, and a press on the chevron opens the other ways. Each way is a [`MenuItem::action`], or a
/// [`MenuItem::radio`] if the ways are one set of choices.
#[derive(IntoElement)]
pub struct SplitButton {
    id: ElementId,
    face: Button,
    ways: Vec<MenuItem>,
    variant: ButtonVariant,
    size: ControlSize,
    more: Option<SharedString>,
    hint: Option<SharedString>,
    disabled: bool,
    reason: Option<SharedString>,
    open: Option<bool>,
    default_open: bool,
    change: Option<Change<bool>>,
}

impl SplitButton {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        ways: impl IntoIterator<Item = MenuItem>,
    ) -> Self {
        let id = id.into();
        Self::around(id.clone(), Button::new((id, "face"), label), ways)
    }

    /// Around a button a part made itself.
    pub(super) fn around(id: ElementId, face: Button, ways: impl IntoIterator<Item = MenuItem>) -> Self {
        Self {
            id,
            face,
            ways: ways.into_iter().collect(),
            variant: ButtonVariant::default(),
            size: ControlSize::default(),
            more: None,
            hint: None,
            disabled: false,
            reason: None,
            open: None,
            default_open: false,
            change: None,
        }
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.face = self.face.icon(icon);
        self
    }

    /// The name of the main part for a screen reader, if its words are shorter: "New pipeline" for "New".
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.face = self.face.named(name);
        self
    }

    /// The name of the chevron. The default is "More ways".
    pub fn more_label(mut self, name: impl Into<SharedString>) -> Self {
        self.more = Some(name.into());
        self
    }

    /// The tooltip of the chevron, if its name does not tell how the ways are different.
    pub fn hint(mut self, words: impl Into<SharedString>) -> Self {
        self.hint = Some(words.into());
        self
    }

    /// Disables both parts.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Disables both parts and shows the reason.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    /// Whether the menu is open, when the app controls it. The change comes through [`SplitButton::on_open_change`].
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    pub fn on_click(mut self, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        let click: Click = Rc::new(click);
        self.face = self.face.on_click(move |event, window, cx| click(event, window, cx));
        self
    }
}

impl RenderOnce for SplitButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (variant, size) = (self.variant, self.size);
        let shut = self.disabled || self.reason.is_some();
        // the line between the halves of a filled one, its own ground mixed with its ink; the two
        // edges of an outlined one lie on each other
        let seam = match variant {
            ButtonVariant::Default => Some(t.color("primary").blend(t.color_at("primary-foreground", 0.3))),
            ButtonVariant::Secondary => Some(t.color("secondary").blend(t.color_at("foreground", 0.15))),
            ButtonVariant::Destructive => Some(t.color_at("destructive", 0.25)),
            _ => None,
        };
        let faded = if shut { t.number("disabled-opacity") } else { 1.0 };
        let lies_over = variant == ButtonVariant::Outline;
        let more = self.more.unwrap_or_else(|| word(cx, "splitButton.more"));
        let (hint, disabled, reason) = (self.hint, self.disabled, self.reason.clone());
        let mut menu = Menu::new((self.id.clone(), "ways"), self.ways)
            .align(Align::End)
            .default_open(self.default_open && !shut);
        if let Some(open) = self.open {
            menu = menu.open(open && !shut);
        }
        if let Some(change) = self.change {
            menu = menu.on_open_change(move |open, window, cx| change(open, window, cx));
        }
        let chevron = menu.trigger(move |menu, _, cx| {
            let chevron = IconButton::new("ways", icons::CHEVRON_DOWN, more)
                .variant(variant)
                .size(size)
                .joined(Side::Left)
                .menu(menu.is_open(cx))
                .disabled(disabled)
                .reason(reason)
                .on_click(menu.toggles());
            match hint {
                Some(hint) => chevron.tooltip(hint),
                None => chevron,
            }
        });
        row()
            .id(self.id)
            .flex_none()
            .child(
                self.face
                    .variant(variant)
                    .size(size)
                    .disabled(self.disabled)
                    .reason(self.reason)
                    .joined(Side::Right),
            )
            .children(seam.map(|seam| div().flex_none().w(px(1.0)).self_stretch().bg(seam.opacity(faded))))
            .child(
                div()
                    .flex_none()
                    .when(lies_over, |half| half.ml(px(-1.0)))
                    .child(chevron),
            )
    }
}
