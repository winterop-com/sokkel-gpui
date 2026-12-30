//! A list of tracks or episodes. Each row has the number or a small picture, the title above a
//! second line, a muted column, and the length. The user can put the tracks in their own order, or
//! drag a track to another place on the page.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, Pixels, Role, ScrollHandle, SharedString, Window, div, prelude::*, px, relative,
};
use sokkel_gpui::{
    ControlSize, DragData, DragGrip, DragPreview, GroupLabel, Moved, PaintExt, RowHeights, Sorting, TextExt, TextRole,
    Tokens, Weight, col, focus, focus_outline, icons, phrase, probe, ring, row, rows_in_view, tokens, word,
};

use crate::artwork::Artwork;
use sokkel_gpui::seconds::{format_length, format_remaining};

#[derive(Clone)]
pub struct Track {
    pub id: SharedString,
    pub title: SharedString,
    /// The second line, such as the artist when it is not the artist of the album.
    pub subtitle: Option<SharedString>,
    /// The number on the album, at the start of the row.
    pub number: Option<SharedString>,
    /// A picture at the start of the row, in place of the number.
    pub artwork: Option<Artwork>,
    /// A muted column before the length, such as the album, when the list is wide enough.
    pub meta: Option<SharedString>,
    /// The length in seconds.
    pub duration: f64,
    /// The number of the disc in a set, from 1. If the list has more than one disc, each has a
    /// heading.
    pub disc: Option<u32>,
}

impl Track {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>, duration: f64) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            number: None,
            artwork: None,
            meta: None,
            duration,
            disc: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn number(mut self, number: impl ToString) -> Self {
        self.number = Some(number.to_string().into());
        self
    }

    pub fn artwork(mut self, artwork: Artwork) -> Self {
        self.artwork = Some(artwork);
        self
    }

    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    pub fn disc(mut self, disc: u32) -> Self {
        self.disc = Some(disc);
        self
    }
}

/// How the current row shows its progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackProgress {
    /// The time left, in place of the length.
    Left,
    /// A line along the bottom of the row.
    Bar,
}

/// Whether each track opens a disc: the first of each, on a list over more than one.
fn opens_disc(discs: &[Option<u32>]) -> Vec<bool> {
    let disc = |nth: usize| discs[nth].unwrap_or(1);
    let many = (1..discs.len()).any(|nth| disc(nth) != disc(0));
    (0..discs.len())
        .map(|nth| many && (nth == 0 || disc(nth - 1) != disc(nth)))
        .collect()
}

type Pick = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;
type Actions = Rc<dyn Fn(&Track, &mut Window, &mut App) -> AnyElement>;
type Moves = Rc<dyn Fn(&Moved, &mut Window, &mut App)>;

/// The width from which a row shows its quiet column.
const META_FROM: Pixels = px(576.0);
/// And for the grip of one dragged elsewhere.
const GRIP_FROM: Pixels = px(448.0);

/// A list that draws only the rows in view. Thus a library of thousands of tracks scrolls as fast
/// as an album. When the user can change the order, every row is drawn.
#[derive(Clone, IntoElement)]
pub struct TrackList {
    id: ElementId,
    tracks: Rc<[Track]>,
    current: Option<SharedString>,
    playing: bool,
    position: Option<f64>,
    progress: Option<TrackProgress>,
    plain: bool,
    wide: bool,
    scroll: Option<ScrollHandle>,
    play: Option<Pick>,
    open: Option<Pick>,
    actions: Option<Actions>,
    moves: Option<Moves>,
    kind: Option<SharedString>,
    timed: bool,
}

impl TrackList {
    pub fn new(id: impl Into<ElementId>, tracks: impl Into<Rc<[Track]>>) -> Self {
        Self {
            id: id.into(),
            tracks: tracks.into(),
            current: None,
            playing: false,
            position: None,
            progress: None,
            plain: false,
            wide: false,
            scroll: None,
            play: None,
            open: None,
            actions: None,
            moves: None,
            kind: None,
            timed: false,
        }
    }

    /// The track that plays or is paused.
    pub fn current(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.current = id.into();
        self
    }

    pub fn playing(mut self, playing: bool) -> Self {
        self.playing = playing;
        self
    }

