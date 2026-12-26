//! The target of a press on a link. The app's own opener gets the link. Without an opener, the
//! system gets it, but only for a web, email or phone address.

use std::rc::Rc;

use gpui::{App, Global, Window};

type Open = Rc<dyn Fn(&str, &mut Window, &mut App)>;

struct Links(Open);

impl Global for Links {}

/// The schemes that go to the system when the app has no opener.
const SYSTEM: [&str; 4] = ["http", "https", "mailto", "tel"];

/// Sets a function that is called with every link that the parts of the library follow, for an app
/// with its own pages.
///
/// An app that opens other addresses does it here: a path of its own, a file, or another scheme.
/// Without an opener, only an `http`, `https`, `mailto` or `tel` address opens.
pub fn set_link_opener(cx: &mut App, open: impl Fn(&str, &mut Window, &mut App) + 'static) {
    cx.set_global(Links(Rc::new(open)));
}

/// Follows a link in the same way as every part: the app's opener gets it. Without an opener, the
/// system opens an `http`, `https`, `mailto` or `tel` address, and no other address opens.
pub fn open_link(href: &str, window: &mut Window, cx: &mut App) {
    match cx.try_global::<Links>().map(|links| links.0.clone()) {
        Some(open) => open(href, window, cx),
        None if system_opens(href) => cx.open_url(href),
        // the app's developer sees why the press does nothing
        None => eprintln!("The link {href:?} does not open: the app has no opener (set_link_opener)."),
    }
}

/// Whether the app has an opener of its own.
pub(crate) fn has_opener(cx: &App) -> bool {
    cx.has_global::<Links>()
}

/// Whether the system gets this address when the app has no opener.
pub(crate) fn system_opens(href: &str) -> bool {
    let scheme = href.split_once(':').map_or("", |(scheme, _)| scheme);
    SYSTEM.iter().any(|known| scheme.eq_ignore_ascii_case(known)) && !href.contains(char::is_control)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use gpui::{AnyElement, Context, Modifiers, Render, TestAppContext, VisualTestContext, div, point, prelude::*, px};

    use super::*;
    use crate::{Button, MarkdownView};

    struct Page(fn() -> AnyElement);

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child((self.0)())
        }
    }

    /// Presses each place of a small page, and gives the address that the system got.
    fn pressed(cx: &mut TestAppContext, page: fn() -> AnyElement) -> Option<String> {
        cx.update(|cx| {
            if !cx.has_global::<crate::Theme>() {
                crate::init(cx);
            }
        });
        let window = cx.add_window(move |_, _| Page(page));
        cx.run_until_parked();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        for y in (1..80).step_by(3) {
            for x in (1..240).step_by(3) {
                cx.simulate_click(point(px(x as f32), px(y as f32)), Modifiers::none());
            }
        }
        cx.opened_url()
    }

    #[gpui::test]
    fn the_system_gets_only_web_mail_and_phone_addresses(cx: &mut TestAppContext) {
        let window = cx.add_window(|_, _| Page(|| div().into_any_element()));
        let mut open = |href: &str| {
            window.update(cx, |_, window, cx| open_link(href, window, cx)).unwrap();
            cx.opened_url()
        };
        let kept = [
            "notes.txt",
            "../notes.txt",
            "/docs/pipelines",
            "//files.example/share/notes.txt",
            "\\\\files.example\\share\\notes.txt",
            "file:///notes.txt",
            "app-of-ours://open",
            " https://example.org",
            "https://example.org/\nnotes",
            "",
        ];
        for href in kept {
            assert_eq!(open(href), None, "{href:?}");
        }
        for href in [
            "https://example.org/docs",
            "HTTP://example.org",
            "mailto:ada@tidevann.example",
            "tel:+4712345678",
        ] {
            assert_eq!(open(href).as_deref(), Some(href));
        }
    }

    #[gpui::test]
    fn the_opener_of_the_app_gets_each_address(cx: &mut TestAppContext) {
        thread_local! {
            static HEARD: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        }
        cx.update(|cx| {
            set_link_opener(cx, |href, _, _| {
                HEARD.with_borrow_mut(|heard| heard.push(href.to_owned()))
            })
        });
        let window = cx.add_window(|_, _| Page(|| div().into_any_element()));
        for href in ["/docs/pipelines", "app-of-ours://open", "https://example.org"] {
            window.update(cx, |_, window, cx| open_link(href, window, cx)).unwrap();
        }
        assert_eq!(
            HEARD.take(),
            ["/docs/pipelines", "app-of-ours://open", "https://example.org"]
        );
        assert_eq!(cx.opened_url(), None);
    }

    #[gpui::test]
    fn a_button_with_a_file_address_opens_nothing_without_an_opener(cx: &mut TestAppContext) {
        let got = pressed(cx, || {
            Button::new("notes", "Open the notes of the nightly export")
                .href(gpui::SharedString::from("file:///notes.txt"))
                .into_any_element()
        });
        assert_eq!(got, None);
    }

    #[gpui::test]
    fn a_relative_markdown_link_opens_nothing_without_an_opener(cx: &mut TestAppContext) {
        for text in [
            "[the notes of the export](notes.txt)",
            "[the notes of the export](//files.example/share/notes.txt)",
            "[the notes of the export](<\\\\\\\\files.example\\\\share\\\\notes.txt>)",
            "[the notes of the export](irc://chat.example/ops)",
        ] {
            thread_local! {
                static TEXT: RefCell<&'static str> = const { RefCell::new("") };
            }
            TEXT.set(text);
            let got = pressed(cx, || {
                MarkdownView::new("notes", TEXT.with_borrow(|text| *text)).into_any_element()
            });
            assert_eq!(got, None, "{text}");
        }
    }

    #[gpui::test]
    fn a_web_markdown_link_goes_to_the_system(cx: &mut TestAppContext) {
        let got = pressed(cx, || {
            MarkdownView::new("notes", "[the notes of the export](https://example.org/notes)").into_any_element()
        });
        assert_eq!(got.as_deref(), Some("https://example.org/notes"));
    }
}
