//! The window that a deck opens for the presenter, beside that of the audience.

use gpui::{
    AnyWindowHandle, App, Context, Entity, IntoElement, Render, TitlebarOptions, Window, WindowBounds, WindowOptions,
    prelude::*, px, size,
};
use sokkel_gpui::word;

use crate::deck::{Deck, DeckView, Held};

#[derive(Default)]
struct OwnWindow {
    view: Option<Entity<Presenting>>,
    handle: Option<AnyWindowHandle>,
    /// The platform opened none: the deck shows the presenter's view itself.
    refused: bool,
}

impl OwnWindow {
    fn close(&mut self, cx: &mut App) {
        self.view = None;
        if let Some(handle) = self.handle.take() {
            handle.update(cx, |_, window, _| window.remove_window()).ok();
        }
    }
}

/// The same deck as the page's, drawn again as the page draws it and as it moves.
struct Presenting {
    deck: Deck,
    held: Entity<Held>,
}

impl Render for Presenting {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.deck.own_window(&self.held, window, cx)
    }
}

/// Opens, renews or closes the window as `wanted`, and says whether the presenter's view is in it.
pub(crate) fn follow(deck: &Deck, held: &Entity<Held>, wanted: bool, window: &mut Window, cx: &mut App) -> bool {
    // held by nothing but the page's own frame, so that the deck going away takes the window along
    let own = window.use_keyed_state((deck.id.clone(), "own-window"), cx, |_, cx| {
        cx.on_release(|own: &mut OwnWindow, cx| own.close(cx)).detach();
        OwnWindow::default()
    });
    let refused = own.read(cx).refused;
    let open = own.read(cx).view.is_some();
    if (wanted && !refused) || open || (refused && !wanted) {
        let (own, deck, held) = (own.downgrade(), deck.clone(), held.clone());
        window.defer(cx, move |_, cx| {
            let Some(own) = own.upgrade() else { return };
            if !wanted {
                return own.update(cx, |own, cx| {
                    own.refused = false;
                    own.close(cx);
                });
            }
            match own.read(cx).view.clone() {
                Some(view) => view.update(cx, |view, cx| {
                    view.deck = deck;
                    cx.notify();
                }),
                None => start(&own, deck, held, cx),
            }
        });
    }
    wanted && !refused
}

fn start(own: &Entity<OwnWindow>, deck: Deck, held: Entity<Held>, cx: &mut App) {
    let view = cx.new(|cx| {
        cx.observe(&held, |_, _, cx| cx.notify()).detach();
        Presenting { deck, held }
    });
    own.update(cx, |own, _| own.view = Some(view.clone()));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(1120.0), px(720.0)), cx)),
        titlebar: Some(TitlebarOptions {
            title: Some(word(cx, "deck.presenter")),
            ..Default::default()
        }),
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| {
        let shown = view.clone();
        window.on_window_should_close(cx, move |window, cx| {
            let Presenting { deck, held } = shown.read(cx);
            let (deck, held) = (deck.clone(), held.clone());
            deck.show(DeckView::Audience, &held, window, cx);
            true
        });
        sokkel_gpui::root(view, window, cx)
    });
    let own = own.downgrade();
    cx.spawn(async move |cx| {
        let opened = opening.await;
        cx.update(|cx| {
            let Some(own) = own.upgrade() else {
                if let Ok(handle) = opened {
                    handle.update(cx, |_, window, _| window.remove_window()).ok();
                }
                return;
            };
            own.update(cx, |own, cx| {
                own.refused = opened.is_err();
                own.handle = opened.ok().map(Into::into);
                // asked for and given up before it was there
                if own.view.is_none() || own.refused {
                    own.close(cx);
                }
                cx.notify();
            });
        });
    })
    .detach();
}
