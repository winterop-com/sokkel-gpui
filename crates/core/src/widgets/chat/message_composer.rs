//! Message composer (sokkel-design `parts/message-composer`): the field where the user writes a message to people.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Entity, ExternalPaths, MouseButton, Pixels, Role, SharedString,
    Stateful, Window, div, img, prelude::*, px,
};

use super::writing::{
    Act, ComposerMentions, ComposerState, Hear, Press, Take, bringing, picks, sorted, suggestions, writing,
};
use crate::{
    Align, BroughtFile, Checkbox, ControlSize, EmojiPicker, EmojiPickerPopover, Focus, Icon, IconButton, MarkdownView,
    Menu, MenuItem, PaintExt, Place, PopoverHandle, Segment, Segmented, Side, TextExt, TextRole, TextSpec, Tokens,
    Tooltip, Weight, col, icons, own_width, pressable, probe, ring, row, scroll_area, tokens, word,
};

/// A formatting the toolbar offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Bold,
    Italic,
    Underline,
    Strike,
    Link,
    Ordered,
    Bullets,
    Code,
    CodeBlock,
}

/// The toolbar's groups, in order: the text's look, links and lists, code.
const GROUPS: [&[Format]; 3] = [
    &[Format::Bold, Format::Italic, Format::Underline, Format::Strike],
    &[Format::Link, Format::Ordered, Format::Bullets],
    &[Format::Code, Format::CodeBlock],
];

impl Format {
    /// The markdown put before and after the selection; a code block has its own fence.
    fn marks(self) -> (&'static str, &'static str) {
        match self {
            Self::Bold => ("**", "**"),
            Self::Italic => ("_", "_"),
            Self::Underline => ("__", "__"),
            Self::Strike => ("~~", "~~"),
            Self::Link => ("[", "](https://)"),
            Self::Ordered => ("1. ", ""),
            Self::Bullets => ("- ", ""),
            Self::Code => ("`", "`"),
            Self::CodeBlock => ("```\n", "\n```"),
        }
    }

    fn look(self) -> (&'static str, Icon) {
        match self {
            Self::Bold => ("bold", icons::BOLD),
            Self::Italic => ("italic", icons::ITALIC),
            Self::Underline => ("underline", icons::UNDERLINE),
            Self::Strike => ("strike", icons::STRIKETHROUGH),
            Self::Link => ("link", icons::LINK),
            Self::Ordered => ("ordered", icons::LIST_ORDERED),
            Self::Bullets => ("bullets", icons::LIST),
            Self::Code => ("code", icons::CODE),
            Self::CodeBlock => ("codeBlock", icons::SQUARE_CODE),
        }
    }

    fn label(self, cx: &App) -> SharedString {
        word(cx, &format!("messageComposer.format.{}", self.look().0))
    }
}

/// A language in the code block menu: the name for its fence and the words in the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FenceLanguage {
    pub id: SharedString,
    pub label: SharedString,
}

/// The languages that the code block menu lists after Plain text, if the app gives none of its own.
pub fn fence_languages() -> Vec<FenceLanguage> {
    [
        ("json", "JSON"),
        ("yaml", "YAML"),
        ("sql", "SQL"),
        ("jq", "jq"),
        ("bash", "Shell"),
        ("typescript", "TypeScript"),
        ("python", "Python"),
        ("mermaid", "Mermaid"),
        ("javascript", "JavaScript"),
        ("tsx", "TSX"),
        ("jsx", "JSX"),
        ("html", "HTML"),
        ("css", "CSS"),
        ("markdown", "Markdown"),
        ("diff", "Diff"),
    ]
    .map(|(id, label)| FenceLanguage {
        id: id.into(),
        label: label.into(),
    })
    .into()
}

/// What a fence for `language` puts before and after the selection, so that it stands on lines of
/// its own.
fn fence(text: &str, range: &Range<usize>, language: &str) -> (String, String) {
    let (before, after) = (&text[..range.start], &text[range.end..]);
    let lead = if before.is_empty() || before.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let tail = if after.is_empty() || after.starts_with('\n') {
        ""
    } else {
        "\n"
    };
    (format!("{lead}```{language}\n"), format!("\n```{tail}"))
}

const ACTION: Pixels = px(28.0);
/// Between the pieces of the toolbar and of the row under the text.
const GAP: Pixels = px(2.0);

/// How many groups a toolbar `room` wide shows, the rest behind More: a rule and its margins, 9,
/// stand before every group but the first.
fn fit_groups(room: Pixels) -> usize {
    let rule = px(9.0) + GAP;
    let width = |at: usize| {
        let buttons = GROUPS[at].len() as f32;
        ACTION * buttons + GAP * (buttons - 1.0) + if at > 0 { rule } else { px(0.0) }
    };
    let more = rule + ACTION;
    let all = |count: usize| (0..count).fold(px(0.0), |used, at| used + width(at) + GAP) - GAP;
    if all(GROUPS.len()) <= room {
        return GROUPS.len();
    }
    (0..GROUPS.len())
        .rev()
        .find(|count| *count == 0 || all(*count) + GAP + more <= room)
        .unwrap_or(0)
}

