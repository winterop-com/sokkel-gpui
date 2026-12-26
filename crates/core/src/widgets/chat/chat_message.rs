//! Chat message (sokkel-ui `ChatMessage`): one message in a team chat. This file also has the head of each day, the
//! mark where the new messages begin, and the line that shows who writes now.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, Entity, Focusable as _, ImageSource, Pixels, Role, ScrollHandle,
    SharedString, Subscription, Window, div, point, prelude::*, px, size,
};
use gpui_base::input::{Enter, Escape};

use super::ChatPerson;
use super::conversation::Follows;
use super::emoji_picker::Select;
use super::writing::{Hear, Press};
use crate::overlay::lifted;
use crate::parts::pressable;
use crate::widgets::data::{gives_file, sticky::sticky};
use crate::widgets::media::LightboxImage;
use crate::{
    Align, AvatarSize, Button, ControlSize, DragData, DragGrip, DragPreview, Fielded, IconButton, ImageLightbox,
    InputEvent, MarkdownView, Menu, MenuItem, PaintExt, PersonAvatar, Place, Reaction, ReactionBar, ReactionChips,
    ReactionPopover, Side, TextExt, TextField, TextRole, TextareaState, Tooltip, Weight, col, focus, focus_outline,
    icons, innermost, phrase, popup_surface, probe, ring, row, spoken, tokens, word,
};

/// The replies to a message, folded into one line.
#[derive(Clone)]
pub struct ChatThread {
    count: usize,
    people: Vec<ChatPerson>,
    last: SharedString,
}

impl ChatThread {
    /// The number of replies, the people who wrote them with the latest first, and the time of the last reply.
    pub fn new(count: usize, people: impl IntoIterator<Item = ChatPerson>, last: impl Into<SharedString>) -> Self {
        Self {
            count,
            people: people.into_iter().take(3).collect(),
            last: last.into(),
        }
    }
}

/// What the app draws in a file's place, so wide at most.
type Player = (Pixels, Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>);

/// A file that comes with a message. It is a picture if it has one, a recording or a video in the app's player, or else
/// a card.
#[derive(Clone)]
pub struct ChatFile {
    id: SharedString,
    name: SharedString,
    detail: Option<SharedString>,
    picture: Option<ImageSource>,
    player: Option<Player>,
    drag: Option<DragData>,
    path: Option<PathBuf>,
}

impl ChatFile {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            detail: None,
            picture: None,
            player: None,
            drag: None,
            path: None,
        }
    }

    /// A short fact below the name on a card: `CSV, 2.1 MB`.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// A picture that shows in the message. A press shows it full screen.
    pub fn picture(mut self, picture: impl Into<Option<ImageSource>>) -> Self {
        self.picture = picture.into();
        self
    }

    /// A recording, in the app's player: the media crate's `AudioPlayer` as a card.
    pub fn audio<E: IntoElement>(self, player: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.played(px(320.0), player)
    }

    /// A video, in the app's player: the media crate's `VideoPlayer`.
    pub fn video<E: IntoElement>(self, player: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.played(px(384.0), player)
    }

    fn played<E: IntoElement>(mut self, width: Pixels, player: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.player = Some((width, Rc::new(move |window, cx| player(window, cx).into_any_element())));
        self
    }

    /// Lets the user drag a picture or a card to a place in the window that accepts `drag`. The user drags it with the
    /// pointer, or by its grip from the keyboard. A file in a player stays in its place.
    pub fn drag(mut self, drag: impl Into<Option<DragData>>) -> Self {
        self.drag = drag.into();
        self
    }

    /// The path of the file on this computer. If the user drags a picture or a card out of the window, the program
    /// where they drop it gets the file. The system must support such drags: macOS does, and Linux with Wayland does.
    pub fn path(mut self, path: impl Into<Option<PathBuf>>) -> Self {
        self.path = path.into();
        self
    }
}

/// The edit of a message in its place: the text as written, and the functions that save or cancel the edit.
#[derive(Clone)]
pub struct ChatEdit {
    text: SharedString,
    save: Hear<SharedString>,
    cancel: Rc<dyn Fn(&mut Window, &mut App)>,
}

