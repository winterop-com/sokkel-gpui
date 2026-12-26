//! One tracked thing, in little space (sokkel-design `parts/track-card`).

use std::rc::Rc;

use gpui::{App, ClickEvent, ElementId, ImageSource, ObjectFit, Role, SharedString, Window, div, img, prelude::*, px};

use super::{TrackGlyph, TrackKind, affiliation_name};
use crate::{
    Chip, ChipTone, Freshness, FreshnessThresholds, Lead, MenuItem, PaintExt, TextExt, TextRole, TrackAffiliation,
    Weight, col, focus, phrase, probe, ring, row, tokens,
};

/// A state of a track, as the chip on its card shows it: "Simulated", or "Live" in good.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackState {
    pub label: SharedString,
    pub tone: ChipTone,
}

impl TrackState {
    pub fn new(label: impl Into<SharedString>, tone: ChipTone) -> Self {
        Self {
            label: label.into(),
            tone,
        }
    }
}

/// A word alone, only edged.
impl From<&'static str> for TrackState {
    fn from(label: &'static str) -> Self {
        Self::new(label, ChipTone::Outline)
    }
}

type Judge = Rc<dyn Fn(&TrackAffiliation, &mut Window, &mut App)>;
type Pick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The card of a track. It shows the symbol, name, id and freshness of the track. Below them are its affiliation, its
/// states and its current activity.
#[derive(IntoElement)]
pub struct TrackCard {
    id: ElementId,
    name: SharedString,
    kind: TrackKind,
    affiliation: TrackAffiliation,
    code: Option<SharedString>,
    heading: Option<f32>,
    thumbnail: Option<ImageSource>,
    states: Vec<TrackState>,
    detail: Option<SharedString>,
    updated: Option<Option<i64>>,
    now: Option<i64>,
    freshness: FreshnessThresholds,
    judge: Option<Judge>,
    pick: Option<Pick>,
    selected: bool,
    framed: bool,
}

