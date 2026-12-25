//! What a program printed, in the colors it set.

use gpui::prelude::*;
use sokkel_gpui::AnsiText;

use crate::{Story, page, still};

/// Marks of an escape's start, for lines that can be read here.
fn escaped(text: &str) -> String {
    text.replace('^', "\u{1b}[")
}

const RUN: &str = "^1mtidevann run nightly-export^0m ^2m(project harbor, worker 3)^0m
^32m\u{2713}^0m fetch      ^2m1.2s^0m   4,812 rows from ^4mapi.example.org^24m
^32m\u{2713}^0m transform  ^2m0.8s^0m   4,790 rows, 22 dropped
^33m!^0m validate   ^2m0.3s^0m   ^33m3 warnings^0m: missing ^3mcountry^23m on rows 17, 204, 381
^31m\u{2717}^0m upload     ^2m4.1s^0m   ^1;31mconnection reset^0m by ^36mstorage.example.org^0m
^90m-^0m notify     ^9mskipped^29m after a failure

^1;31mfailed^0m in 6.4s, retry with ^7m tidevann runs retry 4812 ^0m";

fn colors() -> String {
    let names = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];
    let line = |from: usize| {
        let names = names.iter().enumerate();
        names
            .map(|(at, name)| format!("^{}m{name:<8}^0m ", from + at))
            .collect::<String>()
    };
    let cube = (0..6).map(|down| {
        (0..36)
            .map(|across| format!("^48;5;{}m ^0m", 16 + down * 36 + across))
            .collect::<String>()
    });
    let ramp = (0..48).map(|step| {
        let red = 40 + step * 200 / 47;
        format!("^38;2;{red};120;{}m\u{2588}^0m", 240 - red)
    });
    let sixteen = [line(30), line(90), line(40)].join("\n");
    format!(
        "{sixteen}\n\n{}\n\n{}",
        cube.collect::<Vec<_>>().join("\n"),
        ramp.collect::<String>()
    )
}

pub fn stories() -> Vec<Story> {
    vec![Story::new("ANSI text", "Output and colors", (720.0, 520.0), |_, cx| {
        still(cx, |_, _| {
            page()
                .p_0()
                .w_full()
                .child(AnsiText::new("run", escaped(RUN)).block())
                .child(AnsiText::new("colors", escaped(&colors())).block())
                .child(AnsiText::new(
                    "line",
                    escaped("The last line was ^1;31mfailed^0m in 6.4s at ^36mupload^0m."),
                ))
        })
    })]
}
