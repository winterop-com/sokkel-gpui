//! Emoji picker (sokkel-design `parts/emoji-picker`): a search in all the emoji, a grid of them by kind, and a tab for
//! each kind.

use std::ops::Range;
use std::rc::Rc;
use std::sync::OnceLock;

use gpui::{
    AnyElement, App, Div, ElementId, Entity, FocusHandle, Focusable as _, KeyDownEvent, Pixels, Role, ScrollHandle,
    SharedString, Stateful, TextRun, Toggled, Window, div, point, prelude::*, px,
};

use crate::emoji::{EmojiGroup, EmojiItem, emoji_list, search_emoji};
use crate::{
    Align, Icon, InputState, Paint, PaintExt, Place, Popover, PopoverHandle, RowHeights, SearchField, Side, TextExt,
    TextRole, Tokens, Tooltip, col, icons, popup_surface, probe, ring, row, rows_in_view, scroll_area, scroll_state,
    spoken, tokens, word,
};

const COLUMNS: usize = 8;
const WIDTH: Pixels = px(320.0);
const HEIGHT: Pixels = px(384.0);
const CELL: Pixels = px(38.0);

/// The raised hand of the skin tone button, in each tone.
const HANDS: [&str; 6] = [
    "\u{270B}",
    "\u{270B}\u{1F3FB}",
    "\u{270B}\u{1F3FC}",
    "\u{270B}\u{1F3FD}",
    "\u{270B}\u{1F3FE}",
    "\u{270B}\u{1F3FF}",
];

/// The recent emoji and the skin tone. All the pickers share them, if the app does not control these values itself. To
/// keep them between runs, set this global when the app starts, and observe it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EmojiMemory {
    /// Newest first.
    pub recent: Vec<SharedString>,
    /// 0 to 5.
    pub tone: usize,
}

impl gpui::Global for EmojiMemory {}

/// An emoji that the user chose: the character, in the chosen tone, and its English name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickedEmoji {
    pub emoji: SharedString,
    pub name: SharedString,
}

pub(super) type Select = Rc<dyn Fn(&PickedEmoji, &mut Window, &mut App)>;
type Recent = Rc<dyn Fn(&[SharedString], &mut Window, &mut App)>;

#[derive(Clone, IntoElement)]
pub struct EmojiPicker {
    id: ElementId,
    recent: Option<Vec<SharedString>>,
    limit: usize,
    tone: Option<usize>,
    tones: bool,
    auto_focus: bool,
    query: SharedString,
    select: Option<Select>,
    recent_change: Option<Recent>,
    tone_change: Option<Rc<dyn Fn(&usize, &mut Window, &mut App)>>,
    close: Option<Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>>,
}

impl EmojiPicker {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            recent: None,
            limit: 24,
            tone: None,
            tones: true,
            auto_focus: true,
            query: SharedString::default(),
            select: None,
            recent_change: None,
            tone_change: None,
            close: None,
        }
    }

    pub fn on_select(mut self, select: impl Fn(&PickedEmoji, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }

    /// The recent emoji, with the newest first, when the app controls them. Without it, the picker uses those of
    /// [`EmojiMemory`].
    pub fn recent(mut self, recent: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.recent = Some(recent.into_iter().map(Into::into).collect());
        self
    }

    pub fn on_recent_change(mut self, change: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.recent_change = Some(Rc::new(change));
        self
    }

    /// The maximum number of recent emoji.
    pub fn recent_limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }

    /// The skin tone, 0 to 5, when the app controls it. Without it, the picker uses that of [`EmojiMemory`].
    pub fn skin_tone(mut self, tone: usize) -> Self {
        self.tone = Some(tone.min(5));
        self
    }

    pub fn on_skin_tone_change(mut self, change: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.tone_change = Some(Rc::new(change));
        self
    }

    /// Whether the skin tone button shows.
    pub fn skin_tones(mut self, tones: bool) -> Self {
        self.tones = tones;
        self
    }

    /// Whether the search field gets the focus when the picker shows.
    pub fn auto_focus(mut self, auto_focus: bool) -> Self {
        self.auto_focus = auto_focus;
        self
    }

    /// The text in the search field at the start.
    pub fn default_query(mut self, query: impl Into<SharedString>) -> Self {
        self.query = query.into();
        self
    }

    /// Called on Escape when the search field is empty.
    pub fn on_close(mut self, close: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(close));
        self
    }

    fn recent_now(&self, cx: &App) -> Vec<SharedString> {
        match &self.recent {
            Some(recent) => recent.clone(),
            None => cx.try_global::<EmojiMemory>().cloned().unwrap_or_default().recent,
        }
    }

    fn pick(&self, cell: &PickedEmoji, window: &mut Window, cx: &mut App) {
        if let Some(select) = &self.select {
            select(cell, window, cx);
        }
        let mut recent = self.recent_now(cx);
        recent.retain(|emoji| *emoji != cell.emoji);
        recent.insert(0, cell.emoji.clone());
        recent.truncate(self.limit);
        if self.recent.is_none() {
            cx.default_global::<EmojiMemory>().recent.clone_from(&recent);
        }
        if let Some(change) = &self.recent_change {
            change(&recent, window, cx);
        }
        window.refresh();
    }

    fn take_tone(&self, tone: usize, window: &mut Window, cx: &mut App) {
        if self.tone.is_none() {
            cx.default_global::<EmojiMemory>().tone = tone;
        }
        if let Some(change) = &self.tone_change {
            change(&tone, window, cx);
        }
        window.refresh();
    }
}

