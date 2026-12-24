use gpui::{AnyView, App, SharedString, Window, hsla, point, prelude::*, px};
use sokkel_gpui::{ColorField, ColorSwatch, ControlSize, Fielded, Typed, col, hex};

use super::{Page, hold, put};
use crate::{Story, page};

type Held = [Option<SharedString>; 3];

/// Eight label colors around the hue circle, as a tag editor offers them.
fn swatches() -> Vec<ColorSwatch> {
    [
        ("Red", 4.0),
        ("Orange", 28.0),
        ("Yellow", 48.0),
        ("Green", 140.0),
        ("Teal", 176.0),
        ("Blue", 212.0),
        ("Violet", 262.0),
        ("Pink", 326.0),
    ]
    .map(|(name, hue)| ColorSwatch::new(hex(hsla(hue / 360.0, 0.6, 0.55, 1.0)), name))
    .into()
}

fn fields(held: &Held, cx: &gpui::Context<Page<Held>>, alpha: bool) -> gpui::Div {
    let field = |id: &'static str, label: &'static str| {
        let field = ColorField::new(id, label).swatches(swatches());
        if alpha { field.alpha() } else { field }
    };
    page().child(
        col()
            .w(px(312.0))
            .gap(px(16.0))
            .child(
                field("label", "Label color")
                    .value(held[0].clone())
                    .on_change(put(cx, |held: &mut Held, color| held[0] = color)),
            )
            .child(
                field("accent", "Accent")
                    .help("Leave it empty to follow the theme.")
                    .value(held[1].clone())
                    .on_change(put(cx, |held: &mut Held, color| held[1] = color)),
            )
            .child(
                field("zone", "Zone color")
                    .required(true)
                    .size(ControlSize::Sm)
                    .value(held[2].clone())
                    .on_change(put(cx, |held: &mut Held, color| held[2] = color)),
            )
            .child(field("shut", "Harbor color").value(held[0].clone()).disabled(true)),
    )
}

fn plain(_: &mut Window, cx: &mut App) -> AnyView {
    let held: Held = [Some("#47c270".into()), None, Some("#2f6fb0".into())];
    hold(cx, held, |held, _, cx| fields(held, cx, false))
}

fn alpha(_: &mut Window, cx: &mut App) -> AnyView {
    let held: Held = [Some("#f2b84bcc".into()), None, Some("#2f6fb04d".into())];
    hold(cx, held, |held, _, cx| fields(held, cx, true))
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Color field", "Colors", (360.0, 360.0), plain)
            .act("opened by key", |s| {
                s.click("Label color");
                s.keys("alt-down");
            })
            .act("moved by key", |s| {
                s.click("Label color");
                s.keys("alt-down tab shift-left shift-down tab");
            })
            .act("picked", |s| {
                s.click("Label color");
                s.keys("alt-down");
                s.click("Violet");
            })
            .act("unreadable", |s| {
                s.activate();
                s.click("Accent");
                s.type_text("teal");
                s.keys("tab");
            }),
        Story::new("Color field", "Alpha", (360.0, 360.0), alpha)
            .act("dragged", |s| {
                s.click("Label color");
                s.keys("alt-down");
                let area = s.find("Saturation and brightness").center();
                s.drag(area, area + point(px(60.0), px(-40.0)));
            })
            .act("percent", |s| {
                s.activate();
                s.click("Alpha");
                s.keys("shift-down down");
            }),
    ]
}
