//! The bar's arrangements: the one line, and what each layout grows into.

use gpui::{AnyElement, App, Div, Pixels, Window, div, prelude::*, px};
use sokkel_gpui::{Tokens, col, row, tokens};

use super::MediaBarLayout;
use super::deck::{Deck, Draw};
use super::growth::{TALL, WIDE, glow, grows, panel_growth, rows_growth, stage_growth};
use crate::controls::Scale;

/// A bar at the height and the width it has now.
#[derive(Clone)]
pub(super) struct Bar {
    pub deck: Deck,
    pub layout: MediaBarLayout,
    pub height: f32,
    pub width: f32,
    pub visualizer: Option<Draw>,
    pub expandable: bool,
}

/// A row of the transport's buttons.
const CONTROLS: f32 = 36.0;

/// How tall the bar stands: its size, or what a narrow one line folded in two needs.
pub(super) fn drawn_height(layout: MediaBarLayout, size: f32, width: f32, face: bool) -> f32 {
    if grows(layout, size) || width >= WIDE {
        return size;
    }
    let folded = 20.0 + 40.0 + if face { 8.0 + CONTROLS } else { 6.0 + 32.0 };
    size.max(folded)
}

impl Bar {
    pub fn draw(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let grown = grows(self.layout, self.height);
        let faced = self.deck.face.is_some();
        match self.layout {
            _ if !grown && faced => self.face_line(window, cx),
            _ if !grown => self.line(window, cx),
            MediaBarLayout::Rows if faced => self.face_rows(window, cx),
            MediaBarLayout::Rows => self.rows(window, cx),
            MediaBarLayout::Panel => self.panel(window, cx),
            MediaBarLayout::Stage => self.stage(window, cx),
        }
        .into_any_element()
    }

    fn narrow(&self) -> bool {
        self.width < WIDE
    }

    fn expand(&self, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let button = self.expandable.then(|| self.deck.expand(window, cx))?;
        Some(button.into_any_element())
    }

    fn cornered(&self, window: &mut Window, cx: &mut App) -> Option<Div> {
        let button = self.expand(window, cx)?;
        Some(div().absolute().top(px(6.0)).right(px(6.0)).child(button))
    }

    /// The speed, the volume, the app's own controls and the fullscreen button.
    fn ends(&self, volume: Option<bool>, expand: bool, window: &mut Window, cx: &mut App) -> Div {
        let speed = self.deck.speed(Scale::Bar, window, cx);
        let volume = volume.map(|compact| self.deck.volume(compact, window, cx));
        let extras = self.deck.extras(window, cx);
        let expand = expand.then(|| self.expand(window, cx)).flatten();
        row()
            .flex_none()
            .gap(px(8.0))
            .children(speed)
            .children(volume)
            .children(extras)
            .children(expand)
    }

    /// The transport between shuffle and repeat.
    fn middle(&self, scale: Scale, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        let transport = self.deck.transport(scale, window, cx);
        row()
            .flex_none()
            .justify_center()
            .gap(px(8.0))
            .children(self.deck.shuffle(Scale::Bar, &t, cx))
            .child(transport)
            .children(self.deck.repeat(Scale::Bar, &t, cx))
    }

    /// The visualizer behind the words, faint until the bar is tall.
    fn backdrop(&self, window: &mut Window, cx: &mut App) -> Option<Div> {
        let strength = glow(self.height);
        let visualizer = self.visualizer.as_ref().filter(|_| strength > 0.0)?;
        Some(
            div()
                .absolute()
                .inset_0()
                .opacity(strength)
                .child(visualizer(window, cx)),
        )
    }

    fn corner(cover: f32, t: &Tokens) -> Pixels {
        t.radius(if cover >= 160.0 { "surface" } else { "mini" })
    }

    fn line(&self, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        let (deck, narrow) = (&self.deck, self.narrow());
        let cover = if narrow {
            40.0
        } else {
            (self.height - 17.0).max(48.0).min(self.height)
        };
        let words = deck.words(super::growth::Tier::Pair, false, &t);
        let what = row()
            .flex_1()
            .min_w_0()
            .gap(px(12.0))
            .child(deck.cover(px(cover), t.radius("mini"), &t))
            .child(words.flex_1());
        let position = deck.line(window, cx);
        if narrow {
            let transport = deck.transport(Scale::Bar, window, cx);
            let ends = self.ends(None, true, window, cx);
            return col()
                .size_full()
                .justify_center()
                .gap(px(6.0))
                .px(px(12.0))
                .child(row().min_w_0().gap(px(12.0)).child(what).child(transport))
                .child(
                    row()
                        .min_w_0()
                        .gap(px(8.0))
                        .child(div().flex_1().min_w_0().child(position))
                        .child(ends),
                );
        }
        let middle = self.middle(Scale::Bar, window, cx);
        let ends = self.ends(Some(false), true, window, cx);
        row()
            .size_full()
            .gap(px(24.0))
            .px(px(12.0))
            .child(share(what, 1.0))
            .child(share(col(), 1.6).gap(px(2.0)).child(middle).child(position))
            .child(share(row(), 1.0).justify_end().child(ends))
    }