/// Whether a composer shows the text that the user writes or a preview of the message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MessageComposerMode {
    #[default]
    Write,
    Preview,
}

/// A time in the send menu, such as "Tomorrow" with "09:00" as its detail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageSchedule {
    id: SharedString,
    label: SharedString,
    detail: Option<SharedString>,
}

impl MessageSchedule {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            detail: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// A button in the rows of a message composer, with the look of the composer's own buttons. Use it for more actions
/// after the mention button.
#[derive(IntoElement)]
pub struct MessageComposerAction {
    id: ElementId,
    icon: Icon,
    label: SharedString,
    pressed: Option<bool>,
    open: Option<bool>,
    disabled: bool,
    click: Option<Press>,
}

impl MessageComposerAction {
    pub fn new(id: impl Into<ElementId>, icon: Icon, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            pressed: None,
            open: None,
            disabled: false,
            click: None,
        }
    }

    /// On or off, for a button that toggles.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    /// The button opens a menu. `open` tells if the menu is open now.
    pub fn menu(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(mut self, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(click));
        self
    }
}

/// A round button of the composer's own paints: `piece` in each state, its corners, its label as
/// its tooltip. The caller gives its width.
fn button(
    id: impl Into<ElementId>,
    piece: &str,
    label: &SharedString,
    disabled: bool,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> (Stateful<Div>, Focus) {
    let paint = |state: &str| t.paint(&format!("message-composer.base.{state}.{piece}"));
    let (rest, hover) = (paint("rest"), paint("hover"));
    let (face, focus) = pressable(id, label.clone(), window, cx);
    let face = face
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .h(ACTION)
        .rounded(ACTION / 2.0)
        .paint(rest)
        .when(disabled, |el| el.cursor_not_allowed())
        .when(!disabled, |el| el.hover(move |el| el.paint(hover)));
    (face, focus)
}

fn focus_ring(piece: &str, focus: &Focus, joined: Option<Side>, t: &Tokens) -> Option<Div> {
    let outline = t.paint(&format!("message-composer.base.focus.{piece}")).outline?;
    let line = ring(outline, ACTION / 2.0, px(0.0));
    focus.visible.then(|| match joined {
        Some(Side::Left) => line.rounded_l(px(0.0)),
        Some(_) => line.rounded_r(px(0.0)),
        None => line,
    })
}

impl RenderOnce for MessageComposerAction {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str| t.paint(&format!("message-composer.base.{state}.action"));
        let (face, focus) = button(self.id.clone(), "action", &self.label, self.disabled, &t, window, cx);
        let open = self.open == Some(true);
        let click = self.click.filter(|_| !self.disabled);
        let face = face
            .w(ACTION)
            .when_some(self.pressed, |el, on| el.aria_toggled(on.into()))
            .when_some(self.open, |el, open| el.aria_expanded(open))
            .when(self.pressed == Some(true), |el| el.paint(paint("pressed")))
            .when(open, |el| el.paint(paint("open")))
            .when_some(paint("disabled").opacity.filter(|_| self.disabled), |el, faded| {
                el.opacity(faded)
            })
            .child(self.icon.size(px(16.0)))
            .children(focus_ring("action", &focus, None, &t))
            .when_some(click, |el, click| {
                el.on_click(move |event, window, cx| click(event, window, cx))
            });
        Tooltip::new(self.label).on(self.id, focus.visible && !open, face, window, cx)
    }
}

/// The content that a message composer sends: the text as written and its files.
#[derive(Clone, Debug, PartialEq)]
pub struct MessageDraft {
    pub text: SharedString,
    pub files: Vec<BroughtFile>,
}

/// The field for a message to people. The app keeps the text and the files to send in a [`ComposerState`], and empties
/// it after it sends a message.
#[derive(IntoElement)]
pub struct MessageComposer {
    state: Entity<ComposerState>,
    placeholder: Option<SharedString>,
    disabled: bool,
    formatting: bool,
    preview: bool,
    math: bool,
    mode: Option<MessageComposerMode>,
    default_mode: MessageComposerMode,
    languages: Vec<FenceLanguage>,
    code_menu: bool,
    holds: bool,
    accept: Vec<SharedString>,
    emoji: Option<EmojiPicker>,
    mentions: Option<ComposerMentions>,
    actions: Vec<AnyElement>,
    schedule: Option<(Vec<MessageSchedule>, Hear<SharedString>)>,
    also: Option<(SharedString, bool, Hear<bool>)>,
    change: Option<Hear<SharedString>>,
    files_change: Option<Hear<[BroughtFile]>>,
    refuse: Option<Hear<[BroughtFile]>>,
    pick_error: Option<Hear<SharedString>>,
    mode_change: Option<Hear<MessageComposerMode>>,
    send: Option<Hear<MessageDraft>>,
    add: Option<Press>,
    on_emoji: Option<Press>,
    on_mention: Option<Press>,
    more: Option<Press>,
    later: Option<Press>,
}

