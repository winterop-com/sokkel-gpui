//! Input and output card (sokkel-ui `IOCard`): what a step, an endpoint or a tool takes and gives.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*, px};
use serde_json::Value;

use crate::parts::own_width;
use crate::widgets::chat::{CodeBlock, CodeLanguage};
use crate::{
    Align, IconButton, Menu, MenuItem, SchemaView, Segment, Segmented, TextExt, TextRole, Weight, col, icons, row,
    tokens, word,
};

/// The width from which the output is beside the input.
const TWO_COLUMNS: f32 = 672.0;

/// The input or the output of an [`IOCard`]: a JSON Schema and an example of a value.
#[derive(Clone)]
pub struct IOSide {
    schema: Rc<Value>,
    example: Option<SharedString>,
}

impl IOSide {
    /// Keep the schema in an `Rc`. The card then reads it only one time.
    pub fn new(schema: impl Into<Rc<Value>>) -> Self {
        Self {
            schema: schema.into(),
            example: None,
        }
    }

    /// A value that is valid for the schema. A switch in the head of the side shows it in place of the fields.
    pub fn example(mut self, example: &Value) -> Self {
        self.example = serde_json::to_string_pretty(example).ok().map(Into::into);
        self
    }
}

/// A card for a thing that takes an input and gives an output, such as a step of a job, an endpoint or a tool. The two
/// sides are beside each other on a wide card, and one above the other on a narrow card.
#[derive(IntoElement)]
pub struct IOCard {
    id: ElementId,
    title: Option<SharedString>,
    code: Option<SharedString>,
    description: Option<SharedString>,
    status: Vec<AnyElement>,
    menu: Vec<MenuItem>,
    input: Option<IOSide>,
    output: Option<IOSide>,
}

impl IOCard {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            title: None,
            code: None,
            description: None,
            status: Vec::new(),
            menu: Vec::new(),
            input: None,
            output: None,
        }
    }

    /// The name of the thing. Without it, the code is the name.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The name of the thing in the system, in the code face.
    pub fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Adds a part to the line below the name, such as a [`crate::Chip`].
    pub fn status(mut self, status: impl IntoElement) -> Self {
        self.status.push(status.into_any_element());
        self
    }

    /// The items of the menu at the end of the head.
    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.menu = items.into_iter().collect();
        self
    }

    /// What the thing takes. Without it, the card says that the thing takes nothing.
    pub fn input(mut self, side: IOSide) -> Self {
        self.input = Some(side);
        self
    }

    /// What the thing gives. Without it, the card says that the thing gives nothing.
    pub fn output(mut self, side: IOSide) -> Self {
        self.output = Some(side);
        self
    }
}

fn side(
    id: ElementId,
    label: SharedString,
    side: Option<IOSide>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let t = tokens(window, cx);
    let example_shown = window.use_keyed_state((id.clone(), "example"), cx, |_, _| false);
    let shown = *example_shown.read(cx);
    let example = side.as_ref().and_then(|side| side.example.clone());
    let switch = example.is_some().then(|| {
        let views = [
            Segment::new("schema", word(cx, "ioCard.schema")),
            Segment::new("example", word(cx, "ioCard.example")),
        ];
        Segmented::new((id.clone(), "view"), label.clone(), views)
            .value(SharedString::from(if shown { "example" } else { "schema" }))
            .on_change(move |view, _, cx| {
                let example = view.as_ref() == "example";
                example_shown.update(cx, |shown, cx| {
                    *shown = example;
                    cx.notify();
                });
            })
    });
    let content = match (side, example.filter(|_| shown)) {
        (_, Some(example)) => CodeBlock::new((id.clone(), "code"), example)
            .language(CodeLanguage::Json)
            .small()
            .into_any_element(),
        (Some(side), None) => SchemaView::new((id.clone(), "fields"), side.schema).into_any_element(),
        (None, None) => div()
            .text_color(t.color("muted-foreground"))
            .child(word(cx, "ioCard.none"))
            .into_any_element(),
    };
    col()
        .id(id)
        .role(Role::Group)
        .aria_label(label.clone())
        .min_w_0()
        .gap(t.px(8.0))
        .child(
            row()
                .min_h(t.density("control-sm"))
                .gap(t.px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_role(&t, TextRole::Xs)
                        .weight(&t, Weight::Semibold)
                        .child(label),
                )
                .children(switch),
        )
        .child(content)
}

