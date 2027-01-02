//! What charts and panels do in a window, with no picture taken: hard data drawn, and what is
//! pressed. `cargo test -p sokkel-gpui-charts --test window -- word` runs those named with a word.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{SharedString, TextRun, div, font, point, prelude::*, px, size};
use sokkel_gpui::{Catalog, col};
use sokkel_gpui_charts::data::{Cell, Row};
use sokkel_gpui_charts::{
    AxisSide, Chart, ChartBand, ChartExport, ChartFormat, ChartGrid, ChartImage, ChartKind, ChartLayer, ChartMark,
    ChartPanel, ChartPress, ChartSpec, ChartStep, ChartTarget, DashboardArrange, DashboardItem, DashboardWidget,
    LayerMark, LinkedPanel, Ohlc, PanelMark, PanelSpan, ScoreColumn, ScoreFill, ScoreRow, ScoreTable, Stack, StatPanel,
    Zoom,
};
use sokkel_gpui_testkit::{Test, run, stage};

const TESTS: &[Test] = &[
    ("every kind draws hard data", every_kind_draws_hard_data),
    ("a sparkline draws hard data", a_sparkline_draws_hard_data),
    ("a legend hides in any language", a_legend_hides_in_any_language),
    ("a sunburst opens by key", a_sunburst_opens_by_key),
    ("a press gives its category", a_press_gives_its_category),
    ("a drag is not a press", a_drag_is_not_a_press),
    ("the keys press a category", the_keys_press_a_category),
    ("linked panels draw their marks", linked_panels_draw_their_marks),
    ("a panel hands its picture over", a_panel_hands_its_picture_over),
    ("the end labels stay inside the chart", the_end_labels_stay_inside),
    ("small multiples draw hard data", small_multiples_draw_hard_data),
    ("the bars of two axes stack by name", the_bars_of_two_axes_stack),
    (
        "an arranged board says what it takes",
        an_arranged_board_says_what_it_takes,
    ),
    ("a scorecard says its values", a_scorecard_says_its_values),
    ("a group of a scorecard folds", a_group_of_a_scorecard_folds),
    ("a scorecard draws hard data", a_scorecard_draws_hard_data),
];

fn main() {
    run(TESTS);
}

const KINDS: [ChartKind; 28] = [
    ChartKind::Bar,
    ChartKind::Line,
    ChartKind::Area,
    ChartKind::Pie,
    ChartKind::Donut,
    ChartKind::Heatmap,
    ChartKind::Scatter,
    ChartKind::Histogram,
    ChartKind::Boxplot,
    ChartKind::Waterfall,
    ChartKind::Funnel,
    ChartKind::Bullet,
    ChartKind::Step,
    ChartKind::Range,
    ChartKind::Fan,
    ChartKind::Stream,
    ChartKind::Dual,
    ChartKind::Linked,
    ChartKind::Candlestick,
    ChartKind::Radar,
    ChartKind::Rose,
    ChartKind::Gauge,
    ChartKind::Rings,
    ChartKind::Treemap,
    ChartKind::Sunburst,
    ChartKind::Sankey,
    ChartKind::Calendar,
    ChartKind::Parallel,
];

/// Rows of a label, a group and two figures.
fn rows(of: &[(&str, &str, f64, f64)]) -> Vec<Row> {
    of.iter()
        .map(|(x, group, y, z)| {
            Row::of([
                ("x", Cell::from(*x)),
                ("group", Cell::from(*group)),
                ("y", Cell::Number(*y)),
                ("z", Cell::Number(*z)),
            ])
        })
        .collect()
}

