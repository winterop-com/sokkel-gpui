//! Letter (sokkel-design `parts/letter`): one letter in a mail thread. It is folded and shows its first words, or it is
//! open and shows its body.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, ImageSource, Role, SharedString, Window, div, prelude::*, px};

use crate::widgets::values::Change;
use crate::{
    AvatarSize, PaintExt, PersonAvatar, TextExt, TextRole, Weight, col, focus, icons, phrase, probe, ring, row, tokens,
    word,
};

#[derive(IntoElement)]
pub struct Letter {
    id: ElementId,
    name: SharedString,
    address: Option<SharedString>,
    image: Option<ImageSource>,
    to: Vec<SharedString>,
    time: SharedString,
    attached: bool,
    snippet: Option<SharedString>,
    open: Option<bool>,
    default_open: bool,
    foldable: bool,
    turn: Option<Change<bool>>,
    children: Vec<AnyElement>,
}

impl Letter {
    /// A letter from `name`, with its `time` in the app's own words.
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, time: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            address: None,
            image: None,
            to: Vec::new(),
            time: time.into(),
            attached: false,
            snippet: None,
            open: None,
            default_open: false,
            foldable: true,
            turn: None,
            children: Vec::new(),
        }
    }

    pub fn address(mut self, address: impl Into<SharedString>) -> Self {
        self.address = Some(address.into());
        self
    }

    /// The sender's picture.
    pub fn image(mut self, image: impl Into<ImageSource>) -> Self {
        self.image = Some(image.into());
        self
    }

    /// The people who got the letter. They show while the letter is open.
    pub fn to(mut self, names: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.to = names.into_iter().map(Into::into).collect();
        self
    }

    /// The letter has attached files.
    pub fn attached(mut self, attached: bool) -> Self {
        self.attached = attached;
        self
    }

    /// The first words of the letter. They show while it is folded.
    pub fn snippet(mut self, words: impl Into<SharedString>) -> Self {
        self.snippet = Some(words.into());
        self
    }

    /// Whether the letter is open, when the app controls it. Use it together with [`Letter::on_open_change`].
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    /// Always open, and its head is not a button. Use it for the latest letter of the thread.
    pub fn fixed(mut self) -> Self {
        self.foldable = false;
        self
    }

    pub fn on_open_change(mut self, turn: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.turn = Some(Rc::new(turn));
        self
    }
}

impl ParentElement for Letter {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Letter {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |piece: &str| t.paint(&format!("letter.base.rest.{piece}"));
        let own = window.use_keyed_state((self.id.clone(), "open"), cx, |_, _| self.default_open);
        let open = !self.foldable || self.open.unwrap_or(*own.read(cx));
        let wide = window.viewport_size().width >= px(640.0);
        let address = self.address.filter(|_| open && wide);
        let line = if open {
            (!self.to.is_empty()).then(|| phrase(cx, "letter.to", &[("names", self.to.join(", ").into())]))
        } else {
            self.snippet
        };
        let clip = word(cx, "letter.attached");
        let name = [Some(&self.name), address.as_ref(), self.attached.then_some(&clip)]
            .into_iter()
            .chain([Some(&self.time), line.as_ref()])
            .flatten()
            .map(SharedString::as_ref)
            .collect::<Vec<_>>()
            .join(", ");

        // the small texts stand on the name's baseline
        let sink = t.role(TextRole::Sm).baseline() - t.role(TextRole::Xs).baseline();
        let head = row()
            .items_start()
            .gap(px(12.0))
            .min_w_0()
            .child(
                PersonAvatar::new(self.name.clone())
                    .image(self.image)
                    .size(AvatarSize::Md),
            )
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(8.0))
                            .min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_role(&t, TextRole::Sm)
                                    .weight(&t, Weight::Medium)
                                    .child(self.name.clone()),
                            )
                            .children(address.map(|address| {
                                div()
                                    .min_w_0()
                                    .mt(sink)
                                    .truncate()
                                    .text_role(&t, TextRole::Xs)
                                    .paint(paint("address"))
                                    .child(address)
                            }))
                            .child(
                                row()
                                    .flex_none()
                                    .ml_auto()
                                    .mt(sink)
                                    .gap(px(4.0))
                                    .text_role(&t, TextRole::Xs)
                                    .paint(paint("time"))
                                    .tabular()
                                    .when(self.attached, |time| time.child(icons::PAPERCLIP.size(px(14.0))))
                                    .child(self.time),
                            ),
                    )
                    .children(line.map(|line| {
                        div()
                            .truncate()
                            .text_role(&t, TextRole::Sm)
                            .paint(paint("line"))
                            .child(line)
                    })),
            );
        let head = if self.foldable {
            let focus = focus((self.id.clone(), "head"), window, cx);
            let radius = t.radius("control");
            let ringed = t
                .paint("letter.base.focus.head")
                .ring_outline()
                .filter(|_| focus.visible);
            let turn = self.turn;
            head.id((self.id.clone(), "head"))
                .role(Role::Button)
                .aria_label(name)
                .aria_expanded(open)
                .relative()
                .rounded(radius)
                .cursor_pointer()
                .track_focus(&focus.handle.tab_stop(true))
                .on_click(move |_, window, cx| {
                    own.update(cx, |own, cx| {
                        *own = !open;
                        cx.notify();
                    });
                    if let Some(turn) = &turn {
                        turn(&!open, window, cx);
                    }
                })
                .when_some(ringed, |h, outline| h.child(ring(outline, radius, px(0.0))))
                .child(probe(self.name))
                .into_any_element()
        } else {
            head.into_any_element()
        };
        col()
            .id(self.id)
            .role(Role::Article)
            .w_full()
            .min_w_0()
            .px(px(if t.phone { 16.0 } else { 24.0 }))
            .pt(px(12.0))
            .pb(px(if open { 20.0 } else { 12.0 }))
            .border_b_1()
            .when_some(paint("letter").rule, |l, rule| l.border_color(rule))
            .child(head)
            .when(open && !self.children.is_empty(), |l| {
                l.child(
                    col()
                        .mt(px(12.0))
                        .gap(px(16.0))
                        .min_w_0()
                        .when(wide, |b| b.pl(px(44.0)))
                        .children(self.children),
                )
            })
    }
}
