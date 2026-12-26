//! Detail sheet (sokkel-ui `DetailSheet`): the detail of one thing in a sheet from the right. The user can thus read a
//! row of a list and stay on the list. [`SourceSheet`] shows the source of a record in such a sheet.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Pixels, Role, SharedString, Window, div, prelude::*, px};

use super::{
    ResizeEdge,
    resize_edge::held_size,
    shell::{Edge, over},
};
use crate::{
    CodeBlock, CodeLanguage, IconButton, Side, TextExt, TextRole, col, icons, probe, row, scroll_area, scroll_keys,
    scroll_state, tokens,
    widgets::{dialog::Act, values::Change},
    word,
};

/// The share of the window a sheet may be dragged to where the app gives no limit.
const MOST: f32 = 0.92;

/// The sheet. Draw it only while it is open, as for a [`crate::Dialog`]. Its body gets the focus, so the keys scroll
/// it, and the user can drag its left edge. On a phone, it is as wide as the window.
#[derive(IntoElement)]
pub struct DetailSheet {
    id: ElementId,
    title: SharedString,
    code: Option<SharedString>,
    description: Option<SharedString>,
    line: Vec<AnyElement>,
    foot: Vec<AnyElement>,
    size: Option<Pixels>,
    default_size: Pixels,
    limits: (Pixels, Option<Pixels>),
    sized: Option<Change<Pixels>>,
    close: Option<Act>,
    children: Vec<AnyElement>,
}

impl DetailSheet {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            code: None,
            description: None,
            line: Vec::new(),
            foot: Vec::new(),
            size: None,
            default_size: px(896.0),
            limits: (px(384.0), None),
            sized: None,
            close: None,
            children: Vec::new(),
        }
    }

    /// The code of the thing, above its title.
    pub fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// A sentence below the title.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// An element on the line below the title. Add the chips of the thing first, and then its actions, such as a button
    /// that opens its page.
    pub fn item(mut self, item: impl IntoElement) -> Self {
        self.line.push(item.into_any_element());
        self
    }

    /// An action at the bottom of the sheet. It stays visible while the body scrolls.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.foot.push(action.into_any_element());
        self
    }

    /// The width, when the app controls it with [`DetailSheet::on_size`]. Without it, the sheet controls its width
    /// itself.
    pub fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.size = Some(size.into());
        self
    }

    pub fn on_size(mut self, sized: impl Fn(&Pixels, &mut Window, &mut App) + 'static) -> Self {
        self.sized = Some(Rc::new(sized));
        self
    }

    /// The width at the start, and after a reset.
    pub fn default_size(mut self, size: impl Into<Pixels>) -> Self {
        self.default_size = size.into();
        self
    }

    /// The minimum and the maximum width for a drag. Without a maximum, the limit is most of the window.
    pub fn limits(mut self, least: impl Into<Pixels>, most: impl Into<Option<Pixels>>) -> Self {
        self.limits = (least.into(), most.into());
        self
    }

    /// Called when the sheet asks to close. The app must then stop drawing it.
    pub fn on_close(mut self, close: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(close));
        self
    }
}