impl ChatEdit {
    /// `save` is called with the text on Save or Enter, and never with an empty text. `cancel` is called on Cancel or
    /// Escape.
    pub fn new(
        text: impl Into<SharedString>,
        save: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
        cancel: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            text: text.into(),
            save: Rc::new(save),
            cancel: Rc::new(cancel),
        }
    }
}

/// One message. It has the author's square picture, the name and time on one line, and the body directly below. Then
/// come the files, the reactions and the line that opens the replies.
///
/// A message that comes soon after one of the same author is `continued`. It has no picture and no name, and its time
/// shows in the margin while the pointer is on the message. The actions of the message float at its top right while the
/// pointer is on it or it has the focus.
#[derive(IntoElement)]
pub struct ChatMessage {
    id: ElementId,
    author: SharedString,
    image: Option<ImageSource>,
    time: SharedString,
    time_title: Option<SharedString>,
    body: MarkdownView,
    continued: bool,
    edited: Option<Option<SharedString>>,
    highlighted: bool,
    reveal: bool,
    opens_author: Option<Press>,
    editing: Option<ChatEdit>,
    active: bool,
    files: Vec<ChatFile>,
    reactions: Vec<Reaction>,
    toggle: Option<Hear<SharedString>>,
    react: Option<Select>,
    bar: Option<ReactionBar>,
    thread: Option<ChatThread>,
    opens_thread: Option<Press>,
    reply: Option<Press>,
    menu: Vec<MenuItem>,
}

impl ChatMessage {
    /// `time` is the time as the conversation shows it: `09:42`.
    pub fn new(
        id: impl Into<ElementId>,
        author: impl Into<SharedString>,
        time: impl Into<SharedString>,
        body: MarkdownView,
    ) -> Self {
        Self {
            id: id.into(),
            author: author.into(),
            image: None,
            time: time.into(),
            time_title: None,
            body,
            continued: false,
            edited: None,
            highlighted: false,
            reveal: false,
            opens_author: None,
            editing: None,
            active: false,
            files: Vec::new(),
            reactions: Vec::new(),
            toggle: None,
            react: None,
            bar: None,
            thread: None,
            opens_thread: None,
            reply: None,
            menu: Vec::new(),
        }
    }

    /// The author's picture. It replaces their initials after it loads.
    pub fn image(mut self, image: impl Into<Option<ImageSource>>) -> Self {
        self.image = image.into();
        self
    }

    /// The full date and time, which shows while the pointer is on the time.
    pub fn time_title(mut self, words: impl Into<SharedString>) -> Self {
        self.time_title = Some(words.into());
        self
    }

    pub fn continued(mut self, continued: bool) -> Self {
        self.continued = continued;
        self
    }

    /// Shows after the last words that the message was edited. While the pointer is on it, the time of the edit shows.
    pub fn edited(mut self, when: impl Into<Option<SharedString>>) -> Self {
        self.edited = Some(when.into());
        self
    }

    /// Highlights the message, as the target of a link or of an open thread.
    pub fn highlighted(mut self, highlighted: bool) -> Self {
        self.highlighted = highlighted;
        self
    }

    /// Scrolls the message to the middle of its scroll area each time this becomes true, and highlights it while this
    /// is true. Use it for the message that a pin, a search or a link leads to.
    pub fn reveal(mut self, reveal: bool) -> Self {
        self.reveal = reveal;
        self
    }

    /// Makes the author's picture and name a button, such as one that opens the author's profile.
    pub fn on_author(mut self, open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.opens_author = Some(Rc::new(open));
        self
    }

    /// Replaces the body with a field that contains the text, with Cancel and Save.
    pub fn editing(mut self, edit: impl Into<Option<ChatEdit>>) -> Self {
        self.editing = edit.into();
        self
    }

