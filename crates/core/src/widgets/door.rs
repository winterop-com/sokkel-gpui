//! The frame of the account screens (sokkel-ui's `Door`): the brand pane beside a form. On a phone, the brand is a bar
//! above the form. `SignIn`, `SignUp` and `Setup` share this file.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, KeyDownEvent, Pixels, Role, SharedString, Stateful, Window, container_query, div,
    prelude::*, px,
};

use super::frame::{drags_window, window_strip};
use super::sign_in::SignInAnswer;
use crate::parts::in_text;
use crate::{
    Button, ControlSize, Icon, IconButton, Problem, ResizeEdge, TextExt, TextRole, Tokens, col, desktop, icons,
    in_the_dark, probe, row, scroll_area, spinner, tokens, word,
};

/// Narrower than this, the brand is a bar over the form.
const PANES: f32 = 768.0;
/// The narrowest the brand is drawn, and the room the form keeps beside it.
const BRAND: Pixels = px(320.0);
const FORM: Pixels = px(480.0);

type Resized = Rc<dyn Fn(&Option<Pixels>, &mut Window, &mut App)>;
/// Sends the form.
pub(super) type OnSend = Rc<dyn Fn(&mut Window, &mut App)>;

/// What every account screen has: the brand, and what stands around the fields of the form.
pub(super) struct Door {
    pub id: ElementId,
    pub name: SharedString,
    pub mark: Option<Icon>,
    pub art: Option<AnyElement>,
    pub facts: Vec<(SharedString, SharedString)>,
    pub probe: Option<(SharedString, SignInAnswer)>,
    pub brand: Option<Pixels>,
    pub sized: Option<Resized>,
    pub resizable: bool,
    pub eyebrow: Option<SharedString>,
    pub description: Option<SharedString>,
    pub ready: bool,
    pub error: Option<SharedString>,
    pub busy: bool,
    pub alternatives: Vec<Button>,
    pub footer: Option<AnyElement>,
}

/// The options that every account screen takes, in the one impl of each. The path leads to its [`Door`].
macro_rules! door_options {
    ($($door:ident).+) => {
        /// The mark of the app, on a tile in the primary color.
        pub fn mark(mut self, mark: $crate::Icon) -> Self {
            self.$($door).+.mark = Some(mark);
            self
        }

        /// The picture above the name of the brand, such as [`crate::FlowLines`]. It does not show on a phone, where
        /// there is no space for it.
        pub fn art(mut self, art: impl gpui::IntoElement) -> Self {
            self.$($door).+.art = Some(art.into_any_element());
            self
        }

        /// Facts below the name of the brand, such as the instance and the version. On a phone, the bar shows the
        /// first one.
        pub fn facts<A: Into<gpui::SharedString>, B: Into<gpui::SharedString>>(
            mut self,
            facts: impl IntoIterator<Item = (A, B)>,
        ) -> Self {
            let facts = facts.into_iter().map(|(name, fact)| (name.into(), fact.into()));
            self.$($door).+.facts = facts.collect();
            self
        }

        /// A short line above the title, such as "Welcome to Tidevann".
        pub fn eyebrow(mut self, words: impl Into<gpui::SharedString>) -> Self {
            self.$($door).+.eyebrow = Some(words.into());
            self
        }

        pub fn description(mut self, words: impl Into<gpui::SharedString>) -> Self {
            self.$($door).+.description = Some(words.into());
            self
        }

        /// Whether the user can send the form when its fields are correct. An example is true only after the server
        /// answered.
        pub fn ready(mut self, ready: bool) -> Self {
            self.$($door).+.ready = ready;
            self
        }

        /// Lets the user drag the line between the panes to set the width of the brand. A double click on it goes back
        /// to half.
        pub fn resizable(mut self) -> Self {
            self.$($door).+.resizable = true;
            self
        }

        /// The width of the brand at the start, such as the one saved at the last visit. The default is half the
        /// window. The form always keeps its space.
        pub fn default_brand_width(mut self, width: impl Into<Option<gpui::Pixels>>) -> Self {
            self.$($door).+.brand = width.into();
            self
        }

        /// Called with the new width after a drag, and with `None` when it goes back to half.
        pub fn on_brand_width(
            mut self,
            sized: impl Fn(&Option<gpui::Pixels>, &mut gpui::Window, &mut gpui::App) + 'static,
        ) -> Self {
            self.$($door).+.sized = Some(std::rc::Rc::new(sized));
            self
        }

        /// A try is in progress. The user cannot change the fields.
        pub fn busy(mut self, busy: bool) -> Self {
            self.$($door).+.busy = busy;
            self
        }

        /// Other ways to sign in, each as wide as the form.
        pub fn alternatives(mut self, ways: impl IntoIterator<Item = $crate::Button>) -> Self {
            self.$($door).+.alternatives.extend(ways);
            self
        }

        /// Content below the form, such as the person to ask for an account.
        pub fn footer(mut self, footer: impl gpui::IntoElement) -> Self {
            self.$($door).+.footer = Some(footer.into_any_element());
            self
        }
    };
}
pub(super) use door_options;

