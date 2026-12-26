//! Page header (sokkel-design `parts/page-header`): the title of a page, facts about it, and its actions with the
//! primary one last. Its layout depends on the width of its own container, never on the width of the window.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, ElementId, Pixels, Role, SharedString, Window, div, prelude::*, px};

use super::{Toolbar, ToolbarItem, own_width, pressable, shell};
use crate::{
    IconButton, PaintExt, TextExt, TextRole, Tooltip, col, focus_outline, icons, prose, ring, row, tokens, tracked,
    widgets::button::Click, word,
};

/// One place above a page. It is a link if it has an action.
#[derive(Clone)]
pub struct Crumb {
    pub(crate) label: SharedString,
    pub(crate) code: bool,
    pub(crate) go: Option<Click>,
}

impl Crumb {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            code: false,
            go: None,
        }
    }

    /// A code, shown in the code face.
    pub fn code(mut self) -> Self {
        self.code = true;
        self
    }

    pub fn on_click(mut self, go: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.go = Some(Rc::new(go));
        self
    }
}

#[derive(IntoElement)]
pub struct PageHeader {
    id: ElementId,
    title: Option<SharedString>,
    title_element: Option<AnyElement>,
    code: Option<SharedString>,
    count: Option<SharedString>,
    description: Option<SharedString>,
    description_element: Option<AnyElement>,
    meta: Vec<AnyElement>,
    aside: Option<AnyElement>,
    lead: Option<(AnyElement, Pixels)>,
    actions: Vec<AnyElement>,
    items: Vec<ToolbarItem>,
    primary: Option<ToolbarItem>,
    words_only: bool,
    actions_fill: bool,
    trail: Vec<Crumb>,
    trail_in_top: bool,
    back: Option<Click>,
    back_label: Option<SharedString>,
    single_line: Option<bool>,
}

impl PageHeader {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            title: Some(title.into()),
            ..Self::blank(id)
        }
    }

    /// The page of a thing that has no name of its own. Its code is the title.
    pub fn of_code(id: impl Into<ElementId>, code: impl Into<SharedString>) -> Self {
        Self {
            code: Some(code.into()),
            ..Self::blank(id)
        }
    }

    fn blank(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            title: None,
            title_element: None,
            code: None,
            count: None,
            description: None,
            description_element: None,
            meta: Vec::new(),
            aside: None,
            lead: None,
            actions: Vec::new(),
            items: Vec::new(),
            primary: None,
            words_only: false,
            actions_fill: false,
            trail: Vec::new(),
            trail_in_top: true,
            back: None,
            back_label: None,
            single_line: None,
        }
    }

    /// An element in place of the title, such as a title that the user edits in its place.
    pub fn title_element(mut self, title: impl IntoElement) -> Self {
        self.title_element = Some(title.into_any_element());
        self
    }

    /// The code of the thing, below the title.
    pub fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// A short count beside the title, such as the number of loaded rows.
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }

    /// A sentence below the title: what the page contains.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// An element in place of the description, such as a description that the user edits in its place.
    pub fn description_element(mut self, description: impl IntoElement) -> Self {
        self.description_element = Some(description.into_any_element());
        self
    }

    /// Adds a small fact below the title.
    pub fn meta(mut self, fact: impl IntoElement) -> Self {
        self.meta.push(fact.into_any_element());
        self
    }

    /// A picture before the block of the title, vertically centered on it.
    pub fn aside(mut self, picture: impl IntoElement) -> Self {
        self.aside = Some(picture.into_any_element());
        self
    }

    /// An element before the actions that is not an action and never folds, and the width to keep for it.
    pub fn lead(mut self, lead: impl IntoElement, width: impl Into<Pixels>) -> Self {
        self.lead = Some((lead.into_any_element(), width.into()));
        self
    }

    /// Adds a button at the end of the row. Add the primary one last.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// Actions that move into More, with the last one first, when the header becomes narrower.
    pub fn items(mut self, items: impl IntoIterator<Item = ToolbarItem>) -> Self {
        self.items.extend(items);
        self
    }

    /// The filled action after the items. It never folds.
    pub fn primary(mut self, item: ToolbarItem) -> Self {
        self.primary = Some(item);
        self
    }

    /// Shows the items with only their words. Their icons show only in More.
    pub fn words_only(mut self) -> Self {
        self.words_only = true;
        self
    }

    /// The actions fill the space beside the title. Without it, they have their own width.
    pub fn actions_fill(mut self) -> Self {
        self.actions_fill = true;
        self
    }

    /// The places above the page, with the nearest last. In a shell, they show in its top bar.
    pub fn trail(mut self, trail: impl IntoIterator<Item = Crumb>) -> Self {
        self.trail = trail.into_iter().collect();
        self
    }

    /// Whether the trail shows in the top bar of a shell. With false, it shows above the title there too.
    pub fn trail_in_top(mut self, in_top: bool) -> Self {
        self.trail_in_top = in_top;
        self
    }

    pub fn on_back(mut self, back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.back = Some(Rc::new(back));
        self
    }

    /// The name of the place that the back link leads to, in place of "Back".
    pub fn back_label(mut self, words: impl Into<SharedString>) -> Self {
        self.back_label = Some(words.into());
        self
    }

    /// Shows the title on one line. A long title is cut, and the full title shows on hover, as for a code as the title.
    pub fn single_line(mut self, single: bool) -> Self {
        self.single_line = Some(single);
        self
    }
}

