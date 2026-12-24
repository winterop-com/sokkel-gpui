use gpui::prelude::*;
use sokkel_gpui::{TrackAffiliation, TrackGlyph, TrackGlyphSize, TrackKind, col, row, tokens};

use crate::{Story, shelf, still};

pub fn stories() -> Vec<Story> {
    vec![Story::new("Track glyph", "kinds", (520.0, 400.0), |_, cx| {
        still(cx, |window, cx| {
            let muted = tokens(window, cx).color("muted-foreground");
            let mut page = col().gap(gpui::px(12.0));
            for affiliation in TrackAffiliation::ALL {
                page = page.child(
                    shelf(affiliation.token(), window, cx).children(TrackKind::ALL.map(|kind| {
                        TrackGlyph::new(kind)
                            .affiliation(affiliation)
                            .size(TrackGlyphSize::Lg)
                            .named()
                    })),
                );
            }
            let turned = [0.0, 45.0, 90.0, 200.0, 315.0].map(|heading| {
                TrackGlyph::new(TrackKind::Aircraft)
                    .affiliation(TrackAffiliation::Hostile)
                    .heading(heading)
                    .size(TrackGlyphSize::Lg)
            });
            let sizes = [TrackGlyphSize::Sm, TrackGlyphSize::Md, TrackGlyphSize::Lg];
            page.child(shelf("heading", window, cx).children(turned))
                .child(
                    shelf("sizes", window, cx)
                        .children(sizes.map(|size| TrackGlyph::new(TrackKind::Vessel).heading(30.0).size(size))),
                )
                .child(
                    shelf("ink around it", window, cx).child(
                        row()
                            .gap(gpui::px(8.0))
                            .text_color(muted)
                            .child(TrackGlyph::new(TrackKind::Sensor))
                            .child("Harbor radar"),
                    ),
                )
        })
    })]
}