/// The words around the fields, which each screen has of its own.
pub(super) struct DoorWords {
    pub title: SharedString,
    pub submit: SharedString,
    pub busy: SharedString,
    pub or: SharedString,
    /// Whether the arrow of the button stays while a try is in progress.
    pub busy_arrow: bool,
}

impl Door {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            mark: None,
            art: None,
            facts: Vec::new(),
            probe: None,
            brand: None,
            sized: None,
            resizable: false,
            eyebrow: None,
            description: None,
            ready: true,
            error: None,
            busy: false,
            alternatives: Vec::new(),
            footer: None,
        }
    }

    /// The form around its `fields`. `after` stands between the other ways and the footer. While the form is not
    /// `ready`, the button looks disabled but keeps the focus.
    pub fn form(
        &mut self,
        words: DoorWords,
        fields: impl IntoElement,
        after: Option<AnyElement>,
        ready: bool,
        send: OnSend,
        t: &Tokens,
    ) -> Stateful<Div> {
        let muted = t.color("muted-foreground");
        let head = col()
            .gap(px(6.0))
            .children(self.eyebrow.take().map(|words| {
                let role = t.role(TextRole::Eyebrow);
                div()
                    .text_role(t, TextRole::Eyebrow)
                    .text_color(t.color("primary-ink"))
                    .child(crate::tracked(words.to_uppercase(), role.tracking))
            }))
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(words.title.clone())
                    .text_role(t, TextRole::WelcomeTitle)
                    .child(words.title),
            )
            .children(
                self.description
                    .take()
                    .map(|words| div().text_role(t, TextRole::Body).text_color(muted).child(words)),
            );
        let press = send.clone();
        let button = Button::new("submit", if self.busy { words.busy } else { words.submit })
            .full()
            .tall()
            .busy(self.busy)
            .waiting(!ready)
            .when(!self.busy || words.busy_arrow, |button| {
                button.icon_end(icons::ARROW_RIGHT)
            })
            .on_click(move |_, window, cx| press(window, cx));
        let ways = std::mem::take(&mut self.alternatives);
        let ways = (!ways.is_empty()).then(|| {
            let line = || div().flex_1().h(px(1.0)).bg(t.color("border"));
            col()
                .gap(px(20.0))
                .child(
                    row()
                        .gap(px(12.0))
                        .text_role(t, TextRole::Help)
                        .text_color(muted)
                        .child(line())
                        .child(words.or)
                        .child(line()),
                )
                .child(
                    col()
                        .gap(px(8.0))
                        .children(ways.into_iter().map(|way| way.full().tall())),
                )
        });
        col()
            .id("form")
            .role(Role::Form)
            .w_full()
            .max_w(px(448.0))
            .gap(px(20.0))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "enter" && in_text(window) {
                    cx.stop_propagation();
                    send(window, cx);
                }
            })
            .child(head)
            .child(fields)
            .child(
                col()
                    .gap(px(12.0))
                    .children(self.error.clone().map(|error| Problem::new("refused", error)))
                    .child(button),
            )
            .children(ways)
            .children(after)
            .children(
                self.footer
                    .take()
                    .map(|footer| div().text_role(t, TextRole::Help).text_color(muted).child(footer)),
            )
    }

    /// The two panes of `screen`, whose [`Door`] is `door`. The name of the line between them is `seam`, and `form`
    /// builds the content of the second one.
    pub fn draw<S: 'static>(
        mut screen: S,
        door: fn(&mut S) -> &mut Self,
        seam: SharedString,
        form: fn(&mut S, &Tokens, &mut Window, &mut App) -> Stateful<Div>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<S> {
        let t = tokens(window, cx);
        let page = t.color("background");
        let (id, name) = {
            let door = door(&mut screen);
            (door.id.clone(), door.name.clone())
        };
        let room = container_query(move |size, window, cx| {
            let t = tokens(window, cx);
            let wide = size.width >= px(PANES);
            let own = door(&mut screen);
            let brand = Brand {
                name: own.name.clone(),
                mark: own.mark,
                art: own.art.take().filter(|_| wide),
                facts: std::mem::take(&mut own.facts),
                probe: own.probe.take(),
                bar: !wide,
            };
            let (start, resizable, sized) = (own.brand, own.resizable, own.sized.take());
            let brand = in_the_dark(brand, cx);
            let form = form(&mut screen, &t, window, cx);
            let least = size.height;
            if !wide {
                let form = scroll_area("form-scroll", window, cx, |area| {
                    area.child(div().flex_none().w_full().px(px(20.0)).py(px(32.0)).child(form))
                });
                return col()
                    .size_full()
                    .child(div().flex_none().w_full().child(brand))
                    .child(form.flex_1().min_h_0())
                    .into_any_element();
            }
            // without a title bar, the top of the form's side moves the window as the brand does
            let strip = window_strip("strip", window, cx);
            let form = form.when(strip.is_some(), |form| form.block_mouse_except_scroll());
            let form = scroll_area("form-scroll", window, cx, |area| {
                area.child(
                    col()
                        .flex_none()
                        .w_full()
                        .min_h(least)
                        .items_center()
                        .justify_center()
                        .p(px(48.0))
                        .child(form),
                )
            });
            // half the window, or as it was dragged, while the form keeps its room
            let most = (size.width - FORM).max(BRAND);
            let half = (size.width / 2.0).clamp(BRAND, most).round();
            let own = window.use_keyed_state("brand-width", cx, |_, _| start);
            let width = own.read(cx).map_or(half, |width| width.clamp(BRAND, most));
            let seam = resizable.then(|| {
                ResizeEdge::new("seam", seam, width)
                    .limits(BRAND, most)
                    .reset(half)
                    .on_change(move |to, window, cx| {
                        let to = (*to != half).then_some(*to);
                        own.update(cx, |own, cx| {
                            *own = to;
                            cx.notify();
                        });
                        if let Some(sized) = &sized {
                            sized(&to, window, cx);
                        }
                    })
            });
            div()
                .relative()
                .flex()
                .size_full()
                // under the seam and the form, which keep their presses
                .children(strip.map(|strip| strip.left(width)))
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .w(width)
                        .h_full()
                        .child(brand)
                        .children(seam),
                )
                .child(form.flex_1().min_w_0().h_full())
                .into_any_element()
        });
        div()
            .id(id)
            .role(Role::Main)
            .aria_label(name.clone())
            .relative()
            .size_full()
            .bg(page)
            .child(probe(name))
            .child(room)
    }
}

