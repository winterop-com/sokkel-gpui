//! Composer (sokkel-design `parts/composer`): the field where the user writes a message to an assistant.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, Entity, ExternalPaths, Hsla, KeyDownEvent, MouseButton, Pixels, SharedString,
    Window, div, prelude::*, px,
};

use super::composer_files::ComposerAttachment;
use super::writing::{
    Act, ComposerMentions, ComposerState, Hear, Press, Take, bringing, picks, sorted, suggestions, writing,
};
use crate::within::{Round, within};
use crate::{
    BroughtFile, ButtonVariant, Chip, ChipSize, ChipTone, ControlSize, Dialog, DialogWidth, Icon, IconButton, Outline,
    PaintExt, TextExt, TextRole, Tokens, Weight, col, dot, eased, icons, live, own_width, probe, ring, row, spinner,
    spoken, tokens, word,
};

/// The layout of a composer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ComposerLayout {
    /// The text at the top, and the controls in a row below it.
    #[default]
    Stacked,
    /// One line with round ends, until the text needs a line of its own.
    Inline,
}

/// A thing that the message is about, such as the selected object or an open file. It shows as a chip above the text.
#[derive(Clone, Debug)]
pub struct ComposerContext {
    id: SharedString,
    label: SharedString,
    icon: Option<Icon>,
}

impl ComposerContext {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// The state of the app's dictation. The app records, changes the speech into text, and inserts the text with
/// [`ComposerState::insert_transcript`].
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Dictation {
    #[default]
    Idle,
    Recording {
        seconds: f64,
        /// The words up to now, if the app recognizes them while the person speaks.
        heard: Option<SharedString>,
        /// The latest levels of the voice, each from 0 to 1.
        levels: Vec<f32>,
    },
    Transcribing,
    Failed(DictationProblem),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DictationProblem {
    /// The app has no permission to use the microphone.
    Refused,
    /// There is no microphone.
    Missing,
    /// The speech could not be changed into text.
    Failed,
}

/// A request from a composer to the app's dictation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DictationAsk {
    Start,
    Finish,
    /// Stop without the text, or remove a failure.
    Cancel,
}

/// The field for a message to an assistant. The app keeps the text in a [`ComposerState`], and empties it after it
/// sends a message.
#[derive(IntoElement)]
pub struct Composer {
    state: Entity<ComposerState>,
    layout: ComposerLayout,
    placeholder: Option<SharedString>,
    send_label: Option<SharedString>,
    busy: bool,
    disabled: bool,
    attachments: Vec<ComposerAttachment>,
    accept: Vec<SharedString>,
    context: Vec<ComposerContext>,
    note: Option<AnyElement>,
    tools: Vec<AnyElement>,
    dictation: Option<(Dictation, Hear<DictationAsk>)>,
    mentions: Option<ComposerMentions>,
    change: Option<Hear<SharedString>>,
    send: Option<Hear<SharedString>>,
    stop: Option<Press>,
    attach: Option<Hear<[BroughtFile]>>,
    refuse: Option<Hear<[BroughtFile]>>,
    pick_error: Option<Hear<SharedString>>,
    remove: Option<Hear<SharedString>>,
    cancel: Option<Hear<SharedString>>,
    remove_context: Option<Hear<SharedString>>,
}

impl Composer {
    pub fn new(state: &Entity<ComposerState>) -> Self {
        Self {
            state: state.clone(),
            layout: ComposerLayout::default(),
            placeholder: None,
            send_label: None,
            busy: false,
            disabled: false,
            attachments: Vec::new(),
            accept: Vec::new(),
            context: Vec::new(),
            note: None,
            tools: Vec::new(),
            dictation: None,
            mentions: None,
            change: None,
            send: None,
            stop: None,
            attach: None,
            refuse: None,
            pick_error: None,
            remove: None,
            cancel: None,
            remove_context: None,
        }
    }

    pub fn layout(mut self, layout: ComposerLayout) -> Self {
        self.layout = layout;
        self
    }

