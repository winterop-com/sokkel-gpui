//! No access (sokkel-design `parts/no-access`): a full window for a person who is signed in but has no permission to
//! use the app. It shows the account and a sign-out button.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, ElementId, ImageSource, Role, SharedString, Window, div, img, prelude::*, px};

use crate::{
    AppBar, Button, Crumb, Icon, PaintExt, TextExt, TextRole, TopBar, Weight, col, icons, initials, prose, row, tokens,
    widgets::button::Click, word,
};

#[derive(IntoElement)]
pub struct NoAccess {
    id: ElementId,
    account: SharedString,
    mark: Option<AnyElement>,
    name: Option<SharedString>,
    detail: Option<SharedString>,
    image: Option<ImageSource>,
    title: Option<SharedString>,
    reason: Option<SharedString>,
    signed_in_as: Option<SharedString>,
    sign_out_label: Option<SharedString>,
    icon: Icon,
    busy: bool,
    action: Option<AnyElement>,
    sign_out: Click,
}

impl NoAccess {
    /// `account` is the account of the signed-in person.
    pub fn new(id: impl Into<ElementId>, account: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            account: account.into(),
            mark: None,
            name: None,
            detail: None,
            image: None,
            title: None,
            reason: None,
            signed_in_as: None,
            sign_out_label: None,
            icon: icons::SHIELD_X,
            busy: false,
            action: None,
            sign_out: Rc::new(|_, _, _| {}),
        }
    }

    pub fn on_sign_out(mut self, sign_out: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.sign_out = Rc::new(sign_out);
        self
    }

    /// The mark of the app in the bar.
    pub fn mark(mut self, mark: impl IntoElement) -> Self {
        self.mark = Some(mark.into_any_element());
        self
    }

    /// The name of the app in the bar.
    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Text below the account: its address or its team.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The picture of the account, in place of its initial.
    pub fn image(mut self, image: impl Into<ImageSource>) -> Self {
        self.image = Some(image.into());
        self
    }

    /// The title in place of "No access", such as "Not on this watch".
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The words above the account, in place of "Signed in as".
    pub fn signed_in_as(mut self, words: impl Into<SharedString>) -> Self {
        self.signed_in_as = Some(words.into());
        self
    }

    /// The words on the button, in place of "Sign out".
    pub fn sign_out_label(mut self, words: impl Into<SharedString>) -> Self {
        self.sign_out_label = Some(words.into());
        self
    }

    /// The reason, if the app knows more than the default words tell.
    pub fn reason(mut self, reason: impl Into<SharedString>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// The icon above the title. The default is a crossed shield.
    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into().unwrap_or(icons::SHIELD_X);
        self
    }

    /// The sign-out is in progress.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// One more action before Sign out: a request for access.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for NoAccess {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |piece: &str| t.paint(&format!("no-access.base.rest.{piece}"));
        let surface = t.radius("surface");
        let title = self.title.unwrap_or_else(|| word(cx, "noAccess.title"));
        let signed_in_as = self.signed_in_as.unwrap_or_else(|| word(cx, "noAccess.signedInAs"));
        let leave = self.sign_out_label.unwrap_or_else(|| word(cx, "noAccess.signOut"));
        let letter = initials(&self.account, 1);
        let person = match self.image {
            Some(image) => img(image).size_full().rounded_full().into_any_element(),
            None => div().child(letter).into_any_element(),
        };
        let account = row()
            .w_full()
            .min_w_0()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(12.0))
            .border_1()
            .rounded(surface)
            .paint(paint("account"))
            .child(
                row()
                    .flex_none()
                    .justify_center()
                    .size(px(36.0))
                    .rounded_full()
                    .text_role(&t, TextRole::Body)
                    .weight(&t, Weight::Semibold)
                    .paint(paint("avatar"))
                    .child(person),
            )
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_role(&t, TextRole::Help)
                            .paint(paint("signedInAs"))
                            .child(signed_in_as),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_role(&t, TextRole::Action)
                            .paint(paint("name"))
                            .child(self.account),
                    )
                    .children(self.detail.map(|detail| {
                        div()
                            .truncate()
                            .text_role(&t, TextRole::Xs)
                            .paint(paint("detail"))
                            .child(detail)
                    })),
            );
        let sign_out = self.sign_out;
        let actions = row()
            .w_full()
            .flex_wrap()
            .justify_center()
            .gap(px(8.0))
            .children(self.action)
            .child(
                Button::new("sign-out", leave)
                    .outline()
                    .icon(icons::LOG_OUT)
                    .busy(self.busy)
                    .on_click(move |event, window, cx| sign_out(event, window, cx)),
            );
        let page = col()
            .w_full()
            .max_w(px(448.0))
            .items_center()
            .gap(px(24.0))
            .text_center()
            .child(
                row()
                    .justify_center()
                    .size(px(48.0))
                    .rounded(surface)
                    .paint(paint("icon"))
                    .child(self.icon.size(px(24.0))),
            )
            .child(
                col()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("title")
                            .role(Role::Heading)
                            .aria_label(title.clone())
                            .text_role(&t, TextRole::Page)
                            .paint(paint("title"))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_role(&t, TextRole::Body)
                            .paint(paint("reason"))
                            .child(prose(self.reason.unwrap_or_else(|| word(cx, "noAccess.reason")))),
                    ),
            )
            .child(account.text_left())
            .child(actions);
        let mut bar = TopBar::new("bar").palette(false);
        if let Some(mark) = self.mark {
            bar = bar.mark(mark);
        }
        if let Some(name) = self.name {
            bar = bar.trail([Crumb::new(name)]);
        }
        col()
            .id(self.id)
            .size_full()
            .paint(paint("screen"))
            .child(AppBar::new(bar))
            .child(
                div()
                    .id("main")
                    .role(Role::Main)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        row()
                            .min_h_full()
                            .justify_center()
                            .px(px(20.0))
                            .py(px(40.0))
                            .child(page),
                    ),
            )
    }
}