    /// Shows the message as if the pointer is on it.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn files(mut self, files: impl IntoIterator<Item = ChatFile>) -> Self {
        self.files = files.into_iter().collect();
        self
    }

    pub fn reactions(mut self, reactions: impl IntoIterator<Item = Reaction>) -> Self {
        self.reactions = reactions.into_iter().collect();
        self
    }

    /// Called with the id of the reaction that the user presses, to add the user's own reaction or to remove it.
    pub fn on_toggle(mut self, toggle: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.toggle = Some(Rc::new(toggle));
        self
    }

    /// Adds the reaction bar, after the reactions and on top of the message. Called with the chosen emoji.
    pub fn on_react(mut self, react: impl Fn(&crate::PickedEmoji, &mut Window, &mut App) + 'static) -> Self {
        self.react = Some(Rc::new(react));
        self
    }

    /// The reaction bar with its options.
    pub fn reaction_bar(mut self, bar: ReactionBar) -> Self {
        self.bar = Some(bar);
        self
    }

    /// The replies to the message, which a press opens.
    pub fn thread(
        mut self,
        thread: Option<ChatThread>,
        open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.thread = thread;
        self.opens_thread = Some(Rc::new(open));
        self
    }

    /// Adds a button to reply in the thread of the message.
    pub fn on_reply(mut self, reply: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.reply = Some(Rc::new(reply));
        self
    }

    /// The other actions on the message, in the menu of the last button on top of it.
    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.menu = items.into_iter().collect();
        self
    }
}

/// What the pointer is on, and what is open over the message.
#[derive(Clone, Copy, Default, PartialEq)]
struct Near {
    row: bool,
    bar: bool,
    thread: bool,
    reacting: bool,
    menu: bool,
}

impl RenderOnce for ChatMessage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        window.with_id(self.id.clone(), |window| self.draw(window, cx))
    }
}

/// What sets one of the things a message is near.
fn sets(near: &Entity<Near>, set: fn(&mut Near, bool)) -> impl Fn(&bool, &mut Window, &mut App) + 'static + use<> {
    let near = near.clone();
    move |on, _, cx| {
        near.update(cx, |near, cx| {
            let was = *near;
            set(near, *on);
            if *near != was {
                cx.notify();
            }
        })
    }
}