fn cell_of(item: &'static EmojiItem, tone: usize) -> PickedEmoji {
    let toned = tone.checked_sub(1).and_then(|tone| item.tones.get(tone));
    PickedEmoji {
        emoji: SharedString::new_static(toned.unwrap_or(&item.emoji)),
        name: SharedString::new_static(&item.name),
    }
}

struct Section {
    /// None for the recent ones and for what a search found.
    group: Option<EmojiGroup>,
    label: SharedString,
    cells: Vec<PickedEmoji>,
}

/// How many emoji are measured before a picker first shows; the others are once it has.
const FIRST: usize = 400;

/// The emoji the fonts here draw as one colored glyph, in the list's order: the first of them, or
/// all, and which.
fn drawable(all: bool, window: &Window) -> (&'static [EmojiItem], bool) {
    static SOME: OnceLock<Vec<EmojiItem>> = OnceLock::new();
    static ALL: OnceLock<Vec<EmojiItem>> = OnceLock::new();
    let font = window.text_style().font();
    let one = |item: &&EmojiItem| {
        let run = TextRun {
            len: item.emoji.len(),
            font: font.clone(),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(item.emoji.clone().into(), px(20.0), &[run], None);
        let mut glyphs = line.runs.iter().flat_map(|run| &run.glyphs);
        glyphs.next().is_some_and(|glyph| glyph.is_emoji) && glyphs.next().is_none()
    };
    if let Some(list) = ALL.get() {
        return (list, true);
    }
    let (first, rest) = emoji_list().split_at(FIRST.min(emoji_list().len()));
    let first = SOME.get_or_init(|| first.iter().filter(one).cloned().collect());
    if !all {
        return (first, false);
    }
    let whole = ALL.get_or_init(|| first.iter().chain(rest.iter().filter(one)).cloned().collect());
    (whole, true)
}

fn group_key(group: Option<EmojiGroup>) -> (&'static str, Icon) {
    match group {
        None => ("recent", icons::CLOCK),
        Some(EmojiGroup::Smileys) => ("smileys", icons::SMILE),
        Some(EmojiGroup::People) => ("people", icons::HAND),
        Some(EmojiGroup::Animals) => ("animals", icons::PAW_PRINT),
        Some(EmojiGroup::Food) => ("food", icons::APPLE),
        Some(EmojiGroup::Activities) => ("activities", icons::VOLLEYBALL),
        Some(EmojiGroup::Travel) => ("travel", icons::CAR),
        Some(EmojiGroup::Objects) => ("objects", icons::LIGHTBULB),
        Some(EmojiGroup::Symbols) => ("symbols", icons::HEART),
        Some(EmojiGroup::Flags) => ("flags", icons::FLAG),
    }
}

fn group_name(group: Option<EmojiGroup>, cx: &App) -> SharedString {
    word(cx, &format!("emojiPicker.groups.{}", group_key(group).0))
}

fn sections(list: &'static [EmojiItem], query: &str, recent: &[SharedString], tone: usize, cx: &App) -> Vec<Section> {
    if !query.trim().is_empty() {
        let cells: Vec<PickedEmoji> = search_emoji(list, query)
            .into_iter()
            .map(|item| cell_of(item, tone))
            .collect();
        let found = Section {
            group: None,
            label: word(cx, "emojiPicker.results"),
            cells,
        };
        return Some(found)
            .filter(|found| !found.cells.is_empty())
            .into_iter()
            .collect();
    }
    let named = |emoji: &SharedString| {
        let is = |item: &&EmojiItem| {
            item.emoji.as_str() == emoji.as_ref() || item.tones.iter().any(|toned| toned == emoji.as_ref())
        };
        list.iter()
            .find(is)
            .map_or(emoji.clone(), |item| SharedString::new_static(&item.name))
    };
    let lately = Section {
        group: None,
        label: group_name(None, cx),
        cells: recent
            .iter()
            .map(|emoji| PickedEmoji {
                emoji: emoji.clone(),
                name: named(emoji),
            })
            .collect(),
    };
    let kinds = EmojiGroup::ALL.map(|group| Section {
        group: Some(group),
        label: group_name(Some(group), cx),
        cells: list
            .iter()
            .filter(|item| item.group == group)
            .map(|item| cell_of(item, tone))
            .collect(),
    });
    Some(lately)
        .into_iter()
        .chain(kinds)
        .filter(|section| !section.cells.is_empty())
        .collect()
}

/// A row of the grid: a section's heading, or up to eight cells counted across every section.
#[derive(Clone, Debug, PartialEq)]
enum Line {
    Head(usize),
    Cells(Range<usize>),
}

fn lines(counts: &[usize]) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut first = 0;
    for (section, count) in counts.iter().enumerate() {
        lines.push(Line::Head(section));
        let end = first + count;
        lines.extend(
            (first..end)
                .step_by(COLUMNS)
                .map(|from| Line::Cells(from..(from + COLUMNS).min(end))),
        );
        first = end;
    }
    lines
}

