//! Waits of a page, of content and of a list (sokkel-ui `Loading`): the bar along the top of a page, content that loads
//! again below a bar, and the shape of a list before its rows arrive.

use std::time::Duration;

use gpui::{
    AnimationExt as _, AnyElement, App, Context, Div, ElementId, FocusHandle, Global, KeystrokeEvent, Pixels, Role,
    SharedString, Subscription, Task, WeakFocusHandle, Window, div, prelude::*, px, relative,
};
use gpui_base::active_focus_trap;

use super::loading_bar::LoadingBar;
use super::skeleton::{pulse, strength};
use crate::{col, eased, noted, probe, row, tokens, word};

#[derive(Default)]
struct Wait {
    waiting: bool,
    long: bool,
    _timer: Option<Task<()>>,
}

/// Whether a wait has lasted `delay`. It is false again immediately after the wait ends.
fn long_wait(id: ElementId, waiting: bool, delay: Duration, window: &mut Window, cx: &mut App) -> bool {
    let wait = window.use_keyed_state((id, "wait"), cx, |_, _| Wait::default());
    if wait.read(cx).waiting != waiting {
        wait.update(cx, |wait, cx| {
            wait.waiting = waiting;
            wait.long = waiting && delay.is_zero();
            wait._timer = (waiting && !wait.long).then(|| {
                cx.spawn(async move |wait, cx| {
                    cx.background_executor().timer(delay).await;
                    wait.update(cx, |wait, cx| {
                        wait.long = true;
                        cx.notify();
                    })
                    .ok();
                })
            });
        });
    }
    wait.read(cx).long
}

/// How long the bar of a page stays after the page is there. It fills and fades in this time.
const GOES: Duration = Duration::from_millis(400);

#[derive(Default)]
struct Progress {
    shown: bool,
    goes: Option<Task<()>>,
}

impl Progress {
    /// Whether the bar shows, and whether it is on its way out.
    fn hear(&mut self, long: bool, cx: &mut Context<Self>) -> (bool, bool) {
        if long {
            self.shown = true;
            self.goes = None;
        } else if self.shown && cx.reduce_motion() {
            self.shown = false;
        } else if self.shown && self.goes.is_none() {
            self.goes = Some(cx.spawn(async move |progress, cx| {
                cx.background_executor().timer(GOES).await;
                progress
                    .update(cx, |progress, cx| {
                        progress.shown = false;
                        progress.goes = None;
                        cx.notify();
                    })
                    .ok();
            }));
        }
        (self.shown, self.goes.is_some())
    }
}

/// The bar along the top of a page while the page loads. It shows only after the load has taken 200 ms, so a fast page
/// shows nothing. When the load is complete, the bar goes to its end and fades. Put it among the children of an
/// [`crate::AppBar`], or in a `relative()` box that does not scroll.
#[derive(IntoElement)]
pub struct PageProgress {
    id: ElementId,
    loading: bool,
    share: Option<f32>,
    delay: Duration,
    label: Option<SharedString>,
}

impl PageProgress {
    pub fn new(id: impl Into<ElementId>, loading: bool) -> Self {
        Self {
            id: id.into(),
            loading,
            share: None,
            delay: Duration::from_millis(200),
            label: None,
        }
    }

    /// The progress, from 0 to 1. Without it, the bar slides.
    pub fn value(mut self, share: impl Into<Option<f32>>) -> Self {
        self.share = share.into();
        self
    }

    /// How long a load is before the bar shows.
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// What the user waits for, for a screen reader.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl RenderOnce for PageProgress {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let long = long_wait(self.id.clone(), self.loading, self.delay, window, cx);
        let progress = window.use_keyed_state((self.id.clone(), "progress"), cx, |_, _| Progress::default());
        let (shown, goes) = progress.update(cx, |progress, cx| progress.hear(long, cx));
        let place = div().absolute().top_0().left_0().right_0();
        if !shown {
            return place;
        }
        let strength = eased((self.id.clone(), "fade"), if goes { 0.0 } else { 1.0 }, window, cx);
        let label = self.label.unwrap_or_else(|| word(cx, "loading.page"));
        let bar = LoadingBar::new((self.id, "bar")).label(label.clone()).bare(px(3.0));
        let bar = match self.share.or(goes.then_some(1.0)) {
            Some(_) if goes => bar.value(1.0),
            Some(share) => bar.value(share),
            None => bar,
        };
        place.opacity(strength).child(bar).child(probe(label))
    }
}

/// The contents that a [`LoadingOverlay`] covers now, in every window.
#[derive(Default)]
struct Covers(Vec<WeakFocusHandle>);