impl ChatMessage {
    fn draw(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let muted = t.color("muted-foreground");
        let own = focus("message", window, cx).handle;
        let state = window.use_keyed_state("near", cx, |_, _| Near::default());
        let near = *state.read(cx);
        let lit = self.active || near.reacting || near.menu;
        let held = own.contains_focused(window, cx) && !own.is_focused(window) && window.last_input_was_keyboard();
        let pointed = near.row || near.bar;
        let shows = pointed || lit || held;
        let editing = self.editing.is_some();
        let offers = self.react.is_some() || self.reply.is_some() || !self.menu.is_empty();
        let bar = (shows && !editing && offers).then(|| self.hover_bar(&state, near, window, cx));
        if bar.is_none() && near.bar {
            state.update(cx, |near, _| near.bar = false);
        }
        let ground = match (self.highlighted || self.reveal, pointed) {
            (true, on) => Some(t.color_at("warning", if on { 0.15 } else { 0.10 })),
            (false, true) => Some(t.color("hover")),
            (false, false) => (lit || editing).then(|| t.color_at("muted", 0.4)),
        };

        let timed = |time: SharedString, title: Option<SharedString>, window: &mut Window, cx: &mut App| {
            let face = div().id("time").flex_none().whitespace_nowrap().tabular().child(time);
            match title {
                Some(title) => Tooltip::new(title)
                    .on("time", false, face, window, cx)
                    .into_any_element(),
                None => face.into_any_element(),
            }
        };
        let name = SharedString::from(format!("{}, {}", self.author, self.time));
        let gutter = if self.continued {
            let time = shows.then(|| timed(self.time.clone(), self.time_title.clone(), window, cx));
            let line = t.role(TextRole::Sm).line_height;
            div()
                .pt(px(2.0))
                .text_role(&t, TextRole::TwoXs)
                .line_height(px(line))
                .text_color(muted)
                .children(time)
                .into_any_element()
        } else {
            let face = PersonAvatar::new(self.author.clone())
                .image(self.image.take())
                .size(AvatarSize::Lg)
                .square();
            let face = div().id("face").mt(px(4.0)).flex_none().child(face);
            match self.opens_author.clone() {
                // the name after it is the same button for the keyboard and a screen reader
                Some(open) => face
                    .cursor_pointer()
                    .hover(|el| el.opacity(0.85))
                    .on_click(move |event, window, cx| open(event, window, cx))
                    .into_any_element(),
                None => face.into_any_element(),
            }
        };
        let head = (!self.continued).then(|| {
            let words = div()
                .min_w_0()
                .truncate()
                .text_role(&t, TextRole::Sm)
                .weight(&t, Weight::Semibold);
            let author = match self.opens_author.clone() {
                Some(open) => {
                    let (face, focus) = pressable("author", self.author.clone(), window, cx);
                    face.min_w_0()
                        .child(words.hover(|el| el.underline()).child(self.author.clone()))
                        .when(focus.visible, |el| {
                            el.child(ring(focus_outline(&t), t.radius("mini"), px(0.0)))
                        })
                        .on_click(move |event, window, cx| open(event, window, cx))
                        .into_any_element()
                }
                None => words.child(self.author.clone()).into_any_element(),
            };
            let time = timed(self.time.clone(), self.time_title.clone(), window, cx);
            row().min_w_0().items_baseline().gap(px(8.0)).child(author).child(
                div()
                    .flex_none()
                    .text_role(&t, TextRole::Xs)
                    .text_color(muted)
                    .child(time),
            )
        });
        let body = match self.editing.take() {
            Some(edit) => EditInPlace { edit }.into_any_element(),
            None => {
                let mut body = self.body.link_marks();
                if let Some(when) = self.edited.take() {
                    let title = when.map(|when| phrase(cx, "chatMessage.editedAt", &[("when", when.into())]));
                    body = body.ending(word(cx, "chatMessage.edited"), title);
                }
                body.into_any_element()
            }
        };
        let files = (!self.files.is_empty()).then(|| draw_files(std::mem::take(&mut self.files), &t, window, cx));
        let reactions = (!self.reactions.is_empty()).then(|| {
            let mut chips = ReactionChips::new("reactions", self.reactions.clone());
            if let Some(toggle) = self.toggle.clone() {
                chips = chips.on_toggle(move |id, window, cx| toggle(id, window, cx));
            }
            if let Some(react) = self.react.clone() {
                chips = chips.on_react(move |picked, window, cx| react(picked, window, cx));
            }
            if let Some(bar) = self.bar.clone() {
                chips = chips.bar(bar);
            }
            div().mt(px(6.0)).child(chips)
        });
        let thread = self.thread.take().map(|thread| {
            let open = self.opens_thread.take();
            thread_line(thread, open, &state, near.thread, window, cx)
        });
        let (over, under) = match self.continued {
            true => (t.density("chat-follow"), t.density("chat-follow")),
            false => (t.density("chat-gap"), t.density("chat-follow")),
        };
        div()
            .id(self.id)
            .role(Role::Article)
            .aria_label(name.clone())
            .track_focus(&own)
            .relative()
            .flex()
            .flex_none()
            .w_full()
            .min_w_0()
            .gap(px(10.0))
            .px(t.density("chat-inset"))
            .pt(over)
            .pb(under)
            .when_some(ground, |el, ground| el.bg(ground))
            .on_hover(sets(&state, |near, on| near.row = on))
            .child(probe(name))
            .children(self.reveal.then_some(Revealed))
            .child(div().flex().flex_none().w(px(36.0)).justify_center().child(gutter))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .children(head)
                    .child(body)
                    .children(files)
                    .children(reactions)
                    .children(thread),
            )
            .children(bar)
    }

    /// React, reply and the menu, over the message's top edge.
    fn hover_bar(
        &mut self,
        state: &Entity<Near>,
        near: Near,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let react = self.react.clone().map(|react| {
            let name = word(cx, "chatMessage.react");
            let mine = self.reactions.iter().filter(|one| one.mine).map(|one| one.id.clone());
            let bar = self.bar.clone().unwrap_or_else(|| ReactionBar::new("react"));
            let bar = bar
                .selected(mine)
                .on_react(move |picked, window, cx| react(picked, window, cx));
            ReactionPopover::new(bar)
                .place(Place::new(Side::Top, Align::End))
                .open(near.reacting)
                .on_open_change(sets(state, |near, on| near.reacting = on))
                .trigger(move |handle, _, _| {
                    IconButton::new("react-open", icons::SMILE_PLUS, name)
                        .size(ControlSize::Xs)
                        .menu(near.reacting)
                        .on_click(handle.toggles())
                })
        });
        let reply = self.reply.clone().map(|reply| {
            IconButton::new("reply", icons::MESSAGE_SQUARE_TEXT, word(cx, "chatMessage.reply"))
                .size(ControlSize::Xs)
                .on_click(move |event, window, cx| reply(event, window, cx))
        });
        let more = (!self.menu.is_empty()).then(|| {
            let name = word(cx, "chatMessage.more");
            Menu::new("more", std::mem::take(&mut self.menu))
                .align(Align::End)
                .min_width(px(192.0))
                .open(near.menu)
                .on_open_change(sets(state, |near, on| near.menu = on))
                .trigger(move |handle, _, _| {
                    IconButton::new("more-open", icons::ELLIPSIS, name)
                        .size(ControlSize::Xs)
                        .menu(near.menu)
                        .on_click(handle.toggles())
                })
        });
        // a box of no height holds its place at the message's top
        div()
            .absolute()
            .top(px(-14.0))
            .right(t.density("chat-inset"))
            .child(lifted(
                popup_surface(&t)
                    .id("bar")
                    .flex_row()
                    .items_center()
                    .occlude()
                    .gap(px(1.0))
                    .p(px(2.0))
                    .border_color(t.color("border"))
                    .text_color(t.color("muted-foreground"))
                    .on_hover(sets(state, |near, on| near.bar = on))
                    .children(react)
                    .children(reply)
                    .children(more),
            ))
    }
}