impl RenderOnce for PageHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // what it keeps is its own, beside another of its kind
        window.with_id(self.id.clone(), |window| self.draw(window, cx))
    }
}

impl PageHeader {
    fn draw(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("page-header.base.{state}.{piece}"));
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let wide = width.unwrap_or(window.viewport_size().width) >= px(512.0);
        let to_top = self.trail_in_top && shell::state_trail(&self.trail, cx);
        let trailed = !to_top && !self.trail.is_empty();

        let by_code = self.title.is_none() && self.title_element.is_none();
        let one_line = self.single_line.unwrap_or(by_code);
        let words = self.title.clone().or_else(|| self.code.clone()).unwrap_or_default();
        let title_spec = t.role(TextRole::PageTitle);
        let tracking = title_spec.tracking;
        // the shell moves the focus here when the route changes
        let handle = window.use_keyed_state((self.id.clone(), "heading"), cx, |_, cx| cx.focus_handle());
        let handle = handle.read(cx).clone();
        shell::state_heading(&handle, cx);
        let heading = div()
            .id("title")
            .role(Role::Heading)
            .aria_level(1)
            .aria_label(words.clone())
            .track_focus(&handle)
            .min_w_0()
            .map(|h| {
                if by_code {
                    h.code_role(&t, TextRole::PageTitle)
                } else {
                    h.text_role(&t, TextRole::PageTitle)
                }
            })
            .paint(paint(if by_code { "codeTitle" } else { "rest" }, "title"));
        let heading = match self.title_element {
            Some(title) => heading.child(title),
            None if one_line => heading.child(tracked(words.clone(), tracking)),
            None => heading.flex().flex_wrap().children(
                line_parts(&words)
                    .into_iter()
                    .map(|part| tracked(part.to_owned(), tracking))
                    .collect::<Vec<_>>(),
            ),
        };
        let heading = if one_line {
            Tooltip::new(words)
                .on("title", false, heading, window, cx)
                .into_any_element()
        } else {
            heading.into_any_element()
        };
        let help = t.role(TextRole::Help);
        let title_row = row()
            .items_start()
            .min_w_0()
            .gap(px(8.0))
            .child(heading)
            .children(self.count.map(|count| {
                div()
                    .flex_none()
                    .pt(title_spec.baseline() - help.baseline())
                    .text_role(&t, TextRole::Help)
                    .tabular()
                    .paint(paint("rest", "count"))
                    .child(count)
            }));

        let trail = trailed.then(|| {
            row()
                .id("trail")
                .role(Role::Navigation)
                .aria_label(word(cx, "pageHeader.trail"))
                .min_w_0()
                .gap(px(4.0))
                .text_role(&t, TextRole::Help)
                .paint(paint("rest", "crumb"))
                .children(self.trail.into_iter().enumerate().map(|(i, crumb)| {
                    let label = crumb.label.clone();
                    let face = match crumb.go {
                        Some(go) => {
                            let (face, focus) = pressable(("crumb", i), label.clone(), window, cx);
                            face.role(Role::Link)
                                .hover(|f| f.paint(paint("hover", "crumb")))
                                .on_click(move |event, window, cx| go(event, window, cx))
                                .when(focus.visible, |f| {
                                    f.child(ring(focus_outline(&t), t.length("radius-sm"), px(0.0)))
                                })
                        }
                        None => div().id(("crumb", i)),
                    };
                    row()
                        .min_w_0()
                        .gap(px(4.0))
                        .child(
                            face.min_w_0()
                                .when(crumb.code, |f| f.code_role(&t, TextRole::Help))
                                .child(div().truncate().child(label)),
                        )
                        .child(icons::CHEVRON_RIGHT.size(px(12.0)).ink(paint("rest", "chevron").ink))
                }))
        });