/// The button at the end of a secret that shows its text.
pub(super) fn show_button(
    shown: bool,
    words: SharedString,
    turn: impl Fn(&mut Window, &mut App) + 'static,
) -> IconButton {
    IconButton::new("show", if shown { icons::EYE_OFF } else { icons::EYE }, words)
        .size(ControlSize::Xs)
        .pressed(shown)
        .on_click(move |_, window, cx| turn(window, cx))
}

/// Whether a text looks like an email address. It is as loose as a browser's own check: a host of one name is an
/// address too.
pub(super) fn could_be_email(text: &str) -> bool {
    let part = |part: &str| !part.is_empty() && !part.contains(|c: char| c.is_whitespace() || c == '@');
    text.split_once('@')
        .is_some_and(|(name, host)| part(name) && part(host))
}

/// The brand's own words and mark, in the dark whatever the page's scheme.
#[derive(IntoElement)]
struct Brand {
    name: SharedString,
    mark: Option<Icon>,
    art: Option<AnyElement>,
    facts: Vec<(SharedString, SharedString)>,
    probe: Option<(SharedString, SignInAnswer)>,
    bar: bool,
}

/// What a server answered, as the brand says it.
fn heard(answer: SignInAnswer, t: &Tokens, cx: &App) -> Option<AnyElement> {
    Some(match answer {
        SignInAnswer::Asking => row()
            .gap(px(6.0))
            .child(spinner("asking", px(12.0)))
            .child(word(cx, "signIn.asking"))
            .into_any_element(),
        SignInAnswer::Answered(version) => div().truncate().child(version?).into_any_element(),
        SignInAnswer::Silent => div()
            .text_color(t.color("critical-ink"))
            .child(word(cx, "signIn.noAnswer"))
            .into_any_element(),
    })
}