    /// The text in the empty field. The default is "Ask anything".
    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// The label of Send, where it does something else, such as "Run". The default is "Send".
    pub fn send_label(mut self, label: impl Into<SharedString>) -> Self {
        self.send_label = Some(label.into());
        self
    }

    /// An answer streams now. Stop replaces Send.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The files that go with the message. Send is not available until all the files are uploaded.
    pub fn attachments(mut self, files: impl IntoIterator<Item = ComposerAttachment>) -> Self {
        self.attachments = files.into_iter().collect();
        self
    }

    /// The files that the composer accepts, by ending (`.csv`), type or family (`image/*`). Without it, the composer
    /// accepts every file.
    pub fn accept<S: Into<SharedString>>(mut self, accept: impl IntoIterator<Item = S>) -> Self {
        self.accept = accept.into_iter().map(Into::into).collect();
        self
    }

    /// The things that the message is about.
    pub fn context(mut self, context: impl IntoIterator<Item = ComposerContext>) -> Self {
        self.context = context.into_iter().collect();
        self
    }

    /// A short line below the controls, such as the place where the changes apply.
    pub fn note(mut self, note: impl IntoElement) -> Self {
        self.note = Some(note.into_any_element());
        self
    }

    /// One more control beside the attach button, such as a model picker. Its corners become round.
    pub fn tool(mut self, tool: impl IntoElement) -> Self {
        self.tools.push(tool.into_any_element());
        self
    }