impl RenderOnce for IOCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let muted = t.color("muted-foreground");
        let own = self.id.clone();
        let (width, ruler) = own_width(own.clone(), window, cx);
        let wide = width.is_some_and(|width| width >= px(TWO_COLUMNS));

        let coded = self.title.is_none();
        let (name, code) = match self.title {
            Some(title) => (title, self.code),
            None => (self.code.unwrap_or_default(), None),
        };
        let spec = t.role(TextRole::SectionTitle);
        let title = div()
            .id("title")
            .role(Role::Heading)
            .aria_level(3)
            .text_role(&t, TextRole::SectionTitle)
            .when(coded, |el| {
                el.code_role(&t, TextRole::SectionTitle)
                    .font_family(t.mono(spec.weight))
            })
            .truncate()
            .child(name.clone());
        let head = col()
            .flex_1()
            .min_w_0()
            .gap(t.px(4.0))
            .child(title)
            .children(code.map(|code| {
                div()
                    .code_role(&t, TextRole::Xs)
                    .text_color(muted)
                    .truncate()
                    .child(code)
            }))
            .when(!self.status.is_empty(), |head| {
                head.child(
                    row()
                        .flex_wrap()
                        .gap(t.px(8.0))
                        .pt(t.px(4.0))
                        .text_role(&t, TextRole::Xs)
                        .text_color(muted)
                        .children(self.status),
                )
            })
            .children(
                self.description
                    .map(|words| div().pt(t.px(4.0)).text_color(muted).child(words)),
            );
        let menu = (!self.menu.is_empty()).then(|| {
            let menu = Menu::new("menu", self.menu)
                .align(Align::End)
                .min_width(px(176.0))
                .trigger(|menu, _, cx| {
                    IconButton::new("menu", icons::ELLIPSIS, word(cx, "ioCard.menu"))
                        .menu(menu.is_open(cx))
                        .on_click(menu.toggles())
                });
            // on a phone the button is a finger wide, and its icon stays in the same place
            let side = t.density("control-sm");
            let more = (t.target(side) - side) / 2.0;
            div()
                .flex_none()
                .mt(px(-4.0) - more)
                .mr(px(-4.0) - more)
                .mb(-more)
                .ml(-more)
                .child(menu)
        });

        let sides = [
            ("input", word(cx, "ioCard.input"), self.input),
            ("output", word(cx, "ioCard.output"), self.output),
        ];
        let sides: Vec<_> = sides
            .into_iter()
            .map(|(id, label, one)| {
                div().min_w_0().when(wide, |el| el.flex_1()).child(side(
                    ElementId::from((own.clone(), id)),
                    label,
                    one,
                    window,
                    cx,
                ))
            })
            .collect();
        col()
            .id(self.id)
            .role(Role::Article)
            .aria_label(name)
            .relative()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .rounded(t.radius("surface"))
            .border_1()
            .border_color(t.color("border-strong"))
            .bg(t.color("card"))
            .text_role(&t, TextRole::Sm)
            .text_color(t.color("foreground"))
            .child(ruler)
            .child(
                row()
                    .items_start()
                    .gap(t.px(8.0))
                    .p(t.px(16.0))
                    .border_b_1()
                    .border_color(t.color("border"))
                    .child(head)
                    .children(menu),
            )
            .child(
                div()
                    .flex()
                    .map(|el| if wide { el.items_start() } else { el.flex_col() })
                    .gap(t.px(24.0))
                    .p(t.px(16.0))
                    .children(sides),
            )
    }
}