impl RenderOnce for Brand {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let muted = t.color("muted-foreground");
        let tile = |side: f32, icon: f32| {
            self.mark.map(|mark| {
                row()
                    .flex_none()
                    .justify_center()
                    .size(px(side))
                    .rounded(t.radius("surface"))
                    .bg(t.color("primary"))
                    .text_color(t.color("primary-foreground"))
                    .child(mark.size(px(icon)))
            })
        };
        let lights = desktop::buttons_over(window, cx);
        let ground = div()
            .size_full()
            .bg(t.color("brand-ground"))
            .text_color(t.color("foreground"));
        let ground = if lights {
            drags_window(ground, window, cx)
        } else {
            ground
        };
        if self.bar {
            let (fact, answer) = match self.probe {
                Some((server, answer)) => (Some(server), heard(answer, &t, cx)),
                None => (self.facts.first().map(|(_, fact)| fact.clone()), None),
            };
            let fact = fact.map(|fact| {
                row()
                    .flex_1()
                    .min_w_0()
                    .justify_end()
                    .gap(px(8.0))
                    .code_role(&t, TextRole::Help)
                    .text_color(muted)
                    .child(div().min_w_0().truncate().child(fact))
                    .children(answer.map(|answer| div().flex_none().child(answer)))
            });
            return ground
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(20.0))
                .py(px(16.0))
                .when(lights, |bar| bar.pl(t.length("spacing-traffic-lights")))
                .border_b_1()
                .border_color(t.color("border"))
                .children(tile(40.0, 24.0))
                .child(
                    div()
                        .flex_none()
                        .text_role(&t, TextRole::DetailTitle)
                        .child(self.name.clone()),
                )
                .children(fact);
        }
        let mut facts: Vec<(SharedString, AnyElement)> = Vec::new();
        if let Some((server, answer)) = self.probe {
            facts.push((word(cx, "signIn.probeServer"), server.into_any_element()));
            let answer = heard(answer, &t, cx);
            facts.extend(answer.map(|answer| (word(cx, "signIn.probeVersion"), answer)));
        }
        let own = self.facts.into_iter();
        facts.extend(own.map(|(name, fact)| (name, fact.into_any_element())));
        let facts = (!facts.is_empty()).then(|| {
            let (names, facts): (Vec<_>, Vec<_>) = facts.into_iter().unzip();
            row()
                .items_start()
                .gap(px(40.0))
                .child(
                    col()
                        .flex_none()
                        .gap(px(4.0))
                        .text_color(muted)
                        .text_role(&t, TextRole::Help)
                        .line_height(px(20.0))
                        .children(names),
                )
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.0))
                        .code_role(&t, TextRole::Help)
                        .line_height(px(20.0))
                        .children(facts.into_iter().map(|fact| div().truncate().child(fact))),
                )
        });
        ground
            .flex()
            .flex_col()
            .gap(px(40.0))
            .p(px(48.0))
            .child(div().flex_1().min_h_0().children(self.art))
            .child(
                col()
                    .flex_none()
                    .gap(px(32.0))
                    .child(
                        row().min_w_0().gap(px(20.0)).children(tile(72.0, 40.0)).child(
                            div()
                                .min_w_0()
                                .text_role(&t, TextRole::BrandName)
                                .child(self.name.clone()),
                        ),
                    )
                    .children(facts),
            )
    }
}
