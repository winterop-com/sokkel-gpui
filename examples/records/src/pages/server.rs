//! What the demo server is and what it offers: its kinds of record, the parameters each reads, and
//! its operations.

use gpui::{Context, IntoElement, Window, div, prelude::*, px};
use sokkel_gpui::{
    ApiLink, Badge, BadgeVariant, Cell, Column, DescriptionList, Fact, FactLayout, LinkedText, PageHeader, Section,
    ShellPage, StackPlace, Table, TagChips, TermWidth, TextExt, TextRole, col, tokens,
};

use crate::app::Records;
use crate::data::backend::SERVER;

struct Operation {
    name: &'static str,
    on: &'static str,
    does: &'static str,
}

/// A search parameter a kind reads: its name, the type of its value, and what it does.
type Param = (&'static str, &'static str, &'static str);

struct Kind {
    name: &'static str,
    interactions: &'static str,
    params: &'static [Param],
    detail: &'static str,
}

const COUNT: Param = ("count", "number", "How many to answer with at most, 20 when left out.");

const OPERATIONS: [Operation; 3] = [
    Operation {
        name: "draft",
        on: "forms",
        does: "Answers a form with test answers drawn from a seed, the same again for the same seed. What Fill with \
               test data asks for.",
    },
    Operation {
        name: "forward",
        on: "responses",
        does: "Sends one received response on to the register, which takes it or refuses it with a reason.",
    },
    Operation {
        name: "health",
        on: "the server",
        does: "Runs every check over the metadata and the households, and answers with what it finds.",
    },
];

const KINDS: [Kind; 4] = [
    Kind {
        name: "forms",
        interactions: "read, list",
        params: &[
            (
                "kind",
                "token",
                "Only forms of this kind: periodic, event, registration or followup.",
            ),
            COUNT,
        ],
        detail: "The forms the server serves, each with its sections and questions.",
    },
    Kind {
        name: "places",
        interactions: "read, list",
        params: &[
            ("level", "token", "Only places at this level: country, region or site."),
            (
                "parent",
                "reference",
                "Only the places directly under this one, by its id.",
            ),
            COUNT,
        ],
        detail: "The country, its regions and their sites, each with its parent.",
    },
    Kind {
        name: "households",
        interactions: "list, create by registration",
        params: &[
            (
                "identifier",
                "token",
                "The household with this identifier, matched exactly.",
            ),
            COUNT,
        ],
        detail: "The registered households, named by their identifiers.",
    },
    Kind {
        name: "responses",
        interactions: "create, read, list",
        params: &[
            (
                "state",
                "token",
                "Only records in this state: received, forwarded, rejected or withdrawn.",
            ),
            ("form", "reference", "Only records filed on this form, by its id."),
            COUNT,
        ],
        detail: "Every record filed, with where it is now.",
    },
];

pub fn draw(_: &mut Window, _: &mut Context<Records>) -> ShellPage {
    ShellPage::new()
        .child(
            PageHeader::new("header", "Server")
                .description(
                    "What the server says about itself at /metadata: the whole of what a caller can ask of it.",
                )
                .action(ApiLink::new("api", "/metadata")),
        )
        .child(
            Section::new("server", SERVER.name)
                .description("The server the app reads and files through.")
                .child(
                    DescriptionList::new([
                        Fact::new("Version", SERVER.version).code(),
                        Fact::new("Base", SERVER.base).code(),
                        Fact::new("Authentication", "None: this demo sends no credentials"),
                        Fact::new("Storage", "This app, through the demo backend"),
                    ])
                    .layout(FactLayout::Stacked)
                    .two_columns(),
                ),
        )
        .child(
            Section::new("kinds", "Kinds of record")
                .flat()
                .meta(KINDS.len().to_string())
                .description(
                    "What a caller can read from the server, and how. Open a kind for the search parameters it reads.",
                )
                .child(kinds()),
        )
        .child(
            Section::new("operations", "Declared operations")
                .flat()
                .meta(OPERATIONS.len().to_string())
                .description("What a caller can ask the server to do beyond reading.")
                .child(operations()),
        )
}

fn kinds() -> impl IntoElement {
    let columns = [
        Column::drawn("name", "Kind", |kind: &Kind, window, cx| {
            let t = tokens(window, cx);
            Cell::element(
                col().child(div().code_role(&t, TextRole::Body).child(kind.name)).child(
                    div()
                        .text_role(&t, TextRole::Help)
                        .text_color(t.color("muted-foreground"))
                        .child(kind.detail),
                ),
            )
        })
        .share(px(160.0), 1.0),
        Column::new("interactions", "Interactions", |kind: &Kind| {
            Cell::code(kind.interactions)
        })
        .width(px(192.0)),
        Column::drawn("params", "Parameters", |kind: &Kind, _, _| {
            Cell::element(TagChips::new("params", kind.params.iter().map(|(name, ..)| *name)).outline())
        })
        .width(px(224.0)),
    ];
    let detail = |kind: &Kind, _: &mut Window, _: &mut gpui::App| {
        let params = kind.params.iter().map(|(name, value, does)| {
            Fact::element(*name, LinkedText::new(*name).text(format!("{does} ")).muted(*value)).code_term()
        });
        DescriptionList::new(params).term_width(TermWidth::Fixed(px(112.0)))
    };
    Table::new(
        "kinds",
        "Kinds of record",
        Vec::from(KINDS),
        |kind| kind.name.into(),
        columns,
    )
    .named(|kind| kind.name)
    .list()
    .auto_rows()
    .detail(detail)
}

fn operations() -> impl IntoElement {
    let columns = [
        Column::new("name", "Operation", |operation: &Operation| Cell::code(operation.name)).width(px(128.0)),
        Column::drawn("on", "Declared on", |operation: &Operation, _, _| {
            Cell::element(Badge::new("on", operation.on).variant(BadgeVariant::Outline))
        })
        .width(px(144.0)),
        Column::new("does", "What it does", |operation: &Operation| operation.does)
            .share(px(256.0), 1.0)
            .stack(StackPlace::Primary),
    ];
    Table::new(
        "operations",
        "Declared operations",
        Vec::from(OPERATIONS),
        |one| one.name.into(),
        columns,
    )
    .named(|operation| operation.name)
    .list()
    .auto_rows()
}
