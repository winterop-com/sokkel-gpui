//! The choice of a block for a step. It is a searchable list on top of a canvas, or the list of
//! blocks beside it, for a drag or a press.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, Entity, Focusable as _, KeyDownEvent, Pixels, Role, SharedString, Size,
    Subscription, Window, div, prelude::*, px,
};
use sokkel_gpui::parts::pressable;
use sokkel_gpui::{
    Chip, DragPreview, GroupLabel, InputEvent, InputState, Outline, PaintExt, SearchField, TextExt, TextRole, Tokens,
    Tooltip, col, focus_outline, icons, ring, row, scroll_area, scroll_state, search_bar, tokens, word,
};

use crate::blocks::{BlockGroup, PipelineBlock, group_blocks};

const WIDTH: Pixels = px(256.0);
/// The tallest a picker is.
const HEIGHT: f32 = 320.0;
const GLYPH_BOX: f32 = 28.0;

type Pick = Rc<dyn Fn(&PipelineBlock, &mut Window, &mut App)>;
type Close = Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>;

/// One block as a row: its glyph, its title (in the code face where that is its kind), under it the
/// kind of a named one or, `described`, its description, and its badge at the end.
fn block_row(block: &PipelineBlock, lit: bool, described: bool, t: &Tokens) -> Div {
    let named = block.named().is_some();
    let words = block.description.clone().filter(|words| described && !words.is_empty());
    let muted = t.color("muted-foreground");
    let code = |role| t.mono_within(400.0, t.role(role).size);
    let under = match words {
        Some(words) => Some(div().text_role(t, TextRole::Xs).line_clamp(2).child(words)),
        None => named.then(|| {
            let kind = div()
                .text_role(t, TextRole::Xs)
                .font_family(code(TextRole::Xs))
                .truncate();
            kind.child(block.kind.clone())
        }),
    };
    let title = div().truncate().line_height(px(20.0)).child(block.title().clone());
    let badge = block.shown_badge().map(|badge| {
        let id = SharedString::from(format!("{} badge", block.kind));
        let chip = Chip::new(id, badge.label.clone()).tone(badge.tone);
        let chip = match &badge.title {
            Some(title) => chip.title(title.clone()),
            None => chip,
        };
        div().flex_none().self_start().child(chip)
    });
    row()
        .w_full()
        .min_w_0()
        .gap(px(10.0))
        .child(
            row()
                .flex_none()
                .justify_center()
                .size(px(GLYPH_BOX))
                .border_1()
                .border_color(t.color(if lit { "border-strong" } else { "border" }))
                .corner(t, "control")
                .bg(t.color("background"))
                .text_color(if lit { t.color("foreground") } else { muted })
                .child(block.icon.unwrap_or(icons::BOX).size(px(14.0))),
        )
        .child(
            col()
                .flex_1()
                .min_w_0()
                .child(match named {
                    true => title.text_role(t, TextRole::Sm).line_height(px(20.0)),
                    false => title
                        .text_role(t, TextRole::Sm)
                        .font_family(code(TextRole::Sm))
                        .line_height(px(20.0)),
                })
                .children(under.map(|under| under.line_height(px(16.0)).text_color(muted))),
        )
        .children(badge)
}

/// What a list says with nothing to list.
fn said(words: SharedString, t: &Tokens) -> Div {
    row()
        .justify_center()
        .px(px(8.0))
        .py(px(20.0))
        .text_center()
        .text_role(t, TextRole::Sm)
        .text_color(t.color("muted-foreground"))
        .child(words)
}

/// What is typed in a picker, and the row Enter picks.
struct Search {
    input: Entity<InputState>,
    query: SharedString,
    at: usize,
    _typed: Subscription,
}

impl Search {
    fn new(words: SharedString, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(words));
        window.focus(&input.focus_handle(cx), cx);
        let typed = cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                (this.query, this.at) = (input.read(cx).value().clone(), 0);
                cx.notify();
            }
        });
        Self {
            input,
            query: SharedString::default(),
            at: 0,
            _typed: typed,
        }
    }
}

/// A searchable list of blocks, from which the user chooses one for a new step. The step can go
/// after a step, between two steps, or at the end of a connection.
///
/// The search gets the focus. The arrow keys move through the list, and Enter chooses a block.
/// Escape clears the search, or closes the picker when the search is empty. Give it only the blocks
/// that fit in the place of the new step, and put it in a [`crate::GraphOverlay`].
#[derive(IntoElement)]
pub struct BlockPicker {
    id: ElementId,
    blocks: Vec<PipelineBlock>,
    groups: Vec<BlockGroup>,
    title: Option<SharedString>,
    placeholder: Option<SharedString>,
    loading: bool,
    described: bool,
    width: Pixels,
    height: Pixels,
    pick: Option<Pick>,
    close: Option<Close>,
}

impl BlockPicker {
    pub fn new(
        id: impl Into<ElementId>,
        blocks: impl IntoIterator<Item = PipelineBlock>,
        groups: impl IntoIterator<Item = BlockGroup>,
    ) -> Self {
        Self {
            id: id.into(),
            blocks: blocks.into_iter().collect(),
            groups: groups.into_iter().collect(),
            title: None,
            placeholder: None,
            loading: false,
            described: false,
            width: WIDTH,
            height: px(HEIGHT),
            pick: None,
            close: None,
        }
    }