    /// Shows the progress on the current row. `position` is in seconds.
    pub fn progress(mut self, progress: TrackProgress, position: f64) -> Self {
        (self.progress, self.position) = (Some(progress), Some(position));
        self
    }

    /// Draws the list on the background around it, as in a side panel, and not on its own surface.
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    /// Makes the pictures wide, as the frames of a video, and not covers.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    /// Scrolls the current row into view when it changes, in the area of `scroll`.
    pub fn follow(mut self, scroll: &ScrollHandle) -> Self {
        self.scroll = Some(scroll.clone());
        self
    }

    /// Called to play a track on a press on its row.
    pub fn on_play(mut self, play: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.play = Some(Rc::new(play));
        self
    }

    /// Called to open the page of a track on a press on its row. A press on its number or picture
    /// then plays it.
    pub fn on_open(mut self, open: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(open));
        self
    }

    /// The controls of a row, at its end.
    pub fn actions<E: IntoElement>(mut self, actions: impl Fn(&Track, &mut Window, &mut App) -> E + 'static) -> Self {
        self.actions = Some(Rc::new(move |track, window, cx| {
            actions(track, window, cx).into_any_element()
        }));
        self
    }

    /// Adds a grip at the end of each row, which moves the row with a drag or with the arrow keys.
    pub fn on_move(mut self, moves: impl Fn(&Moved, &mut Window, &mut App) + 'static) -> Self {
        self.moves = Some(Rc::new(moves));
        self
    }

    /// Lets the user drag rows to another place on the page. That place accepts them with
    /// `on_drop::<DragData>` as this kind, with the id of the track.
    pub fn drag(mut self, kind: impl Into<SharedString>) -> Self {
        self.kind = Some(kind.into());
        self
    }

    /// The lines under the titles are times, in the face of figures.
    pub(crate) fn timed(mut self) -> Self {
        self.timed = true;
        self
    }

    fn line(&self) -> Pixels {
        px(if self.plain { 0.0 } else { 1.0 })
    }

    /// A row's height, the rule under it not counted.
    fn height(&self, track: &Track, t: &Tokens) -> Pixels {
        let line = |role: TextRole| t.role(role).line_height;
        let words = line(TextRole::Sm) + track.subtitle.as_ref().map_or(0.0, |_| line(TextRole::Xs));
        let lead = if track.artwork.is_some() { 36.0 } else { 0.0 };
        px(words.max(lead) + 12.0).max(t.density("row"))
    }

    fn head_height(&self, nth: usize, t: &Tokens) -> Pixels {
        px(t.role(TextRole::Help).line_height + 6.0) + self.head_top(nth) + self.line()
    }

    fn head_top(&self, nth: usize) -> Pixels {
        px(if self.plain && nth > 0 { 16.0 } else { 10.0 })
    }

    fn pad(&self, t: &Tokens) -> Pixels {
        if self.plain { px(8.0) } else { t.density("panel-pad") }
    }
}

/// What stands at one place of the list this frame.
#[derive(Clone, Copy)]
struct Standing {
    nth: usize,
    /// It is the first or the last as they are drawn now.
    first: bool,
    last: bool,
    list: Pixels,
}

impl RenderOnce for TrackList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let count = self.tracks.len();
        let discs: Vec<_> = self.tracks.iter().map(|track| track.disc).collect();
        let opens = match self.moves {
            // an order of one's own has no discs
            Some(_) => vec![false; count],
            None => opens_disc(&discs),
        };
        let line = self.line();
        let heights: Vec<Pixels> = (0..count)
            .map(|nth| {
                let head = if opens[nth] { self.head_height(nth, &t) } else { px(0.0) };
                let rule = if nth + 1 < count { line } else { px(0.0) };
                head + self.height(&self.tracks[nth], &t) + rule
            })
            .collect();
        let current = self
            .current
            .as_ref()
            .and_then(|id| self.tracks.iter().position(|track| track.id == *id));
        let list = div()
            .id(self.id.clone())
            .role(Role::List)
            .w_full()
            .when(!self.plain, |l| {
                l.corner(&t, "surface")
                    .border_1()
                    .border_color(t.color("border-strong"))
                    .bg(t.color("card"))
            });
        if self.moves.is_some() {
            return list.child(self.sorted(&t, window, cx));
        }
        let followed = window.use_keyed_state((self.id.clone(), "followed"), cx, |_, _| None::<usize>);
        let news = current.filter(|_| *followed.read(cx) != current);
        followed.update(cx, |followed, _| *followed = current);
        let scroll = self.scroll.clone();
        let rows = rows_in_view(RowHeights::each(heights), move |shown, width, window, cx| {
            shown
                .map(|nth| {
                    let standing = Standing {
                        nth,
                        first: nth == 0,
                        last: nth + 1 == count,
                        list: width,
                    };
                    let head = opens[nth].then(|| self.head(nth, &tokens(window, cx), cx));
                    let row = self.row(standing, None, window, cx);
                    col().w_full().children(head).child(row).into_any_element()
                })
                .collect()
        });
        list.child(match scroll {
            Some(scroll) => rows.reveal(news, &scroll),
            None => rows,
        })
    }
}