fn hard() -> Vec<(&'static str, Vec<Row>)> {
    let long = "the nightly export of every project in the harbor, with its attachments";
    vec![
        ("none", Vec::new()),
        ("one", rows(&[("a", "g", 3.0, 4.0)])),
        (
            "zeros",
            rows(&[("a", "g", 0.0, 0.0), ("b", "g", 0.0, 0.0), ("c", "h", 0.0, 0.0)]),
        ),
        (
            "negative",
            rows(&[("a", "g", -3.0, -4.0), ("b", "g", -9.0, 1.0), ("b", "h", 2.0, -1.0)]),
        ),
        (
            "no numbers",
            rows(&[
                ("a", "g", f64::NAN, f64::INFINITY),
                ("b", "h", f64::NEG_INFINITY, 1.0),
                ("c", "g", 2.0, f64::NAN),
            ]),
        ),
        (
            "close and large",
            rows(&[("a", "g", 1e18, 1e18), ("b", "h", 1e18 + 1024.0, 1e18 + 4096.0)]),
        ),
        (
            "the largest",
            rows(&[("a", "g", f64::MAX, 1.0), ("b", "h", -f64::MAX, f64::MIN_POSITIVE)]),
        ),
        (
            "names of two lines",
            rows(&[("a\nb", "g\r\nh", 3.0, 4.0), ("c\n", "\n", 9.0, 1.0)]),
        ),
        ("long labels", rows(&[(long, long, 3.0, 4.0), ("b", "g", 9.0, 1.0)])),
        (
            "a stray date",
            rows(&[("0001-01-01", "g", 3.0, 4.0), ("2026-12-03", "h", 9.0, 1.0)]),
        ),
    ]
}

fn every_kind_draws_hard_data() {
    let (mut stage, view) = stage(
        (ChartKind::Bar, Vec::new(), (0.0, 0.0)),
        |(kind, rows, (wide, high)), _, _| {
            let rows: &Vec<Row> = rows;
            let plain = ChartSpec::new(rows.clone()).x("x").y("y").y("z").path(["x", "group"]);
            let grouped = ChartSpec::new(rows.clone())
                .x("x")
                .y("y")
                .series("group")
                .path(["group", "x"])
                .band(ChartBand::new("y", "z"))
                .history("z")
                .ohlc(Ohlc::new("y", "z", "y", "z"))
                .averages([2])
                .steps([ChartStep::new(None), ChartStep::new(Some(2.0))])
                .target(ChartTarget::new(5.0))
                .mark(ChartMark::new("a").label("Late\nfor a day"));
            let numbers = ChartSpec::new(rows.clone()).x("y").y("z");
            let specs = [plain, grouped, numbers];
            col().children(specs.into_iter().enumerate().map(|(at, spec)| {
                div()
                    .w(px(*wide))
                    .child(Chart::new(SharedString::from(format!("chart {at}")), *kind, spec).height(px(*high)))
            }))
        },
    );
    for kind in KINDS {
        for (_, rows) in hard() {
            for room in [(300.0, 150.0), (40.0, 24.0)] {
                stage.update(|_, cx| {
                    view.update(cx, |view, cx| {
                        view.state = (kind, rows.clone(), room);
                        cx.notify();
                    })
                });
                // stepped through too, which draws the tooltip
                stage.keys("tab right right end escape");
            }
        }
    }
}

fn a_sparkline_draws_hard_data() {
    let (mut stage, _) = stage((), |_, _, _| {
        col().children([f64::NAN, f64::INFINITY, f64::MAX].map(|value| {
            StatPanel::new(SharedString::from(value.to_string()), "Runs", value).sparkline([1.0, value, 3.0, -value])
        }))
    });
    stage.settle();
}

fn a_legend_hides_in_any_language() {
    let (mut stage, _) = stage((), |_, _, _| {
        let spec = ChartSpec::new(rows(&[("a", "g", 3.0, 4.0), ("b", "g", -2.0, 4.0)]))
            .x("x")
            .y("y");
        div()
            .w(px(400.0))
            .child(ChartPanel::new("panel", "Change", ChartKind::Waterfall, spec))
    });
    stage.update(|window, cx| {
        Catalog::new([("chart.rise", "Opp"), ("chart.fall", "Ned"), ("chart.total", "Sum")]).install(cx);
        window.refresh();
    });
    stage.keys("tab right right");
    let said = |stage: &mut sokkel_gpui_testkit::Stage| stage.names().iter().any(|(name, _)| name == "Ned");
    assert!(said(&mut stage), "the legend is in the app's words");
}