    fn face(&self, window: &mut Window, cx: &mut App) -> Div {
        let face = self.deck.face.as_ref().map(|face| face(window, cx));
        col().flex_1().min_w_0().h_full().justify_center().children(face)
    }

    /// The app's own display in the place of the words and the position.
    fn face_line(&self, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        let face = self.face(window, cx);
        if self.narrow() {
            return self.face_folded(40.0, 10.0, face, window, cx);
        }
        let cover = (self.height - 17.0).max(48.0).min(self.height);
        let middle = self.middle(Scale::Bar, window, cx);
        let ends = self.ends(Some(false), true, window, cx);
        row()
            .size_full()
            .gap(px(24.0))
            .px(px(12.0))
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .gap(px(16.0))
                    .child(self.deck.cover(px(cover), t.radius("mini"), &t))
                    .child(face),
            )
            .child(middle)
            .child(ends)
    }

    fn face_folded(&self, cover: f32, pad: f32, face: Div, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        let transport = self.deck.transport(Scale::Bar, window, cx);
        let ends = self.ends(None, true, window, cx);
        let sleeve = (cover >= 32.0).then(|| self.deck.cover(px(cover), t.radius("mini"), &t));
        col()
            .size_full()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(pad))
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .gap(px(12.0))
                    .children(sleeve)
                    .child(face),
            )
            .child(
                row()
                    .flex_none()
                    .justify_center()
                    .gap(px(4.0))
                    .child(transport)
                    .child(ends),
            )
    }

    fn face_rows(&self, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        let rows = rows_growth(self.height, self.width);
        let face = self.face(window, cx);
        if self.narrow() {
            let cover = (self.height - 2.0 * rows.pad - CONTROLS - 8.0).min(72.0);
            return self.face_folded(cover, rows.pad, face, window, cx);
        }
        let scale = if self.height >= TALL { Scale::Panel } else { Scale::Bar };
        let middle = self.middle(scale, window, cx);
        let ends = self.ends(Some(rows.compact_volume), !rows.corner, window, cx);
        row()
            .relative()
            .size_full()
            .gap(px(16.0))
            .px(px(12.0))
            .py(px(rows.pad))
            .child(self.deck.cover(px(rows.cover), Self::corner(rows.cover, &t), &t))
            .child(face)
            // the controls stay where they are without a face, at the foot of the top row
            .child(
                row()
                    .h_full()
                    .flex_none()
                    .items_end()
                    .gap(px(24.0))
                    .pb(px(rows.wave + rows.gap))
                    .child(middle)
                    .child(ends),
            )
            .children(rows.corner.then(|| self.cornered(window, cx)).flatten())
    }

    /// The cover across two rows: what plays, the transport and the volume over the waveform.
    fn rows(&self, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        let (deck, narrow) = (&self.deck, self.narrow());
        let rows = rows_growth(self.height, self.width);
        let scale = if self.height >= TALL { Scale::Panel } else { Scale::Bar };
        let cover = deck.cover(px(rows.cover), Self::corner(rows.cover, &t), &t);
        let (outer, inner) = if narrow {
            (None, Some(cover))
        } else {
            (Some(cover), None)
        };
        let words = deck.words(rows.tier, false, &t);
        let what = row()
            .min_w_0()
            .items_end()
            .gap(px(12.0))
            .children(inner)
            .child(words.flex_1());
        let top = row().relative().flex_1().min_h_0().items_end();
        let top = if narrow {
            let transport = deck.transport(scale, window, cx);
            let extras = deck.extras(window, cx);
            let expand = (!rows.corner).then(|| self.expand(window, cx)).flatten();
            top.gap(px(12.0)).child(what.flex_1()).child(
                row()
                    .flex_none()
                    .gap(px(8.0))
                    .child(transport)
                    .children(extras)
                    .children(expand),
            )
        } else {
            let middle = self.middle(scale, window, cx);
            let ends = self.ends(Some(rows.compact_volume), !rows.corner, window, cx);
            let top = top.gap(px(24.0)).child(share(what, 1.0)).child(middle);
            match rows.compact_volume {
                true => top.child(ends),
                false => top.child(share(row(), 1.0).justify_end().child(ends)),
            }
        };
        let speed = narrow.then(|| deck.speed(Scale::Bar, window, cx)).flatten();
        let foot = row()
            .flex_none()
            .min_w_0()
            .gap(px(8.0))
            .child(deck.wave(rows.wave, false, window, cx).flex_1())
            .children(speed);
        row()
            .relative()
            .size_full()
            .gap(px(16.0))
            .px(px(12.0))
            .py(px(rows.pad))
            .children(outer)
            .child(
                col()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .gap(px(rows.gap))
                    .children(self.backdrop(window, cx).map(|b| b.bottom(px(rows.wave + rows.gap))))
                    .child(top)
                    .child(foot),
            )
            .children(rows.corner.then(|| self.cornered(window, cx)).flatten())
    }

    /// The cover as tall as the bar; the words and the waveform over the transport.
    fn panel(&self, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        let (deck, narrow) = (&self.deck, self.narrow());
        let foot = t.length("spacing-shell-foot");
        let panel = panel_growth(self.height, self.width, foot.into());
        let cover = (panel.cover > 0.0).then(|| {
            let radius = if narrow { t.radius("mini") } else { px(0.0) };
            deck.cover(px(panel.cover), radius, &t)
        });
        let (outer, inner) = if narrow { (None, cover) } else { (cover, None) };
        let what = row()
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .items_end()
            .gap(px(12.0))
            .when(self.expandable, |what| what.pr(px(32.0)))
            .children(inner)
            .child(deck.words(panel.tier, false, &t).flex_1());
        let (shuffle, repeat) = match narrow {
            true => (None, None),
            false => (deck.shuffle(Scale::Bar, &t, cx), deck.repeat(Scale::Bar, &t, cx)),
        };
        let transport = deck.transport(Scale::Bar, window, cx);
        let volume = (!narrow).then_some(panel.compact_volume);
        let ends = self.ends(volume, false, window, cx);
        let controls = row()
            .flex_none()
            .h(foot)
            .gap(px(4.0))
            .px(px(12.0))
            .when(narrow, |c| c.justify_center())
            .children(shuffle)
            .children(repeat)
            .child(transport)
            .when(!narrow, |c| c.child(div().flex_1()))
            .child(ends);
        let backdrop = self
            .backdrop(window, cx)
            .map(|b| b.bottom(px(panel.gap + panel.wave + 4.0)));
        let above = col()
            .relative()
            .flex_1()
            .min_h_0()
            .px(px(20.0))
            .pt(px(8.0))
            .pb(px(4.0))
            .gap(px(panel.gap))
            .children(backdrop)
            .child(what)
            .child(deck.wave(panel.wave, false, window, cx).flex_none())
            .children(self.cornered(window, cx));
        row()
            .size_full()
            .items_stretch()
            .children(outer)
            .child(col().flex_1().min_w_0().h_full().child(above).child(controls))
    }

    /// The words over the waveform over the transport, in the middle between the cover and the volume.
    fn stage(&self, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        let (deck, narrow) = (&self.deck, self.narrow());
        let stage = stage_growth(self.height, self.width);
        let scale = if stage.tall { Scale::Panel } else { Scale::Bar };
        let controls = if narrow {
            let transport = deck.transport(scale, window, cx);
            let ends = self.ends(None, false, window, cx);
            row().gap(px(8.0)).child(transport).child(ends)
        } else {
            self.middle(scale, window, cx)
        };
        let middle = col()
            .flex_1()
            .min_w_0()
            .h_full()
            .justify_end()
            .gap(px(stage.gap))
            .child(
                deck.words(stage.tier, true, &t)
                    .when(self.expandable, |words| words.px(px(32.0))),
            )
            .child(deck.wave(stage.wave, false, window, cx))
            .child(controls.h(px(CONTROLS)).justify_center());
        let side = || div().flex_none().w(px(stage.side)).h_full().flex();
        let (cover, ends) = if narrow {
            (None, None)
        } else {
            let radius = Self::corner(stage.cover, &t);
            let ends = self.ends(Some(stage.compact_volume), false, window, cx);
            (
                Some(side().items_center().child(deck.cover(px(stage.cover), radius, &t))),
                Some(side().items_end().justify_end().child(ends.h(px(CONTROLS)))),
            )
        };
        let from = if narrow { 0.0 } else { stage.cover + 2.0 * stage.pad };
        let backdrop = self
            .backdrop(window, cx)
            .map(|b| b.left(px(from)).bottom(px(stage.under)));
        row()
            .relative()
            .size_full()
            .children(backdrop)
            .child(
                row()
                    .size_full()
                    .gap(px(24.0))
                    .p(px(stage.pad))
                    .children(cover)
                    .child(middle)
                    .children(ends),
            )
            .children(self.cornered(window, cx))
    }
}

/// A column that takes this share of what the others leave, whatever it holds.
fn share(el: Div, share: f32) -> Div {
    el.min_w_0().flex_grow(share).flex_shrink(1.0).flex_basis(px(0.0))
}
