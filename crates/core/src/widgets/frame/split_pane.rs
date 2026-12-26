//! Two panes that share a box, with a line between them that the user drags (after sokkel-ui's `SplitPane`, which has
//! no spec).

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Pixels, Size, Window, div, prelude::*, px, relative};

use crate::widgets::values::Change;
use crate::within::{innermost, within};
use crate::{ResizeEdge, Side, tokens, word};

/// The behavior of a split when it is narrow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplitNarrow {
    /// Puts the panes one above the other.
    #[default]
    Stack,
    /// Shows only one of them.
    Only(SplitSide),
}

/// One of the two panes of a split.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitSide {
    First,
    Second,
}

/// The pane a split shows alone, as what is drawn in it reads it with [`split_alone`].
#[derive(Clone, Copy)]
struct Alone(Option<SplitSide>);

/// The pane that shows alone in the split around the caller, or `None` while both show. Use it for a back button that
/// is in the second pane only while the first is not visible.
pub fn split_alone(cx: &App) -> Option<SplitSide> {
    innermost::<Alone>(cx).and_then(|alone| alone.0)
}

/// The split. It fills its container, which must be a flex column or have a set height. Content that can be higher than
/// its pane must scroll itself.
#[derive(IntoElement)]
pub struct SplitPane {
    id: ElementId,
    first: AnyElement,
    second: AnyElement,
    down: bool,
    share: Option<f32>,
    default_share: f32,
    limits: (f32, f32),
    change: Option<Change<f32>>,
    resizable: bool,
    narrow: SplitNarrow,
    narrow_below: Pixels,
    only: Option<SplitSide>,
    label: Option<gpui::SharedString>,
}

impl SplitPane {
    pub fn new(id: impl Into<ElementId>, first: impl IntoElement, second: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            first: first.into_any_element(),
            second: second.into_any_element(),
            down: false,
            share: None,
            default_share: 0.5,
            limits: (0.2, 0.8),
            change: None,
            resizable: true,
            narrow: SplitNarrow::default(),
            narrow_below: px(640.0),
            only: None,
            label: None,
        }
    }

    /// Puts the first pane above the second, not beside it.
    pub fn down(mut self) -> Self {
        self.down = true;
        self
    }

    /// The share of the first pane, from 0 to 1, when the app controls it. Without it, the split controls the share
    /// itself.
    pub fn share(mut self, share: impl Into<Option<f32>>) -> Self {
        self.share = share.into();
        self
    }

    /// The share at the start, and after a double click on the line. The default is half.
    pub fn default_share(mut self, share: f32) -> Self {
        self.default_share = share;
        self
    }

    /// The minimum and the maximum share of the first pane. The defaults are 0.2 and 0.8.
    pub fn limits(mut self, least: f32, most: f32) -> Self {
        self.limits = (least, most);
        self
    }

    pub fn on_share_change(mut self, change: impl Fn(&f32, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Whether the user can drag the line.
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// The behavior when the container is narrower than [`SplitPane::narrow_below`].
    pub fn narrow(mut self, narrow: SplitNarrow) -> Self {
        self.narrow = narrow;
        self
    }

    /// The width below which the split is narrow. The default is 640.
    pub fn narrow_below(mut self, width: impl Into<Pixels>) -> Self {
        self.narrow_below = width.into();
        self
    }

    /// Shows only this pane at any width.
    pub fn only(mut self, side: impl Into<Option<SplitSide>>) -> Self {
        self.only = side.into();
        self
    }

    /// The name of the line for a screen reader.
    pub fn label(mut self, words: impl Into<gpui::SharedString>) -> Self {
        self.label = Some(words.into());
        self
    }
}

impl RenderOnce for SplitPane {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (least, most) = self.limits;
        let own = window.use_keyed_state((self.id.clone(), "share"), cx, |_, _| None::<f32>);
        let start = self.default_share.clamp(least, most);
        let share = self.share.or(*own.read(cx)).unwrap_or(start).clamp(least, most);
        let (room, ruler) = own_size(self.id.clone(), window, cx);
        let narrow = room.is_some_and(|room| room.width < self.narrow_below);
        let alone = self.only.or(match self.narrow {
            SplitNarrow::Only(side) if narrow => Some(side),
            _ => None,
        });
        let across = !self.down && !narrow;
        let split = div()
            .id(self.id.clone())
            .relative()
            .flex()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(ruler);
        let pane = || div().flex().flex_col().min_w_0().min_h_0().overflow_hidden();
        if let Some(side) = alone {
            let shown = match side {
                SplitSide::First => self.first,
                SplitSide::Second => self.second,
            };
            let shown = within(Alone(alone), shown);
            return split.child(pane().flex_1().child(shown)).into_any_element();
        }
        let held = self.share.is_some();
        let length = room.map(|room| if across { room.width } else { room.height });
        let edge = length
            .filter(|length| self.resizable && *length > px(0.0))
            .map(|length| {
                let label = self.label.unwrap_or_else(|| word(cx, "splitPane.resize"));
                let change = self.change;
                ResizeEdge::new((self.id, "edge"), label, (length * share).round())
                    .side(if across { Side::Right } else { Side::Bottom })
                    .limits((length * least).round(), (length * most).round())
                    .reset((length * start).round())
                    .on_change(move |size, window, cx| {
                        let share = (*size / length).clamp(least, most);
                        if !held {
                            own.update(cx, |own, cx| {
                                *own = Some(share);
                                cx.notify();
                            });
                        }
                        if let Some(change) = &change {
                            change(&share, window, cx);
                        }
                    })
            });
        // the rule lies over the first pane's last pixels, where a rule of its content's own would
        let rule = div().absolute().bg(t.color("border-strong")).map(|rule| {
            if across {
                rule.top_0().bottom_0().right_0().w(px(1.0))
            } else {
                rule.left_0().right_0().bottom_0().h(px(1.0))
            }
        });
        split
            .when(!across, |split| split.flex_col())
            .child(
                div()
                    .relative()
                    .flex_none()
                    .map(|first| {
                        if across {
                            first.w(relative(share)).h_full()
                        } else {
                            first.h(relative(share)).w_full()
                        }
                    })
                    .child(pane().size_full().child(within(Alone(None), self.first)))
                    .child(rule)
                    .children(edge),
            )
            .child(pane().flex_1().child(within(Alone(None), self.second)))
            .into_any_element()
    }
}

/// The size the box named `id` had when it was last drawn, and the child that measures it.
fn own_size(id: ElementId, window: &mut Window, cx: &mut App) -> (Option<Size<Pixels>>, impl IntoElement + use<>) {
    let state = window.use_keyed_state((id, "size"), cx, |_, _| None::<Size<Pixels>>);
    let size = *state.read(cx);
    let ruler = gpui::canvas(
        move |bounds, window, cx| {
            let now = bounds.size;
            let same = |was: Size<Pixels>| {
                (was.width - now.width).abs() <= px(0.5) && (was.height - now.height).abs() <= px(0.5)
            };
            if !state.read(cx).is_some_and(same) {
                window.defer(cx, move |_, cx| {
                    state.update(cx, |size, cx| {
                        *size = Some(now);
                        cx.notify();
                    })
                });
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0();
    (size, ruler)
}