fn a_panel_hands_its_picture_over() {
    let (mut stage, view) = stage(None::<ChartExport>, |_, _, cx| {
        let spec = ChartSpec::new(rows(&[("a <b> & \"c\"", "g", 3.0, 4.0), ("b", "h", 2.0, 4.0)]))
            .x("x")
            .y("y")
            .series("group");
        let kept = cx.listener(|held, export: &ChartExport, _, cx| {
            held.state = Some(export.clone());
            cx.notify();
        });
        let panel = ChartPanel::new("panel", "Runs", ChartKind::Bar, spec);
        div().w(px(400.0)).child(panel.height(px(200.0)).on_export(kept))
    });
    for (item, format) in [("Export as SVG", ChartFormat::Svg), ("Export as PNG", ChartFormat::Png)] {
        stage.click("Export");
        stage.click(item);
        let (bytes, svg) = stage.update(|_, cx| {
            let export = view.read(cx).state.clone().expect("it was told");
            assert_eq!(export.format, format);
            let bytes = export.image.bytes(format, cx).expect("it draws");
            (bytes, export.image.svg().to_owned())
        });
        match format {
            ChartFormat::Svg => assert!(svg.contains("a &lt;b&gt; &amp;") && bytes == svg.as_bytes()),
            ChartFormat::Png => {
                let drawn = image::load_from_memory(&bytes).expect("a PNG");
                assert!(drawn.width() > 700 && drawn.height() > 400, "two pixels to one");
            }
        }
    }
}

/// The part of `text` between `from` and the next `to`.
fn between<'a>(text: &'a str, from: &str, to: &str) -> &'a str {
    let rest = text.split_once(from).expect(from).1;
    rest.split_once(to).expect(to).0
}