/// Where a key takes the grid's cell from `at`; `None` where Up leaves the grid.
fn step(lines: &[Line], at: usize, key: &str) -> Option<usize> {
    let rows: Vec<&Range<usize>> = lines
        .iter()
        .filter_map(|line| match line {
            Line::Cells(cells) => Some(cells),
            Line::Head(_) => None,
        })
        .collect();
    let row = rows.iter().position(|cells| cells.contains(&at))?;
    let last = rows.last()?.end - 1;
    let under = |cells: &Range<usize>| (cells.start + at - rows[row].start).min(cells.end - 1);
    match key {
        "left" => Some(at.saturating_sub(1)),
        "right" => Some((at + 1).min(last)),
        "home" => Some(0),
        "end" => Some(last),
        "up" => rows[..row].last().map(|cells| under(cells)),
        "down" => Some(rows.get(row + 1).map_or(at, |cells| under(cells))),
        _ => Some(at),
    }
}

/// What a picker's sections are made of; they are made again when it changes.
#[derive(PartialEq)]
struct Asked {
    query: SharedString,
    recent: Vec<SharedString>,
    tone: usize,
    /// How many emoji there are to choose from, and the language of the headings.
    list: usize,
    locale: String,
}

/// What a picker keeps while it is drawn.
struct Picking {
    sections: Option<(Asked, Rc<Vec<Section>>)>,
    search: Entity<InputState>,
    /// The search the grid was last drawn for.
    asked: SharedString,
    at: usize,
    /// The tab the focus stands on, while it is off the current one.
    tab: Option<usize>,
    /// The section to scroll to, once it is drawn.
    go: Option<Option<EmojiGroup>>,
    choosing_tone: bool,
    grid: FocusHandle,
    tabs: FocusHandle,
    tone: FocusHandle,
    hands: [FocusHandle; 6],
}

impl RenderOnce for EmojiPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // two pickers of one parent keep apart what they remember
        window.with_id(self.id.clone(), |window| self.drawn(window, cx))
    }
}