/// Brings the message around it to the middle of what scrolls it, once.
#[derive(IntoElement)]
struct Revealed;

impl RenderOnce for Revealed {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let done = window.use_keyed_state("revealed", cx, |_, _| false);
        let scroll = innermost::<ScrollHandle>(cx);
        let follows = innermost::<Follows>(cx);
        gpui::canvas(
            move |bounds, window, cx| {
                if *done.read(cx) {
                    return;
                }
                done.update(cx, |done, _| *done = true);
                let Some(scroll) = scroll else { return };
                if let Some(follows) = follows {
                    follows.0.set(false);
                }
                let by = bounds.center().y - scroll.bounds().center().y;
                let at = scroll.offset();
                let to = (at.y - by).clamp(-scroll.max_offset().y, px(0.0));
                scroll.set_offset(point(at.x, to));
                window.defer(cx, |window, _| window.refresh());
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }
}

fn draw_files(files: Vec<ChatFile>, t: &crate::Tokens, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let pictures: Vec<LightboxImage> = files
        .iter()
        .filter(|file| file.player.is_none())
        .filter_map(|file| Some(LightboxImage::new(file.picture.clone()?, file.name.clone())))
        .collect();
    let mut at = 0;
    let files = files.into_iter().map(|mut file| -> AnyElement {
        if let Some((width, player)) = file.player.take() {
            let player = window.with_id(file.id.clone(), |window| player(window, cx));
            return div()
                .id(file.id)
                .role(Role::Group)
                .aria_label(file.name)
                .w(width)
                .max_w_full()
                .child(player)
                .into_any_element();
        }
        let carried = Carried::of(&file, window, cx);
        let shown = match file.picture {
            Some(picture) => {
                at += 1;
                let shown = ImageLightbox::new(file.id.clone(), picture, file.name)
                    .images(pictures.clone(), at - 1)
                    .framed(size(px(384.0), px(240.0)));
                let Some(carried) = carried else {
                    return shown.into_any_element();
                };
                let grip = carried.grip(cx).map(|grip| {
                    let grip = grip.ground(t.color("secondary"));
                    div().absolute().top(px(6.0)).right(px(6.0)).child(grip)
                });
                return carried.around(div().child(shown).children(grip));
            }
            None => file_card(&file, t),
        };
        match carried {
            Some(carried) => {
                let grip = carried.grip(cx);
                carried.around(shown.children(grip.map(|grip| div().flex_none().mr(px(-6.0)).child(grip))))
            }
            None => shown.id(file.id).into_any_element(),
        }
    });
    let files: Vec<AnyElement> = files.collect();
    row().mt(px(6.0)).items_start().flex_wrap().gap(px(8.0)).children(files)
}

fn file_card(file: &ChatFile, t: &crate::Tokens) -> gpui::Div {
    row()
        .w(px(288.0))
        .max_w_full()
        .gap(px(12.0))
        .px(px(12.0))
        .py(px(8.0))
        .corner(t, "surface")
        .border_1()
        .border_color(t.color("border"))
        .bg(t.color("card"))
        .child(
            row()
                .flex_none()
                .justify_center()
                .size(px(36.0))
                .rounded(t.length("radius-md"))
                .bg(t.color_at("primary", 0.15))
                .child(icons::FILE_TEXT.size(px(18.0)).ink(t.color("primary-ink"))),
        )
        .child(
            col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_role(t, TextRole::Sm)
                        .weight(t, Weight::Medium)
                        .child(file.name.clone()),
                )
                .children(file.detail.clone().map(|detail| {
                    div()
                        .truncate()
                        .text_role(t, TextRole::Xs)
                        .text_color(t.color("muted-foreground"))
                        .child(detail)
                })),
        )
}