/// Where the labels of `days` start and end below a chart, and the width of its picture.
fn day_labels(kind: ChartKind, days: &[&'static str], every: usize) -> (Vec<(f32, f32)>, f32) {
    let of: Vec<_> = days.iter().map(|day| (*day, "g", 3.0, 4.0)).collect();
    let spec = ChartSpec::new(rows(&of)).x("x").y("y").label_every(every);
    let (mut stage, view) = stage((None::<ChartExport>, kind, spec), |(_, kind, spec), _, cx| {
        let kept = cx.listener(|held, export: &ChartExport, _, cx| {
            held.state.0 = Some(export.clone());
            cx.notify();
        });
        let panel = ChartPanel::new("panel", "Runs", *kind, spec.clone());
        div().w(px(400.0)).child(panel.height(px(200.0)).on_export(kept))
    });
    stage.click("Export");
    stage.click("Export as SVG");
    stage.update(|window, cx| {
        let export = view.read(cx).state.0.clone().expect("it was told");
        let svg = export.image.svg();
        let labels = svg.split("<text ").skip(1).filter_map(|text| {
            let words = between(text, ">", "</text>").to_owned();
            days.contains(&words.as_str()).then(|| {
                let start: f32 = between(text, "x=\"", "\"").parse().expect("a number");
                let size: f32 = between(text, "font-size=\"", "\"").parse().expect("a number");
                let run = TextRun {
                    len: words.len(),
                    font: font(between(text, "font-family=\"'", "'").to_owned()),
                    color: gpui::black(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = window.text_system().shape_line(words.into(), px(size), &[run], None);
                (start, start + f32::from(line.width))
            })
        });
        let labels = labels.collect();
        (labels, between(svg, "width=\"", "\"").parse().expect("a number"))
    })
}

fn the_end_labels_stay_inside() {
    // the space around the chart in its picture
    let pad = 16.0;
    let (monday, sunday) = ("Monday 14 December", "Sunday 20 December");
    let week = [monday, "Tue", "Wed", "Thu", "Fri", "Sat", sunday];
    for (kind, days, every) in [
        (ChartKind::Area, &[monday, sunday][..], 1),
        (ChartKind::Line, &[monday, "Wed", sunday], 1),
        (ChartKind::Step, &week, 3),
        (ChartKind::Bar, &week, 6),
    ] {
        let (labels, wide) = day_labels(kind, days, every);
        assert!(labels.len() > 1, "{kind:?}: {labels:?}");
        for (start, end) in &labels {
            assert!(*start >= pad && *end <= wide - pad, "{kind:?}: {labels:?} in {wide}");
        }
        for pair in labels.windows(2) {
            assert!(pair[0].1 < pair[1].0, "{kind:?}: {labels:?} run together");
        }
    }
}

fn small_multiples_draw_hard_data() {
    let (mut stage, view) = stage((ChartKind::Bar, Vec::new()), |(kind, rows), _, _| {
        let rows: &Vec<Row> = rows;
        let spec = ChartSpec::new(rows.clone()).x("x").y("y").path(["x"]);
        ChartGrid::new("grid", *kind, spec, "group").height(px(80.0))
    });
    for kind in KINDS {
        for (_, rows) in hard() {
            stage.update(|_, cx| {
                view.update(cx, |view, cx| {
                    view.state = (kind, rows);
                    cx.notify();
                })
            });
        }
    }
}

fn a_sunburst_opens_by_key() {
    let (mut stage, _) = stage((), |_, _, _| {
        let spec = ChartSpec::new(rows(&[
            ("a", "g", 3.0, 4.0),
            ("b", "g", 2.0, 4.0),
            ("c", "h", 2.0, 4.0),
        ]))
        .y("y")
        .path(["group", "x"])
        .label("Runs");
        div().w(px(300.0)).child(Chart::new("chart", ChartKind::Sunburst, spec))
    });
    let shown = |stage: &mut sokkel_gpui_testkit::Stage| stage.image().into_raw();
    stage.keys("tab right escape");
    let whole = shown(&mut stage);
    stage.keys("right enter escape");
    assert!(shown(&mut stage) != whole, "the group is the middle");
}

const PRESSED: [ChartKind; 5] = [
    ChartKind::Line,
    ChartKind::Area,
    ChartKind::Bar,
    ChartKind::Linked,
    ChartKind::Candlestick,
];

/// Ten days in a chart 400 wide, and the presses that it gives.
fn pressed(kind: ChartKind, zoom: Option<Zoom>) -> (sokkel_gpui_testkit::Stage, Rc<RefCell<Vec<ChartPress>>>) {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let hears = heard.clone();
    let (stage, _) = stage((), move |_, _, _| {
        let days = (0..10).map(|d| {
            Row::of([
                ("x", Cell::from(format!("day {d}"))),
                ("y", Cell::Number(f64::from(d % 4 + 2))),
                ("z", Cell::Number(f64::from(d % 3 + 1))),
            ])
        });
        let mut spec = ChartSpec::new(days.collect::<Vec<_>>()).x("x").label("Runs").y("y");
        spec = match kind {
            ChartKind::Linked => spec.y("z").panel("z", LinkedPanel::new(PanelMark::Area)),
            ChartKind::Candlestick => spec.ohlc(Ohlc::new("y", "y", "z", "z")),
            _ => spec,
        };
        if let Some(zoom) = zoom.clone() {
            spec = spec.zoom(zoom);
        }
        let hears = hears.clone();
        div()
            .w(px(400.0))
            .child(Chart::new("chart", kind, spec).on_press(move |press, _, _| hears.borrow_mut().push(press.clone())))
    });
    (stage, heard)
}

fn day_at(index: usize) -> ChartPress {
    ChartPress {
        index,
        category: format!("day {index}").into(),
    }
}

fn a_press_gives_its_category() {
    for kind in PRESSED {
        let (mut stage, heard) = pressed(kind, None);
        let chart = stage.find("Runs");
        let y = chart.top() + px(60.0);
        stage.press_at(point(chart.right() - px(14.0), y), 1);
        assert_eq!(heard.take(), [day_at(9)], "{kind:?}");
        stage.press_at(point(chart.left() + px(2.0), chart.bottom() - px(2.0)), 1);
        assert_eq!(heard.take(), [], "{kind:?} outside the plot");
        // a finger does not move over the chart before it presses
        let (mut stage, heard) = pressed(kind, None);
        stage.tap("Runs");
        let taps = heard.take();
        assert_eq!(taps.len(), 1, "{kind:?}");
        assert_eq!(taps[0], day_at(taps[0].index), "{kind:?}");
    }
    // with a zoom, the place is among all days
    let (mut stage, heard) = pressed(ChartKind::Linked, Some(Zoom::Between("day 5".into(), "day 7".into())));
    let chart = stage.find("Runs");
    stage.press_at(point(chart.right() - px(14.0), chart.top() + px(60.0)), 1);
    assert_eq!(heard.take(), [day_at(7)]);
}

fn a_drag_is_not_a_press() {
    for kind in PRESSED {
        let (mut stage, heard) = pressed(kind, None);
        let chart = stage.find("Runs");
        let from = point(chart.left() + px(200.0), chart.top() + px(60.0));
        stage.drag(from, from + point(px(60.0), px(0.0)));
        assert_eq!(heard.take(), [], "{kind:?}");
        // nor is one that comes back
        stage.drag_and_hold(from, from + point(px(60.0), px(0.0)));
        stage.drag(from + point(px(60.0), px(0.0)), from);
        assert_eq!(heard.take(), [], "{kind:?} and back");
    }
}

fn the_keys_press_a_category() {
    for kind in PRESSED {
        let (mut stage, heard) = pressed(kind, None);
        stage.keys("tab enter");
        assert_eq!(heard.take(), [], "{kind:?} at no day");
        stage.keys("right right enter");
        assert_eq!(heard.take(), [day_at(1)], "{kind:?}");
        stage.keys("end space");
        assert_eq!(heard.take(), [day_at(9)], "{kind:?}");
        stage.keys("escape enter");
        assert_eq!(heard.take(), [], "{kind:?} after Escape");
    }
}

fn linked_panels_draw_their_marks() {
    let (mut stage, view) = stage(None, |mark: &Option<&'static str>, _, _| {
        let mut spec = ChartSpec::new(rows(&[
            ("a", "g", 3.0, 4.0),
            ("b", "g", 2.0, 4.0),
            ("c", "g", 2.0, 4.0),
        ]))
        .x("x")
        .y("y")
        .y("z");
        if let Some(mark) = mark {
            spec = spec.mark(ChartMark::new(*mark));
        }
        div().w(px(300.0)).child(Chart::new("chart", ChartKind::Linked, spec))
    });
    let mark = |stage: &mut sokkel_gpui_testkit::Stage, day: &'static str| {
        stage.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.state = Some(day);
                cx.notify();
            })
        });
    };
    let plain = stage.image().into_raw();
    mark(&mut stage, "b");
    assert!(stage.image().into_raw() != plain, "the mark is drawn");
    mark(&mut stage, "no such day");
    assert!(stage.image().into_raw() == plain, "a mark of no category is left out");
}