impl Global for Covers {}

/// Whether the focus is in covered content. A dialog or a menu that this content opened is above the cover.
fn focus_covered(window: &Window, cx: &App) -> bool {
    let (Some(now), Some(covers)) = (window.focused(cx), cx.try_global::<Covers>()) else {
        return false;
    };
    let layer = active_focus_trap(window, cx);
    covers
        .0
        .iter()
        .filter_map(WeakFocusHandle::upgrade)
        .any(|body| body.contains(&now, window) && !layer.as_ref().is_some_and(|layer| body.contains(layer, window)))
}

/// Keeps the keyboard out of the covered content, and brings the focus back to it.
struct Cover {
    /// Contains the content and has the focus in place of a covered control. It keeps the place in the order of Tab.
    own: FocusHandle,
    body: FocusHandle,
    waiting: bool,
    long: bool,
    /// What had the focus when the wait started. This can be the button that started it.
    start: Option<WeakFocusHandle>,
    /// What gets the focus after the wait. The best one is first.
    back: Vec<WeakFocusHandle>,
    _heard: [Subscription; 2],
}

impl Cover {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (own, body) = (cx.focus_handle(), cx.focus_handle());
        let window_of = window.window_handle();
        // gpui has no way to take the controls of an element out of the order of Tab
        let tab = cx.observe_keystrokes(move |cover, event: &KeystrokeEvent, window, cx| {
            if cover.long && event.keystroke.key == "tab" && window.window_handle() == window_of {
                let back = event.keystroke.modifiers.shift;
                cover.pass(if back { Window::focus_prev } else { Window::focus_next }, window, cx);
            }
        });
        // the app or a part can also send the focus to a covered control
        let sent = cx.on_focus_in(&body, window, |cover, window, cx| cover.take(window, cx));
        Self {
            own,
            body,
            waiting: false,
            long: false,
            start: None,
            back: Vec::new(),
            _heard: [tab, sent],
        }
    }

    fn hear(&mut self, waiting: bool, long: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.waiting != waiting {
            self.waiting = waiting;
            let focused = window.focused(cx).filter(|_| waiting);
            self.start = focused.map(|focused| focused.downgrade());
        }
        if self.long == long {
            return;
        }
        self.long = long;
        let body = self.body.downgrade();
        let covers = &mut cx.default_global::<Covers>().0;
        covers.retain(|cover| *cover != body && cover.upgrade().is_some());
        if long {
            covers.push(body);
        }
        // the controls that are drawn now are known after this frame
        cx.defer_in(window, move |cover, window, cx| match long {
            true => cover.take(window, cx),
            false => cover.give_back(window, cx),
        });
    }

    /// Takes the focus from a covered control.
    fn take(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(now) = window.focused(cx).filter(|_| self.long && focus_covered(window, cx)) else {
            return;
        };
        if !self.body.contains(&now, window) {
            return;
        }
        // a button that is disabled while it loads lost the focus to the control that has it now
        let start = self.start.take().filter(|start| {
            let start = start.upgrade();
            start.is_some_and(|start| start != now && !start.is_rendered(window))
        });
        self.back = start.into_iter().chain([now.downgrade()]).collect();
        window.focus(&self.own, cx);
    }

    /// Gives the focus back, unless the person moved it. If the control is gone, the next Tab goes to the first control
    /// of the content.
    fn give_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let back = std::mem::take(&mut self.back);
        if !self.own.is_focused(window) {
            return;
        }
        let mut back = back.iter().filter_map(WeakFocusHandle::upgrade);
        if let Some(back) = back.find(|back| back.is_rendered(window)) {
            window.focus(&back, cx);
        }
    }

    /// Goes on from a covered control to the next one that is not covered, in the same dialog.
    fn pass(&mut self, step: fn(&mut Window, &mut App), window: &mut Window, cx: &mut Context<Self>) {
        if !focus_covered(window, cx) {
            return;
        }
        let layer = active_focus_trap(window, cx);
        let mut seen = Vec::new();
        while focus_covered(window, cx) || layer.as_ref().is_some_and(|layer| !layer.contains_focused(window, cx)) {
            let now = window.focused(cx);
            if seen.contains(&now) {
                window.focus(&self.own, cx);
                return;
            }
            seen.push(now);
            step(window, cx);
        }
    }
}