impl MessageComposer {
    pub fn new(state: &Entity<ComposerState>) -> Self {
        Self {
            state: state.clone(),
            placeholder: None,
            disabled: false,
            formatting: true,
            preview: true,
            math: true,
            mode: None,
            default_mode: MessageComposerMode::Write,
            languages: fence_languages(),
            code_menu: false,
            holds: false,
            accept: Vec::new(),
            emoji: None,
            mentions: None,
            actions: Vec::new(),
            schedule: None,
            also: None,
            change: None,
            files_change: None,
            refuse: None,
            pick_error: None,
            mode_change: None,
            send: None,
            add: None,
            on_emoji: None,
            on_mention: None,
            more: None,
            later: None,
        }
    }

    /// The text in the empty field. The default is "Message".
    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Whether the formatting toolbar shows at the start. The default is true.
    pub fn default_formatting(mut self, shown: bool) -> Self {
        self.formatting = shown;
        self
    }

    /// Whether the toolbar has Write and Preview. The default is true.
    pub fn preview(mut self, preview: bool) -> Self {
        self.preview = preview;
        self
    }

    /// Whether a `$` can start math. If this is false, every `$` in a message is a dollar sign.
    pub fn math(mut self, math: bool) -> Self {
        self.math = math;
        self
    }

    /// The mode that shows, when the app controls it.
    pub fn mode(mut self, mode: impl Into<Option<MessageComposerMode>>) -> Self {
        self.mode = mode.into();
        self
    }

    pub fn default_mode(mut self, mode: MessageComposerMode) -> Self {
        self.default_mode = mode;
        self
    }

    /// The languages the code block menu lists after Plain text.
    pub fn code_languages(mut self, languages: impl IntoIterator<Item = FenceLanguage>) -> Self {
        self.languages = languages.into_iter().collect();
        self
    }

    /// Opens the code block menu at the start.
    pub fn default_code_menu_open(mut self, open: bool) -> Self {
        self.code_menu = open;
        self
    }

    /// Keeps files until the user sends them. The add button opens the system's file picker, and pasted or dropped
    /// files join the others.
    pub fn hold_files(mut self) -> Self {
        self.holds = true;
        self
    }

    /// The files that the composer accepts, by ending (`.csv`), type or family (`image/*`). Without it, the composer
    /// accepts every file.
    pub fn accept<S: Into<SharedString>>(mut self, accept: impl IntoIterator<Item = S>) -> Self {
        self.accept = accept.into_iter().map(Into::into).collect();
        self
    }

    /// Adds the emoji button, which opens `picker`. The chosen emoji goes in at the caret.
    pub fn emoji(mut self, picker: EmojiPicker) -> Self {
        self.emoji = Some(picker);
        self
    }

    /// Suggests people at the caret when the user types an `@` or presses the mention button.
    pub fn mentions(mut self, mentions: ComposerMentions) -> Self {
        self.mentions = Some(mentions);
        self
    }

    /// One more button after the mention button, such as a [`MessageComposerAction`].
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// The times in a menu beside Send. `choose` is called with the id of the chosen time.
    pub fn schedule(
        mut self,
        times: impl IntoIterator<Item = MessageSchedule>,
        choose: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.schedule = Some((times.into_iter().collect(), Rc::new(choose)));
        self
    }

    /// Another place for a reply in a thread, such as "#deploys", and whether the reply also goes there.
    pub fn also_send(
        mut self,
        to: impl Into<SharedString>,
        checked: bool,
        change: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.also = Some((to.into(), checked, Rc::new(change)));
        self
    }

    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Called with the files of the composer when the user adds or removes one. A send removes them all.
    pub fn on_files_change(mut self, change: impl Fn(&[BroughtFile], &mut Window, &mut App) + 'static) -> Self {
        self.files_change = Some(Rc::new(change));
        self
    }

    pub fn on_mode_change(mut self, change: impl Fn(&MessageComposerMode, &mut Window, &mut App) + 'static) -> Self {
        self.mode_change = Some(Rc::new(change));
        self
    }

    /// Called with the files that `accept` does not allow, so that the app can tell the user why.
    pub fn on_refuse(mut self, refuse: impl Fn(&[BroughtFile], &mut Window, &mut App) + 'static) -> Self {
        self.refuse = Some(Rc::new(refuse));
        self
    }

    /// Called with the reason when the system's file picker does not open.
    pub fn on_pick_error(mut self, failed: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.pick_error = Some(Rc::new(failed));
        self
    }

    pub fn on_send(mut self, send: impl Fn(&MessageDraft, &mut Window, &mut App) + 'static) -> Self {
        self.send = Some(Rc::new(send));
        self
    }

    /// Adds the add button, for an app that handles the press itself. To let the composer pick files, use
    /// [`MessageComposer::hold_files`] instead.
    pub fn on_add(mut self, add: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.add = Some(Rc::new(add));
        self
    }

