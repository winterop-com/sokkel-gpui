//! Deck (sokkel-design `parts/deck`): slides that show one by one, for the audience or for the
//! presenter. The user moves it live, or the cues of a narration move it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Div, ElementId, Entity, FocusHandle, KeyDownEvent, Pixels, Role, SharedString,
    Stateful, Window, canvas, div, prelude::*, px, relative,
};
use sokkel_gpui::parts::own_width;
use sokkel_gpui::{
    CaptionStyle, Captions, Focus, IconButton, PaintExt, TextExt, TextRole, Tokens, Weight, col, focus, focus_outline,
    icons, phrase, probe, ring, row, seconds::format_length, spoken, tokens, tracked, within, word,
};

use crate::presenter_window;
use crate::stage::{SLIDE_HEIGHT, SLIDE_WIDTH};
use crate::stops::{DeckAct, DrawSlide, Stops, caption_at, cue_at, cue_seek, drawn, keyed};
use crate::{DeckCaption, DeckCue, DeckSlide, DeckStop, SlideView, Stage};
use sokkel_gpui::eased;

/// From this width the presenter's notes stand beside the slide, not under it.
const WIDE: Pixels = px(768.0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeckView {
    /// Only the slide.
    #[default]
    Audience,
    /// The current slide, the next slide, the notes and the time.
    Presenter,
}

type Told<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;
/// A key the deck does not know, taken by what stands around it.
pub(crate) type OtherKey = Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>;

/// What the deck holds where the app does not.
pub(crate) struct Held {
    stop: DeckStop,
    view: DeckView,
    captions: bool,
    /// The stop a narration's cues were last told to be at.
    told: Option<DeckStop>,
}

#[derive(IntoElement, Clone)]
pub struct Deck {
    pub(crate) id: ElementId,
    slides: Rc<[DeckSlide]>,
    stop: Option<DeckStop>,
    first: DeckStop,
    view: Option<DeckView>,
    first_view: DeckView,
    timed: Option<(Rc<[DeckCue]>, f64)>,
    captions: Rc<[DeckCaption]>,
    caption_style: CaptionStyle,
    captions_on: Option<bool>,
    overlay: Option<DrawSlide>,
    elapsed: Option<f64>,
    progress: bool,
    controls: bool,
    fills: bool,
    fullscreen: bool,
    presenter_window: bool,
    foot: Option<Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>>,
    other_key: Option<OtherKey>,
    on_stop: Option<Told<DeckStop>>,
    on_view: Option<Told<DeckView>>,
    on_seek: Option<Told<f64>>,
    on_captions: Option<Told<bool>>,
    on_fullscreen: Option<Told<bool>>,
}

impl Deck {
    pub fn new(id: impl Into<ElementId>, slides: impl IntoIterator<Item = DeckSlide>) -> Self {
        Self {
            id: id.into(),
            slides: slides.into_iter().collect(),
            stop: None,
            first: DeckStop::default(),
            view: None,
            first_view: DeckView::default(),
            timed: None,
            captions: Rc::default(),
            caption_style: CaptionStyle::default(),
            captions_on: None,
            overlay: None,
            elapsed: None,
            progress: true,
            controls: true,
            fills: false,
            fullscreen: false,
            presenter_window: false,
            foot: None,
            other_key: None,
            on_stop: None,
            on_view: None,
            on_seek: None,
            on_captions: None,
            on_fullscreen: None,
        }
    }

    /// The current slide and step, when the app controls them.
    pub fn stop(mut self, stop: DeckStop) -> Self {
        self.stop = Some(stop);
        self
    }

    /// The slide and the step at the start, when the deck controls them.
    pub fn first_stop(mut self, stop: DeckStop) -> Self {
        self.first = stop;
        self
    }

    /// Called with the stop to which a key, a button or a cue moves the deck.
    pub fn on_stop_change(mut self, told: impl Fn(&DeckStop, &mut Window, &mut App) + 'static) -> Self {
        self.on_stop = Some(Rc::new(told));
        self
    }

    /// The view, when the app controls it.
    pub fn view(mut self, view: DeckView) -> Self {
        self.view = Some(view);
        self
    }

    /// The view at the start, when the deck controls it.
    pub fn first_view(mut self, view: DeckView) -> Self {
        self.first_view = view;
        self
    }

    pub fn on_view_change(mut self, told: impl Fn(&DeckView, &mut Window, &mut App) + 'static) -> Self {
        self.on_view = Some(Rc::new(told));
        self
    }

    /// Opens the view of the presenter in its own window, and only the slide stays here. When the
    /// user closes that window, the deck goes back to the view of the audience.
    pub fn presenter_window(mut self) -> Self {
        self.presenter_window = true;
        self
    }

    /// Makes the deck follow a narration. The cues must be in order, and `position` is the current
    /// position in seconds.
    pub fn timed(mut self, cues: impl Into<Rc<[DeckCue]>>, position: f64) -> Self {
        self.timed = Some((cues.into(), position));
        self
    }

    /// Called with a second of the narration, when a key or a button moves a deck that follows a
    /// narration. Without it, these keys and buttons are disabled.
    pub fn on_seek(mut self, seek: impl Fn(&f64, &mut Window, &mut App) + 'static) -> Self {
        self.on_seek = Some(Rc::new(seek));
        self
    }

    /// Sets the captions of the narration.
    pub fn captions(mut self, captions: impl Into<Rc<[DeckCaption]>>) -> Self {
        self.captions = captions.into();
        self
    }

    /// Sets the look of the captions that the viewer chose.
    pub fn caption_style(mut self, style: CaptionStyle) -> Self {
        self.caption_style = style;
        self
    }

    /// Whether the captions are on, when the app controls it. When the deck controls it, they are
    /// on at the start.
    pub fn captions_on(mut self, on: bool) -> Self {
        self.captions_on = Some(on);
        self
    }

    pub fn on_captions_change(mut self, told: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_captions = Some(Rc::new(told));
        self
    }

    /// Draws content on top of every slide, such as a [`crate::ChapterBadge`].
    pub fn overlay<E: IntoElement>(
        mut self,
        overlay: impl Fn(&SlideView, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.overlay = Some(drawn(overlay));
        self
    }

    /// Sets the seconds since the start of the talk, from the clock of the app, for the view of the
    /// presenter.
    pub fn elapsed(mut self, seconds: f64) -> Self {
        self.elapsed = Some(seconds);
        self
    }

    /// Hides the line along the bottom of the stage.
    pub fn no_progress(mut self) -> Self {
        self.progress = false;
        self
    }

    /// Hides the buttons below the stage. The keys still work.
    pub fn no_controls(mut self) -> Self {
        self.controls = false;
        self
    }

    /// Makes the deck as tall as its box. The slide is in the center of the space above the
    /// controls.
    pub fn fill(mut self) -> Self {
        self.fills = true;
        self
    }

    /// Whether the app shows the deck in full screen. The audience then sees only the stage. A
    /// press on it goes forward, and a press on its first third goes back.
    pub fn fullscreen(mut self, fullscreen: bool) -> Self {
        self.fullscreen = fullscreen;
        self
    }

    /// Called when the F key or the button asks to go into or out of full screen. The app must make
    /// the change. Without it, the key and the button are absent.
    pub fn on_fullscreen_change(mut self, ask: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_fullscreen = Some(Rc::new(ask));
        self
    }

    /// Draws content below the controls, such as the player of a narration.
    pub fn foot<E: IntoElement>(mut self, foot: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.foot = Some(Rc::new(move |window, cx| foot(window, cx).into_any_element()));
        self
    }

    pub(crate) fn other_key(mut self, key: OtherKey) -> Self {
        self.other_key = Some(key);
        self
    }

    fn stops(&self) -> Stops {
        Stops(self.slides.iter().map(|slide| slide.steps).collect())
    }

    fn stop_now(&self, held: &Held) -> DeckStop {
        let stop = match &self.timed {
            Some((cues, position)) => cue_at(cues, *position).map(|at| cues[at].stop).unwrap_or_default(),
            None => self.stop.unwrap_or(held.stop),
        };
        self.stops().held(stop)
    }

    fn view_now(&self, held: &Held) -> DeckView {
        self.view.unwrap_or(held.view)
    }

    fn captions_now(&self, held: &Held) -> bool {
        !self.captions.is_empty() && self.captions_on.unwrap_or(held.captions)
    }

    fn movable(&self) -> bool {
        self.timed.is_none() || self.on_seek.is_some()
    }

    /// Whether the deck has `act` to do, where it is pressed or keyed.
    fn knows(&self, act: DeckAct, place: Place) -> bool {
        match act {
            DeckAct::Captions => !self.captions.is_empty(),
            DeckAct::Fullscreen => place == Place::OwnWindow || self.on_fullscreen.is_some(),
            DeckAct::Presenter => true,
            _ => self.movable(),
        }
    }

    fn act(&self, act: DeckAct, held: &Entity<Held>, place: Place, window: &mut Window, cx: &mut App) {
        let now = self.stop_now(held.read(cx));
        let by = match act {
            DeckAct::Next => 1,
            DeckAct::Previous => -1,
            DeckAct::First => isize::MIN,
            DeckAct::Last => isize::MAX,
            DeckAct::Fullscreen if place == Place::OwnWindow => return window.toggle_fullscreen(),
            DeckAct::Fullscreen => {
                if let Some(ask) = &self.on_fullscreen {
                    ask(&!self.fullscreen, window, cx);
                }
                return;
            }
            DeckAct::Presenter => {
                let view = match self.view_now(held.read(cx)) {
                    DeckView::Audience => DeckView::Presenter,
                    DeckView::Presenter => DeckView::Audience,
                };
                return self.show(view, held, window, cx);
            }
            DeckAct::Captions => {
                let on = !self.captions_now(held.read(cx));
                held.update(cx, |held, cx| {
                    held.captions = on;
                    cx.notify();
                });
                if let Some(told) = &self.on_captions {
                    told(&on, window, cx);
                }
                return;
            }
        };
        if let Some((cues, position)) = &self.timed {
            if let (Some(seek), Some(to)) = (&self.on_seek, cue_seek(cues, *position, by)) {
                seek(&to, window, cx);
            }
            return;
        }
        let to = self.stops().moved(now, by);
        if to == now {
            return;
        }
        held.update(cx, |held, cx| {
            held.stop = to;
            cx.notify();
        });
        if let Some(told) = &self.on_stop {
            told(&to, window, cx);
        }
    }

    pub(crate) fn show(&self, view: DeckView, held: &Entity<Held>, window: &mut Window, cx: &mut App) {
        held.update(cx, |held, cx| {
            held.view = view;
            cx.notify();
        });
        if let Some(told) = &self.on_view {
            told(&view, window, cx);
        }
    }

    /// `Slide 3 of 8`.
    fn place(&self, now: DeckStop, cx: &App) -> SharedString {
        let args = [("number", (now.slide + 1).into()), ("count", self.slides.len().into())];
        phrase(cx, "deck.slideOf", &args)
    }

    /// `Step 2 of 4`, on a slide of several.
    fn step_place(&self, now: DeckStop, cx: &App) -> Option<SharedString> {
        let steps = self.slides.get(now.slide)?.steps;
        let args = [("number", (now.step + 1).into()), ("count", steps.into())];
        (steps > 1).then(|| phrase(cx, "deck.stepOf", &args))
    }

    /// `Slide 3 of 8: The plan. Step 2 of 4`.
    fn spoken(&self, now: DeckStop, cx: &App) -> SharedString {
        let mut said = self.place(now, cx).to_string();
        if let Some(title) = self.slides.get(now.slide).and_then(|slide| slide.title.as_ref()) {
            said += &format!(": {title}");
        }
        if let Some(step) = self.step_place(now, cx) {
            said += &format!(". {step}");
        }
        said.into()
    }

    /// The slide at `now` with everything that lies on it.
    fn stage(&self, now: DeckStop, held: &Held, preview: bool, window: &mut Window, cx: &mut App) -> Stage {
        let stops = self.stops();
        let steps = stops.0.get(now.slide).copied().unwrap_or(1);
        let share = match stops.count() {
            0 | 1 => 1.0,
            count => stops.index(now) as f32 / (count - 1) as f32,
        };
        let line = (self.progress && !preview).then(|| eased((self.id.clone(), "progress"), share, window, cx));
        let captions = !preview && self.captions_now(held);
        let position = self.timed.as_ref().map_or(0.0, |(_, position)| *position);
        let words = caption_at(&self.captions, position).filter(|_| captions);
        let (words, style) = (words.map(|caption| caption.text.clone()), self.caption_style);
        let (slide, overlay) = (self.slides.get(now.slide).cloned(), self.overlay.clone());
        let id: ElementId = (self.id.clone(), if preview { "next" } else { "stage" }).into();
        let stage = Stage::new(id, move |view, window, cx| {
            let t = tokens(window, cx);
            let mut view = *view;
            let foot = (SLIDE_WIDTH * 0.025).max(16.0);
            if captions && view.scale > 0.0 {
                // two lines, and the padding of the box they may stand in
                let size = style.text_size(&t, SLIDE_WIDTH * view.scale) / view.scale;
                view.held = foot + 2.0 * 1.35 * size;
            }
            let layers = slide.map(|slide| {
                let over = [Some(slide.draw), slide.overlay, overlay];
                over.into_iter()
                    .flatten()
                    .map(|draw| draw(&view, window, cx))
                    .collect::<Vec<_>>()
            });
            let layers = layers
                .into_iter()
                .flatten()
                .map(|layer| div().absolute().inset_0().child(layer));
            let slide = div()
                .id(("slide", now.slide))
                .relative()
                .size_full()
                .children(layers)
                .children(words.map(|words| Captions::new(words).style(style).foot(view.px(foot)).widest(0.85)))
                .children(line.map(|share| progress_line(share, &view, &t)));
            within(view, slide)
        });
        let stage = stage.step(now.step, steps);
        if preview { stage.preview() } else { stage }
    }

    /// The next stop, the notes and where the talk stands.
    fn aside(&self, now: DeckStop, held: &Held, bounded: bool, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        let stops = self.stops();
        let next = stops.moved(now, 1);
        let head = |words| {
            let spec = t.role(TextRole::Eyebrow);
            div()
                .flex_none()
                .text_spec(&t, spec)
                .text_color(t.color("muted-foreground"))
                .child(tracked(
                    SharedString::from(word(cx, words).to_uppercase()),
                    spec.tracking,
                ))
        };
        let (next_head, notes_head) = (head("deck.nextSlide"), head("deck.notes"));
        let muted = t.color("muted-foreground");
        let notes = self.slides.get(now.slide).and_then(|slide| slide.notes.clone());
        let notes = match notes {
            Some(notes) => div().child(notes),
            None => div().text_color(muted).child(word(cx, "deck.noNotes")),
        };
        let facts = row()
            .flex_none()
            .flex_wrap()
            .gap_x(px(16.0))
            .gap_y(px(4.0))
            .text_role(&t, TextRole::Sm)
            .tabular()
            .text_color(muted)
            .child(div().text_color(t.color("foreground")).child(self.place(now, cx)))
            .children(self.step_place(now, cx))
            .children(self.elapsed.map(|seconds| {
                row().gap(px(4.0)).child(word(cx, "deck.elapsed")).child(
                    div()
                        .weight(&t, Weight::Medium)
                        .text_color(t.color("foreground"))
                        .child(format_length(seconds)),
                )
            }));
        let preview = if next == now {
            row()
                .w_full()
                .aspect_ratio(SLIDE_WIDTH / SLIDE_HEIGHT)
                .justify_center()
                .corner(&t, "surface")
                .border_1()
                .border_dashed()
                .border_color(t.color("border"))
                .text_role(&t, TextRole::Sm)
                .text_color(muted)
                .child(word(cx, "deck.end"))
                .into_any_element()
        } else {
            self.stage(next, held, true, window, cx).into_any_element()
        };
        col()
            .min_h_0()
            .gap(px(16.0))
            .child(col().flex_none().gap(px(6.0)).child(next_head).child(preview))
            .child(
                col()
                    .gap(px(6.0))
                    .when(bounded, |notes| notes.flex_1().min_h_0())
                    .child(notes_head)
                    .child(
                        div()
                            .id((self.id.clone(), "notes"))
                            .text_role(&t, TextRole::Base)
                            .when(bounded, |notes| notes.flex_1().min_h_0().overflow_y_scroll())
                            .child(notes),
                    ),
            )
            .child(facts)
    }

    fn button(
        &self,
        name: &'static str,
        icon: sokkel_gpui::Icon,
        label: &str,
        act: DeckAct,
        bar: &Bar,
        cx: &App,
    ) -> IconButton {
        let (deck, held, home, place) = (self.clone(), bar.held.clone(), bar.home.clone(), bar.place);
        let button = IconButton::new((self.id.clone(), name), icon, word(cx, label));
        button.on_click(move |_: &ClickEvent, window, cx| {
            deck.act(act, &held, place, window, cx);
            // a button that shuts at the deck's end takes no keys any more
            if matches!(act, DeckAct::Next | DeckAct::Previous) {
                window.focus(&home, cx);
            }
        })
    }

    /// The buttons under the stage.
    fn bar(&self, now: DeckStop, bar: &Bar, t: &Tokens, window: &Window, cx: &App) -> Div {
        let held = bar.held.read(cx);
        let stops = self.stops();
        let at = stops.index(now);
        let (captions, presents) = (self.captions_now(held), self.view_now(held) == DeckView::Presenter);
        let on = |on: bool| on.then(|| t.color("primary"));
        let full = match bar.place {
            Place::OwnWindow => window.is_fullscreen(),
            Place::Page => self.fullscreen,
        };
        let (full_icon, full_word) = match full {
            true => (icons::MINIMIZE, "deck.exitFullscreen"),
            false => (icons::MAXIMIZE, "deck.fullscreen"),
        };
        let button = |name, icon, label: &str, act| self.button(name, icon, label, act, bar, cx);
        let shown = |act| self.knows(act, bar.place);
        row()
            .flex_none()
            .w_full()
            .gap(px(4.0))
            .child(
                button("previous", icons::CHEVRON_LEFT, "deck.previous", DeckAct::Previous)
                    .disabled(!self.movable() || at == 0),
            )
            .child(
                button("forward", icons::CHEVRON_RIGHT, "deck.next", DeckAct::Next)
                    .disabled(!self.movable() || at + 1 >= stops.count()),
            )
            .child(
                row()
                    .px(px(4.0))
                    .gap(px(4.0))
                    .text_role(t, TextRole::Sm)
                    .tabular()
                    .text_color(t.color("muted-foreground"))
                    .child(
                        div()
                            .weight(t, Weight::Medium)
                            .text_color(t.color("foreground"))
                            .child((now.slide + 1).to_string()),
                    )
                    .child(format!("/ {}", self.slides.len())),
            )
            .child(div().flex_1())
            .when(shown(DeckAct::Captions), |row| {
                row.child(
                    button("captions", icons::CAPTIONS, "deck.captions", DeckAct::Captions)
                        .pressed(captions)
                        .ink(on(captions)),
                )
            })
            .child(
                button(
                    "presenter",
                    icons::PRESENTATION,
                    if presents { "deck.audience" } else { "deck.presenter" },
                    DeckAct::Presenter,
                )
                .pressed(presents)
                .ink(on(presents)),
            )
            .when(shown(DeckAct::Fullscreen), |row| {
                row.child(button("fullscreen", full_icon, full_word, DeckAct::Fullscreen))
            })
    }

    /// The region that hears the deck's keys and says where it stands.
    fn region(&self, now: DeckStop, bar: &Bar, focus: &Focus, cx: &App) -> Stateful<Div> {
        let (deck, held, home, place) = (self.clone(), bar.held.clone(), bar.home.clone(), bar.place);
        let name = word(
            cx,
            if place == Place::Page {
                "deck.deck"
            } else {
                "deck.presenter"
            },
        );
        let said = self.spoken(now, cx);
        col()
            .id(self.id.clone())
            .role(Role::Region)
            .aria_label(name.clone())
            .relative()
            .min_w_0()
            .gap(px(8.0))
            .track_focus(&focus.handle.clone().tab_stop(true))
            .on_key_down(move |event, window, cx| {
                // what a slide has of its own takes its keys: a field typed in, a slider moved
                if window
                    .context_stack()
                    .iter()
                    .any(|at| at.contains("Input") || at.contains("Slider"))
                {
                    return;
                }
                // space on a button of the deck presses it
                let pressed = event.keystroke.key == "space" && !home.is_focused(window);
                match keyed(&event.keystroke).filter(|act| deck.knows(*act, place)) {
                    Some(act) if !pressed => {
                        cx.stop_propagation();
                        deck.act(act, &held, place, window, cx);
                    }
                    Some(_) => {}
                    None => {
                        if let Some(other) = &deck.other_key {
                            other(event, window, cx);
                        }
                    }
                }
            })
            .child(probe(name))
            .child(spoken("said", said).changes())
    }

    /// The presenter's view in a box this wide, as tall as it needs or filling its room.
    fn presenting(
        &self,
        now: DeckStop,
        bar: &Bar,
        width: Pixels,
        bounded: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        // what a stage and its aside read of the deck does not change while they are built
        let read = bar.held.read(cx).snapshot();
        let main = self.stage(now, &read, false, window, cx);
        let square = self.fullscreen && bar.place == Place::Page;
        let main = if square { main.square() } else { main };
        let aside = self.aside(now, &read, bounded, window, cx);
        let gap = px(16.0);
        if width >= WIDE {
            row()
                .items_stretch()
                .gap(gap)
                .when(bounded, |view| view.flex_1().min_h_0())
                .child(div().flex_none().w((width - gap) * 2.0 / 3.0).child(main))
                .child(aside.flex_1().min_w_0())
        } else {
            col()
                .gap(gap)
                .when(bounded, |view| view.flex_1().min_h_0())
                .child(div().flex_none().w_full().child(main))
                .child(aside.when(bounded, |aside| aside.flex_1()))
        }
    }

    /// The presenter's own window, drawn from the same deck.
    pub(crate) fn own_window(
        &self,
        held: &Entity<Held>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let now = self.stop_now(held.read(cx));
        let focus = focus((self.id.clone(), "window"), window, cx);
        if window.focused(cx).is_none() {
            window.focus(&focus.handle, cx);
        }
        let bar = Bar {
            held: held.clone(),
            home: focus.handle.clone(),
            place: Place::OwnWindow,
        };
        let pad = px(16.0);
        let width = window.viewport_size().width - pad * 2.0;
        self.region(now, &bar, &focus, cx)
            .size_full()
            .p(pad)
            .bg(t.color("background"))
            .child(self.presenting(now, &bar, width, true, window, cx))
            .child(self.bar(now, &bar, &t, window, cx))
    }
}

impl Held {
    fn snapshot(&self) -> Self {
        Self { ..*self }
    }
}

/// Which of the deck's windows something is pressed in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Page,
    OwnWindow,
}

/// What a press under the stage acts on.
struct Bar {
    held: Entity<Held>,
    home: FocusHandle,
    place: Place,
}

/// How far through the deck its slide stands, along the stage's foot.
fn progress_line(share: f32, view: &SlideView, t: &Tokens) -> impl IntoElement + use<> {
    let paint = t.paint("deck.base.rest.progress");
    let width = view.px(SLIDE_WIDTH);
    // the stage's whole shape, all but its foot cut away, so the line follows the stage's corners
    let shape = |ground: Option<gpui::Hsla>| {
        div()
            .absolute()
            .left_0()
            .bottom_0()
            .w(width)
            .h(view.px(SLIDE_HEIGHT))
            .rounded(view.corner)
            .when_some(ground, |line, ground| line.bg(ground))
    };
    div()
        .absolute()
        .left_0()
        .bottom_0()
        .w_full()
        .h(view.px(4.0))
        .overflow_hidden()
        .child(shape(paint.ground))
        .child(
            div()
                .absolute()
                .left_0()
                .bottom_0()
                .h_full()
                .w(relative(share))
                .overflow_hidden()
                .child(shape(paint.mark)),
        )
}

impl RenderOnce for Deck {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let held = window.use_keyed_state((self.id.clone(), "held"), cx, |_, _| Held {
            stop: self.first,
            view: self.first_view,
            captions: true,
            told: None,
        });
        let now = self.stop_now(held.read(cx));
        if self.timed.is_some() {
            let before = held.update(cx, |held, _| held.told.replace(now));
            if let Some(told) = self.on_stop.clone().filter(|_| before.is_some_and(|was| was != now)) {
                window.defer(cx, move |window, cx| told(&now, window, cx));
            }
        }
        let wanted = self.presenter_window && self.view_now(held.read(cx)) == DeckView::Presenter;
        let elsewhere = presenter_window::follow(&self, &held, wanted, window, cx);
        let presents = self.view_now(held.read(cx)) == DeckView::Presenter && !elsewhere;
        let alone = self.fullscreen && !presents;
        let filled = self.fills || self.fullscreen;

        let focus = focus(self.id.clone(), window, cx);
        let bar = Bar {
            held: held.clone(),
            home: focus.handle.clone(),
            place: Place::Page,
        };
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let main = if presents {
            let pad = if self.fullscreen { px(32.0) } else { px(0.0) };
            let width = width.unwrap_or(WIDE) - pad;
            self.presenting(now, &bar, width, filled, window, cx).into_any_element()
        } else {
            let read = held.read(cx).snapshot();
            let stage = self.stage(now, &read, false, window, cx);
            let stage = if self.fullscreen { stage.square() } else { stage };
            let stage = if filled { stage.fill() } else { stage };
            let (deck, on) = (self.clone(), held.clone());
            let area = Rc::new(Cell::new(Bounds::default()));
            let seen = area.clone();
            div()
                .id((self.id.clone(), "audience"))
                .relative()
                .w_full()
                .when(filled, |stage| stage.flex_1().min_h_0())
                .child(stage)
                .when(alone, |stage| {
                    stage
                        .child(
                            canvas(move |bounds, _, _| seen.set(bounds), |_, _, _, _| {})
                                .absolute()
                                .inset_0(),
                        )
                        .on_click(move |event, window, cx| {
                            let area = area.get();
                            let back = event.position().x < area.left() + area.size.width / 3.0;
                            let act = if back { DeckAct::Previous } else { DeckAct::Next };
                            deck.act(act, &on, Place::Page, window, cx);
                        })
                })
                .into_any_element()
        };
        let foot = self.foot.as_ref().map(|foot| foot(window, cx));
        self.region(now, &bar, &focus, cx)
            .w_full()
            .when(filled, |deck| deck.h_full().min_h_0())
            .when(self.fullscreen, |deck| match alone {
                true => deck.gap_0().bg(t.color("terminal")),
                false => deck.p(px(16.0)).bg(t.color("background")),
            })
            .child(ruler)
            .child(main)
            .when(self.controls && !alone, |deck| {
                deck.child(self.bar(now, &bar, &t, window, cx))
            })
            .children(foot)
            .when(focus.visible && !self.fullscreen, |deck| {
                deck.child(ring(focus_outline(&t), t.radius("surface"), px(0.0)))
            })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use gpui::{Context, Focusable as _, Render, TestAppContext, VisualTestContext};
    use sokkel_gpui::{InputState, SearchField};

    use super::*;

    struct Page {
        field: Entity<InputState>,
        heard: Rc<RefCell<Vec<DeckStop>>>,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (field, heard) = (self.field.clone(), self.heard.clone());
            let slides = (0..3).map(move |_| {
                let field = field.clone();
                DeckSlide::new(move |_, _, _| SearchField::new(&field).shortcut(false))
            });
            Deck::new("deck", slides).on_stop_change(move |stop, _, _| heard.borrow_mut().push(*stop))
        }
    }

    #[gpui::test]
    fn what_is_typed_in_a_field_on_a_slide_is_not_the_decks(cx: &mut TestAppContext) {
        cx.update(sokkel_gpui::init);
        let heard = Rc::new(RefCell::new(Vec::new()));
        let told = heard.clone();
        let (page, cx) = cx.add_window_view(move |window, cx| Page {
            field: cx.new(|cx| InputState::new(window, cx)),
            heard: told,
        });
        let field = page.read_with(cx, |page, _| page.field.clone());
        let focus = |to: FocusHandle, cx: &mut VisualTestContext| {
            cx.update(|window, cx| window.focus(&to, cx));
            cx.run_until_parked();
        };
        let own = field.read_with(cx, |field, cx| field.focus_handle(cx));
        focus(own.clone(), cx);
        cx.simulate_keystrokes("p space c f right end");
        assert!(heard.borrow().is_empty(), "{:?}", heard.borrow());
        assert!(cx.update(|window, _| own.is_focused(window)));
        // the deck itself still answers
        cx.update(|window, cx| {
            window.blur(cx);
            window.focus_next(cx);
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("right");
        assert_eq!(*heard.borrow(), [DeckStop::new(1, 0)]);
    }
}