/// Content that loads again. After 300 ms it becomes dim in its place, with a bar along its top edge. It then takes no
/// presses and Tab goes past it, and a control in it that has the focus gets it back after the wait. The content stays in
/// its place, so nothing jumps. A page that has no content yet shows a [`ListSkeleton`] or a [`crate::PageState`].
///
/// Keep the button that starts the load, and a field that the person can type in during the load, outside the overlay.
#[derive(IntoElement)]
pub struct LoadingOverlay {
    id: ElementId,
    loading: bool,
    delay: Duration,
    label: Option<SharedString>,
    radius: Pixels,
    fill: bool,
    children: Vec<AnyElement>,
}

impl LoadingOverlay {
    pub fn new(id: impl Into<ElementId>, loading: bool) -> Self {
        Self {
            id: id.into(),
            loading,
            delay: Duration::from_millis(300),
            label: None,
            radius: px(0.0),
            fill: false,
            children: Vec::new(),
        }
    }

    /// How long a wait is before the content becomes dim.
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// What the user waits for, for a screen reader.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The corner of the content, such as that of a surface. The bar starts and ends beside it.
    pub fn radius(mut self, radius: impl Into<Pixels>) -> Self {
        self.radius = radius.into();
        self
    }

    /// Fills the rest of a column, as for the body of a panel.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }
}

impl ParentElement for LoadingOverlay {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

/// How strong content is while it loads again.
const DIM: f32 = 0.5;

impl RenderOnce for LoadingOverlay {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let loading = self.loading;
        let long = long_wait(self.id.clone(), loading, self.delay, window, cx);
        let cover = window.use_keyed_state((self.id.clone(), "cover"), cx, Cover::new);
        cover.update(cx, |cover, cx| cover.hear(loading, long, window, cx));
        let (own, body) = (cover.read(cx).own.clone(), cover.read(cx).body.clone());
        let strength = eased((self.id.clone(), "dim"), if long { DIM } else { 1.0 }, window, cx);
        let bar = long.then(|| {
            let label = self.label.unwrap_or_else(|| word(cx, "loading.label"));
            // a page that contains the overlay still scrolls
            div()
                .id((self.id.clone(), "over"))
                .absolute()
                .inset_0()
                .block_mouse_except_scroll()
                .px(self.radius)
                .child(
                    LoadingBar::new((self.id.clone(), "bar"))
                        .label(label.clone())
                        .bare(px(2.0)),
                )
                .child(probe(label))
        });
        let content = col()
            .flex_1()
            .min_w_0()
            .when(self.fill, |content| content.min_h_0())
            .track_focus(&body)
            .when(strength < 1.0, |content| content.opacity(strength))
            .children(self.children);
        let all = col()
            .id(self.id)
            .role(Role::Group)
            .relative()
            .w_full()
            .min_w_0()
            .when(self.fill, |all| all.flex_1().min_h_0())
            .track_focus(&own)
            .child(content)
            .children(bar);
        noted(all, move |node| {
            if loading {
                node.set_busy();
            }
        })
    }
}

/// How long the lines of the rows are, one after the other, as shares of the room.
const LENGTHS: [f32; 4] = [1.0, 0.8, 2.0 / 3.0, 0.75];

/// The shape of a list before its rows arrive: rows with lines of different lengths and a short value at the end, or
/// cards. It has the height of the list, so the page does not jump when the rows arrive.
#[derive(IntoElement)]
pub struct ListSkeleton {
    id: ElementId,
    rows: usize,
    cards: bool,
    label: Option<SharedString>,
}

impl ListSkeleton {
    /// `rows` is the number of rows that the list will probably have in view.
    pub fn new(id: impl Into<ElementId>, rows: usize) -> Self {
        Self {
            id: id.into(),
            rows,
            cards: false,
            label: None,
        }
    }

    /// Cards in a grid in place of rows: four side by side in a wide window, three in a narrower one, and two on a phone.
    pub fn cards(mut self) -> Self {
        self.cards = true;
        self
    }

