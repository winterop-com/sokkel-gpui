//! Banner (sokkel-design `parts/banner`): a strip across the top for a state that continues until it changes. The app
//! draws it while the state continues.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, ElementId, Role, SharedString, Window, div, prelude::*, px};

use crate::{Icon, IconButton, PaintExt, TextExt, TextRole, icons, row, spoken, tokens, widgets::button::Click, word};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BannerTone {
    Critical,
    Warning,
    #[default]
    Info,
    Good,
}

impl BannerTone {
    fn key(self) -> &'static str {
        match self {
            Self::Critical => "critical",
            Self::Warning => "warning",
            Self::Info => "info",
            Self::Good => "good",
        }
    }

    pub(crate) fn icon(self) -> Icon {
        match self {
            Self::Critical => icons::CIRCLE_ALERT,
            Self::Warning => icons::TRIANGLE_ALERT,
            Self::Info => icons::INFO,
            Self::Good => icons::CIRCLE_CHECK,
        }
    }
}

#[derive(IntoElement)]
pub struct Banner {
    id: ElementId,
    message: AnyElement,
    words: SharedString,
    tone: BannerTone,
    icon: Option<Icon>,
    actions: Vec<AnyElement>,
    dismiss: Option<Click>,
}

impl Banner {
    pub fn new(id: impl Into<ElementId>, message: impl Into<SharedString>) -> Self {
        let words = message.into();
        Self::element(id, words.clone(), div().child(words))
    }

    /// A banner whose message is a component of its own, such as a sentence with links. A screen reader reads `words`
    /// when the banner appears.
    pub fn element(id: impl Into<ElementId>, words: impl Into<SharedString>, message: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            message: message.into_any_element(),
            words: words.into(),
            tone: BannerTone::default(),
            icon: None,
            actions: Vec::new(),
            dismiss: None,
        }
    }

    pub fn tone(mut self, tone: BannerTone) -> Self {
        self.tone = tone;
        self
    }

    /// An icon in place of the mark of the tone.
    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// Adds a dismiss button.
    pub fn on_dismiss(mut self, dismiss: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.dismiss = Some(Rc::new(dismiss));
        self
    }
}

impl RenderOnce for Banner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = t.paint(&format!("banner.{}.rest.container", self.tone.key()));
        let urgent = self.tone == BannerTone::Critical;
        let role = if urgent { Role::Alert } else { Role::Status };
        let end = !self.actions.is_empty() || self.dismiss.is_some();
        row()
            .id(self.id)
            .role(role)
            .w_full()
            .flex_none()
            .flex_wrap()
            .gap_x(px(8.0))
            .gap_y(px(4.0))
            .px(px(12.0))
            .py(px(6.0))
            .border_b_1()
            .text_role(&t, TextRole::Body)
            .paint(paint)
            .when_some(paint.rule, |b, rule| b.border_color(rule))
            .child(
                row()
                    .min_w_0()
                    .flex_grow_1()
                    .flex_shrink_1()
                    .flex_basis(px(280.0))
                    .gap(px(8.0))
                    .child(self.icon.unwrap_or(self.tone.icon()).size(px(16.0)))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(spoken("said", self.words).urgent(urgent).around(self.message)),
                    ),
            )
            .when(end, |b| {
                b.child(
                    row()
                        .flex_none()
                        .ml_auto()
                        .gap(px(8.0))
                        .children(self.actions)
                        .children(self.dismiss.map(|dismiss| {
                            IconButton::new("dismiss", icons::X, word(cx, "banner.dismiss"))
                                .ink(paint.ink)
                                .on_click(move |event, window, cx| dismiss(event, window, cx))
                        })),
                )
            })
    }
}
