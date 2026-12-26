//! Code to read, not to edit. [`CodeText`] is code in the `code-*` colors. [`CodeBlock`] puts a frame around it, with a
//! title, line numbers and a copy button.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, ClickEvent, ClipboardItem, Div, ElementId, Entity, FocusHandle, Hsla, Role, ScrollHandle, SharedString,
    Window, div, prelude::*, px,
};

use super::code::{CodeLanguage, CodeTag, CodeToken};
use super::code_editor::LARGE_DOCUMENT;
use super::rich_text::{Face, RichText};
use crate::{
    Button, ControlSize, Icon, IconButton, PaintExt, TextExt, TextRole, TextSpec, Tokens, Weight, col, focus, icons,
    row, scroll_state, scrollbar_across, spoken, tokens, word,
};

/// How long a copy says it is done.
const COPIED: Duration = Duration::from_millis(1500);

type KeptTokens = Option<(SharedString, CodeLanguage, Rc<Vec<CodeToken>>)>;

/// The tokens of a text, read again when it changes; none past the size the editor colors.
fn tokens_of(
    id: &ElementId,
    code: &SharedString,
    language: CodeLanguage,
    window: &mut Window,
    cx: &mut App,
) -> Rc<Vec<CodeToken>> {
    let kept = window.use_keyed_state((id.clone(), "tokens"), cx, |_, _| KeptTokens::None);
    if let Some((text, of, tokens)) = kept.read(cx)
        && text == code
        && *of == language
    {
        return tokens.clone();
    }
    let tokens = Rc::new(match code.len() > LARGE_DOCUMENT {
        true => Vec::new(),
        false => language.tokens(code, cx),
    });
    let keep = Some((code.clone(), language, tokens.clone()));
    kept.update(cx, |kept, _| *kept = keep);
    tokens
}

/// The ink of each stretch of `code`, plain ones in `ink`, and the text's lines `line_height` high.
fn code_text(
    id: impl Into<ElementId>,
    code: &str,
    tokens: &[CodeToken],
    spec: TextSpec,
    ink: Hsla,
    t: &Tokens,
) -> RichText {
    let mut text = RichText::new(
        id,
        TextSpec {
            size: spec.size * t.mono_scale(spec.size),
            ..spec
        },
    )
    .role(Role::Code);
    let face = Face::new(t.mono(spec.weight), ink);
    let mut at = 0;
    for token in tokens {
        text.push(&code[at..token.from], &face);
        let ink = token.kind.ink().map_or(ink, |key| t.color(key));
        let italic = matches!(token.kind, CodeTag::Comment | CodeTag::Emphasis);
        text.push(
            &code[token.from..token.to],
            &Face {
                ink,
                italic,
                ..face.clone()
            },
        );
        at = token.to;
    }
    text.push(&code[at..], &face);
    if code.is_empty() {
        text.push(" ", &face);
    }
    text
}

/// Highlighted code without a frame, in the size of a text role.
#[derive(IntoElement)]
pub struct CodeText {
    id: ElementId,
    code: SharedString,
    language: CodeLanguage,
    role: TextRole,
    wrap: bool,
}

impl CodeText {
    pub fn new(id: impl Into<ElementId>, code: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            code: code.into(),
            language: CodeLanguage::Text,
            role: TextRole::Body,
            wrap: false,
        }
    }

    pub fn language(mut self, language: CodeLanguage) -> Self {
        self.language = language;
        self
    }

    pub fn role(mut self, role: TextRole) -> Self {
        self.role = role;
        self
    }

    /// Wraps long lines. Without this, they continue past the end.
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }
}

impl RenderOnce for CodeText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let spec = t.role(self.role);
        let tokens = tokens_of(&self.id, &self.code, self.language, window, cx);
        let text = code_text(self.id, &self.code, &tokens, spec, t.color("foreground"), &t);
        if self.wrap { text } else { text.no_wrap() }
    }
}

/// A button that copies `text`, and shows for a moment that it did.
#[derive(IntoElement)]
pub struct CopyButton {
    id: ElementId,
    text: SharedString,
    size: ControlSize,
    words: Option<(SharedString, SharedString)>,
    labeled: Option<Icon>,
    focus: Option<FocusHandle>,
}

