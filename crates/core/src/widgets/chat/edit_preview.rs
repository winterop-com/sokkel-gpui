//! An editor beside the result of its source (after sokkel-ui's `EditPreview`, which has no spec). They are two cards
//! with titles, or the two halves of a pane.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, SharedString, Window, div, prelude::*, px};

use crate::parts::own_width;
use crate::widgets::values::Change;
use crate::{
    PaneHeader, Segment, Segmented, SplitNarrow, SplitPane, SplitSide, Tokens, col, row, scroll_area, tokens, word,
};

/// Which of the two parts show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditPreviewView {
    /// Both, if there is space. If not, one at a time, with a switch.
    #[default]
    Both,
    Edit,
    Preview,
}

impl EditPreviewView {
    fn key(self) -> &'static str {
        if self == Self::Preview { "preview" } else { "edit" }
    }
}

/// An editor and its preview. The part fills the height of its container, and is never lower than 320. If it is
/// narrower than 768, or 640 as a pane, only one of the two shows at a time.
#[derive(IntoElement)]
pub struct EditPreview {
    id: ElementId,
    edit: AnyElement,
    preview: AnyElement,
    edit_label: Option<SharedString>,
    edit_actions: Vec<AnyElement>,
    preview_actions: Vec<AnyElement>,
    view: EditPreviewView,
    shown: Option<EditPreviewView>,
    default_shown: EditPreviewView,
    show: Option<Change<EditPreviewView>>,
    pane: bool,
    share: Option<f32>,
    share_change: Option<Change<f32>>,
    flush: bool,
}

impl EditPreview {
    /// `edit` fills its half from edge to edge. `preview` has padding, and scrolls.
    pub fn new(id: impl Into<ElementId>, edit: impl IntoElement, preview: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            edit: edit.into_any_element(),
            preview: preview.into_any_element(),
            edit_label: None,
            edit_actions: Vec::new(),
            preview_actions: Vec::new(),
            view: EditPreviewView::Both,
            shown: None,
            default_shown: EditPreviewView::Edit,
            show: None,
            pane: false,
            share: None,
            share_change: None,
            flush: false,
        }
    }

    /// Puts the two parts edge to edge and fills a pane of the app. The user can drag the line between them.
    pub fn pane(mut self) -> Self {
        self.pane = true;
        self
    }

    /// The name of the editor where it does not edit text: "Options".
    pub fn edit_label(mut self, words: impl Into<SharedString>) -> Self {
        self.edit_label = Some(words.into());
        self
    }

    /// Shows both, or only one at every width.
    pub fn view(mut self, view: EditPreviewView) -> Self {
        self.view = view;
        self
    }

    /// The part that shows while there is space for only one, when the app controls it. Without it, this component
    /// controls the choice itself.
    pub fn shown(mut self, shown: impl Into<Option<EditPreviewView>>) -> Self {
        self.shown = shown.into();
        self
    }

    /// The part that shows first while there is space for only one. The default is the editor.
    pub fn default_shown(mut self, shown: EditPreviewView) -> Self {
        self.default_shown = shown;
        self
    }

    pub fn on_shown_change(mut self, show: impl Fn(&EditPreviewView, &mut Window, &mut App) + 'static) -> Self {
        self.show = Some(Rc::new(show));
        self
    }

    /// A control in the head of the editor.
    pub fn edit_action(mut self, action: impl IntoElement) -> Self {
        self.edit_actions.push(action.into_any_element());
        self
    }

    /// A control in the head of the preview.
    pub fn preview_action(mut self, action: impl IntoElement) -> Self {
        self.preview_actions.push(action.into_any_element());
        self
    }

    /// The editor's share of an [`EditPreview::pane`], from 0 to 1, when the app controls it.
    pub fn share(mut self, share: impl Into<Option<f32>>) -> Self {
        self.share = share.into();
        self
    }

    pub fn on_share_change(mut self, change: impl Fn(&f32, &mut Window, &mut App) + 'static) -> Self {
        self.share_change = Some(Rc::new(change));
        self
    }

    /// The preview also fills its half from edge to edge, and scrolls its own content, as a canvas does.
    pub fn flush_preview(mut self) -> Self {
        self.flush = true;
        self
    }
}