impl EmojiPicker {
    fn drawn(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let query = self.query.clone();
        let auto_focus = self.auto_focus;
        let state = window.use_keyed_state((self.id.clone(), "picking"), cx, |window, cx| {
            let search = cx.new(|cx| InputState::new(window, cx));
            search.update(cx, |search, cx| search.set_value(query.clone(), window, cx));
            if auto_focus {
                let handle = search.focus_handle(cx);
                window.defer(cx, move |window, cx| window.focus(&handle, cx));
            }
            Picking {
                sections: None,
                search,
                asked: query,
                at: 0,
                tab: None,
                go: None,
                choosing_tone: false,
                grid: cx.focus_handle(),
                tabs: cx.focus_handle(),
                tone: cx.focus_handle(),
                hands: std::array::from_fn(|_| cx.focus_handle()),
            }
        });
        let search = state.read(cx).search.clone();
        let query = search.read(cx).value();
        let searching = !query.trim().is_empty();
        let recent = self.recent_now(cx);
        let tone = match self.tone {
            Some(tone) => tone,
            None => cx.try_global::<EmojiMemory>().map_or(0, |kept| kept.tone.min(5)),
        };
        // a kind far down the list, or a search, needs every emoji at once
        let all = searching || state.read(cx).go.is_some();
        let (list, whole) = drawable(all, window);
        if !whole {
            // once this frame stands
            window
                .spawn(cx, async move |cx| {
                    cx.update(|window, _| {
                        drawable(true, window);
                        window.refresh();
                    })
                    .ok();
                })
                .detach();
        }
        let asked = Asked {
            query: query.clone(),
            recent: recent.clone(),
            tone,
            list: list.len(),
            locale: crate::words::locale(cx).to_owned(),
        };
        let kept = state.read(cx).sections.as_ref();
        let sections = match kept.filter(|(made, _)| *made == asked) {
            Some((_, sections)) => sections.clone(),
            None => {
                let sections = Rc::new(sections(list, &query, &recent, tone, cx));
                let keep = Some((asked, sections.clone()));
                state.update(cx, |state, _| state.sections = keep);
                sections
            }
        };
        let lines = Rc::new(lines(&sections.iter().map(|s| s.cells.len()).collect::<Vec<_>>()));
        let head = px(t.role(TextRole::Badge).line_height + 10.0);
        let heights = RowHeights::each(lines.iter().map(|line| match line {
            Line::Head(_) => head,
            Line::Cells(_) => CELL,
        }));
        let starts: Vec<Pixels> = lines
            .iter()
            .enumerate()
            .filter(|(_, line)| matches!(line, Line::Head(_)))
            .map(|(at, _)| heights.start(at))
            .collect();

        let grid_id = ElementId::from((self.id.clone(), "grid"));
        let scroll = scroll_state(grid_id.clone(), window, cx);
        state.update(cx, |state, _| {
            if state.asked != query {
                state.asked = query.clone();
                state.at = 0;
                scroll.set_offset(point(px(0.0), px(0.0)));
            }
            let count: usize = sections.iter().map(|section| section.cells.len()).sum();
            state.at = state.at.min(count.saturating_sub(1));
            if let Some(group) = state.go.take_if(|_| !searching)
                && let Some(section) = sections.iter().position(|section| section.group == group)
            {
                scroll.set_offset(point(px(0.0), -starts[section]));
            }
        });
        let from_top = -scroll.offset().y;
        let in_view = starts
            .partition_point(|start| *start <= from_top + px(4.0))
            .saturating_sub(1);

        let group = sections.get(in_view).and_then(|section| section.group);
        let keys = self.keys(&state, &sections, &lines, &heights, &scroll, head);
        col()
            .id(self.id.clone())
            .role(Role::Group)
            .aria_label(word(cx, "emojiPicker.label"))
            .w(WIDTH)
            .max_w_full()
            .h(HEIGHT)
            .text_role(&t, TextRole::Body)
            .paint(t.paint("emoji-picker.base.rest.box"))
            .rounded(t.radius("surface") - px(1.0))
            .capture_key_down(keys)
            .child(self.head(&state, tone, &t, window, cx))
            .child(if sections.is_empty() {
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .p(px(16.0))
                    .paint(t.paint("emoji-picker.base.rest.empty"))
                    .child(spoken("empty", word(cx, "emojiPicker.empty")).around(word(cx, "emojiPicker.empty")))
                    .into_any_element()
            } else {
                let covered = Covered {
                    label: sections[in_view].label.clone(),
                    up: starts
                        .get(in_view + 1)
                        .map_or(px(0.0), |next| (*next - from_top - head).min(px(0.0))),
                };
                self.grid(
                    grid_id,
                    &state,
                    sections.clone(),
                    lines,
                    heights,
                    covered,
                    &t,
                    window,
                    cx,
                )
            })
            .child(self.tabs(&state, !recent.is_empty(), searching, group, &t, window, cx))
    }
}

/// The heading that stays over the grid as it scrolls.
struct Covered {
    label: SharedString,
    /// How far the next one has pushed it up.
    up: Pixels,
}