impl CopyButton {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            size: ControlSize::Xs,
            words: None,
            labeled: None,
            focus: None,
        }
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// The words before and after the press, where "Copy" alone does not tell what the button copies.
    pub fn words(mut self, copy: impl Into<SharedString>, copied: impl Into<SharedString>) -> Self {
        self.words = Some((copy.into(), copied.into()));
        self
    }
}

impl CopyButton {
    /// Shows the words beside `icon`, for a place among other buttons with words. The button is as high as the small
    /// ones, unless a later `size` sets another height.
    pub fn labeled(mut self, icon: Icon) -> Self {
        self.labeled = Some(icon);
        self.size = ControlSize::Sm;
        self
    }

    fn focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }
}

fn copied(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<usize> {
    window.use_keyed_state((id.clone(), "copied"), cx, |_, _| 0)
}

impl RenderOnce for CopyButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = copied(&self.id, window, cx);
        let done = *state.read(cx) > 0;
        let said = (self.id.clone(), "said");
        let label = match self.words {
            Some((_, copied)) if done => copied,
            Some((copy, _)) => copy,
            None => word(cx, if done { "codeBlock.copied" } else { "codeBlock.copy" }),
        };
        let text = self.text;
        let told = if done { label.clone() } else { SharedString::default() };
        let copy = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
            state.update(cx, |presses, cx| {
                *presses += 1;
                cx.notify();
            });
            let state = state.clone();
            cx.spawn(async move |cx| {
                cx.background_executor().timer(COPIED).await;
                state.update(cx, |presses, cx| {
                    *presses = presses.saturating_sub(1);
                    cx.notify();
                });
            })
            .detach();
        };
        let button = match self.labeled {
            Some(icon) => Button::new(self.id, label)
                .ghost()
                .size(self.size)
                .icon(if done { icons::CHECK } else { icon })
                .on_click(copy)
                .into_any_element(),
            None => IconButton::new(self.id, if done { icons::CHECK } else { icons::COPY }, label)
                .size(self.size)
                .when_some(self.focus, |button, focus| button.focus(focus))
                .on_click(copy)
                .into_any_element(),
        };
        div().flex_none().child(button).child(spoken(said, told))
    }
}

/// The frame code stands in, its content relative to it.
pub(super) fn code_frame(t: &Tokens, focused: bool, critical: bool) -> Div {
    col()
        .relative()
        .w_full()
        .min_w_0()
        .corner(t, "surface")
        .border_1()
        .border_color(if focused {
            t.color("ring")
        } else if critical {
            t.color_at("critical", if t.dark { 0.4 } else { 0.3 })
        } else {
            t.color("input")
        })
        .when(t.dark && !critical, |el| el.bg(t.color_at("input", 0.3)))
        .child(
            // the editor's ground washes the frame's own
            div()
                .absolute()
                .inset_0()
                .rounded((t.radius("surface") - px(1.0)).max(px(0.0)))
                .bg(t.color("editor-ground")),
        )
}

/// Code in a frame of its own. Long lines scroll sideways, and a copy button shows at the corner while the pointer is
/// on the frame.
#[derive(IntoElement)]
pub struct CodeBlock {
    id: ElementId,
    code: SharedString,
    language: CodeLanguage,
    title: Option<SharedString>,
    small: bool,
    critical: bool,
    wrap: bool,
    copy: bool,
    caret: bool,
    start_line: Option<usize>,
    max_height: Option<f32>,
    line_height: Option<f32>,
    scroll: Option<ScrollHandle>,
}

impl CodeBlock {
    pub fn new(id: impl Into<ElementId>, code: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            code: code.into(),
            language: CodeLanguage::Text,
            title: None,
            small: false,
            critical: false,
            wrap: false,
            copy: true,
            caret: false,
            start_line: None,
            max_height: None,
            line_height: None,
            scroll: None,
        }
    }

    pub fn language(mut self, language: CodeLanguage) -> Self {
        self.language = language;
        self
    }

    /// A line above the code, with the copy button at its end.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// Shows the code in the critical color, for the output of an error.
    pub fn critical(mut self) -> Self {
        self.critical = true;
        self
    }

    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    pub fn copy(mut self, copy: bool) -> Self {
        self.copy = copy;
        self
    }

    /// Numbers the lines from `first`. Lines that wrap have no numbers.
    pub fn line_numbers(mut self, first: usize) -> Self {
        self.start_line = Some(first);
        self
    }

    /// The maximum height. Higher code scrolls.
    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height);
        self
    }

    pub(crate) fn caret(mut self, caret: bool) -> Self {
        self.caret = caret;
        self
    }

    /// Where it is scrolled to, for one whose own state is not kept.
    pub(super) fn scrolls(mut self, handle: ScrollHandle) -> Self {
        self.scroll = Some(handle);
        self
    }

    pub(crate) fn lines(mut self, height: f32) -> Self {
        self.line_height = Some(height);
        self
    }
}

