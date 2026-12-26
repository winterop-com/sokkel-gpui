//! Settings page (sokkel-design `parts/settings-page`): the settings of an app that fill their container, such as a
//! window of their own. The card for its rows is also here.

use std::rc::Rc;

use gpui::{App, ClickEvent, ElementId, Entity, Pixels, SharedString, Window, div, prelude::*, px};

use super::settings_dialog::{Panes, pane_options};
use super::{ResetScope, SettingRow, SettingsGroup, drags_window, own_width};
use crate::{Button, InputState, PaintExt, TextExt, TextRole, col, desktop, probe, row, spoken, tokens, word};

/// The width of its own it needs for the list and a section beside each other.
const BOTH: Pixels = px(560.0);

/// Dense settings on one quiet card, with lines between them. You can give it a [`Setting`](crate::Setting) directly.
#[derive(IntoElement)]
pub struct SettingCard {
    rows: Vec<SettingRow>,
}

impl SettingCard {
    pub fn new(rows: impl IntoIterator<Item = impl Into<SettingRow>>) -> Self {
        Self {
            rows: rows.into_iter().map(Into::into).collect(),
        }
    }
}

impl RenderOnce for SettingCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let rule = t.color("border");
        let rows = self.rows.into_iter().enumerate().map(|(i, row)| {
            div()
                .when(i > 0, |r| r.border_t_1().border_color(rule))
                .child(row.dense())
        });
        col()
            .w_full()
            .min_w_0()
            .px(t.density("panel-pad"))
            .border_1()
            .rounded(t.radius("surface"))
            .paint(t.paint("settings-page.base.rest.card"))
            .children(rows)
    }
}

type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The settings in the page itself, from the same groups as a [`SettingsDialog`](crate::SettingsDialog). Its container
/// must have a height, such as a window.
#[derive(IntoElement)]
pub struct SettingsPage {
    id: ElementId,
    panes: Panes,
    head: bool,
    ruled: bool,
    done: Option<Click>,
    error: Option<SharedString>,
}

impl SettingsPage {
    pub fn new(id: impl Into<ElementId>, groups: impl IntoIterator<Item = SettingsGroup>) -> Self {
        Self {
            id: id.into(),
            panes: Panes::new(groups),
            head: false,
            ruled: false,
            done: None,
            error: None,
        }
    }

    pane_options!();

    /// Shows the title above all the content, for a window of its own. In a window without a title bar, the user moves
    /// the window by it, and it has space for the window's buttons.
    pub fn head(mut self) -> Self {
        self.head = true;
        self
    }

    /// Shows the rows of the dialog on the page itself, in place of dense rows in a card.
    pub fn ruled(mut self) -> Self {
        self.ruled = true;
        self
    }

    /// Adds Done, which closes the window of the page.
    pub fn on_done(mut self, done: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.done = Some(Rc::new(done));
        self
    }

    /// Shows in place of the footer that the app could not save the settings.
    pub fn foot_error(mut self, words: impl Into<Option<SharedString>>) -> Self {
        self.error = words.into();
        self
    }
}

impl RenderOnce for SettingsPage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |piece: &str| t.paint(&format!("settings-page.base.rest.{piece}"));
        let rule = |piece: &str| paint(piece).rule.unwrap_or_else(|| t.color("border"));
        let own = self.panes.own(&self.id, window, cx);
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let width = width.unwrap_or(window.viewport_size().width);
        window.with_id(self.id.clone(), |window| {
            let laid = self.panes.lay(&own, width < BOTH, !self.ruled, &t, window, cx);
            let title = word(cx, "settings.title");
            let head = (self.head || laid.inside.is_some()).then(|| {
                let lit = self.head && desktop::buttons_over(window, cx);
                let back = laid.inside;
                let head = row()
                    .flex_none()
                    .h(px(48.0))
                    .gap(px(4.0))
                    .pr(px(16.0))
                    .pl(match (lit, back.is_some()) {
                        (true, _) => t.length("spacing-traffic-lights"),
                        (_, true) => px(8.0),
                        _ => px(16.0),
                    })
                    .border_b_1()
                    .border_color(rule("head"))
                    .children(back.map(|back| div().occlude().child(back)))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_role(&t, TextRole::DetailTitle)
                            .child(title.clone()),
                    );
                if lit { drags_window(head, window, cx) } else { head }
            });
            let note = match self.error {
                Some(error) => div()
                    .paint(paint("rowError"))
                    .child(spoken("not-saved", error.clone()).urgent(true).around(error)),
                None => div()
                    .paint(paint("saved"))
                    .child(spoken("saved", laid.note.clone()).changes().around(laid.note)),
            };
            let foot = row()
                .flex_none()
                .gap(px(8.0))
                .px(px(16.0))
                .py(t.density("panel-pad"))
                .border_t_1()
                .border_color(rule("footer"))
                .children(laid.reset)
                .child(note.flex_1().min_w_0().text_role(&t, TextRole::Help))
                .children(self.done.map(|done| {
                    Button::new("done", word(cx, "settings.done"))
                        .on_click(move |event, window, cx| done(event, window, cx))
                }));
            col()
                .id("page")
                .relative()
                .size_full()
                .min_h_0()
                .child(ruler)
                .child(probe(format!("{title} page")))
                .text_role(&t, TextRole::Body)
                .paint(paint("container"))
                .children(head)
                .child(
                    row()
                        .items_stretch()
                        .flex_1()
                        .min_h_0()
                        .children(laid.column)
                        .children(laid.pane),
                )
                .child(foot)
                .children(laid.asking)
        })
    }
}