/// A file that can be dragged: to a place in the window, out of it, or both.
struct Carried {
    id: SharedString,
    name: SharedString,
    data: DragData,
    /// Whether a place in the window may take it.
    inside: bool,
    path: Option<PathBuf>,
    group: SharedString,
    lifted: Entity<bool>,
    away: bool,
}

impl Carried {
    fn of(file: &ChatFile, window: &mut Window, cx: &mut App) -> Option<Self> {
        let inside = file.drag.is_some();
        let own = || DragData::new("chat-file", file.id.clone(), file.name.clone()).icon(icons::FILE_TEXT);
        let data = file.drag.clone().or_else(|| file.path.is_some().then(own))?;
        let lifted = window.use_keyed_state((ElementId::from(file.id.clone()), "lifted"), cx, |_, _| false);
        let away = *lifted.read(cx) && cx.has_active_drag();
        if *lifted.read(cx) && !away {
            lifted.update(cx, |lifted, _| *lifted = false);
        }
        Some(Self {
            id: file.id.clone(),
            name: file.name.clone(),
            data,
            inside,
            path: file.path.clone(),
            group: format!("chat-file/{}", file.id).into(),
            lifted,
            away,
        })
    }

    /// What the keyboard picks it up by, where there is somewhere to bring it.
    fn grip(&self, cx: &App) -> Option<DragGrip> {
        let name = phrase(cx, "chatMessage.dragFile", &[("name", (&self.name).into())]);
        let (id, lifted) = ((ElementId::from(self.id.clone()), "grip"), self.lifted.clone());
        self.inside.then(|| {
            DragGrip::new(id, name, self.data.clone())
                .on_hover(self.group.clone())
                .on_lift(move |_, _, cx| lifted.update(cx, |lifted, _| *lifted = true))
                .file(self.path.clone())
        })
    }

    fn around(self, el: gpui::Div) -> AnyElement {
        let (lifted, path) = (self.lifted, self.path);
        el.id(self.id)
            .relative()
            .group(self.group)
            .when(self.away, |el| el.opacity(0.4))
            .on_drag(self.data, move |data, offset, window, cx| {
                lifted.update(cx, |lifted, _| *lifted = true);
                DragPreview::new(data, offset, window, cx)
            })
            .when_some(path, gives_file)
            .into_any_element()
    }
}