        let quiet = |key: &str| div().text_role(&t, TextRole::Help).paint(paint("rest", key));
        let description = self
            .description_element
            .or_else(|| self.description.map(|words| prose(words).into_any_element()));
        let shares = description.is_some() || !self.meta.is_empty();
        let beside = self.aside.is_some();
        let lines = col()
            .min_w_0()
            .flex_1()
            .children(trail)
            .child(title_row)
            .children(
                self.code
                    .filter(|_| !by_code)
                    .map(|code| quiet("code").code_role(&t, TextRole::Help).truncate().child(code)),
            )
            .children(description.map(|description| {
                div()
                    .mt(px(4.0))
                    .max_w(px(65.0 * 0.54 * t.role(TextRole::Body).size))
                    .text_role(&t, TextRole::Body)
                    .paint(paint("rest", "description"))
                    .child(description)
            }))
            .when(!self.meta.is_empty(), |b| {
                b.child(
                    quiet("meta")
                        .mt(px(6.0))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_x(px(12.0))
                        .gap_y(px(4.0))
                        .children(self.meta),
                )
            });
        let folding = !self.items.is_empty() || self.primary.is_some();
        let fill = folding || self.actions_fill;
        let square = t.density("control-sm");
        let back_label = self.back_label.unwrap_or_else(|| word(cx, "pageHeader.back"));
        let back = self.back.map(|back| {
            // level with the title's line, under the trail's
            let over = if trailed { help.line_height } else { 0.0 };
            div()
                .self_start()
                .mt(px(over + (title_spec.line_height - f32::from(t.target(square))) / 2.0))
                .child(
                    IconButton::new("back", icons::CHEVRON_LEFT, back_label)
                        .on_click(move |event, window, cx| back(event, window, cx)),
                )
        });
        let block = row()
            .min_w_0()
            .items_center()
            .gap(px(if beside { 12.0 } else { 8.0 }))
            .children(back)
            .children(self.aside.map(|aside| div().flex_none().child(aside)))
            .child(lines)
            .map(|b| match (fill, shares, wide) {
                (true, _, wide) => b.flex_shrink_1().when(wide, |b| b.max_w(gpui::relative(0.6))),
                (_, true, _) => b.flex_grow_1().flex_shrink_1().flex_basis(px(256.0)),
                (_, _, true) => b.flex_1().min_w(px(128.0)),
                _ => b.flex_grow_1().flex_shrink_1(),
            });

        let lead = self.lead;
        let actions = self.actions;
        let any = lead.is_some() || !actions.is_empty();
        let tools = if folding {
            let bar = Toolbar::new("tools", self.items)
                .primary(self.primary)
                .words_only(self.words_only)
                .outline()
                .at_end();
            let bar = match lead {
                Some((lead, width)) => bar.lead(lead, width),
                None => bar,
            };
            Some(
                row()
                    .min_w_0()
                    .flex_grow_1()
                    .flex_shrink_1()
                    .flex_basis(px(128.0))
                    .justify_end()
                    .gap(px(8.0))
                    .child(bar)
                    .children(actions),
            )
        } else {
            any.then(|| {
                row()
                    .gap(px(8.0))
                    .map(|a| {
                        if fill {
                            a.min_w_0().flex_grow_1().flex_shrink_1().flex_basis(px(128.0))
                        } else {
                            a.flex_none().max_w_full().flex_wrap()
                        }
                    })
                    .children(lead.map(|(lead, _)| lead))
                    .children(actions)
            })
        };
        row()
            .id(self.id)
            .relative()
            .w_full()
            .items_end()
            .justify_between()
            .gap_x(px(16.0))
            .gap_y(px(12.0))
            .when(!(fill && wide), |h| h.flex_wrap())
            .child(ruler)
            .child(block)
            .children(tools)
    }
}

/// The pieces a title may be wrapped between: after a space, and between characters of the scripts
/// written without them, but never before a mark that closes.
fn line_parts(words: &str) -> Vec<&str> {
    let unspaced = |c: char| matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}');
    let closes = |c: char| {
        matches!(
            c,
            '\u{3001}' | '\u{3002}' | '\u{300d}' | '\u{300f}' | '\u{3011}' | '\u{30fc}'
        )
    };
    let mut parts = Vec::new();
    let mut from = 0;
    for ((_, before), (at, after)) in words.char_indices().zip(words.char_indices().skip(1)) {
        if (before == ' ' && after != ' ') || (unspaced(before) && !closes(after) && after != ' ') {
            parts.push(&words[from..at]);
            from = at;
        }
    }
    parts.push(&words[from..]);
    parts
}

#[cfg(test)]
mod tests {
    use super::line_parts;

    #[test]
    fn a_title_wraps_at_spaces_and_between_unspaced_characters() {
        assert_eq!(line_parts("Harbor sensors"), ["Harbor ", "sensors"]);
        assert_eq!(
            line_parts("\u{6e2f}\u{53e3}\u{3002}A1"),
            ["\u{6e2f}", "\u{53e3}\u{3002}", "A1"]
        );
        assert_eq!(line_parts(""), [""]);
    }
}