impl ParentElement for DetailSheet {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for DetailSheet {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let view = window.viewport_size().width;
        let least = self.limits.0;
        let limits = (least, self.limits.1.unwrap_or((view * MOST).round()).max(least));
        let fixed = self.size.is_some() && self.sized.is_none();
        let (width, set) = held_size(
            self.id.clone(),
            self.size,
            self.default_size,
            limits,
            self.sized.clone(),
            window,
            cx,
        );
        let close = self.close.clone().unwrap_or_else(|| Rc::new(|_, _| {}));
        let shade = tokens(window, cx).color_at("shade", 0.10);
        over(
            self.id.clone(),
            Edge::Right,
            shade,
            None,
            close.clone(),
            window,
            cx,
            move |room, window, cx| {
                let t = tokens(window, cx);
                let width = if t.phone { room.width } else { width.min(room.width) };
                let edge = (!t.phone && !fixed).then(|| {
                    ResizeEdge::new((self.id.clone(), "edge"), word(cx, "detailSheet.resize"), width)
                        .side(Side::Left)
                        .limits(limits.0, limits.1)
                        .reset(self.default_size)
                        .on_change(move |size, window, cx| set(size, window, cx))
                });
                let body_id = ElementId::from((self.id.clone(), "body"));
                let own = window.use_keyed_state((self.id.clone(), "body-focus"), cx, |window, cx| {
                    let own = cx.focus_handle();
                    window.focus(&own, cx);
                    own
                });
                let own = own.read(cx).clone();
                let scroll = scroll_state(body_id.clone(), window, cx);
                let muted = t.color("muted-foreground");
                let head = row()
                    .flex_none()
                    .items_start()
                    .gap(px(8.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .border_b_1()
                    .border_color(t.color("border"))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(6.0))
                            .children(self.code.map(|code| {
                                div()
                                    .truncate()
                                    .code_role(&t, TextRole::Xs)
                                    .text_color(muted)
                                    .child(code)
                            }))
                            .child(
                                div()
                                    .id("title")
                                    .role(Role::Heading)
                                    .aria_level(2)
                                    .text_role(&t, TextRole::DetailTitle)
                                    .child(self.title.clone()),
                            )
                            .children(
                                self.description
                                    .map(|words| div().text_role(&t, TextRole::Sm).text_color(muted).child(words)),
                            )
                            .when(!self.line.is_empty(), |el| {
                                el.child(row().min_w_0().flex_wrap().gap(px(6.0)).children(self.line))
                            }),
                    )
                    .child(
                        IconButton::new("close", icons::X, word(cx, "detailSheet.close"))
                            .side(Side::Left)
                            .on_click(move |_, window, cx| close(window, cx)),
                    );
                let gap = t.density("section-gap");
                let body = scroll_area(body_id, window, cx, |area| {
                    let area = area.track_focus(&own).p(px(16.0)).gap(gap).children(self.children);
                    scroll_keys(area, &own, &scroll)
                });
                let sheet = col()
                    .id("sheet")
                    .role(Role::Dialog)
                    .aria_label(self.title.clone())
                    .relative()
                    .size_full()
                    .bg(t.color("popover"))
                    .text_color(t.color("popover-foreground"))
                    .text_role(&t, TextRole::Body)
                    .when(!t.phone, |el| el.border_l_1().border_color(t.color("border")))
                    .child(probe(format!("{} sheet", self.title)))
                    .child(head)
                    .child(body.flex_1())
                    .when(!self.foot.is_empty(), |el| {
                        el.child(
                            row()
                                .flex_none()
                                .flex_wrap()
                                .justify_end()
                                .gap(px(8.0))
                                .px(px(16.0))
                                .py(px(8.0))
                                .border_t_1()
                                .border_color(t.color("border"))
                                .children(self.foot),
                        )
                    })
                    .children(edge);
                (sheet.into_any_element(), width)
            },
        )
    }
}

/// The source of a record in a sheet from the right: the data that the server has for it. The user thus gets the raw
/// form with one press and stays on the page.
#[derive(IntoElement)]
pub struct SourceSheet {
    sheet: DetailSheet,
    source: SharedString,
    language: CodeLanguage,
}

impl SourceSheet {
    /// `source` is JSON, unless you set another language.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>, source: impl Into<SharedString>) -> Self {
        Self {
            sheet: DetailSheet::new(id, title).default_size(px(576.0)),
            source: source.into(),
            language: CodeLanguage::Json,
        }
    }

    pub fn language(mut self, language: CodeLanguage) -> Self {
        self.language = language;
        self
    }

    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.sheet = self.sheet.description(words);
        self
    }

    pub fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.sheet = self.sheet.size(size);
        self
    }

    pub fn on_size(mut self, sized: impl Fn(&Pixels, &mut Window, &mut App) + 'static) -> Self {
        self.sheet = self.sheet.on_size(sized);
        self
    }

    pub fn on_close(mut self, close: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.sheet = self.sheet.on_close(close);
        self
    }
}

impl RenderOnce for SourceSheet {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.sheet.child(
            CodeBlock::new("source", self.source)
                .language(self.language)
                .line_numbers(1)
                .small(),
        )
    }
}