fn thread_line(
    thread: ChatThread,
    open: Option<Press>,
    state: &Entity<Near>,
    pointed: bool,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let muted = t.color("muted-foreground");
    let replies = phrase(cx, "chatMessage.replies", &[("count", thread.count.into())]);
    let last = phrase(cx, "chatMessage.lastReply", &[("when", (&thread.last).into())]);
    let name = SharedString::from(format!("{replies}, {last}"));
    let (face, focus) = pressable("thread", name, window, cx);
    let on = pointed || focus.visible;
    let radius = t.length("radius-md");
    let words = if on { word(cx, "chatMessage.viewThread") } else { last };
    let edge = if pointed {
        t.color("border")
    } else {
        gpui::transparent_black()
    };
    div().flex().w_full().min_w_0().child(
        face.flex()
            .items_center()
            .min_w_0()
            .max_w_full()
            .when(!t.phone, |el| el.w_full().max_w(px(448.0)))
            .mt(px(4.0))
            .ml(px(-4.0))
            .gap(px(8.0))
            .px(px(4.0))
            .py(px(2.0))
            .rounded(radius)
            .border_1()
            .border_color(edge)
            .when(pointed, |el| el.bg(t.color("background")))
            .text_role(&t, TextRole::Xs)
            .child(
                row()
                    .flex_none()
                    .gap(px(2.0))
                    .children(thread.people.into_iter().map(ChatPerson::face)),
            )
            .child(
                div()
                    .flex_none()
                    .weight(&t, Weight::Semibold)
                    .text_color(t.color("primary-ink"))
                    .when(pointed, |el| el.underline())
                    .child(replies),
            )
            .child(div().min_w_0().truncate().text_color(muted).child(words))
            .when(on, |el| {
                el.child(div().flex_1())
                    .child(icons::CHEVRON_RIGHT.size(px(14.0)).ink(muted))
            })
            .when(focus.visible, |el| el.child(ring(focus_outline(&t), radius, px(1.0))))
            .on_hover(sets(state, |near, on| near.thread = on))
            .on_click(move |event, window, cx| {
                if let Some(open) = &open {
                    open(event, window, cx);
                }
            }),
    )
}

/// The editor in a message's body's place: the text in a field that grows with it, the caret at its
/// end, and the two buttons under it.
#[derive(IntoElement)]
struct EditInPlace {
    edit: ChatEdit,
}

struct Draft {
    area: Entity<TextareaState>,
    _heard: Subscription,
}

/// The most lines the field grows to.
const LINES: usize = 11;

impl RenderOnce for EditInPlace {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let ChatEdit { text, save, cancel } = self.edit;
        let draft = window.use_keyed_state("edit", cx, |window, cx| {
            let end = text.len();
            let area = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, LINES).default_value(text));
            area.update(cx, |area, cx| area.set_selected_range(end..end, cx));
            // at once: what opened it is drawn no more, and deferred, whoever keeps its focus would win
            area.focus_handle(cx).focus(window, cx);
            Draft {
                _heard: cx.subscribe(&area, |_, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                }),
                area,
            }
        });
        let area = draft.read(cx).area.clone();
        let empty = area.read(cx).value().trim().is_empty();
        let keep = {
            let area = area.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let text = area.read(cx).value();
                if !text.trim().is_empty() {
                    save(&text, window, cx);
                }
            })
        };
        let (enter, drop) = (keep.clone(), cancel.clone());
        let typing = area.clone();
        col()
            .mt(px(2.0))
            .gap(px(6.0))
            .child(
                div()
                    .w_full()
                    .capture_action(move |key: &Enter, window, cx| {
                        if !key.shift && !typing.read(cx).is_composing() {
                            cx.stop_propagation();
                            enter(window, cx);
                        }
                    })
                    .capture_action(move |_: &Escape, window, cx| {
                        cx.stop_propagation();
                        drop(window, cx);
                    })
                    .child(
                        TextField::area(&area, word(cx, "chatMessage.editLabel"))
                            .hide_label()
                            .rows(1)
                            .max_rows(LINES),
                    ),
            )
            .child(
                row()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .text_role(&t, TextRole::Xs)
                            .text_color(t.color("muted-foreground"))
                            .child(word(cx, "chatMessage.editKeys")),
                    )
                    .child(
                        Button::new("cancel", word(cx, "chatMessage.cancelEdit"))
                            .outline()
                            .size(ControlSize::Sm)
                            .on_click(move |_, window, cx| cancel(window, cx)),
                    )
                    .child(
                        Button::new("save", word(cx, "chatMessage.saveEdit"))
                            .size(ControlSize::Sm)
                            .disabled(empty)
                            .on_click(move |_, window, cx| keep(window, cx)),
                    ),
            )
    }
}