impl RenderOnce for CodeBlock {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let id = self.id;
        let role = if self.small { TextRole::Xs } else { TextRole::Body };
        let mut spec = t.role(role);
        spec.line_height = self.line_height.unwrap_or(spec.line_height);
        let ink = t.color(if self.critical { "critical-ink" } else { "foreground" });
        let pad = px(if self.small { 10.0 } else { 12.0 });
        let on_copy = focus((id.clone(), "copy-focus"), window, cx);
        let focus = focus((id.clone(), "code"), window, cx);
        let scroll = self.scroll.unwrap_or_else(|| scroll_state(id.clone(), window, cx));
        let done = *copied(&ElementId::from((id.clone(), "copy")), window, cx).read(cx) > 0;

        let read = tokens_of(&id, &self.code, self.language, window, cx);
        let text = code_text((id.clone(), "text"), &self.code, &read, spec, ink, &t).caret(self.caret);
        let text = if self.wrap { text } else { text.no_wrap() };
        let numbers = self.start_line.filter(|_| !self.wrap).map(|first| {
            let count = self.code.lines().count().max(1);
            let numbers: Vec<String> = (first..first + count).map(|n| n.to_string()).collect();
            div()
                .flex_none()
                .pr(px(12.0))
                .text_right()
                .font_family(t.mono(400.0))
                .text_size(px(spec.size * t.mono_scale(spec.size)))
                .line_height(px(spec.line_height))
                .text_color(t.color("muted-foreground"))
                .child(numbers.join("\n"))
        });
        let content = div()
            .id((id.clone(), "scroll"))
            .track_focus(&focus.handle.clone().tab_stop(true))
            .track_scroll(&scroll)
            .overflow_x_scroll()
            .when_some(self.max_height, |el, height| el.max_h(px(height)).overflow_y_scroll())
            .p(pad)
            .flex()
            .children(numbers)
            .child(
                div()
                    .flex_none()
                    .when(self.wrap, |el| el.flex_1().min_w_0())
                    .child(text),
            );

        let copy = self
            .copy
            .then(|| CopyButton::new((id.clone(), "copy"), self.code.clone()).focus(on_copy.handle));
        let (in_title, over) = if self.title.is_some() {
            (copy, None)
        } else {
            (None, copy)
        };
        let group: SharedString = format!("code-{id}").into();
        let corner = px(if self.small { 6.0 } else { 8.0 });
        code_frame(&t, focus.visible, self.critical)
            .group(group.clone())
            .when_some(self.title, |el, title| {
                el.child(
                    row()
                        .relative()
                        .gap(px(8.0))
                        .px(pad)
                        .pt(pad)
                        .text_role(&t, role)
                        .weight(&t, Weight::Medium)
                        .text_color(ink)
                        .child(div().flex_1().min_w_0().truncate().child(title))
                        .child(div().my(px(-4.0)).mr(px(-6.0)).children(in_title)),
                )
            })
            .child(
                div()
                    .relative()
                    .min_w_0()
                    .child(content)
                    .child(scrollbar_across((id.clone(), "bar"), &scroll, &t)),
            )
            .when_some(over, |el, copy| {
                el.child(
                    div()
                        .absolute()
                        .top(corner)
                        .right(corner)
                        .rounded(t.radius("control").min(px(10.0)))
                        .bg(t.color("background"))
                        .border_1()
                        .border_color(t.color_at("foreground", 0.1))
                        .text_color(t.color("muted-foreground"))
                        .when(!done && !on_copy.visible, |el| {
                            el.opacity(0.0).group_hover(group, |s| s.opacity(1.0))
                        })
                        .child(copy),
                )
            })
    }
}