impl TrackList {
    fn sorted(self, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
        let names = self.tracks.iter().map(|track| (track.id.clone(), track.title.clone()));
        let mut sorting = Sorting::new((self.id.clone(), "order"), names, window, cx);
        if let Some(moves) = self.moves.clone() {
            sorting = sorting.on_move(move |moved, window, cx| moves(moved, window, cx));
        }
        if let Some(kind) = &self.kind {
            sorting = sorting.kind(kind.clone());
        }
        let order = sorting.order(cx);
        let last = order.len().saturating_sub(1);
        // the rule under a row goes with its place, and the last place has none
        let tall = |(place, nth): (usize, usize)| {
            let rule = if place < last { self.line() } else { px(0.0) };
            self.height(&self.tracks[nth], t) + rule
        };
        let heights = RowHeights::each(order.iter().copied().enumerate().map(tall));
        let sorting = sorting.heights((0..order.len()).map(|nth| tall((nth, nth))));
        let kept = sorting.kept(cx);
        let kept = order.iter().enumerate().filter(|(_, nth)| kept.contains(nth));
        let kept: Vec<usize> = kept.map(|(place, _)| place).collect();
        let area = sorting.clone();
        let draw = Rc::new(move |place: usize, list: Pixels, window: &mut Window, cx: &mut App| {
            let nth = order[place];
            let standing = Standing {
                nth,
                first: place == 0,
                last: place == last,
                list,
            };
            let faded = sorting.moving(nth, cx);
            let grip = sorting.grip(nth, window, cx);
            let row = self.row(standing, Some(grip), window, cx);
            let row = div().w_full().child(row).when(faded, |row| row.opacity(0.4));
            sorting.item(nth, row).into_any_element()
        });
        let one = draw.clone();
        let wide = Rc::new(Cell::new(px(0.0)));
        let width = wide.clone();
        let rows = rows_in_view(heights, move |shown, list, window, cx| {
            width.set(list);
            shown.map(|place| draw(place, list, window, cx)).collect()
        })
        .keeping(kept, move |place, window, cx| one(place, wide.get(), window, cx));
        area.area(div().w_full().child(rows), cx).into_any_element()
    }

    fn head(&self, nth: usize, t: &Tokens, cx: &App) -> Div {
        let disc = self.tracks[nth].disc.unwrap_or(1);
        div()
            .h(self.head_height(nth, t))
            .pt(self.head_top(nth))
            .pl(self.pad(t))
            .pr(px(8.0))
            .when(!self.plain, |h| h.border_b_1().border_color(t.color("border")))
            .child(GroupLabel::new(phrase(
                cx,
                "trackList.disc",
                &[("disc", (disc as usize).into())],
            )))
    }

    /// The row's start: its picture or number, or the mark of what plays in its place.
    fn lead(&self, track: &Track, now: bool, t: &Tokens) -> Div {
        let mark = || {
            let icon = if self.playing {
                icons::VOLUME_2
            } else {
                icons::PLAY.filled()
            };
            icon.size(px(14.0))
        };
        let Some(artwork) = track.artwork.clone() else {
            let number = row()
                .w(px(24.0))
                .flex_none()
                .justify_end()
                .text_role(t, TextRole::Xs)
                .tabular()
                .text_color(t.color("muted-foreground"));
            return match now {
                true => number.child(mark().ink(t.color("primary-ink"))),
                false => number.children(track.number.clone()),
            };
        };
        let (width, radius) = (px(if self.wide { 64.0 } else { 36.0 }), t.radius("mini"));
        let artwork = if self.wide { artwork.wide() } else { artwork };
        div()
            .relative()
            .flex_none()
            .w(width)
            .h(px(36.0))
            .rounded(radius)
            .bg(t.color("muted"))
            .child(artwork.rounded(radius))
            .when(now, |lead| {
                lead.child(
                    row()
                        .absolute()
                        .inset_0()
                        .justify_center()
                        .rounded(radius)
                        .bg(t.color("scrim"))
                        .child(mark().ink(t.color("terminal-foreground"))),
                )
            })
    }

