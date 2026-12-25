//! What a row of a list opens beside it or over it.

use gpui::{AnyElement, div, prelude::*, px};
use sokkel_gpui::{
    Badge, Button, Chip, ControlSize, DescriptionList, DetailSheet, Fact, Inspector, InspectorSection, MenuItem,
    Section, Sheet, SourceSheet, col, icons, row,
};

use crate::{Story, still};

const SOURCE: &str = "{\n  \"receipt\": \"9f2c41\",\n  \"form\": \"stock-count\",\n  \"place\": \"harbor/cold-store\",\n  \"by\": \"ada\",\n  \"values\": {\n    \"boxes\": 14,\n    \"opened\": 3,\n    \"note\": \"The second shelf was counted twice, and the lower of the two is what is written here.\"\n  }\n}";

fn list() -> AnyElement {
    let names = ["Harbor", "Juniper", "Larkspur", "Cold store", "Boatyard"];
    Section::new("places", "Places")
        .flush()
        .child(col().children(names.map(|name| div().px(px(16.0)).py(px(8.0)).child(name))))
        .into_any_element()
}

fn inspector() -> Story {
    Story::new("Inspector", "Beside a list", (760.0, 460.0), |_, cx| {
        still(cx, |_, cx| {
            let panel = Inspector::new("place", "Cold store at the old harbor, second floor")
                .code("harbor/cold-store")
                .status(Chip::status("state", "active", cx))
                .status("Last answered on Monday")
                .action(Button::new("fill", "Fill in a form").size(ControlSize::Sm))
                .action(Button::new("open", "Open").outline().size(ControlSize::Sm))
                .menu([MenuItem::from(sokkel_gpui::MenuItem::action("Archive", |_, _, _| {}))])
                .on_close(|_, _| {})
                .child(InspectorSection::new("Details").child(DescriptionList::new([
                    Fact::new("District", "Harbor"),
                    Fact::new("Keeper", "margaret"),
                    Fact::missing("Closed on"),
                ])))
                .child(InspectorSection::new("Notes").child(div().child("The key hangs by the door.")));
            row()
                .size_full()
                .items_stretch()
                .gap(px(16.0))
                .child(div().flex_1().min_w_0().child(list()))
                .child(panel)
        })
    })
}

fn detail(name: &'static str, size: (f32, f32)) -> Story {
    Story::new("Detail sheet", name, size, |_, cx| {
        still(cx, |_, cx| {
            let body = |title: &'static str| {
                Section::new(title, title).child(DescriptionList::new([
                    Fact::new("Boxes", "14"),
                    Fact::new("Opened", "3"),
                    Fact::new("Counted by", "ada"),
                    Fact::missing("Broken"),
                ]))
            };
            div().size_full().child(list()).child(
                DetailSheet::new("sheet", "Monthly stock count, Cold store")
                    .code("9f2c41")
                    .description("Sent on November 17, and not looked at yet.")
                    .default_size(px(560.0))
                    .item(Chip::status("state", "waiting", cx))
                    .item(Badge::new("kind", "Stock"))
                    .item(
                        Button::new("page", "Open the page")
                            .ghost()
                            .size(ControlSize::Xs)
                            .icon(icons::EXPAND),
                    )
                    .action(Button::new("back", "Send back").outline())
                    .action(Button::new("accept", "Accept"))
                    .on_close(|_, _| {})
                    .child(body("Shelves"))
                    .child(body("Cold room"))
                    .child(body("Spare parts")),
            )
        })
    })
    .act("scrolled", |s| {
        s.activate();
        s.keys("pagedown");
    })
}

fn source() -> Story {
    Story::new("Source sheet", "JSON", (800.0, 420.0), |_, cx| {
        still(cx, |_, _| {
            div().size_full().child(list()).child(
                SourceSheet::new("source", "Response 9f2c41", SOURCE)
                    .description("As the server holds it.")
                    .on_close(|_, _| {}),
            )
        })
    })
}

fn beside() -> Story {
    Story::new("Sheet", "From the left", (390.0, 420.0), |_, cx| {
        still(cx, |_, _| {
            let fresh = Button::new("new", "New place").outline().size(ControlSize::Sm);
            div().size_full().child(list()).child(
                Sheet::new("sheet", "Places", |_, _| {})
                    .left()
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .px(px(16.0))
                            .child("Harbor, Juniper and Larkspur."),
                    )
                    .child(row().p(px(16.0)).child(fresh)),
            )
        })
    })
    .phone()
}

pub fn stories() -> Vec<Story> {
    vec![
        inspector(),
        detail("Over a list", (820.0, 520.0)),
        detail("On a phone", (390.0, 620.0)).phone().light_only(),
        source(),
        beside(),
    ]
}