    /// What the user waits for, for a screen reader.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl RenderOnce for ListSkeleton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let label = self.label.unwrap_or_else(|| word(cx, "loading.label"));
        let (rows, cards) = (self.rows, self.cards);
        let (edge, muted, corner, surface) = (t.color("border"), t.color("muted"), t.radius("sm"), t.radius("surface"));
        let height = t.density("row").max(t.px(36.0));
        let (thick, small, pad, gap, end) = (t.px(12.0), t.px(8.0), t.px(12.0), t.px(16.0), t.px(48.0));
        let columns = match f32::from(window.viewport_size().width) {
            ..640.0 => 2,
            640.0..1024.0 => 3,
            _ => 4,
        };
        let place = div()
            .id(self.id.clone())
            .role(Role::Status)
            .aria_label(label.clone())
            .relative()
            .w_full()
            .min_w_0()
            .child(probe(label));
        // one animation for all the bars, and the lines between the rows do not fade
        let shapes = div()
            .w_full()
            .min_w_0()
            .when(cards, |shapes| shapes.grid().grid_cols(columns).gap(gap));
        place.child(shapes.with_animation((self.id, "pulse"), pulse(), move |shapes, at| {
            let bar = || -> Div {
                let ink = muted.opacity(strength(at));
                div().h(thick).rounded(corner).bg(ink)
            };
            shapes.children((0..rows).map(|nth| {
                let line = bar().w(relative(LENGTHS[nth % LENGTHS.len()]));
                if cards {
                    return col()
                        .min_w_0()
                        .gap(small)
                        .p(pad)
                        .border_1()
                        .border_color(edge)
                        .rounded(surface)
                        .child(bar().w(relative(0.5)))
                        .child(line)
                        .child(bar().w(relative(1.0 / 3.0)));
                }
                row()
                    .h(height)
                    .px(pad)
                    .gap(pad)
                    .when(nth + 1 < rows, |row| row.border_b_1().border_color(edge))
                    .child(div().flex_1().min_w_0().child(line))
                    .child(bar().flex_none().w(end))
            }))
        }))
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use gpui::{Entity, Render, TestAppContext};

    use super::*;
    use crate::{Appearance, Motion, Skeleton, set_appearance};

    struct Page {
        loading: bool,
        again: bool,
        shapes: bool,
        drawn: Rc<Cell<usize>>,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.drawn.set(self.drawn.get() + 1);
            div()
                .size_full()
                .child(PageProgress::new("page", self.loading))
                .child(LoadingOverlay::new("content", self.again).child("Runs"))
                .when(self.shapes, |page| {
                    page.child(ListSkeleton::new("rows", 6)).child(Skeleton::new("line"))
                })
        }
    }

    /// A page, and how many times one second draws it.
    struct Drawn {
        page: Entity<Page>,
        drawn: Rc<Cell<usize>>,
    }

    impl Drawn {
        fn new(motion: Motion, cx: &mut TestAppContext) -> Self {
            let drawn = Rc::new(Cell::new(0));
            cx.update(|cx| {
                crate::init(cx);
                let look = Appearance {
                    motion,
                    ..Default::default()
                };
                set_appearance(look, cx);
            });
            let window = cx.add_window({
                let drawn = drawn.clone();
                move |_, _| Page {
                    loading: false,
                    again: false,
                    shapes: false,
                    drawn,
                }
            });
            let page = window.root(cx).expect("the window is open");
            cx.run_until_parked();
            Self { page, drawn }
        }

        fn set(&self, set: impl FnOnce(&mut Page), cx: &mut TestAppContext) {
            self.page.update(cx, |page, cx| {
                set(page);
                cx.notify();
            });
            self.second(cx);
        }

        fn second(&self, cx: &mut TestAppContext) -> usize {
            let before = self.drawn.get();
            for _ in 0..60 {
                cx.executor().advance_clock(Duration::from_micros(16_667));
                cx.run_until_parked();
            }
            self.drawn.get() - before
        }
    }

    #[gpui::test]
    fn a_page_draws_only_while_it_loads(cx: &mut TestAppContext) {
        let page = Drawn::new(Motion::On, cx);
        assert_eq!(page.second(cx), 0, "nothing loads");
        page.set(|page| page.loading = true, cx);
        let bar = page.second(cx);
        assert!((28..=31).contains(&bar), "{bar} times with the bar of the page");
        page.set(|page| page.loading = false, cx);
        assert_eq!(page.second(cx), 0, "the bar is gone");
        page.set(|page| page.again = true, cx);
        let bar = page.second(cx);
        assert!((28..=31).contains(&bar), "{bar} times with covered content");
        page.set(|page| page.again = false, cx);
        assert_eq!(page.second(cx), 0, "the cover is gone");
        page.set(|page| page.shapes = true, cx);
        let shapes = page.second(cx);
        assert!((13..=16).contains(&shapes), "{shapes} times with shapes");
        page.set(|page| page.shapes = false, cx);
        assert_eq!(page.second(cx), 0, "the shapes are gone");
    }

    #[gpui::test]
    fn nothing_moves_with_reduced_motion(cx: &mut TestAppContext) {
        let page = Drawn::new(Motion::Off, cx);
        page.set(|page| (page.loading, page.again, page.shapes) = (true, true, true), cx);
        assert_eq!(page.second(cx), 0);
    }
}