    fn row(&self, at: Standing, grip: Option<AnyElement>, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = tokens(window, cx);
        let track = &self.tracks[at.nth];
        let id = ElementId::from((self.id.clone(), track.id.clone()));
        let now = self.current.as_ref() == Some(&track.id);
        let own = focus((id.clone(), "body"), window, cx);
        // the whole row takes the wash of its track, not of its own controls
        let over = window.use_keyed_state((id.clone(), "over"), cx, |_, _| false);
        let carried = window.use_keyed_state((id.clone(), "carried"), cx, |_, _| false);
        let hears = |over: &gpui::Entity<bool>| {
            let over = over.clone();
            move |now: &bool, _: &mut Window, cx: &mut App| {
                over.update(cx, |over, cx| {
                    *over = *now;
                    cx.notify();
                })
            }
        };
        let name = phrase(cx, "trackList.play", &[("title", track.title.to_string().into())]);
        let press = |pick: &Pick| {
            let (pick, id) = (pick.clone(), track.id.clone());
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| pick(&id, window, cx)
        };
        let main = self.open.as_ref().or(self.play.as_ref());
        // a linked row's lead is a button of its own
        let plays = self.play.as_ref().filter(|_| self.open.is_some());
        let pad = self.pad(&t);
        let lead = self.lead(track, now, &t);
        let played = self.position.filter(|_| now);
        let time = match (self.progress, played) {
            (Some(TrackProgress::Left), Some(played)) => format_remaining(played, track.duration),
            _ => format_length(track.duration),
        };
        let lead_focus = focus((id.clone(), "lead"), window, cx);
        let outline = focus_outline(&t);
        let radius = t.radius("control");
        let lead = match plays {
            Some(play) => row()
                .id((id.clone(), "lead"))
                .role(Role::Button)
                .aria_label(name.clone())
                .relative()
                .flex_none()
                .h_full()
                .pl(pad)
                .cursor_pointer()
                .track_focus(&lead_focus.handle.clone().tab_stop(true))
                .on_hover(hears(&over))
                .on_click(press(play))
                .child(lead)
                .when(lead_focus.visible, |lead| lead.child(ring(outline, radius, px(0.0))))
                .child(probe(name.clone()))
                .into_any_element(),
            None => lead.into_any_element(),
        };
        let title = div()
            .min_w_0()
            .truncate()
            .when(now, |title| {
                title.weight(&t, Weight::Medium).text_color(t.color("primary-ink"))
            })
            .child(track.title.clone());
        let quiet = |el: Div, role: TextRole| el.text_role(&t, role).text_color(t.color("muted-foreground"));
        let subtitle = track.subtitle.clone();
        let words = col().flex_1().min_w_0().child(title).children(subtitle.map(|words| {
            let line = quiet(div().min_w_0().truncate(), TextRole::Xs);
            let line = if self.timed {
                line.code_role(&t, TextRole::Xs)
            } else {
                line
            };
            line.child(words)
        }));
        let meta = track.meta.clone().filter(|_| at.list >= META_FROM);
        let (linked, lead) = match plays {
            Some(_) => (Some(lead), None),
            None => (None, Some(lead)),
        };
        let playing = word(cx, "trackList.playing");
        let said = if self.open.is_some() { track.title.clone() } else { name };
        let body = row()
            .id((id.clone(), "body"))
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap(px(12.0))
            .pl(if linked.is_some() { px(8.0) } else { pad })
            .children(lead)
            .child(words)
            .children(meta.map(|meta| quiet(div().flex_none().w(relative(0.28)).truncate(), TextRole::Sm).child(meta)))
            .child(
                div()
                    .flex_none()
                    .min_w(px(48.0))
                    .text_right()
                    .code_role(&t, TextRole::Xs)
                    .text_color(t.color("muted-foreground"))
                    .child(time),
            )
            .when_some(main, |body, main| {
                body.role(if self.open.is_some() { Role::Link } else { Role::Button })
                    .aria_label(said.clone())
                    .aria_selected(now)
                    .when(now && self.playing, |body| body.aria_description(playing))
                    .cursor_pointer()
                    .track_focus(&own.handle.clone().tab_stop(true))
                    .on_hover(hears(&over))
                    .on_click(press(main))
                    .when(own.visible, |body| body.child(ring(outline, radius, px(0.0))))
                    .child(probe(said))
            })
            .when_some(self.kind.clone().filter(|_| self.moves.is_none()), |body, kind| {
                let carried = carried.clone();
                let data = DragData::new(kind, track.id.clone(), track.title.clone());
                body.on_drag(data, move |data, offset, window, cx| {
                    carried.update(cx, |carried, _| *carried = true);
                    DragPreview::new(data, offset, window, cx)
                })
            });
        if !cx.has_active_drag() && *carried.read(cx) {
            carried.update(cx, |carried, _| *carried = false);
        }
        // a narrow list keeps the room for the title
        let lift = self
            .kind
            .clone()
            .filter(|_| self.moves.is_none() && at.list >= GRIP_FROM);
        let lift = lift.map(|kind| {
            let label = phrase(cx, "draggableTrackList.drag", &[("title", (&track.title).into())]);
            let data = DragData::new(kind, track.id.clone(), track.title.clone());
            let carried = carried.clone();
            DragGrip::new((id.clone(), "grip"), label, data)
                .size(ControlSize::Sm)
                .on_lift(move |_, _, cx| carried.update(cx, |carried, _| *carried = true))
                .into_any_element()
        });
        let grip = grip.or(lift);
        let ends = self.actions.as_ref().map(|actions| actions(track, window, cx));
        let ground = match (now, *over.read(cx)) {
            (true, _) => Some(t.color("secondary")),
            (false, true) => Some(t.color("hover")),
            _ => None,
        };
        let inner = t.radius("surface") - px(1.0);
        let share = played.filter(|_| self.progress == Some(TrackProgress::Bar) && track.duration > 0.0);
        let share = share.map(|played| (played / track.duration).clamp(0.0, 1.0) as f32);
        row()
            .id(id)
            .role(Role::ListItem)
            .aria_position_in_set(at.nth + 1)
            .aria_size_of_set(self.tracks.len())
            .relative()
            .w_full()
            .h(self.height(track, &t) + if at.last { px(0.0) } else { self.line() })
            .gap(px(4.0))
            .pr(px(8.0))
            .text_role(&t, TextRole::Sm)
            .when(!self.plain && !at.last, |row| {
                row.border_b_1().border_color(t.color("border"))
            })
            .map(|row| match self.plain {
                true => row.rounded(radius),
                false => row
                    .when(at.first, |row| row.rounded_t(inner))
                    .when(at.last, |row| row.rounded_b(inner)),
            })
            .when_some(ground, |row, ground| row.bg(ground))
            .when(*carried.read(cx), |row| row.opacity(0.4))
            .children(linked)
            .child(body)
            .children((ends.is_some() || grip.is_some()).then(|| row_of_ends().children(ends).children(grip)))
            .children(share.map(|share| {
                div()
                    .absolute()
                    .left_0()
                    .bottom_0()
                    .h(px(2.0))
                    .w(relative(share))
                    .bg(t.color("primary"))
            }))
            .into_any_element()
    }
}

fn row_of_ends() -> Div {
    row().flex_none().gap(px(2.0)).pl(px(4.0))
}

#[cfg(test)]
mod tests {
    use super::opens_disc;

    #[test]
    fn a_disc_is_headed_only_on_a_list_over_several() {
        assert_eq!(opens_disc(&[Some(1), Some(1), Some(2)]), [true, false, true]);
        assert_eq!(opens_disc(&[None, Some(1)]), [false, false]);
        assert_eq!(opens_disc(&[None, Some(2), Some(2)]), [true, true, false]);
        assert!(opens_disc(&[]).is_empty());
    }
}