    /// Adds a microphone. The dictation is the app's. `ask` is called with the request from its buttons and Escape.
    pub fn dictation(
        mut self,
        dictation: Dictation,
        ask: impl Fn(&DictationAsk, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.dictation = Some((dictation, Rc::new(ask)));
        self
    }

    /// Suggests people at the caret when the user types an `@`.
    pub fn mentions(mut self, mentions: ComposerMentions) -> Self {
        self.mentions = Some(mentions);
        self
    }

    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    pub fn on_send(mut self, send: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.send = Some(Rc::new(send));
        self
    }

    pub fn on_stop(mut self, stop: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.stop = Some(Rc::new(stop));
        self
    }

    /// Accepts files, from the attach button, a drop or a paste.
    pub fn on_attach(mut self, attach: impl Fn(&[BroughtFile], &mut Window, &mut App) + 'static) -> Self {
        self.attach = Some(Rc::new(attach));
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

    /// Removes a file, by its id.
    pub fn on_remove(mut self, remove: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.remove = Some(Rc::new(remove));
        self
    }

    /// Stops the upload of a file and removes the file. Without it, the user cannot remove a file during its upload.
    pub fn on_cancel(mut self, cancel: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.cancel = Some(Rc::new(cancel));
        self
    }

    /// Removes a context chip, by its id.
    pub fn on_remove_context(mut self, remove: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.remove_context = Some(Rc::new(remove));
        self
    }
}

/// Between the pieces of an inline composer, and around them.
const GAP: Pixels = px(6.0);
/// What the text must leave beyond its own width before an open composer closes to one line, so it
/// does not flip at the edge.
const SPARE: Pixels = px(8.0);

impl RenderOnce for Composer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ("composer", self.state.entity_id());
        window.with_id(id, |window| self.drawn(window, cx))
    }
}

impl Composer {
    fn drawn(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let state = self.state;
        let inline = self.layout == ComposerLayout::Inline;
        let placeholder = self.placeholder.unwrap_or_else(|| word(cx, "composer.placeholder"));
        let rows = if t.phone || inline { 9 } else { 11 };
        state.update(cx, |state, cx| {
            state.dress((placeholder.clone(), rows), self.mentions, self.change, window, cx);
            let shut = self.disabled;
            state.area().update(cx, |area, cx| area.set_disabled(shut, cx));
        });
        let text = state.read(cx).text(cx);
        let (dictation, ask) = self.dictation.unzip();
        let hearing = matches!(dictation, Some(Dictation::Recording { .. } | Dictation::Transcribing));
        let failed = match dictation {
            Some(Dictation::Failed(problem)) => Some(problem),
            _ => None,
        };
        let uploading = self.attachments.iter().any(ComposerAttachment::waits);
        let written = !text.trim().is_empty() || !self.attachments.is_empty();
        let ready = written && !self.disabled && !self.busy && !uploading && !hearing;

        // one line or more: what the controls leave of the box, against the text's own width
        let (wide, ruler) = own_width("box", window, cx);
        let (tools_wide, tools_ruler) = own_width("tools", window, cx);
        let size = if inline { ControlSize::Md } else { ControlSize::Sm };
        let button = t.target(size.height(&t));
        let long = window.use_keyed_state("long", cx, |_, _| false);
        if inline && let Some(wide) = wide {
            let buttons = [self.attach.is_some() || hearing, dictation.is_some(), true];
            let buttons = buttons.into_iter().filter(|shown| *shown).count() as f32;
            let tools = tools_wide.filter(|_| !self.tools.is_empty() && !hearing);
            let used = (button + GAP) * buttons + tools.map_or(px(0.0), |tools| tools + GAP);
            let room = wide - GAP * 2.0 - used - px(12.0);
            let line = if text.is_empty() { &placeholder } else { &text };
            long.update(cx, |long, _| {
                let spare = if *long { SPARE } else { px(0.0) };
                *long = line.contains('\n') || t.typed(TextRole::Body).width(line, &t, window) + spare > room;
            });
        }
        let held = !self.attachments.is_empty()
            || !self.context.is_empty()
            || self.note.is_some()
            || hearing
            || failed.is_some();
        let pill = inline && !held && !*long.read(cx);
        let radius = if pill {
            t.target(t.density("control")) / 2.0 + px(12.0)
        } else {
            t.radius("composer")
        };
        let eases = gpui::ElementId::from(("corners", state.entity_id()));
        let radius = px(eased(eases, radius.into(), window, cx));

        let send: Act = {
            let (state, send) = (state.clone(), self.send);
            Rc::new(move |window, cx| {
                if let Some(send) = send.as_ref().filter(|_| ready) {
                    let text = state.read(cx).text(cx);
                    send(&text, window, cx);
                }
            })
        };
        let take = self.attach.map(|attach| {
            let give: Take = Rc::new(move |files, window, cx| attach(&files, window, cx));
            sorted(self.accept, self.refuse, give)
        });

        let takes = take.is_some() && !self.disabled;
        let attach = if hearing {
            let ask = ask.clone();
            Some(
                IconButton::new("cancel", icons::X, word(cx, "composerDictation.cancel")).on_click(
                    move |_, window, cx| {
                        if let Some(ask) = &ask {
                            ask(&DictationAsk::Cancel, window, cx);
                        }
                    },
                ),
            )
        } else {
            take.clone().map(|take| {
                let icon = if inline { icons::PLUS } else { icons::PAPERCLIP };
                IconButton::new("attach", icon, word(cx, "composer.attach"))
                    .variant(if inline {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .disabled(self.disabled)
                    .on_click(move |_, window, cx| picks(take.clone(), self.pick_error.clone(), window, cx))
            })
        };
        let attach = attach.map(|button| button.size(size));
        let middle = match &dictation {
            Some(now) if hearing => vec![strip(now, &t, cx)],
            _ => {
                let tools = (!self.tools.is_empty()).then(|| {
                    row()
                        .relative()
                        .flex_none()
                        .max_w_full()
                        .gap(px(4.0))
                        .children(self.tools)
                        .child(tools_ruler)
                        .into_any_element()
                });
                let space = (!pill).then(|| div().flex_1().into_any_element());
                tools.into_iter().chain(space).collect()
            }
        };
        let microphone = dictation.as_ref().zip(ask.clone()).map(|(now, ask)| {
            let (icon, label, next) = match now {
                Dictation::Recording { .. } => (icons::CHECK, "finish", Some(DictationAsk::Finish)),
                Dictation::Transcribing => (icons::MIC, "transcribing", None),
                _ => (icons::MIC, "dictate", Some(DictationAsk::Start)),
            };
            let button = IconButton::new("dictate", icon, word(cx, &format!("composerDictation.{label}")))
                .size(size)
                .waiting(next.is_none())
                .disabled(self.disabled && !hearing)
                .on_click(move |_, window, cx| {
                    if let Some(next) = next {
                        ask(&next, window, cx);
                    }
                });
            if next == Some(DictationAsk::Finish) {
                button.variant(ButtonVariant::Secondary)
            } else {
                button
            }
        });
        let last = match self.stop.filter(|_| self.busy) {
            Some(stop) => IconButton::new("stop", icons::SQUARE.filled(), word(cx, "composer.stop"))
                .variant(if inline {
                    ButtonVariant::Default
                } else {
                    ButtonVariant::Secondary
                })
                .on_click(move |event, window, cx| stop(event, window, cx)),
            None => {
                let label = match self.send_label {
                    _ if uploading => word(cx, "composer.waiting"),
                    Some(label) => label,
                    None => word(cx, "composer.send"),
                };
                let send = send.clone();
                IconButton::new("send", icons::ARROW_UP, label)
                    .variant(ButtonVariant::Default)
                    .waiting(!ready)
                    .on_click(move |_, window, cx| send(window, cx))
            }
        }
        .size(size);

        let side = if inline { GAP } else { px(12.0) };
        let chips = (!self.context.is_empty()).then(|| {
            let remove = self.remove_context;
            let chips = self.context.into_iter().map(|about| {
                let label = format!("{} {}", word(cx, "composer.remove"), about.label);
                let chip = Chip::new(about.id.clone(), about.label.clone())
                    .size(ChipSize::Sm)
                    .tone(ChipTone::Info)
                    .icon(about.icon)
                    .title(about.label);
                match remove.clone() {
                    Some(remove) => chip
                        .remove_label(label)
                        .on_remove(move |_, window, cx| remove(&about.id, window, cx)),
                    None => chip,
                }
            });
            let chips: Vec<_> = chips.collect();
            row().flex_wrap().gap(px(4.0)).px(side).pt(side).children(chips)
        });
        let playing = window.use_keyed_state("playing", cx, |_, _| None::<SharedString>);
        let watched = playing.read(cx).clone();
        let video = watched.and_then(|id| {
            let file = self.attachments.iter().find(|file| file.id == id)?;
            Some((file.name.clone(), file.player()?))
        });
        if video.is_none() && playing.read(cx).is_some() {
            // taken off while it played: the same id later is another video, not asked for yet
            playing.update(cx, |playing, _| *playing = None);
        }
        let files = (!self.attachments.is_empty()).then(|| {
            let files: Vec<_> = self
                .attachments
                .into_iter()
                .map(|file| {
                    let id = file.id.clone();
                    let drop = if file.waits() { &self.cancel } else { &self.remove };
                    let drop = drop.clone().map(|drop| {
                        let id = id.clone();
                        Rc::new(move |window: &mut Window, cx: &mut App| drop(&id, window, cx)) as Act
                    });
                    let playing = playing.clone();
                    let play = Rc::new(move |_: &mut Window, cx: &mut App| {
                        playing.update(cx, |playing, cx| {
                            *playing = Some(id.clone());
                            cx.notify();
                        })
                    });
                    file.draw(play, drop, &t, window, cx)
                })
                .collect();
            row()
                .flex_wrap()
                .items_start()
                .gap(px(8.0))
                .px(side)
                .pt(side)
                .children(files)
        });
        let failure = failed.map(|problem| failure(problem, &t, cx).px(side).when(!inline, |el| el.pb(px(4.0))));

        let list = wide.and_then(|wide| {
            // where the text starts in the box
            let lead = match (pill, attach.is_some()) {
                (true, true) => GAP * 3.0 + button,
                (true, false) => GAP * 2.0,
                _ if inline => GAP * 2.0,
                _ => px(12.0),
            };
            suggestions(&state, (lead, wide), &t, window, cx)
        });
        let area = div()
            .relative()
            .flex_none()
            .text_spec(&t, t.typed(TextRole::Body))
            .when(inline, |el| el.line_height(px(24.0)).px(px(6.0)).py(px(4.0)))
            .when(!inline, |el| el.min_h(px(48.0)).px(px(12.0)).pt(px(12.0)).pb(px(4.0)))
            .child(
                writing(div().relative(), &state, send, &t, window, cx)
                    .child(probe(placeholder))
                    .children(list),
            );

        let note = self.note.map(|note| {
            div()
                .text_role(&t, TextRole::Xs)
                .text_color(t.color("muted-foreground"))
                .px(side)
                .when(!inline, |el| el.mt(px(-2.0)).pb(px(10.0)))
                .when(inline, |el| el.pb(px(2.0)))
                .child(note)
        });

        let within_box = state.read(cx).frame().contains_focused(window, cx);
        let paint = t.paint(if within_box {
            "composer.base.within.box"
        } else {
            "composer.base.rest.box"
        });
        let over = t.paint("composer.base.over.box");
        let content = if pill {
            row()
                .gap(GAP)
                .p(GAP)
                .children(attach.map(round))
                .child(area.flex_1().min_w_0())
                .children(middle.into_iter().map(round))
                .children(microphone.map(round))
                .child(round(last))
        } else {
            let controls = row()
                .gap(if inline { GAP } else { px(4.0) })
                .when(!inline, |el| el.px(px(8.0)).pb(px(8.0)))
                .children(attach.map(round))
                .children(middle.into_iter().map(round))
                .children(microphone.map(round))
                .child(round(last));
            let content = col().when(inline, |el| el.gap(GAP).p(GAP));
            let content = content.children(chips).children(files);
            // the reason stands over the controls, which are under the text in either layout
            content.child(area).children(failure).child(controls).children(note)
        };

        let state_of = state.clone();
        let frame = content
            .id(("composer", state.entity_id()))
            .relative()
            .w_full()
            .min_w_0()
            .rounded(radius)
            .border_1()
            .paint(paint)
            .elevation(&t, "surface")
            .when(self.disabled, |el| el.opacity(0.6))
            .track_focus(state.read(cx).frame())
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                // a press between the controls is a press on the text
                let on_frame = state_of.read(cx).frame().is_focused(window);
                if on_frame || !window.default_prevented() {
                    let area = state_of.read(cx).area().clone();
                    area.update(cx, |area, cx| area.focus(window, cx));
                    window.prevent_default();
                }
            })
            .on_key_down({
                let ask = ask.filter(|_| hearing || failed.is_some());
                move |event: &KeyDownEvent, window, cx| {
                    if let Some(ask) = ask.as_ref().filter(|_| event.keystroke.key == "escape") {
                        cx.stop_propagation();
                        ask(&DictationAsk::Cancel, window, cx);
                    }
                }
            })
            .child(ruler)
            .when_some(paint.ring, |el, (color, width)| el.child(outline(color, width, radius)))
            .when(takes, |el| {
                el.drag_over::<ExternalPaths>(move |el, _, _, _| el.paint(over))
                    .child(drop_overlay(over.ring, radius, &t, cx))
            });
        let frame = bringing(frame, false, take.filter(|_| takes));

        let dialog = video.map(|(name, player)| {
            let playing = playing.clone();
            Dialog::new("video", name)
                .width(DialogWidth::Lg)
                .on_close(move |_, _, cx| {
                    playing.update(cx, |playing, cx| {
                        *playing = None;
                        cx.notify();
                    })
                })
                .child(player(window, cx))
        });
        div().w_full().min_w_0().child(frame).children(dialog)
    }
}

fn round(control: impl IntoElement) -> impl IntoElement {
    within(Round(true), control)
}

fn outline(color: Hsla, width: Pixels, radius: Pixels) -> Div {
    let line = Outline {
        color,
        width,
        offset: px(0.0),
    };
    ring(line, radius, px(1.0))
}

/// What shows while files are dragged over the composer: its ring, and what a drop does.
fn drop_overlay(wide: Option<(Hsla, Pixels)>, radius: Pixels, t: &Tokens, cx: &App) -> impl IntoElement + use<> {
    row()
        .absolute()
        .inset_0()
        .justify_center()
        .rounded(radius - px(1.0))
        .paint(t.paint("composer.base.rest.dropOverlay"))
        .weight(t, Weight::Medium)
        .invisible()
        .drag_over::<ExternalPaths>(|el, _, _, _| el.visible())
        .children(wide.map(|(color, width)| outline(color, width, radius)))
        .child(word(cx, "composer.drop"))
}

/// The dictation in the tools' place: a pulsing mark, the voice's level or the words heard, and the
/// time; while it is read, the spinner and its word.
fn strip(dictation: &Dictation, t: &Tokens, cx: &App) -> AnyElement {
    let muted = t.color("muted-foreground");
    let frame = row()
        .flex_1()
        .min_w_0()
        .h(px(32.0))
        .gap(px(8.0))
        .px(px(4.0))
        .text_color(muted);
    let Dictation::Recording { seconds, heard, levels } = dictation else {
        let words = word(cx, "composerDictation.transcribing");
        return frame
            .child(spinner("transcribing", px(16.0)))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(spoken("strip", words.clone()).around(words)),
            )
            .into_any_element();
    };
    let listening = word(cx, "composerDictation.recording");
    let voice =
        match heard {
            // the latest words stand at the end, cut at their start
            Some(heard) => row().flex_1().min_w_0().justify_end().overflow_hidden().child(
                div().flex_none().whitespace_nowrap().child(if heard.is_empty() {
                    listening.clone()
                } else {
                    heard.clone()
                }),
            ),
            None if levels.is_empty() => div().flex_1().min_w_0().truncate().child(listening.clone()),
            None => bars(levels, t.color("primary")),
        };
    let xs = t.role(TextRole::Xs).size;
    let seconds = seconds.max(0.0) as u64;
    frame
        .child(spoken("strip", listening))
        .child(live("hearing", dot(px(8.0), t.color("critical"))))
        .child(voice)
        .child(
            div()
                .flex_none()
                .font_family(t.mono(400.0))
                .text_size(px(xs * t.mono_scale(xs)))
                .child(format!("{}:{:02}", seconds / 60, seconds % 60)),
        )
        .into_any_element()
}

