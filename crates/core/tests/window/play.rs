//! A page that hears its parts and draws them anew, in a window of any size.

use gpui::{AnyElement, AnyView, App, Context, Entity, Render, Window, prelude::*, px};
use sokkel_gpui::{Appearance, col};
use sokkel_gpui_testkit::Stage;

/// A page that holds what an app would, drawn anew each time it changes.
pub struct Page<T: 'static> {
    pub held: T,
    draw: fn(&T, &mut Window, &mut Context<Self>) -> AnyElement,
}

impl<T: 'static> Render for Page<T> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        col()
            .size_full()
            .p(px(24.0))
            .items_start()
            .child((self.draw)(&self.held, window, cx))
    }
}

/// A handler that changes what the page holds.
pub fn put<T: 'static, E: ?Sized>(
    cx: &Context<Page<T>>,
    act: impl Fn(&mut T, &E) + 'static,
) -> impl Fn(&E, &mut Window, &mut App) + 'static {
    let page = cx.entity();
    move |event, _, cx| {
        page.update(cx, |page, cx| {
            act(&mut page.held, event);
            cx.notify();
        })
    }
}

/// A stage and the page on it.
pub struct Play<T: 'static> {
    pub stage: Stage,
    page: Entity<Page<T>>,
}

impl<T: Clone + 'static> Play<T> {
    pub fn new(size: (f32, f32), held: T, draw: fn(&T, &mut Window, &mut Context<Page<T>>) -> AnyElement) -> Self {
        let mut page = None;
        let mut stage = Stage::new(size, false, Appearance::default(), |_, cx| {
            let view = cx.new(|_| Page { held, draw });
            page = Some(view.clone());
            AnyView::from(view)
        });
        stage.activate();
        Self {
            stage,
            page: page.expect("the stage builds its page"),
        }
    }

    /// The page itself, for a handler that is not drawn on it.
    pub fn page(&self) -> Entity<Page<T>> {
        self.page.clone()
    }

    pub fn held(&mut self) -> T {
        let page = self.page.clone();
        self.stage.update(|_, cx| page.read(cx).held.clone())
    }

    pub fn set(&mut self, act: impl FnOnce(&mut T)) {
        let page = self.page.clone();
        self.stage.update(|_, cx| {
            page.update(cx, |page, cx| {
                act(&mut page.held);
                cx.notify();
            })
        });
    }
}