fn an_arranged_board_says_what_it_takes() {
    let (mut stage, view) = stage(None, |words: &Option<&'static str>, _, _| {
        let items = [DashboardItem::new("runs", PanelSpan::Half)];
        let board = DashboardArrange::new("board", &items, |item| item.id.clone(), |_, _, _| "Runs today")
            .palette([DashboardWidget::new("chart", "Chart")], |_, _, _, _| {})
            .on_change(|_, _, _| {});
        match words {
            Some(words) => board.end_words(*words),
            None => board,
        }
    });
    let plain = stage.image().into_raw();
    stage.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.state = Some("Drop a chart here");
            cx.notify();
        })
    });
    assert!(stage.image().into_raw() != plain);
}

fn the_bars_of_two_axes_stack() {
    let (mut stage, _) = stage((), |_, _, _| div());
    let row = |day: &str, state: &str, runs: f64| {
        Row::of([
            ("day", day.into()),
            ("state", state.into()),
            ("runs", Cell::Number(runs)),
        ])
    };
    let rows: Vec<Row> = ["done", "failed", "late"]
        .iter()
        .zip([5.0, 3.0, 2.0])
        .flat_map(|(state, runs)| [row("Mon", state, runs), row("Tue", state, runs + 1.0)])
        .collect();
    let bar = ChartLayer {
        mark: Some(LayerMark::Bar),
        axis: Some(AxisSide::Left),
    };
    let spec = ["done", "failed", "late"].iter().fold(
        ChartSpec::new(rows).x("day").y("runs").series("state"),
        |spec, state| spec.layer(*state, bar),
    );
    let mut svg = |spec: &ChartSpec| {
        stage.update(|window, cx| {
            let room = size(px(500.0), px(200.0));
            ChartImage::new(ChartKind::Dual, spec, "", None, room, window, cx)
                .svg()
                .to_owned()
        })
    };
    let beside = svg(&spec);
    let all = svg(&spec.clone().stack(Stack::Stacked));
    let two = spec.clone().stacked_in("done", "ended").stacked_in("failed", "ended");
    let one = two.clone().stacked_in("late", "ended");
    assert_eq!(svg(&one), all, "one name for all the bars is one stack");
    let two = svg(&two);
    assert!(
        two != all && two != beside,
        "a bar without the name stands beside the stack"
    );
}

