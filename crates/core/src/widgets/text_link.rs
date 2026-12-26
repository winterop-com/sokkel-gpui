//! Text link (sokkel-ui `TextLink`): a link that is a value or a word in a sentence. [`LinkedText`] is a sentence with
//! links among its words.

use std::rc::Rc;

use gpui::{App, ClickEvent, ElementId, Hsla, Role, SharedString, Window, prelude::*};

use super::button::Click;
use super::chat::rich_text::{Aside, Face, RichLink, RichText};
use crate::{TextSpec, Tokens, icons, open_link, row, tokens, word};

/// The mark of a link that leads out of the app, and the room before it.
const MARK: f32 = 12.0;
const BEFORE_MARK: f32 = 2.0;

/// The look of a link among the content around it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextLinkVariant {
    /// In the primary color, with an underline on hover.
    #[default]
    Default,
    /// In the color of the text around it and always with an underline, for a link in a paragraph.
    Inline,
    /// Muted, for a link to other content beside the main content.
    Aside,
    /// In the color around it, with an underline only on hover, for the title of a row.
    Quiet,
}

impl TextLinkVariant {
    fn ink(self, around: Hsla, t: &Tokens) -> Hsla {
        match self {
            Self::Default => t.color("primary-ink"),
            Self::Aside => t.color("muted-foreground"),
            Self::Inline | Self::Quiet => around,
        }
    }
}

/// A link on its own: the name of a job in the facts of a run, or the link of a sentence. It has the size of the text
/// around it, and uses more lines if it does not fit on one.
#[derive(IntoElement)]
pub struct TextLink {
    id: ElementId,
    words: SharedString,
    variant: TextLinkVariant,
    code: bool,
    external: bool,
    click: Option<Click>,
}

impl TextLink {
    pub fn new(id: impl Into<ElementId>, words: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            words: words.into(),
            variant: TextLinkVariant::default(),
            code: false,
            external: false,
            click: None,
        }
    }

    pub fn variant(mut self, variant: TextLinkVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Shows the link in the code face, for an id.
    pub fn code(mut self) -> Self {
        self.code = true;
        self
    }

    pub fn on_click(mut self, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(click));
        self
    }

    /// Opens an address, as [`open_link`] does.
    pub fn href(self, href: impl Into<SharedString>) -> Self {
        let href = href.into();
        self.on_click(move |_, window, cx| open_link(&href, window, cx))
    }

    /// Opens an address outside the app. A mark after the words shows this.
    pub fn external(self, href: impl Into<SharedString>) -> Self {
        Self {
            external: true,
            ..self.href(href)
        }
    }
}

impl RenderOnce for TextLink {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let link = Piece::Link {
            words: self.words,
            variant: self.variant,
            code: self.code,
            external: self.external,
            click: self.click,
        };
        let text = LinkedText {
            id: self.id,
            pieces: vec![link],
        };
        row().min_w_0().child(text)
    }
}

enum Piece {
    Words {
        words: SharedString,
        muted: bool,
    },
    Link {
        words: SharedString,
        variant: TextLinkVariant,
        code: bool,
        external: bool,
        click: Option<Click>,
    },
}

/// A sentence with links among its words. Tab stops at each link. The sentence has the size and the color of the text
/// around it.
#[derive(IntoElement)]
pub struct LinkedText {
    id: ElementId,
    pieces: Vec<Piece>,
}

impl LinkedText {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            pieces: Vec::new(),
        }
    }

    pub fn text(self, words: impl Into<SharedString>) -> Self {
        self.words(words, false)
    }

    /// Words in the muted color, such as the kind of the thing that the link before them opens.
    pub fn muted(self, words: impl Into<SharedString>) -> Self {
        self.words(words, true)
    }

    fn words(mut self, words: impl Into<SharedString>, muted: bool) -> Self {
        self.pieces.push(Piece::Words {
            words: words.into(),
            muted,
        });
        self
    }

    pub fn link(
        self,
        words: impl Into<SharedString>,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.link_as(TextLinkVariant::default(), words, click)
    }

    /// Adds a link with another look among the words.
    pub fn link_as(
        mut self,
        variant: TextLinkVariant,
        words: impl Into<SharedString>,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.pieces.push(Piece::Link {
            words: words.into(),
            variant,
            code: false,
            external: false,
            click: Some(Rc::new(click)),
        });
        self
    }

    /// Adds a link to an address outside the app, with a mark after its words. It opens the address as [`open_link`]
    /// does.
    pub fn external(
        mut self,
        variant: TextLinkVariant,
        words: impl Into<SharedString>,
        href: impl Into<SharedString>,
    ) -> Self {
        let href = href.into();
        self.pieces.push(Piece::Link {
            words: words.into(),
            variant,
            code: false,
            external: true,
            click: Some(Rc::new(move |_, window, cx| open_link(&href, window, cx))),
        });
        self
    }
}

impl RenderOnce for LinkedText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let style = window.text_style();
        let rem = window.rem_size();
        let size = style.font_size.to_pixels(rem);
        let spec = TextSpec {
            size: size.into(),
            line_height: style.line_height.to_pixels(size.into(), rem).into(),
            ..t.role(crate::TextRole::Body)
        };
        let mut text = RichText::new(self.id, spec);
        for piece in self.pieces {
            match piece {
                Piece::Words { words, muted } => {
                    let ink = if muted {
                        t.color("muted-foreground")
                    } else {
                        style.color
                    };
                    text.push(&words, &Face::new(style.font_family.clone(), ink));
                }
                Piece::Link {
                    words,
                    variant,
                    code,
                    external,
                    click,
                } => {
                    let family = if code { t.mono(400.0) } else { style.font_family.clone() };
                    let ink = variant.ink(style.color, &t);
                    let inline = variant == TextLinkVariant::Inline;
                    let mut range = text.push(
                        &words,
                        &Face {
                            underline: inline.then(|| t.color("muted-foreground")),
                            ..Face::new(family, ink)
                        },
                    );
                    let name = match external {
                        true => format!("{words} ({})", word(cx, "textLink.newTab")).into(),
                        false => words,
                    };
                    if external {
                        let mark = Aside::Mark(icons::ARROW_UP_RIGHT, MARK, ink);
                        let room = BEFORE_MARK + MARK;
                        let mark = text.push_aside(mark, room, String::new(), &style.font_family);
                        range.end = mark.end;
                    }
                    text.link(RichLink {
                        range,
                        name,
                        role: Role::Link,
                        press: click.map(|click| -> Click {
                            Rc::new(move |event, window, cx| {
                                // a row or a card around it is not pressed too
                                cx.stop_propagation();
                                click(event, window, cx);
                            })
                        }),
                        tooltip: None,
                        hover_line: (!inline).then_some(ink),
                        placed: None,
                    });
                }
            }
        }
        text
    }
}