    /// The place of the new step, as text above the search: "After validate".
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The text in the empty search field. The default is "Find a block".
    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// Whether the blocks still load. The picker then shows this, and Enter chooses nothing.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Shows the description of each block on its own line below the title.
    pub fn show_descriptions(mut self) -> Self {
        self.described = true;
        self
    }

    /// The width of the picker. The default is 256.
    pub fn width(mut self, width: impl Into<Pixels>) -> Self {
        self.width = width.into();
        self
    }

    /// The maximum room of the picker, as given by an overlay.
    pub fn room(mut self, room: Size<f32>) -> Self {
        self.width = self.width.min(px(room.width));
        self.height = px(HEIGHT.min(room.height));
        self
    }

    /// Called when the user chooses a block, with Enter or a press.
    pub fn on_select(mut self, pick: impl Fn(&PipelineBlock, &mut Window, &mut App) + 'static) -> Self {
        self.pick = Some(Rc::new(pick));
        self
    }

    /// Called on a press of Escape in an empty search.
    pub fn on_close(mut self, close: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(close));
        self
    }
}

impl RenderOnce for BlockPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let words = self.placeholder.unwrap_or_else(|| word(cx, "blockPicker.search"));
        let search = window.use_keyed_state((self.id.clone(), "search"), cx, |window, cx| {
            Search::new(words, window, cx)
        });
        let now = search.read(cx);
        let input = now.input.clone();
        let listed = match self.loading {
            true => Vec::new(),
            false => group_blocks(&self.blocks, &self.groups, &now.query),
        };
        let flat: Rc<[PipelineBlock]> = listed
            .iter()
            .flat_map(|(_, inside)| inside)
            .map(|nth| self.blocks[*nth].clone())
            .collect();
        let at = now.at.min(flat.len().saturating_sub(1));

        // the list's children, headings among them, and where each block stands there
        let mut lines: Vec<AnyElement> = Vec::new();
        let mut places = Vec::new();
        for (group, inside) in &listed {
            let head = div().px(px(8.0)).pt(px(6.0)).pb(px(2.0));
            lines.push(head.child(GroupLabel::new(group.label.clone())).into_any_element());
            for nth in inside {
                let block = &self.blocks[*nth];
                let mine = places.len();
                places.push(lines.len());
                let (search, picks, pick) = (search.clone(), flat.clone(), self.pick.clone());
                let id = ElementId::from(("block", mine));
                let line = div()
                    .id(id.clone())
                    .role(Role::ListBoxOption)
                    .aria_label(block.title().clone())
                    .aria_selected(mine == at)
                    .px(px(6.0))
                    .py(px(4.0))
                    .corner(&t, "chip")
                    .cursor_pointer()
                    .when(mine == at, |line| line.bg(t.color("muted")))
                    .on_mouse_move(move |_, _, cx| {
                        if search.read(cx).at != mine {
                            search.update(cx, |search, cx| {
                                search.at = mine;
                                cx.notify();
                            });
                        }
                    })
                    .on_click(move |_, window, cx| {
                        if let Some(pick) = &pick {
                            pick(&picks[mine], window, cx);
                        }
                    })
                    .child(sokkel_gpui::probe(block.title().clone()))
                    .child(block_row(block, mine == at, self.described, &t));
                let hint = block.description.clone().filter(|_| !self.described);
                lines.push(match hint {
                    Some(words) => Tooltip::new(words)
                        .beside()
                        .on(id, false, line, window, cx)
                        .into_any_element(),
                    None => line.into_any_element(),
                });
            }
        }
        if flat.is_empty() {
            let key = match () {
                () if self.loading => "blockPicker.loading",
                () if self.blocks.is_empty() => "blockPicker.nothing",
                () => "blockPicker.none",
            };
            lines.push(said(word(cx, key), &t).into_any_element());
        }

        let scroll = scroll_state((self.id.clone(), "list"), window, cx);
        let keys = {
            let (search, picks, pick, close) = (search.clone(), flat.clone(), self.pick.clone(), self.close.clone());
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                match event.keystroke.key.as_str() {
                    "enter" => {
                        if let (Some(block), Some(pick)) = (picks.get(at), &pick) {
                            pick(block, window, cx);
                        }
                    }
                    key @ ("down" | "up") if !picks.is_empty() => {
                        let step = if key == "down" { 1 } else { picks.len() - 1 };
                        let next = (at + step) % picks.len();
                        scroll.scroll_to_item(places[next]);
                        search.update(cx, |search, cx| {
                            search.at = next;
                            cx.notify();
                        });
                    }
                    "escape" if !search.read(cx).query.is_empty() => {
                        let input = search.read(cx).input.clone();
                        input.update(cx, |input, cx| input.set_value("", window, cx));
                    }
                    "escape" => match &close {
                        Some(close) => close(event, window, cx),
                        None => return,
                    },
                    _ => return,
                }
                cx.stop_propagation();
            }
        };
        let name = word(cx, "blockPicker.list");
        let title = self.title.map(|title| {
            let line = div().flex_none().px(px(12.0)).pt(px(10.0)).truncate();
            line.text_role(&t, TextRole::Badge)
                .text_color(t.color("muted-foreground"))
                .child(title)
        });
        col()
            .id(self.id.clone())
            .w(self.width)
            .max_h(self.height)
            .overflow_hidden()
            .border_1()
            .border_color(t.color("border"))
            .corner(&t, "control")
            .elevation(&t, "pop")
            .bg(t.color("popover"))
            .text_color(t.color("popover-foreground"))
            .on_key_down(keys)
            .children(title)
            .child(search_bar(&input, &t, cx))
            .child(
                scroll_area((self.id, "list"), window, cx, |list| {
                    list.role(Role::ListBox).aria_label(name).p(px(4.0)).children(lines)
                })
                .flex_shrink(1.0),
            )
    }
}