impl EmojiPicker {
    /// The keys of the search and the grid, and Escape's.
    fn keys(
        &self,
        state: &Entity<Picking>,
        sections: &Rc<Vec<Section>>,
        lines: &Rc<Vec<Line>>,
        heights: &RowHeights,
        scroll: &ScrollHandle,
        head: Pixels,
    ) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static {
        let (picker, state) = (self.clone(), state.clone());
        let (sections, lines) = (sections.clone(), lines.clone());
        let (heights, scroll) = (heights.clone(), scroll.clone());
        let reveal = {
            let lines = lines.clone();
            move |at: usize| {
                let holds = |line: &Line| matches!(line, Line::Cells(cells) if cells.contains(&at));
                let Some(line) = lines.iter().position(holds) else {
                    return;
                };
                let (top, bottom) = (heights.start(line), heights.start(line + 1));
                let (from, tall) = (-scroll.offset().y, scroll.bounds().size.height);
                if top - head < from {
                    scroll.set_offset(point(px(0.0), head - top));
                } else if bottom + px(8.0) > from + tall {
                    scroll.set_offset(point(px(0.0), tall - bottom - px(8.0)));
                }
            }
        };
        move |event, window, cx| {
            let key = event.keystroke.key.as_str();
            let (search, at, grid) = {
                let now = state.read(cx);
                (now.search.clone(), now.at, now.grid.clone())
            };
            let typed = search.read(cx).value();
            let writes = search.focus_handle(cx);
            let walks = grid.is_focused(window);
            let cell = |at: usize| sections.iter().flat_map(|section| &section.cells).nth(at).cloned();
            match key {
                "escape" if state.read(cx).choosing_tone => {
                    let back = state.update(cx, |state, cx| {
                        state.choosing_tone = false;
                        cx.notify();
                        state.tone.clone()
                    });
                    window.focus(&back, cx);
                }
                "escape" if !typed.is_empty() => {
                    search.update(cx, |search, cx| search.set_value("", window, cx));
                    window.focus(&writes, cx);
                }
                "escape" => match &picker.close {
                    Some(close) => close(event, window, cx),
                    None => return,
                },
                "down" if writes.is_focused(window) && !sections.is_empty() => {
                    window.focus(&grid, cx);
                    reveal(at);
                }
                "enter" if writes.is_focused(window) && !typed.trim().is_empty() => {
                    if let Some(first) = cell(0) {
                        picker.pick(&first, window, cx);
                    }
                }
                "enter" | "space" if walks => {
                    if let Some(cell) = cell(at) {
                        picker.pick(&cell, window, cx);
                    }
                }
                "left" | "right" | "up" | "down" | "home" | "end" if walks => match step(&lines, at, key) {
                    Some(to) => {
                        state.update(cx, |state, cx| {
                            state.at = to;
                            cx.notify();
                        });
                        reveal(to);
                    }
                    None => window.focus(&writes, cx),
                },
                _ => return,
            }
            cx.stop_propagation();
        }
    }