impl TrackCard {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        kind: TrackKind,
        affiliation: TrackAffiliation,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            affiliation,
            code: None,
            heading: None,
            thumbnail: None,
            states: Vec::new(),
            detail: None,
            updated: None,
            now: None,
            freshness: FreshnessThresholds::default(),
            judge: None,
            pick: None,
            selected: false,
            framed: true,
        }
    }

    /// The id of the track, in the code face after the name. It does not show if it is the name.
    pub fn code(mut self, code: impl Into<Option<SharedString>>) -> Self {
        self.code = code.into();
        self
    }

    /// The direction of the track, in degrees clockwise from north.
    pub fn heading(mut self, degrees: impl Into<Option<f32>>) -> Self {
        self.heading = degrees.into();
        self
    }

    /// A picture of the track at the start of the card.
    pub fn thumbnail(mut self, picture: impl Into<Option<ImageSource>>) -> Self {
        self.thumbnail = picture.into();
        self
    }

    pub fn states(mut self, states: impl IntoIterator<Item = impl Into<TrackState>>) -> Self {
        self.states = states.into_iter().map(Into::into).collect();
        self
    }

    /// One muted line about its current activity, such as its speed and heading.
    pub fn detail(mut self, detail: impl Into<Option<SharedString>>) -> Self {
        self.detail = detail.into();
        self
    }

    /// The time of the last data from the track, in milliseconds since the epoch, or `None` if there was never any.
    /// Without this call, no freshness shows.
    pub fn updated_at(mut self, at: impl Into<Option<i64>>) -> Self {
        self.updated = Some(at.into());
        self
    }

    /// The current time for the freshness. The default is the shared clock.
    pub fn now(mut self, now: impl Into<Option<i64>>) -> Self {
        self.now = now.into();
        self
    }

    pub fn thresholds(mut self, thresholds: FreshnessThresholds) -> Self {
        self.freshness = thresholds;
        self
    }

    /// Makes the affiliation chip a menu of the affiliations. Called with the new affiliation.
    pub fn on_affiliation_change(
        mut self,
        change: impl Fn(&TrackAffiliation, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.judge = Some(Rc::new(change));
        self
    }

    /// Makes the full card one control. Its chip is still a control of its own.
    pub fn on_select(mut self, select: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.pick = Some(Rc::new(select));
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Removes the edge, the background and the padding, for the row of a list.
    pub fn unframed(mut self) -> Self {
        self.framed = false;
        self
    }
}

impl RenderOnce for TrackCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let of = self.affiliation;
        let color = t.color(of.token());
        let called = affiliation_name(of, cx);
        let mut affiliation = Chip::new("affiliation", called.clone()).dot(color);
        if let Some(judge) = self.judge {
            let items = TrackAffiliation::ALL.map(|each| {
                let judge = judge.clone();
                MenuItem::action(affiliation_name(each, cx), move |_, window, cx| {
                    if each != of {
                        judge(&each, window, cx);
                    }
                })
                .lead(Lead::Dot(t.color(each.token())))
                .into()
            });
            let words = phrase(cx, "trackCard.changeAffiliation", &[("affiliation", called.into())]);
            affiliation = affiliation.menu(items).select_label(words);
        }
        let states = self
            .states
            .into_iter()
            .enumerate()
            .map(|(i, state)| Chip::new(("state", i), state.label).tone(state.tone));
        let freshness = self
            .updated
            .map(|at| Freshness::new("updated", at).thresholds(self.freshness).now(self.now));
        let code = self.code.filter(|code| *code != self.name);
        let head = row()
            .min_w_0()
            .gap(px(8.0))
            .child(TrackGlyph::new(self.kind).affiliation(of).heading(self.heading).named())
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .weight(&t, Weight::Medium)
                    .child(self.name.clone()),
            )
            .children(code.map(|code| {
                let mut code = div()
                    .min_w_0()
                    .truncate()
                    .code_role(&t, TextRole::Help)
                    .paint(t.paint("track-card.base.rest.code"))
                    .child(code);
                // cut before the name is
                code.style().flex_shrink = Some(2.0);
                code
            }))
            .children(freshness.map(|freshness| div().flex_none().ml_auto().pl(px(4.0)).child(freshness)));
        let chips = row()
            .min_w_0()
            .flex_wrap()
            .gap(px(6.0))
            .child(affiliation)
            .children(states)
            .children(self.detail.map(|detail| {
                div()
                    .min_w_0()
                    .truncate()
                    .text_role(&t, TextRole::Help)
                    .tabular()
                    .paint(t.paint("track-card.base.rest.detail"))
                    .child(detail)
            }));
        let picture = t.radius("control");
        let thumbnail = self.thumbnail.map(|source| {
            div()
                .flex_none()
                .size(px(40.0))
                .rounded(picture)
                .bg(t.color("muted"))
                .child(img(source).size_full().rounded(picture).object_fit(ObjectFit::Cover))
        });
        let paint = |state: &str| t.paint(&format!("track-card.base.{state}.container"));
        let worn = paint(if self.selected { "selected" } else { "rest" });
        let radius = t.radius("surface");
        let focus = focus(self.id.clone(), window, cx);
        let ringed = worn.ring.filter(|_| self.framed);
        let pressable = self.pick.is_some();
        let card = row()
            .id(self.id)
            .relative()
            .min_w_0()
            .items_start()
            .gap(px(10.0))
            .text_role(&t, TextRole::Body)
            .text_color(worn.ink.unwrap_or(t.color("card-foreground")))
            .when(self.framed, |card| {
                card.p(px(10.0))
                    .border_1()
                    .rounded(radius)
                    .paint(worn)
                    .when(pressable, |card| {
                        let washed = paint("hover").ground;
                        card.hover(|mut card| {
                            card.background = washed.map(Into::into);
                            card
                        })
                    })
            })
            .when_some(ringed, |card, (color, width)| {
                card.child(
                    div()
                        .absolute()
                        .inset(-width - px(1.0))
                        .border(width)
                        .border_color(color)
                        .rounded(radius + width),
                )
            })
            .children(thumbnail)
            .child(col().flex_1().min_w_0().gap(px(4.0)).child(head).child(chips));
        let Some(pick) = self.pick else {
            return card.into_any_element();
        };
        let outline = paint("focus").outline.unwrap_or_else(|| crate::focus_outline(&t));
        card.role(Role::Button)
            .aria_label(self.name.clone())
            .aria_toggled(self.selected.into())
            .track_focus(&focus.handle.clone().tab_stop(true))
            .cursor_pointer()
            .on_click(move |event, window, cx| pick(event, window, cx))
            .child(probe(self.name))
            .when(focus.visible, |card| {
                let border = if self.framed { px(1.0) } else { px(0.0) };
                card.child(ring(outline, radius, border))
            })
            .into_any_element()
    }
}