/// The blocks for a pipeline, listed in their groups below a search. The user can drag a block to a
/// canvas whose editing accepts dropped items. A press chooses the block. The palette fills its
/// column, and its list scrolls. The app holds the search in an [`InputState`].
#[derive(IntoElement)]
pub struct BlockPalette {
    id: ElementId,
    search: Entity<InputState>,
    blocks: Vec<PipelineBlock>,
    groups: Vec<BlockGroup>,
    pick: Option<Pick>,
}

impl BlockPalette {
    pub fn new(
        id: impl Into<ElementId>,
        search: &Entity<InputState>,
        blocks: impl IntoIterator<Item = PipelineBlock>,
        groups: impl IntoIterator<Item = BlockGroup>,
    ) -> Self {
        Self {
            id: id.into(),
            search: search.clone(),
            blocks: blocks.into_iter().collect(),
            groups: groups.into_iter().collect(),
            pick: None,
        }
    }

    /// Called on a press on a block, for example to add it after the chosen step.
    pub fn on_select(mut self, pick: impl Fn(&PipelineBlock, &mut Window, &mut App) + 'static) -> Self {
        self.pick = Some(Rc::new(pick));
        self
    }
}

impl RenderOnce for BlockPalette {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let query = self.search.read(cx).value().clone();
        let listed = group_blocks(&self.blocks, &self.groups, &query);
        let mut sections: Vec<AnyElement> = Vec::new();
        for (group, inside) in &listed {
            let head = GroupLabel::new(group.label.clone()).heading(3);
            sections.push(div().px(px(8.0)).pt(px(8.0)).pb(px(4.0)).child(head).into_any_element());
            for nth in inside {
                sections.push(self.block(&self.blocks[*nth], &t, window, cx));
            }
        }
        if listed.is_empty() {
            sections.push(said(word(cx, "blockPalette.none"), &t).into_any_element());
        }
        let line = t.color("border");
        let field = SearchField::new(&self.search)
            .placeholder(word(cx, "blockPalette.search"))
            .shortcut(false);
        col()
            .id(self.id.clone())
            .role(Role::Navigation)
            .aria_label(word(cx, "blockPalette.label"))
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .border_1()
            .border_color(line)
            .corner(&t, "surface")
            .bg(t.color("card"))
            .child(
                div()
                    .flex_none()
                    .p(px(8.0))
                    .border_b_1()
                    .border_color(line)
                    .child(field),
            )
            .child(
                scroll_area((self.id.clone(), "list"), window, cx, |list| {
                    list.p(px(6.0)).children(sections)
                })
                .flex_1(),
            )
            .child(
                div()
                    .flex_none()
                    .px(px(12.0))
                    .py(px(8.0))
                    .border_t_1()
                    .border_color(line)
                    .text_role(&t, TextRole::Help)
                    .text_color(t.color("muted-foreground"))
                    .child(word(cx, "blockPalette.hint")),
            )
    }
}

impl BlockPalette {
    fn block(&self, block: &PipelineBlock, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
        let id = ElementId::from((ElementId::from("block"), block.kind.clone()));
        let (el, focus) = pressable(id.clone(), block.title().clone(), window, cx);
        let outline = focus_outline(t);
        let inside = Outline {
            offset: -outline.width,
            ..outline
        };
        let (radius, wash) = (t.radius("control"), t.color("hover"));
        let el = el
            .relative()
            .w_full()
            .px(px(6.0))
            .py(px(4.0))
            .rounded(radius)
            .cursor_grab()
            .hover(move |el| el.bg(wash))
            .on_drag(block.drag(), DragPreview::new)
            .when_some(self.pick.clone(), |el, pick| {
                let block = block.clone();
                el.on_click(move |_, window, cx| pick(&block, window, cx))
            })
            .child(block_row(block, false, false, t))
            .when(focus.visible, |el| el.child(ring(inside, radius, px(0.0))));
        match block.description.clone() {
            Some(words) => Tooltip::new(words)
                .beside()
                .on(id, focus.visible, el, window, cx)
                .into_any_element(),
            None => el.into_any_element(),
        }
    }
}