    /// The search and the skin tone button, or the tones to choose from.
    fn head(&self, state: &Entity<Picking>, tone: usize, t: &Rc<Tokens>, window: &mut Window, cx: &mut App) -> Div {
        let side = t.target(t.density("control"));
        let radius = t.length("radius-md");
        let hand = |piece: &str, hand: &'static str| {
            let piece = piece.to_string();
            let paint = move |state: &str, t: &Tokens| t.try_paint(&format!("emoji-picker.base.{state}.{piece}"));
            let hover = paint("hover", t).unwrap_or_default();
            let ring = paint("focus", t).and_then(|paint| paint.outline);
            let face = div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .relative()
                .size(side)
                .rounded(radius)
                .text_role(t, TextRole::Emoji)
                .cursor_pointer()
                .hover(move |face| face.paint(hover))
                .child(hand);
            (face, ring)
        };
        let head = row().flex_none().gap(px(6.0)).pt(px(8.0)).px(px(8.0)).pb(px(6.0));
        if state.read(cx).choosing_tone {
            let chosen = t.paint("emoji-picker.base.chosen.toneChoice");
            let names: [SharedString; 6] = std::array::from_fn(|i| word(cx, &format!("emojiPicker.tones.{i}")));
            let faces: Vec<AnyElement> = names
                .into_iter()
                .enumerate()
                .map(|(i, name)| {
                    let (face, outline) = hand("toneChoice", HANDS[i]);
                    let handle = state.read(cx).hands[i].clone();
                    let visible = handle.is_focused(window) && window.last_input_was_keyboard();
                    let (picker, state) = (self.clone(), state.clone());
                    face.id(("hand", i))
                        .role(Role::RadioButton)
                        .aria_label(name.clone())
                        .aria_toggled(Toggled::from(i == tone))
                        .track_focus(&handle.tab_stop(true))
                        .when(i == tone, |face| face.paint(chosen))
                        .children(outline.filter(|_| visible).map(|o| ring(o, radius, px(0.0))))
                        .child(probe(name))
                        .on_click(move |_, window, cx| {
                            let back = state.update(cx, |state, _| {
                                state.choosing_tone = false;
                                state.tone.clone()
                            });
                            window.focus(&back, cx);
                            picker.take_tone(i, window, cx);
                        })
                        .into_any_element()
                })
                .collect();
            return head.child(
                row()
                    .id("tones")
                    .role(Role::RadioGroup)
                    .aria_label(word(cx, "emojiPicker.skinTone"))
                    .h(side)
                    .flex_1()
                    .justify_between()
                    .children(faces),
            );
        }
        let search = SearchField::new(&state.read(cx).search)
            .placeholder(word(cx, "emojiPicker.search"))
            .label(word(cx, "emojiPicker.searchLabel"))
            .shortcut(false);
        let button = self.tones.then(|| {
            let (face, outline) = hand("toneButton", HANDS[tone]);
            let name = word(cx, "emojiPicker.skinTone");
            let handle = state.read(cx).tone.clone();
            let visible = handle.is_focused(window) && window.last_input_was_keyboard();
            let state = state.clone();
            let face = face
                .id("tone")
                .role(Role::Button)
                .aria_label(name.clone())
                .aria_expanded(false)
                .track_focus(&handle.tab_stop(true))
                .children(outline.filter(|_| visible).map(|o| ring(o, radius, px(0.0))))
                .child(probe(name.clone()))
                .on_click(move |_, window, cx| {
                    let hand = state.update(cx, |state, cx| {
                        state.choosing_tone = true;
                        cx.notify();
                        state.hands[tone].clone()
                    });
                    window.focus(&hand, cx);
                });
            Tooltip::new(name).on("tone", visible, face, window, cx)
        });
        head.child(div().flex_1().min_w_0().child(search)).children(button)
    }

    fn grid(
        &self,
        id: ElementId,
        state: &Entity<Picking>,
        sections: Rc<Vec<Section>>,
        lines: Rc<Vec<Line>>,
        heights: RowHeights,
        covered: Covered,
        t: &Rc<Tokens>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let heading = {
            let paint = t.paint("emoji-picker.base.rest.heading");
            let t = t.clone();
            move |label: SharedString| {
                div()
                    .w_full()
                    .px(px(4.0))
                    .pt(px(6.0))
                    .pb(px(4.0))
                    .text_role(&t, TextRole::Badge)
                    .paint(paint)
                    .child(label)
            }
        };
        let handle = state.read(cx).grid.clone();
        let at = state.read(cx).at;
        let visible = handle.is_focused(window) && window.last_input_was_keyboard();
        let look = Look {
            hover: t.paint("emoji-picker.base.hover.cell"),
            focus: t.paint("emoji-picker.base.focus.cell"),
            radius: t.length("radius-md"),
        };
        let rows = {
            let (picker, state, heading) = (self.clone(), state.clone(), heading.clone());
            rows_in_view(heights, move |shown, width, window, cx| {
                let side = width / COLUMNS as f32;
                shown
                    .map(|line| match &lines[line] {
                        Line::Head(section) => heading(sections[*section].label.clone()).into_any_element(),
                        Line::Cells(range) => {
                            let cells = sections.iter().flat_map(|section| &section.cells);
                            let cells = cells.enumerate().skip(range.start).take(range.len());
                            row()
                                .children(cells.map(|(i, cell)| {
                                    picker.cell(&state, i, cell, side, look, visible && i == at, window, cx)
                                }))
                                .into_any_element()
                        }
                    })
                    .collect()
            })
        };
        div()
            .id("cells")
            .role(Role::Grid)
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .track_focus(&handle.tab_stop(true))
            .child(scroll_area(id, window, cx, |area| area.px(px(8.0)).pb(px(8.0)).child(rows)).flex_1())
            .child(
                div()
                    .absolute()
                    .top(covered.up)
                    .left(px(8.0))
                    .right(px(8.0))
                    .child(heading(covered.label)),
            )
            .into_any_element()
    }

    fn cell(
        &self,
        state: &Entity<Picking>,
        i: usize,
        cell: &PickedEmoji,
        side: Pixels,
        look: Look,
        focused: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let (picker, state, picked) = (self.clone(), state.clone(), cell.clone());
        let outline = look.focus.outline.filter(|_| focused);
        let face = div()
            .id(("cell", i))
            .role(Role::GridCell)
            .aria_label(cell.name.clone())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(side)
            .rounded(look.radius)
            .text_role(&tokens(window, cx), TextRole::Emoji)
            .cursor_pointer()
            .when(focused, |face| face.paint(look.focus).aria_active_descendant())
            .hover(move |face| face.paint(look.hover))
            .child(cell.emoji.clone())
            .children(outline.map(|o| ring(o, look.radius, px(0.0))))
            .child(probe(cell.name.clone()))
            .on_click(move |_, window, cx| {
                state.update(cx, |state, _| state.at = i);
                picker.pick(&picked, window, cx);
            });
        Tooltip::new(cell.name.clone()).on(("cell", i), focused, face, window, cx)
    }

    /// A tab for each kind along the foot, which scrolls to it.
    fn tabs(
        &self,
        state: &Entity<Picking>,
        recent: bool,
        searching: bool,
        in_view: Option<EmojiGroup>,
        t: &Rc<Tokens>,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let groups: Vec<Option<EmojiGroup>> = recent
            .then_some(None)
            .into_iter()
            .chain(EmojiGroup::ALL.map(Some))
            .collect();
        let current = groups.iter().position(|group| *group == in_view).filter(|_| !searching);
        let handle = state.read(cx).tabs.clone();
        let focused = handle.is_focused(window);
        if !focused && state.read(cx).tab.is_some() {
            state.update(cx, |state, _| state.tab = None);
        }
        let at = state.read(cx).tab.or(current).unwrap_or(0);
        let visible = focused && window.last_input_was_keyboard();
        let show = {
            let state = state.clone();
            Rc::new(move |group: Option<EmojiGroup>, window: &mut Window, cx: &mut App| {
                let search = state.update(cx, |state, cx| {
                    state.go = Some(group);
                    cx.notify();
                    state.search.clone()
                });
                search.update(cx, |search, cx| search.set_value("", window, cx));
            })
        };
        let radius = t.length("radius-md");
        let paint = |state: &str| t.paint(&format!("emoji-picker.base.{state}.tab"));
        let (rest, hover, lit, outline) = (paint("rest"), paint("hover"), paint("current"), paint("focus").outline);
        let bar = t.paint("emoji-picker.base.current.tabMark");
        let tabs: Vec<AnyElement> = groups
            .iter()
            .enumerate()
            .map(|(i, group)| {
                let name = group_name(*group, cx);
                let on = current == Some(i);
                let (group, show) = (*group, show.clone());
                let face = div()
                    .id(("tab", i))
                    .role(Role::Tab)
                    .aria_label(name.clone())
                    .aria_selected(on)
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded(radius)
                    .cursor_pointer()
                    .paint(if on { lit } else { rest })
                    .hover(move |face| face.paint(hover))
                    .child(group_key(group).1.size(px(16.0)))
                    .when(on, |face| {
                        face.child(
                            div()
                                .absolute()
                                .left(px(6.0))
                                .right(px(6.0))
                                .bottom(px(-4.0))
                                .h(px(2.0))
                                .rounded_full()
                                .paint(bar),
                        )
                    })
                    .children(outline.filter(|_| visible && i == at).map(|o| ring(o, radius, px(0.0))))
                    .child(probe(name.clone()))
                    .on_click(move |_, window, cx| show(group, window, cx));
                Tooltip::new(name)
                    .on(("tab", i), visible && i == at, face, window, cx)
                    .into_any_element()
            })
            .collect();
        let state = state.clone();
        row()
            .id("tabs")
            .role(Role::Toolbar)
            .aria_label(word(cx, "emojiPicker.tabs"))
            .flex_none()
            .justify_between()
            .gap(px(2.0))
            .px(px(6.0))
            .py(px(4.0))
            .border_t_1()
            .border_color(t.paint("emoji-picker.base.rest.tabs").rule.unwrap_or_default())
            .track_focus(&handle.tab_stop(true))
            .on_key_down(move |event, window, cx| {
                let to = match event.keystroke.key.as_str() {
                    "left" => at.saturating_sub(1),
                    "right" => (at + 1).min(groups.len() - 1),
                    "enter" | "space" => {
                        cx.stop_propagation();
                        return show(groups[at], window, cx);
                    }
                    _ => return,
                };
                cx.stop_propagation();
                state.update(cx, |state, cx| {
                    state.tab = Some(to);
                    cx.notify();
                });
            })
            .children(tabs)
    }
}