/// One day of a conversation: its date on a horizontal line, then its messages. The date stays in view while the day
/// scrolls.
#[derive(IntoElement)]
pub struct ChatDay {
    label: SharedString,
    children: Vec<AnyElement>,
}

impl ChatDay {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            children: Vec::new(),
        }
    }
}

impl ParentElement for ChatDay {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for ChatDay {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let ground = t.color("background");
        let inset = t.density("chat-inset");
        let tall = px(40.0);
        let strip = row()
            .relative()
            .w_full()
            .h(tall)
            .justify_center()
            .bg(ground)
            .child(
                div()
                    .absolute()
                    .left(inset)
                    .right(inset)
                    .top(tall / 2.0)
                    .h(px(1.0))
                    .bg(t.color("border")),
            )
            .child(
                row()
                    .id("day")
                    .role(Role::Splitter)
                    .aria_label(self.label.clone())
                    .relative()
                    .h(px(24.0))
                    .px(px(12.0))
                    .corner(&t, "control")
                    .border_1()
                    .border_color(t.color("border"))
                    .bg(ground)
                    .elevation(&t, "surface")
                    .text_role(&t, TextRole::Xs)
                    .weight(&t, Weight::Semibold)
                    .whitespace_nowrap()
                    .child(self.label),
            );
        div().flex_none().w_full().pt(px(4.0)).child(
            col()
                .relative()
                .w_full()
                .pt(tall)
                .children(self.children)
                .child(sticky(strip)),
        )
    }
}

/// The place where the unread messages begin: a horizontal line in the critical color, with the word at its end.
#[derive(IntoElement, Default)]
pub struct ChatNewDivider {
    label: Option<SharedString>,
}

impl ChatNewDivider {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl RenderOnce for ChatNewDivider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let label = self.label.unwrap_or_else(|| word(cx, "chatNewDivider.label"));
        let inset = t.density("chat-inset");
        row()
            .id("new")
            .role(Role::Splitter)
            .aria_label(label.clone())
            .relative()
            .flex_none()
            .w_full()
            .h(px(16.0))
            .justify_end()
            .px(inset)
            .child(
                div()
                    .absolute()
                    .left(inset)
                    .right(inset)
                    .top(px(8.0))
                    .h(px(1.0))
                    .bg(t.color_at("critical", 0.7)),
            )
            .child(
                div()
                    .relative()
                    .pl(px(6.0))
                    .bg(t.color("background"))
                    .text_role(&t, TextRole::TwoXs)
                    .weight(&t, Weight::Semibold)
                    .text_color(t.color("critical-ink"))
                    .child(label),
            )
    }
}

/// Shows who writes now, below the conversation.
#[derive(IntoElement)]
pub struct ChatTyping {
    words: SharedString,
}

impl ChatTyping {
    pub fn new(words: impl Into<SharedString>) -> Self {
        Self { words: words.into() }
    }
}

impl RenderOnce for ChatTyping {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let muted = t.color("muted-foreground");
        let dots = (0..3).map(|_| div().size(px(4.0)).rounded_full().bg(muted));
        row()
            .flex_none()
            .w_full()
            .min_w_0()
            .h(px(20.0))
            .gap(px(6.0))
            .px(t.density("chat-inset"))
            .text_role(&t, TextRole::Xs)
            .text_color(muted)
            .child(row().flex_none().gap(px(2.0)).children(dots))
            .child(spoken("typing", self.words.clone()).around(div().min_w_0().truncate().child(self.words)))
    }
}