    /// Adds the emoji button, for an app that handles the press itself.
    pub fn on_emoji(mut self, emoji: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_emoji = Some(Rc::new(emoji));
        self
    }

    /// Adds the mention button, for an app that handles the press itself.
    pub fn on_mention(mut self, mention: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_mention = Some(Rc::new(mention));
        self
    }

    /// Adds More after the actions.
    pub fn on_more(mut self, more: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.more = Some(Rc::new(more));
        self
    }

    /// Adds a choice for a time of the person's own. It is the last entry of the send menu, or without a schedule, the
    /// chevron beside Send itself.
    pub fn on_send_later(mut self, later: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.later = Some(Rc::new(later));
        self
    }
}

impl RenderOnce for MessageComposer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ("message-composer", self.state.entity_id());
        window.with_id(id, |window| self.drawn(window, cx))
    }
}

impl MessageComposer {
    fn drawn(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let state = self.state.clone();
        let disabled = self.disabled;
        let placeholder = self
            .placeholder
            .take()
            .unwrap_or_else(|| word(cx, "messageComposer.placeholder"));
        let mentions = self.mentions.clone();
        let change = self.change.take();
        state.update(cx, |state, cx| {
            state.dress((placeholder.clone(), 9), mentions, change, window, cx);
            state.area().update(cx, |area, cx| area.set_disabled(disabled, cx));
        });
        let formatting = window.use_keyed_state("formatting", cx, |_, _| self.formatting);
        let own_mode = window.use_keyed_state("mode", cx, |_, _| self.default_mode);
        let (wide, ruler) = own_width("box", window, cx);
        let mode = if self.preview {
            self.mode.unwrap_or(*own_mode.read(cx))
        } else {
            MessageComposerMode::Write
        };
        let previewing = mode == MessageComposerMode::Preview;
        let shut = disabled || previewing;
        let set_mode: Hear<MessageComposerMode> = {
            let (state, change) = (state.clone(), self.mode_change.take());
            Rc::new(move |next, window, cx| {
                if *next == mode {
                    return;
                }
                own_mode.update(cx, |own, cx| {
                    *own = *next;
                    cx.notify();
                });
                if let Some(change) = &change {
                    change(next, window, cx);
                }
                if *next == MessageComposerMode::Write {
                    // back to the text, its selection where it was
                    let area = state.read(cx).area().clone();
                    window.defer(cx, move |window, cx| area.update(cx, |area, cx| area.focus(window, cx)));
                }
            })
        };

        let text = state.read(cx).text(cx);
        let blank = text.trim().is_empty();
        let empty = blank && state.read(cx).files().is_empty();
        let set_files: Take = {
            let (state, change) = (state.clone(), self.files_change.take());
            Rc::new(move |files, window, cx| {
                state.update(cx, |state, cx| state.set_files(files.iter().cloned(), cx));
                if let Some(change) = &change {
                    change(&files, window, cx);
                }
            })
        };
        let take = (self.holds && !disabled).then(|| {
            let (state, set) = (state.clone(), set_files.clone());
            let hold: Take = Rc::new(move |files, window, cx| {
                let mut held = state.read(cx).files().to_vec();
                for file in files {
                    if !held.contains(&file) {
                        held.push(file);
                    }
                }
                set(held, window, cx);
            });
            sorted(std::mem::take(&mut self.accept), self.refuse.take(), hold)
        });
        let takes = take.is_some();
        let send: Act = {
            let (state, send) = (state.clone(), self.send.take());
            let (set_files, set_mode) = (set_files.clone(), set_mode.clone());
            Rc::new(move |window, cx| {
                if empty || disabled {
                    return;
                }
                let draft = MessageDraft {
                    text: state.read(cx).text(cx),
                    files: state.read(cx).files().to_vec(),
                };
                if let Some(send) = &send {
                    send(&draft, window, cx);
                }
                if !draft.files.is_empty() {
                    set_files(Vec::new(), window, cx);
                }
                set_mode(&MessageComposerMode::Write, window, cx);
            })
        };

        let toolbar = formatting
            .read(cx)
            .then(|| self.toolbar(wide, mode, set_mode.clone(), window, cx));
        let body = if previewing {
            self.message(&text, window, cx).into_any_element()
        } else {
            let list = wide.and_then(|wide| suggestions(&state, (px(12.0), wide), &t, window, cx));
            let spec = TextSpec {
                line_height: 24.0,
                ..t.typed(TextRole::Body)
            };
            div()
                .flex_none()
                .min_h(px(40.0))
                .px(px(12.0))
                .py(px(8.0))
                .text_spec(&t, spec)
                .child(
                    writing(div().relative(), &state, send.clone(), &t, window, cx)
                        .child(probe(placeholder.clone()))
                        .children(list),
                )
                .into_any_element()
        };
        let held = self.held(set_files, &t, cx);
        let also = self.also.take().map(|also| also_send(also, &t, cx));
        let foot = self.foot(empty, shut, formatting, set_mode, take.clone(), send, window, cx);

        let within = state.read(cx).frame().contains_focused(window, cx);
        let paint = t.paint(if within {
            "message-composer.base.within.box"
        } else {
            "message-composer.base.rest.box"
        });
        let over = t.paint("message-composer.base.over.box");
        let radius = t.radius("composer");
        let pressed = state.clone();
        let frame = col()
            .id(("composer", state.entity_id()))
            .relative()
            .w_full()
            .min_w_0()
            .rounded(radius)
            .border_1()
            .paint(paint)
            .text_role(&t, TextRole::Body)
            .when(disabled, |el| el.opacity(0.6))
            .when(takes, |el| {
                el.drag_over::<ExternalPaths>(move |el, _, _, _| el.paint(over))
            })
            .track_focus(state.read(cx).frame())
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                // a press between the controls is a press on the text
                let on_frame = pressed.read(cx).frame().is_focused(window);
                if (on_frame || !window.default_prevented()) && !previewing {
                    let area = pressed.read(cx).area().clone();
                    area.update(cx, |area, cx| area.focus(window, cx));
                    window.prevent_default();
                }
            })
            .child(ruler)
            .children(toolbar)
            .child(body)
            .children(held)
            .children(also)
            .child(foot);
        bringing(frame, true, take)
    }

    /// Bold to code block, as many groups as fit, and Write or Preview at the end.
    fn toolbar(
        &self,
        wide: Option<Pixels>,
        mode: MessageComposerMode,
        set_mode: Hear<MessageComposerMode>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let previewing = mode == MessageComposerMode::Preview;
        let shut = self.disabled || previewing;
        let (room, ruler) = own_width("toolbar", window, cx);
        let fits = room.map_or(GROUPS.len(), |room| fit_groups(room - GAP * 2.0));
        let rule = t
            .paint("message-composer.base.rest.groupRule")
            .ground
            .unwrap_or(t.color("border"));
        let rule = move || div().flex_none().mx(px(4.0)).w(px(1.0)).h(px(16.0)).bg(rule);
        let mut groups = Vec::new();
        for (at, group) in GROUPS[..fits].iter().enumerate() {
            let buttons: Vec<_> = group
                .iter()
                .map(|format| {
                    let (id, icon) = format.look();
                    let action = MessageComposerAction::new(id, icon, format.label(cx)).disabled(shut);
                    if *format == Format::CodeBlock {
                        let menu = Menu::new("code-block", self.languages(cx))
                            .place(Place::new(Side::Top, Align::Start))
                            .min_width(px(208.0))
                            .default_open(self.code_menu);
                        return opens(menu, action, shut).into_any_element();
                    }
                    let puts = self.puts(*format);
                    action
                        .on_click(move |_, window, cx| puts(window, cx))
                        .into_any_element()
                })
                .collect();
            let group = row().flex_none().gap(GAP);
            groups.push(group.when(at > 0, |el| el.child(rule())).children(buttons));
        }
        if fits < GROUPS.len() {
            let mut items = Vec::new();
            for (at, group) in GROUPS[fits..].iter().enumerate() {
                if at > 0 {
                    items.push(MenuItem::Separator);
                }
                items.extend(group.iter().map(|format| {
                    let (_, icon) = format.look();
                    let label = format.label(cx);
                    match format {
                        Format::CodeBlock => MenuItem::sub(label, self.languages(cx)).icon(icon),
                        _ => {
                            let puts = self.puts(*format);
                            MenuItem::action(label, move |_, window, cx| puts(window, cx))
                                .icon(icon)
                                .into()
                        }
                    }
                }));
            }
            let label = word(cx, "messageComposer.moreFormatting");
            let action = MessageComposerAction::new("more-formatting", icons::ELLIPSIS, label).disabled(shut);
            let menu = Menu::new("more-formats", items)
                .place(Place::new(Side::Top, Align::End))
                .min_width(px(208.0))
                .default_open(self.code_menu);
            let group = row().flex_none().gap(GAP);
            groups.push(
                group
                    .when(fits > 0, |el| el.child(rule()))
                    .child(opens(menu, action, shut)),
            );
        }
        let modes = self.preview.then(|| {
            let preview = word(cx, "messageComposer.preview");
            if wide.is_none_or(|wide| wide >= px(448.0)) {
                let options = [
                    Segment::new("write", word(cx, "messageComposer.write")),
                    Segment::new("preview", preview),
                ];
                return Segmented::new("mode", word(cx, "messageComposer.mode"), options)
                    .value(SharedString::from(if previewing { "preview" } else { "write" }))
                    .disabled(self.disabled)
                    .on_change(move |next, window, cx| {
                        let next = match next.as_ref() {
                            "preview" => MessageComposerMode::Preview,
                            _ => MessageComposerMode::Write,
                        };
                        set_mode(&next, window, cx);
                    })
                    .into_any_element();
            }
            let next = if previewing {
                MessageComposerMode::Write
            } else {
                MessageComposerMode::Preview
            };
            MessageComposerAction::new("preview", icons::EYE, preview)
                .pressed(previewing)
                .disabled(self.disabled)
                .on_click(move |_, window, cx| set_mode(&next, window, cx))
                .into_any_element()
        });
        row()
            .flex_none()
            .gap(px(8.0))
            .px(px(6.0))
            .pt(px(4.0))
            .child(
                row()
                    .id("toolbar")
                    .role(Role::Toolbar)
                    .aria_label(word(cx, "messageComposer.formatting"))
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .gap(GAP)
                    .p(GAP)
                    .child(ruler)
                    .children(groups),
            )
            .children(modes.map(|modes| div().flex_none().mr(GAP).child(modes)))
    }

    /// Puts a formatting's marks around the selection.
    fn puts(&self, format: Format) -> impl Fn(&mut Window, &mut App) + 'static {
        let state = self.state.clone();
        move |window, cx| {
            let (open, close) = format.marks();
            wrap(&state, |_, _| (open.into(), close.into()), window, cx);
        }
    }

    /// The code block menu's entries: plain text, then each language.
    fn languages(&self, cx: &App) -> Vec<MenuItem> {
        let entry = |label: SharedString, id: SharedString| {
            let state = self.state.clone();
            let named = id.clone();
            let action = MenuItem::action(label, move |_, window, cx| {
                wrap(&state, |text, range| fence(text, range, &id), window, cx);
            });
            if named.is_empty() {
                action.into()
            } else {
                action.end(named).into()
            }
        };
        let plain = entry(word(cx, "messageComposer.plainText"), "".into());
        let first = [
            MenuItem::label(word(cx, "messageComposer.codeLanguage")),
            plain,
            MenuItem::Separator,
        ];
        let named = self.languages.iter().cloned();
        first
            .into_iter()
            .chain(named.map(|language| entry(language.label, language.id)))
            .collect()
    }

    /// The message as a sent one is drawn, at least as tall as the text was.
    fn message(&self, text: &SharedString, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let least = self.state.read(cx).area().read(cx).input_bounds().size.height + px(16.0);
        let content = if text.trim().is_empty() {
            div()
                .text_color(t.color("muted-foreground"))
                .child(word(cx, "messageComposer.nothingToPreview"))
                .into_any_element()
        } else {
            MarkdownView::new("message", text.clone())
                .math(self.math)
                .into_any_element()
        };
        scroll_area("preview", window, cx, |area| {
            area.max_h(px(384.0)).px(px(12.0)).py(px(8.0)).child(content)
        })
        .flex_none()
        .min_h(least.max(px(40.0)))
    }

    /// The files held to send, each with its picture or a file's mark and a remove button.
    fn held(&self, set: Take, t: &Tokens, cx: &mut App) -> Option<impl IntoElement + use<>> {
        let held = self.state.read(cx).files().to_vec();
        if !self.holds || held.is_empty() {
            return None;
        }
        let files: Vec<_> = held
            .iter()
            .enumerate()
            .map(|(at, file)| {
                let mark = row()
                    .flex_none()
                    .justify_center()
                    .size(px(28.0))
                    .rounded(t.length("radius-md"))
                    .overflow_hidden()
                    .bg(t.color("muted"))
                    .map(|el| match file.picture() {
                        Some(picture) => el.child(
                            img(picture)
                                .size_full()
                                .rounded(t.length("radius-md"))
                                .object_fit(gpui::ObjectFit::Cover),
                        ),
                        None => el.child(icons::FILE_TEXT.size(px(14.0))),
                    });
                let words = col()
                    .min_w_0()
                    .px(px(6.0))
                    .py(px(4.0))
                    .child(div().truncate().weight(t, Weight::Medium).child(file.name.clone()))
                    .child(
                        div()
                            .truncate()
                            .text_color(t.color("muted-foreground"))
                            .child(file.detail_in(crate::locale(cx))),
                    );
                let label = crate::phrase(cx, "attachmentList.remove", &[("name", file.name.clone().into())]);
                let remove = (!self.disabled).then(|| {
                    let (state, set) = (self.state.clone(), set.clone());
                    IconButton::new(("remove", at), icons::X, label)
                        .size(ControlSize::Xs)
                        .on_click(move |_, window, cx| {
                            let mut held = state.read(cx).files().to_vec();
                            held.remove(at);
                            set(held, window, cx);
                        })
                });
                row()
                    .max_w_full()
                    .min_w_0()
                    .p(px(4.0))
                    .rounded(t.length("radius-lg"))
                    .border_1()
                    .border_color(t.color("border"))
                    .bg(t.color("card"))
                    .text_color(t.color("card-foreground"))
                    .text_role(t, TextRole::Xs)
                    .child(mark)
                    .child(words)
                    .children(remove)
            })
            .collect();
        Some(
            row()
                .flex_none()
                .flex_wrap()
                .gap(px(8.0))
                .px(px(12.0))
                .pb(px(8.0))
                .children(files),
        )
    }

    /// Add, the toolbar's toggle, emoji, mention, the app's actions, and Send at the end.
    #[allow(clippy::too_many_arguments)]
    fn foot(
        self,
        empty: bool,
        shut: bool,
        formatting: Entity<bool>,
        set_mode: Hear<MessageComposerMode>,
        take: Option<Take>,
        send: Act,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let add = if self.holds {
            let failed = self.pick_error;
            Some(Rc::new(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                if let Some(take) = take.clone() {
                    picks(take, failed.clone(), window, cx);
                }
            }) as Press)
        } else {
            self.add
        };
        let add = add.map(|add| {
            let label = word(cx, "messageComposer.attach");
            let off = self.holds && self.disabled;
            let (face, focus) = button("add", "add", &label, off, &t, window, cx);
            let face = face
                .w(ACTION)
                .mr(GAP)
                .child(icons::PLUS.size(px(16.0)))
                .children(focus_ring("add", &focus, None, &t))
                .when(!off, |el| el.on_click(move |event, window, cx| add(event, window, cx)));
            Tooltip::new(label).on("add", focus.visible, face, window, cx)
        });
        let shown = *formatting.read(cx);
        let toggle = MessageComposerAction::new(
            "formatting",
            icons::CASE_SENSITIVE,
            word(cx, "messageComposer.formatting"),
        )
        .pressed(shown)
        .on_click(move |_, window, cx| {
            if shown {
                set_mode(&MessageComposerMode::Write, window, cx);
            }
            formatting.update(cx, |formatting, cx| {
                *formatting = !shown;
                cx.notify();
            });
        });
        let smile = MessageComposerAction::new("emoji", icons::SMILE, word(cx, "messageComposer.emoji"));
        let emoji = match (self.emoji, self.on_emoji) {
            (Some(picker), _) => {
                let state = self.state.clone();
                let picker = picker.on_select(move |picked, window, cx| {
                    state.update(cx, |state, cx| {
                        let range = state.area().read(cx).selected_range();
                        let caret = range.start + picked.emoji.len();
                        state.replace(range, &picked.emoji, caret..caret, window, cx);
                    })
                });
                let popover = EmojiPickerPopover::new(picker).trigger(move |handle, _, cx| {
                    let toggle = handle.clone();
                    smile
                        .menu(handle.is_open(cx))
                        .disabled(shut)
                        .on_click(move |_, window, cx| toggle.toggle(window, cx))
                });
                Some(popover.into_any_element())
            }
            (None, Some(emoji)) => Some(
                smile
                    .on_click(move |event, window, cx| emoji(event, window, cx))
                    .into_any_element(),
            ),
            (None, None) => None,
        };
        let at = MessageComposerAction::new("mention", icons::AT_SIGN, word(cx, "messageComposer.mention"));
        let mention = if self.mentions.is_some() {
            let state = self.state.clone();
            Some(at.disabled(shut).on_click(move |_, window, cx| {
                state.update(cx, |state, cx| state.start_mention(window, cx));
            }))
        } else {
            self.on_mention
                .map(|mention| at.on_click(move |event, window, cx| mention(event, window, cx)))
        };
        let more = self.more.map(|more| {
            MessageComposerAction::new("more", icons::ELLIPSIS, word(cx, "messageComposer.more"))
                .on_click(move |event, window, cx| more(event, window, cx))
        });

        let closed = empty || self.disabled;
        let paired = self.schedule.is_some() || self.later.is_some();
        let label = word(cx, "messageComposer.send");
        let (face, focus) = button("send", "send", &label, closed, &t, window, cx);
        let hollow = |piece: &str| t.paint(&format!("message-composer.base.empty.{piece}"));
        let face = face
            .when(empty, |el| {
                el.paint(hollow("send")).hover(|el| el.paint(hollow("send")))
            })
            .when(paired, |el| el.pl(px(8.0)).pr(px(6.0)).rounded_r(px(0.0)))
            .when(!paired, |el| el.w(ACTION))
            .child(icons::SEND_HORIZONTAL.size(px(16.0)))
            .children(focus_ring("send", &focus, paired.then_some(Side::Right), &t))
            .when(!closed, |el| el.on_click(move |_, window, cx| send(window, cx)));
        let face = Tooltip::new(label).on("send", focus.visible, face, window, cx);

        let chevron = paired.then(|| {
            let label = word(cx, "messageComposer.sendLater");
            let (face, focus) = button("later", "chevron", &label, closed, &t, window, cx);
            let face = face
                .rounded_l(px(0.0))
                .border_l_1()
                .pl(px(4.0))
                .pr(px(6.0))
                .when(empty, |el| {
                    el.paint(hollow("chevron")).hover(|el| el.paint(hollow("chevron")))
                })
                .child(icons::CHEVRON_DOWN.size(px(14.0)))
                .children(focus_ring("chevron", &focus, Some(Side::Left), &t));
            let later = self.later;
            let Some((times, choose)) = self.schedule else {
                let face = face.when_some(later.filter(|_| !closed), |el, later| {
                    el.on_click(move |event, window, cx| later(event, window, cx))
                });
                return Tooltip::new(label)
                    .on("later", focus.visible, face, window, cx)
                    .into_any_element();
            };
            let mut items = vec![MenuItem::label(label.clone())];
            items.extend(times.into_iter().map(|time| {
                let choose = choose.clone();
                let action = MenuItem::action(time.label, move |_, window, cx| choose(&time.id, window, cx));
                match time.detail {
                    Some(detail) => action.end(detail).into(),
                    None => action.into(),
                }
            }));
            if let Some(later) = later {
                items.push(MenuItem::Separator);
                let label = word(cx, "messageComposer.customTime");
                items.push(MenuItem::action(label, move |event, window, cx| later(event, window, cx)).into());
            }
            Menu::new("schedule", items)
                .place(Place::new(Side::Top, Align::End))
                .min_width(px(240.0))
                .trigger(move |handle, window, cx| {
                    let open = handle.is_open(cx);
                    let face = face
                        .aria_expanded(open)
                        .when(!closed, |el| el.on_click(handle.toggles()));
                    Tooltip::new(label).on("later", focus.visible && !open, face, window, cx)
                })
                .into_any_element()
        });
        row()
            .flex_none()
            .gap(GAP)
            .px(px(8.0))
            .pb(px(6.0))
            .children(add)
            .child(toggle)
            .children(emoji)
            .children(mention)
            .children(self.actions)
            .children(more)
            .child(row().flex_none().ml_auto().child(face).children(chevron))
    }
}