fn scorecard() -> ScoreTable {
    let steps = [
        ChartStep::new(None).color("critical").label("Behind"),
        ChartStep::new(Some(97.0)).color("good").label("On target"),
    ];
    let rows = vec![
        ScoreRow::new("Oslo", [Some(98.4), Some(98.9), Some(96.2)]).group("Europe"),
        ScoreRow::new("Lima", [None, Some(88.2), Some(88.2)]).group("Americas"),
    ];
    let columns = [
        ScoreColumn::new("Jan"),
        ScoreColumn::new("Feb"),
        ScoreColumn::new("Mar")
            .unit(" points")
            .decimals(2)
            .lower_is_better(true),
    ];
    ScoreTable::new("sites", "Success rate by site", columns, rows)
        .steps(steps)
        .unit("%")
        .decimals(1)
        .trend()
}

fn a_scorecard_says_its_values() {
    let (mut stage, _) = stage((), |(), _, _| scorecard());
    for name in [
        "98.4%, On target",
        "98.9%, On target, Up",
        "96.20 points, Behind, Down",
        "No data",
        "88.2%, Behind",
        "88.20 points, Behind, No change",
    ] {
        assert!(stage.has(name), "no {name:?} among {:?}", stage.names());
    }
}

fn a_group_of_a_scorecard_folds() {
    let (mut stage, _) = stage((), |(), _, _| scorecard());
    stage.click("Europe");
    assert!(!stage.has("98.4%, On target") && stage.has("No data"));
    stage.click("Europe");
    assert!(stage.has("98.4%, On target"));
}

fn a_scorecard_draws_hard_data() {
    let hard = [f64::NAN, f64::INFINITY, -1.0e300, 0.0];
    for fill in [ScoreFill::Tint, ScoreFill::Solid, ScoreFill::Dot] {
        let (mut stage, _) = stage(fill, move |fill, _, _| {
            let rows = vec![
                ScoreRow::new("Oslo", hard),
                // two rows of one name, and more and fewer values than columns
                ScoreRow::new("Lima", [1.0; 9]).key("lima-1"),
                ScoreRow::new("Lima", [None; 0]).key("lima-2"),
            ];
            let columns = ["a", "b", "c", "d"].map(ScoreColumn::new);
            col()
                .w(px(300.0))
                .child(ScoreTable::new("hard", "Hard", columns, rows).trend().fill(*fill))
                .child(ScoreTable::new("none", "None", [], Vec::new()).unframed())
        });
        stage.settle();
        assert!(stage.has("No data"));
    }
}