impl RenderOnce for EditPreview {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let least = px(if self.pane { 640.0 } else { 768.0 });
        let narrow = width.is_some_and(|width| width < least);
        let own = window.use_keyed_state((self.id.clone(), "shown"), cx, |_, _| self.default_shown);
        let shown = match self.view {
            EditPreviewView::Both => self.shown.unwrap_or(*own.read(cx)),
            alone => alone,
        };
        let choose: Change<EditPreviewView> = {
            let (held, show) = (self.shown.is_some(), self.show);
            Rc::new(move |next, window, cx| {
                if !held {
                    own.update(cx, |own, cx| {
                        *own = *next;
                        cx.notify();
                    });
                }
                if let Some(show) = &show {
                    show(next, window, cx);
                }
            })
        };
        let switches = narrow && self.view == EditPreviewView::Both;
        let edit = self.edit_label.unwrap_or_else(|| word(cx, "editPreview.edit"));
        let words = [edit, word(cx, "editPreview.preview")];
        let switch = switches.then(|| {
            Segmented::new(
                "switch",
                word(cx, "editPreview.switch"),
                [
                    Segment::new("edit", words[0].clone()),
                    Segment::new("preview", words[1].clone()),
                ],
            )
            .value(SharedString::from(shown.key()))
            .on_change(move |to, window, cx| {
                let to = if to == "preview" {
                    EditPreviewView::Preview
                } else {
                    EditPreviewView::Edit
                };
                choose(&to, window, cx);
            })
        });
        let edits = shown != EditPreviewView::Preview;
        let pad = t.density("panel-pad");
        let preview = if self.flush {
            self.preview
        } else {
            scroll_area("preview", window, cx, |area| area.p(pad).child(self.preview))
                .flex_1()
                .min_h_0()
                .into_any_element()
        };
        let root = col()
            .id(self.id)
            .relative()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h(px(320.0))
            .child(ruler);

        if self.pane {
            let actions = if edits { self.edit_actions } else { self.preview_actions };
            let strip = switch.map(|switch| {
                actions
                    .into_iter()
                    .fold(PaneHeader::new().start(switch), PaneHeader::action)
            });
            let only = match self.view {
                EditPreviewView::Both => None,
                EditPreviewView::Edit => Some(SplitSide::First),
                EditPreviewView::Preview => Some(SplitSide::Second),
            };
            let split = SplitPane::new("split", self.edit, preview)
                .label(word(cx, "editPreview.resize"))
                .share(self.share)
                .only(only)
                .narrow(SplitNarrow::Only(if edits {
                    SplitSide::First
                } else {
                    SplitSide::Second
                }));
            let split = match self.share_change {
                Some(change) => split.on_share_change(move |share, window, cx| change(share, window, cx)),
                None => split,
            };
            return root.children(strip).child(split).into_any_element();
        }

        let both = self.view == EditPreviewView::Both && !narrow;
        let [edit_title, preview_title] = words;
        let mut cards: Vec<AnyElement> = Vec::new();
        let mut actions = Vec::new();
        for (on, title, own, body) in [
            (edits, edit_title, self.edit_actions, self.edit),
            (!edits, preview_title, self.preview_actions, preview),
        ] {
            if switches && on {
                actions = own;
                cards.push(card(None, Vec::new(), body, &t));
            } else if both || on {
                cards.push(card(Some(title), own, body, &t));
            }
        }
        root.gap(px(12.0))
            .children(switch.map(|switch| {
                row()
                    .flex_none()
                    .justify_between()
                    .gap(px(8.0))
                    .child(switch)
                    .child(row().gap(px(4.0)).children(actions))
            }))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap(t.density("section-gap"))
                    .children(cards),
            )
            .into_any_element()
    }
}

fn card(title: Option<SharedString>, actions: Vec<AnyElement>, body: AnyElement, t: &Tokens) -> AnyElement {
    let head = title.map(|title| {
        actions
            .into_iter()
            .fold(PaneHeader::new().title(title).panel(), PaneHeader::action)
    });
    col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .rounded(t.radius("surface"))
        .border_1()
        .border_color(t.color("border-strong"))
        .bg(t.color("card"))
        .children(head)
        .child(col().flex_1().min_h_0().child(body))
        .into_any_element()
}