/// `menu` opened by `action`.
fn opens(menu: Menu, action: MessageComposerAction, shut: bool) -> Menu {
    menu.trigger(move |handle: &PopoverHandle, _, cx| {
        let toggle = handle.clone();
        action
            .menu(handle.is_open(cx))
            .disabled(shut)
            .on_click(move |_, window, cx| toggle.toggle(window, cx))
    })
}

/// Puts what `marks` says before and after the selection, which stays selected, once the menu it
/// came from has shut.
fn wrap(
    state: &Entity<ComposerState>,
    marks: impl FnOnce(&str, &Range<usize>) -> (String, String),
    window: &mut Window,
    cx: &mut App,
) {
    let area = state.read(cx).area().read(cx);
    let (text, range) = (area.value(), area.selected_range());
    let (open, close) = marks(&text, &range);
    let state = state.clone();
    window.defer(cx, move |window, cx| {
        let put = format!("{open}{}{close}", &text[range.clone()]);
        let after = range.start + open.len()..range.end + open.len();
        state.update(cx, |state, cx| state.replace(range, &put, after, window, cx));
    });
}

/// "Also send to" and the channel, after its box; a press on the words is a press on the box.
fn also_send(
    (to, checked, change): (SharedString, bool, Hear<bool>),
    t: &Tokens,
    cx: &App,
) -> impl IntoElement + use<> {
    let words = word(cx, "messageComposer.alsoSend");
    let named = format!("{words} {to}");
    let press = change.clone();
    row()
        .flex_none()
        .gap(px(8.0))
        .px(px(12.0))
        .pb(px(4.0))
        .text_role(t, TextRole::Help)
        .paint(t.paint("message-composer.base.rest.alsoSend"))
        .child(
            Checkbox::new("also-send", named)
                .checked(checked)
                .on_change(move |checked, window, cx| change(checked, window, cx)),
        )
        .child(
            row()
                .id("also-words")
                .min_w_0()
                .gap(px(4.0))
                .child(words)
                .child(
                    div()
                        .truncate()
                        .weight(t, Weight::Medium)
                        .text_color(t.color("foreground"))
                        .child(to),
                )
                .on_click(move |_, window, cx| press(&!checked, window, cx)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_group_fits_a_wide_toolbar_and_the_last_go_behind_more() {
        assert_eq!(fit_groups(px(1000.0)), 3);
        // the text's group alone, then More
        assert_eq!(fit_groups(px(4.0 * 28.0 + 3.0 * 2.0 + 2.0 + 39.0)), 1);
        assert_eq!(fit_groups(px(20.0)), 0);
        // all three, to the pixel
        let all = 9.0 * 28.0 + 6.0 * 2.0 + 2.0 * (2.0 + 9.0 + 2.0);
        assert_eq!(fit_groups(px(all)), 3);
        assert_eq!(fit_groups(px(all - 1.0)), 2);
    }

    #[test]
    fn a_fence_stands_on_lines_of_its_own() {
        let around = |text: &str, range: Range<usize>| {
            let (open, close) = fence(text, &range, "sql");
            format!(
                "{}{open}{}{close}{}",
                &text[..range.start],
                &text[range.clone()],
                &text[range.end..]
            )
        };
        assert_eq!(around("", 0..0), "```sql\n\n```");
        assert_eq!(around("run select 1 now", 4..12), "run \n```sql\nselect 1\n```\n now");
        assert_eq!(around("a\nb\nc", 2..3), "a\n```sql\nb\n```\nc");
    }
}