#[derive(Clone, Copy)]
struct Look {
    hover: Paint,
    focus: Paint,
    radius: Pixels,
}

type Trigger = Box<dyn FnOnce(&PopoverHandle, &mut Window, &mut App) -> AnyElement>;

/// The picker in a popover, which closes after the user picks an emoji.
#[derive(IntoElement)]
pub struct EmojiPickerPopover {
    picker: EmojiPicker,
    place: Place,
    corner: Option<Pixels>,
    open: Option<bool>,
    default_open: bool,
    close_on_pick: bool,
    trigger: Option<Trigger>,
    change: Option<Rc<dyn Fn(&bool, &mut Window, &mut App)>>,
}

impl EmojiPickerPopover {
    pub fn new(picker: EmojiPicker) -> Self {
        Self {
            picker,
            place: Place::new(Side::Top, Align::Start),
            corner: None,
            open: None,
            default_open: false,
            close_on_pick: true,
            trigger: None,
            change: None,
        }
    }

    /// The control that opens the picker:
    /// `|picker, _, cx| Button::new("react", "React").menu(picker.is_open(cx)).on_click(picker.toggles())`.
    pub fn trigger<E: IntoElement>(
        mut self,
        trigger: impl FnOnce(&PopoverHandle, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.trigger = Some(Box::new(|handle, window, cx| {
            trigger(handle, window, cx).into_any_element()
        }));
        self
    }

    pub fn place(mut self, place: Place) -> Self {
        self.place = place;
        self
    }

    /// The corner radius, for a picker on top of a surface that is rounder than a popup.
    pub fn corner(mut self, radius: impl Into<Option<Pixels>>) -> Self {
        self.corner = radius.into();
        self
    }

    pub fn open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.open = open.into();
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn close_on_pick(mut self, close: bool) -> Self {
        self.close_on_pick = close;
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for EmojiPickerPopover {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self {
            mut picker,
            corner,
            close_on_pick,
            trigger,
            change,
            ..
        } = self;
        let mut popover = Popover::new((picker.id.clone(), "popover"))
            .place(self.place)
            .default_open(self.default_open);
        if let Some(open) = self.open {
            popover = popover.open(open);
        }
        if let Some(change) = change {
            popover = popover.on_open_change(move |open, window, cx| change(open, window, cx));
        }
        if let Some(trigger) = trigger {
            popover = popover.trigger(trigger);
        }
        popover.content(move |handle, _, window, cx| {
            let closes = handle.clone();
            picker.close = Some(Rc::new(move |_, window, cx| closes.hide(window, cx)));
            if close_on_pick {
                let (closes, select) = (handle.clone(), picker.select.take());
                picker.select = Some(Rc::new(move |picked, window, cx| {
                    closes.hide(window, cx);
                    if let Some(select) = &select {
                        select(picked, window, cx);
                    }
                }));
            }
            popup_surface(&tokens(window, cx))
                .when_some(corner, |surface, corner| surface.rounded(corner))
                .child(picker)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_restart_at_each_section() {
        assert_eq!(
            lines(&[3, 10]),
            [
                Line::Head(0),
                Line::Cells(0..3),
                Line::Head(1),
                Line::Cells(3..11),
                Line::Cells(11..13)
            ]
        );
    }

    #[test]
    fn the_arrows_cross_sections_and_stop_at_the_ends() {
        let lines = lines(&[3, 10]);
        let to = |at, key| step(&lines, at, key);
        assert_eq!(to(2, "right"), Some(3));
        assert_eq!(to(12, "right"), Some(12));
        assert_eq!(to(0, "left"), Some(0));
        // to the row's last cell where it is shorter, and out of the grid from the first
        assert_eq!(to(8, "up"), Some(2));
        assert_eq!(to(8, "down"), Some(12));
        assert_eq!(to(12, "down"), Some(12));
        assert_eq!(to(1, "up"), None);
        assert_eq!(to(5, "end"), Some(12));
    }
}