/// The voice's level: 32 bars across the room, centered, none under an eighth of its height.
fn bars(levels: &[f32], ink: Hsla) -> Div {
    let levels = levels.to_vec();
    div().flex_1().min_w_0().h(px(24.0)).child(
        gpui::canvas(
            |_, _, _| {},
            move |room, _, window, _| {
                const BARS: usize = 32;
                let step = room.size.width / BARS as f32;
                let bar = (step * 0.6).max(px(1.0));
                for i in 0..BARS {
                    let level = levels[i * levels.len() / BARS].clamp(0.12, 1.0);
                    let tall = room.size.height * level;
                    let at = gpui::point(
                        room.left() + step * i as f32 + (step - bar) / 2.0,
                        room.center().y - tall / 2.0,
                    );
                    let bar = gpui::Bounds::new(at, gpui::size(bar, tall));
                    window.paint_quad(gpui::fill(bar, ink).corner_radii(bar.size.width / 2.0));
                }
            },
        )
        .size_full(),
    )
}

/// Why a dictation failed, wrapping as far as it needs.
fn failure(problem: DictationProblem, t: &Tokens, cx: &App) -> Div {
    let words = word(
        cx,
        match problem {
            DictationProblem::Refused => "composerDictation.refused",
            DictationProblem::Missing => "composerDictation.missing",
            DictationProblem::Failed => "composerDictation.failed",
        },
    );
    row()
        .items_start()
        .gap(px(6.0))
        .text_role(t, TextRole::Xs)
        .paint(t.paint("composer.base.rest.failure"))
        .child(div().pt(px(3.0)).child(icons::CIRCLE_ALERT.size(px(14.0))))
        .child(
            div()
                .min_w_0()
                .child(spoken("failure", words.clone()).urgent(true).around(words)),
        )
}
