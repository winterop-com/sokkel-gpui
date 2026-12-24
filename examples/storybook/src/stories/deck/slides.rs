use gpui::{AnyElement, IntoElement, div, prelude::*, px};
use sokkel_gpui::{col, row};
use sokkel_gpui_presentation::{Stage, StepsLater, StepsSlide};

use super::talk::{EXPORT_STEPS, chart, figure, picture, problem, quote, steps, the_move, title};
use crate::{Story, still};

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Slides", "Layouts", (1056.0, 1802.0), |_, cx| {
            still(cx, |_, _| {
                let pairs = [
                    [slide("title", None, title), slide("problem", None, problem)],
                    [slide("figure", None, figure), slide("quote", None, quote)],
                    [
                        slide("steps", Some((1, 4)), steps),
                        slide("hidden", Some((1, 4)), hidden),
                    ],
                    [
                        slide("before", Some((0, 2)), the_move),
                        slide("after", Some((1, 2)), the_move),
                    ],
                    [slide("many", Some((4, 6)), many), slide("chart", None, chart)],
                    [slide("picture", None, picture), slide("bare", None, bare)],
                ];
                let pairs = pairs.map(|pair| row().gap(px(16.0)).children(pair.map(|slide| half().child(slide))));
                col().gap(px(16.0)).children(pairs)
            })
        }),
        Story::new("Slides", "At every size", (1072.0, 1832.0), |_, cx| {
            still(cx, |_, _| {
                let sizes = |id: &'static str, step, draw: fn() -> AnyElement| {
                    let at = move |width: f32, nth: usize| {
                        let stage = Stage::new((id, nth), move |_, _, _| draw());
                        let (step, steps): (usize, usize) = step;
                        div().w(px(width)).flex_none().child(stage.step(step, steps))
                    };
                    col()
                        .gap(px(16.0))
                        .child(
                            row()
                                .items_start()
                                .gap(px(16.0))
                                .child(at(160.0, 0))
                                .child(at(512.0, 1)),
                        )
                        .child(at(1024.0, 2))
                };
                col()
                    .gap(px(24.0))
                    .child(sizes("steps", (1, 4), || steps().into_any_element()))
                    .child(sizes("move", (1, 2), || the_move().into_any_element()))
            })
        })
        .light_only(),
    ]
}

fn half() -> gpui::Div {
    div().w(px(496.0)).flex_none()
}

fn slide<E: IntoElement + 'static>(id: &'static str, step: Option<(usize, usize)>, draw: fn() -> E) -> Stage {
    let stage = Stage::new(id, move |_, _, _| draw());
    match step {
        Some((step, steps)) => stage.step(step, steps),
        None => stage,
    }
}

fn hidden() -> StepsSlide {
    StepsSlide::new(EXPORT_STEPS)
        .headline("What is to come stays hidden")
        .later(StepsLater::Hidden)
}

fn many() -> StepsSlide {
    let items = [
        "Fetch the catalog",
        "Transform each record",
        "Validate the fields",
        "Upload the index",
        "Notify the api",
        "Swap the alias",
    ];
    StepsSlide::new(items)
        .kicker("Rebuild-index")
        .headline("From a fresh copy to the search")
}

fn bare() -> sokkel_gpui_presentation::PictureSlide {
    use super::harbor::{HARBOR, harbor};
    sokkel_gpui_presentation::PictureSlide::new(harbor()).alt(HARBOR)
}
