use gpui::{AnyView, App, Context, Div, Render, Window, prelude::*};

use crate::Story;

mod answers;
mod checks;
mod codes;
mod colors;
mod numbers;
mod secrets;
mod segmented;
mod sums;
mod swatches;
mod tags;

/// A page that holds what its fields hold.
struct Page<S: 'static> {
    held: S,
    draw: fn(&S, &mut Window, &mut Context<Self>) -> Div,
}

impl<S> Render for Page<S> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        (self.draw)(&self.held, window, cx)
    }
}

fn hold<S: 'static>(cx: &mut App, held: S, draw: fn(&S, &mut Window, &mut Context<Page<S>>) -> Div) -> AnyView {
    cx.new(|_| Page { held, draw }).into()
}

/// A change handler that puts the new value where the page holds it, a slice as a list.
fn put<S: 'static, V: ToOwned + ?Sized + 'static>(
    cx: &Context<Page<S>>,
    put: fn(&mut S, V::Owned),
) -> impl Fn(&V, &mut Window, &mut App) + use<S, V> {
    let page = cx.weak_entity();
    move |value, _, cx| {
        let value = value.to_owned();
        page.update(cx, |page, cx| {
            put(&mut page.held, value);
            cx.notify();
        })
        .ok();
    }
}

pub fn stories() -> Vec<Story> {
    [
        segmented::stories(),
        checks::stories(),
        numbers::stories(),
        answers::stories(),
        sums::stories(),
        swatches::stories(),
        colors::stories(),
        codes::stories(),
        secrets::stories(),
        tags::stories(),
    ]
    .concat()
}
