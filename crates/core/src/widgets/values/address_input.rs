//! Address input (sokkel-ui `AddressInput`): the people who get a message, each as a chip.

use std::rc::Rc;

use gpui::{
    App, ElementId, Entity, Focusable as _, ImageSource, KeyDownEvent, MouseButton, Role, SharedString, Window, div,
    prelude::*, px,
};
use gpui_base::input::{Backspace, Escape, InputAccessibility, InputEvent, InputState, Paste};

use super::{
    entry::Change,
    line::{input_or_text, line, write},
};
use crate::parts::keep_focus;
use crate::{
    Align, AvatarSize, Field, Fielded, Issue, PersonAvatar, Place, Side, TextExt, TextRole, Tooltip, attach, focus,
    icons, phrase, popup_surface, probe, row, style_input, tokens, word,
};

/// A person who gets a message: an address, and the name that shows in its place if there is one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Address {
    pub address: SharedString,
    pub name: Option<SharedString>,
}

impl Address {
    pub fn new(address: impl Into<SharedString>) -> Self {
        Self {
            address: address.into(),
            name: None,
        }
    }

    pub fn named(address: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            address: address.into(),
            name: Some(name.into()),
        }
    }

    /// The name, or the address if there is no name.
    pub fn shown(&self) -> &SharedString {
        self.name.as_ref().unwrap_or(&self.address)
    }
}

/// A person that the field suggests while the user types an address.
#[derive(Clone)]
pub struct Contact {
    pub name: SharedString,
    pub address: SharedString,
    pub picture: Option<ImageSource>,
}

impl Contact {
    pub fn new(name: impl Into<SharedString>, address: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            address: address.into(),
            picture: None,
        }
    }

    pub fn picture(mut self, picture: impl Into<ImageSource>) -> Self {
        self.picture = Some(picture.into());
        self
    }
}

/// Whether `text` has the form of an email address.
pub fn is_address(text: &str) -> bool {
    let part = |text: &str| {
        !text.is_empty() && !text.contains(|c: char| c.is_whitespace() || matches!(c, '@' | '<' | '>' | ',' | ';'))
    };
    let dotted = |host: &str| {
        let mut letters = host.chars();
        letters.next();
        letters.next_back();
        letters.as_str().contains('.')
    };
    text.split_once('@')
        .is_some_and(|(name, host)| part(name) && part(host) && dotted(host))
}

/// The name and the address of `Name <address>` or `"Name" <address>`.
fn named_address(part: &str) -> Option<(&str, &str)> {
    let (name, address) = part.strip_suffix('>')?.split_once('<')?;
    if address.is_empty() || address.contains('>') {
        return None;
    }
    let name = name.strip_prefix('"').unwrap_or(name).trim_end();
    let name = name.strip_suffix('"').unwrap_or(name);
    (!name.contains('"')).then_some((name.trim(), address.trim()))
}

const PARTED: [char; 3] = [',', ';', '\n'];

/// The people in typed or pasted text, separated by commas, semicolons and line breaks.
pub fn parse_addresses(text: &str) -> Vec<Address> {
    let parts = text.split(PARTED).map(str::trim).filter(|part| !part.is_empty());
    let address = |part: &str| match named_address(part) {
        None => Address::new(part.to_owned()),
        Some(("", address)) => Address::new(address.to_owned()),
        Some((name, address)) => Address::named(address.to_owned(), name.to_owned()),
    };
    parts.map(address).collect()
}

/// How many contacts are offered at most.
const OFFERED: usize = 6;

/// The contacts that match `text` and are not in `taken`, with the best match first. The order is:
///
/// - a name that starts with the text
/// - a word of the name that starts with it
/// - an address that starts with it
/// - a name or an address that contains it
pub fn suggest_contacts(contacts: &[Contact], text: &str, taken: &[Address]) -> Vec<Contact> {
    let term = text.trim().to_lowercase();
    if term.is_empty() {
        return Vec::new();
    }
    let rank = |contact: &Contact| {
        let (name, address) = (contact.name.to_lowercase(), contact.address.to_lowercase());
        if taken.iter().any(|one| one.address.to_lowercase() == address) {
            None
        } else if name.starts_with(&term) {
            Some(0)
        } else if name.split_whitespace().any(|word| word.starts_with(&term)) {
            Some(1)
        } else if address.starts_with(&term) {
            Some(2)
        } else {
            (name.contains(&term) || address.contains(&term)).then_some(3)
        }
    };
    let mut found: Vec<_> = contacts.iter().filter_map(|one| Some((rank(one)?, one))).collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().take(OFFERED).map(|(_, one)| one.clone()).collect()
}

/// A field for people. The user types them, pastes them, or picks them from those that the app knows.
///
/// - Enter, a comma, a semicolon, and a move out of the field make a chip from the typed text.
/// - Backspace in the empty text changes the last chip back to text, to continue it.
/// - A person whose address does not have the correct form has a mark, and the field tells which one.
#[derive(IntoElement)]
pub struct AddressInput {
    field: Field,
    value: Vec<Address>,
    contacts: Vec<Contact>,
    bare: bool,
    typed: SharedString,
    change: Option<Change<[Address]>>,
}

#[derive(Default)]
struct Typing {
    marked: Option<usize>,
    /// The list was closed while this was typed.
    closed: bool,
}

impl AddressInput {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            field: Field::new(id, label),
            value: Vec::new(),
            contacts: Vec::new(),
            bare: false,
            typed: SharedString::default(),
            change: None,
        }
    }

    pub fn value(mut self, value: impl IntoIterator<Item = Address>) -> Self {
        self.value = value.into_iter().collect();
        self
    }

    /// The people that the app knows. The field suggests them while the user types.
    pub fn contacts(mut self, contacts: impl IntoIterator<Item = Contact>) -> Self {
        self.contacts = contacts.into_iter().collect();
        self
    }

    /// Puts the label in the field before the chips, and a line below it in place of a frame. Use it for a form with
    /// lines between its rows, such as a message that the user writes.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self.field.hide_label = true;
        self
    }

    /// The typed text at the start.
    pub fn default_text(mut self, text: impl Into<SharedString>) -> Self {
        self.typed = text.into();
        self
    }

    /// Called with the people after each addition or removal.
    pub fn on_change(mut self, change: impl Fn(&[Address], &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl Fielded for AddressInput {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

impl RenderOnce for AddressInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let mut field = self.field;
        field.mark_first = true;
        let id = field.id.clone();
        let takes = !(field.shut() || field.busy);
        let value = Rc::new(self.value);
        let change = self.change;
        let typing = window.use_keyed_state((id.clone(), "typing"), cx, |_, _| Typing::default());
        let retyped = {
            let typing = typing.clone();
            move |closed: bool, cx: &mut App| {
                typing.update(cx, |typing, cx| {
                    *typing = Typing { marked: None, closed };
                    cx.notify();
                })
            }
        };
        // Adds these and empties the input.
        let add = {
            let (value, retyped, change) = (value.clone(), retyped.clone(), change.clone());
            Rc::new(
                move |input: &Entity<InputState>, added: Vec<Address>, window: &mut Window, cx: &mut App| {
                    retyped(false, cx);
                    write(input, "", window, cx);
                    if let Some(change) = change.as_ref().filter(|_| !added.is_empty()) {
                        let next: Vec<Address> = value.iter().cloned().chain(added).collect();
                        change(&next, window, cx);
                    }
                },
            )
        };
        let input = {
            let (add, retyped) = (add.clone(), retyped.clone());
            line(
                (id.clone(), "input"),
                move |event, input, window, cx| {
                    let text = input.read(cx).value();
                    match event {
                        InputEvent::Change if text.contains(PARTED) => add(input, parse_addresses(&text), window, cx),
                        InputEvent::Change => retyped(false, cx),
                        InputEvent::Blur if takes && !text.trim().is_empty() => {
                            add(input, parse_addresses(&text), window, cx);
                        }
                        _ => {}
                    }
                },
                window,
                cx,
            )
        };
        let begun = window.use_keyed_state((id.clone(), "begun"), cx, |_, _| false);
        if !begun.update(cx, |begun, _| std::mem::replace(begun, true)) && !self.typed.is_empty() {
            write(&input, self.typed, window, cx);
        }
        let text = input.read(cx).value();
        let (marked, closed) = {
            let typing = typing.read(cx);
            (typing.marked, typing.closed)
        };
        let offered = match takes && !closed {
            true => Rc::new(suggest_contacts(&self.contacts, &text, &value)),
            false => Rc::default(),
        };
        let marked = marked.filter(|at| *at < offered.len());

        let wrong: Vec<&Address> = value.iter().filter(|one| !is_address(&one.address)).collect();
        if !wrong.is_empty() {
            let detail: Vec<&str> = wrong.iter().map(|one| one.address.as_str()).collect();
            let words = phrase(cx, "addressInput.issue", &[("count", wrong.len().into())]);
            let (value, change) = (value.clone(), change.clone());
            let issue = Issue::critical(words).detail(detail.join(", ")).action(
                word(cx, "addressInput.removeInvalid"),
                move |_, window, cx| {
                    if let Some(change) = &change {
                        let right = value.iter().filter(|one| is_address(&one.address));
                        change(&right.cloned().collect::<Vec<_>>(), window, cx);
                    }
                },
            );
            field.issues.insert(0, issue);
        }

        let handle = input.focus_handle(cx);
        let within = focus((id.clone(), "frame"), window, cx).handle;
        keep_focus((id.clone(), "kept"), &within, &handle, window, cx);
        let focused = within.contains_focused(window, cx);
        let ink = crate::Paint {
            placeholder: Some(t.color("faint")),
            ..t.paint("text-field.base.rest.control")
        };
        style_input(&input, ink, &t, cx);
        let placeholder = match value.is_empty() {
            true => word(cx, "addressInput.placeholder"),
            false => SharedString::default(),
        };
        let role = match self.contacts.is_empty() {
            true => Role::TextInput,
            false => Role::ComboBox,
        };
        input.update(cx, |input, cx| {
            input.set_disabled(field.shut(), cx);
            input.set_readonly(!takes, cx);
            if input.presentation().placeholder() != &placeholder {
                input.set_placeholder(placeholder, window, cx);
            }
            input.set_accessibility(InputAccessibility::new(Some(role)).with_label(Some(field.label.clone())));
        });

        // The contact marked in the list, taken by Enter or Tab.
        let take = {
            let (add, offered, input) = (add.clone(), offered.clone(), input.clone());
            move |window: &mut Window, cx: &mut App| {
                let Some(contact) = marked.and_then(|at| offered.get(at)) else {
                    return false;
                };
                let one = Address::named(contact.address.clone(), contact.name.clone());
                add(&input, vec![one], window, cx);
                true
            }
        };
        let keys = {
            let (add, typing, input, take, count) =
                (add.clone(), typing.clone(), input.clone(), take.clone(), offered.len());
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                match event.keystroke.key.as_str() {
                    way @ ("down" | "up") if count > 0 => typing.update(cx, |typing, cx| {
                        typing.marked = Some(match (marked, way) {
                            (None, "up") => count - 1,
                            (None, _) => 0,
                            (Some(at), "up") => (at + count - 1) % count,
                            (Some(at), _) => (at + 1) % count,
                        });
                        cx.notify();
                    }),
                    "enter" if !event.keystroke.modifiers.modified() => {
                        let text = input.read(cx).value();
                        if !take(window, cx) {
                            if text.trim().is_empty() {
                                return;
                            }
                            add(&input, parse_addresses(&text), window, cx);
                        }
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }
        };
        let tab = cx.build_action("root::Tab", None).ok();
        let back = {
            let (value, change, input) = (value.clone(), change.clone(), input.clone());
            move |_: &Backspace, window: &mut Window, cx: &mut App| match (&change, value.split_last()) {
                (Some(change), Some((last, rest))) if input.read(cx).value().is_empty() => {
                    change(rest, window, cx);
                    write(&input, last.address.clone(), window, cx);
                }
                _ => cx.propagate(),
            }
        };
        let escape = {
            let (open, retyped) = (!offered.is_empty(), retyped.clone());
            move |_: &Escape, _: &mut Window, cx: &mut App| match open {
                true => retyped(true, cx),
                false => cx.propagate(),
            }
        };
        // a line break in what is pasted would be lost in a field of one line
        let paste = {
            let (add, input) = (add.clone(), input.clone());
            move |_: &Paste, window: &mut Window, cx: &mut App| {
                let text = cx.read_from_clipboard().and_then(|item| item.text());
                if let Some(text) = text.filter(|text| text.contains(PARTED)) {
                    cx.stop_propagation();
                    let text = format!("{}{text}", input.read(cx).value());
                    add(&input, parse_addresses(&text), window, cx);
                }
            }
        };

        let chips = value.iter().enumerate().map(|(at, one)| {
            let shown = one.shown().clone();
            let bad = !is_address(&one.address);
            let title = match bad {
                true => format!("{}: {}", one.address, word(cx, "addressInput.invalid")).into(),
                false => one.address.clone(),
            };
            let remove = {
                let (value, change, handle) = (value.clone(), change.clone(), handle.clone());
                move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                    cx.stop_propagation();
                    if let Some(change) = &change {
                        let mut rest = value.to_vec();
                        rest.remove(at);
                        change(&rest, window, cx);
                    }
                    window.focus(&handle, cx);
                }
            };
            let named = phrase(cx, "addressInput.remove", &[("who", (&shown).into())]);
            let (hover, lit) = (t.color_at("foreground", 0.1), t.color("foreground"));
            let chip = row()
                .id(("person", at))
                .relative()
                .h(t.density("control-xs"))
                .min_w_0()
                .max_w_full()
                .gap(px(4.0))
                .pl(px(8.0))
                .pr(px(2.0))
                .rounded(t.radius("control"))
                .text_role(&t, TextRole::Xs)
                .map(|el| match bad {
                    true => el
                        .bg(t.color_at("destructive", 0.1))
                        .text_color(t.color("destructive"))
                        .child(
                            div()
                                .absolute()
                                .inset(px(-1.0))
                                .rounded(t.radius("control") + px(1.0))
                                .border_1()
                                .border_color(t.color_at("destructive", 0.4)),
                        ),
                    false => el.bg(t.color("secondary")).text_color(t.color("secondary-foreground")),
                })
                .child(div().min_w_0().truncate().child(shown))
                .when(takes, |el| {
                    el.child(
                        row()
                            .id("remove")
                            .role(Role::Button)
                            .aria_label(named.clone())
                            .flex_none()
                            .size(px(20.0))
                            .justify_center()
                            .rounded(t.radius("mini"))
                            .text_color(t.color("muted-foreground"))
                            .cursor_pointer()
                            .hover(|el| el.bg(hover).text_color(lit))
                            .on_click(remove)
                            .child(icons::X.size(px(12.0)))
                            .child(probe(named)),
                    )
                });
            Tooltip::new(title).on(("person", at), false, chip, window, cx)
        });
        let chips = chips.collect::<Vec<_>>();

        let press = handle.clone();
        let frame = match self.bare {
            true => row().relative().w_full().min_w_0().pr(field.end_pad(px(0.0))),
            false => field
                .control(focused, &t)
                .h_auto()
                .pl(px(6.0))
                .pr(field.end_pad(px(6.0))),
        };
        let frame = frame
            .min_h(t.target(t.density("control")))
            .flex_wrap()
            .gap(px(4.0))
            .py(px(4.0))
            .text_role(&t, TextRole::Sm)
            .when(self.bare, |el| {
                el.child(
                    div()
                        .flex_none()
                        .pl(px(4.0))
                        .pr(px(2.0))
                        .text_color(t.color("muted-foreground"))
                        .child(field.label.clone()),
                )
            })
            .track_focus(&within)
            .when(takes, |f| {
                f.on_key_down(keys)
                    .when_some(tab, |f, tab| {
                        f.on_boxed_action(tab.as_ref(), move |_, window, cx| {
                            if !take(window, cx) {
                                cx.propagate();
                            }
                        })
                    })
                    .capture_action(paste)
                    .on_action(back)
                    .on_action(escape)
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.focus(&press, cx);
                        window.prevent_default();
                    })
            })
            .children(chips)
            .child(
                row()
                    .flex_1()
                    .min_w(px(96.0))
                    .h(t.density("control-xs"))
                    .px(px(4.0))
                    .relative()
                    .child(input_or_text(&input, &field.label, field.shut(), ink, &t, cx))
                    .child(probe(field.label.clone())),
            );

        let mut control = attach(frame).place(Place::new(Side::Bottom, Align::Start).gap(px(4.0)));
        if !offered.is_empty() {
            let (label, list) = (word(cx, "addressInput.suggestions"), ElementId::from((id, "list")));
            control = control.hangs().popup(move |room, window, cx| {
                let t = tokens(window, cx);
                let hover = t.color("hover");
                let rows = offered.iter().enumerate().map(|(at, contact)| {
                    let (add, input, typing) = (add.clone(), input.clone(), typing.clone());
                    let one = Address::named(contact.address.clone(), contact.name.clone());
                    let on = marked == Some(at);
                    row()
                        .id(("contact", at))
                        .role(Role::ListBoxOption)
                        .aria_label(format!("{}, {}", contact.name, contact.address))
                        .aria_selected(on)
                        .relative()
                        .min_w_0()
                        .gap(px(8.0))
                        .px(px(8.0))
                        .py(px(6.0))
                        .rounded(t.radius("mini"))
                        .cursor_pointer()
                        .when(on, |el| el.bg(hover))
                        .on_mouse_move(move |_, _, cx| {
                            if !on {
                                typing.update(cx, |typing, cx| {
                                    typing.marked = Some(at);
                                    cx.notify();
                                });
                            }
                        })
                        // at the press, before the input is left and adds what was typed
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            add(&input, vec![one.clone()], window, cx);
                        })
                        .child(
                            PersonAvatar::new(contact.name.clone())
                                .image(contact.picture.clone())
                                .size(AvatarSize::Sm),
                        )
                        .child(div().min_w_0().truncate().child(contact.name.clone()))
                        .child(
                            div()
                                .ml_auto()
                                .min_w_0()
                                .truncate()
                                .pl(px(8.0))
                                .text_role(&t, TextRole::Xs)
                                .text_color(t.color("muted-foreground"))
                                .child(contact.address.clone()),
                        )
                        .child(probe(contact.name.clone()))
                });
                popup_surface(&t)
                    .w(room.trigger.size.width)
                    .p(px(4.0))
                    .occlude()
                    .text_role(&t, TextRole::Sm)
                    .id(list)
                    .role(Role::ListBox)
                    .aria_label(label)
                    .children(rows.collect::<Vec<_>>())
            });
        }
        let control = div()
            .relative()
            .w_full()
            .min_w_0()
            .when(self.bare, |el| el.border_b_1().border_color(t.color("border")))
            .child(control);
        let framed = field.clone().frame(control, Some(handle), window, cx);
        field.explain(framed, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_are_parted_and_their_names_kept() {
        let read = |text: &str| parse_addresses(text);
        assert_eq!(
            read("ada@example.org, grace@example.org;\nlinus@example.org,,"),
            ["ada@example.org", "grace@example.org", "linus@example.org"].map(Address::new)
        );
        assert_eq!(
            read("Grace <grace@example.org>, \"Margaret\" <margaret@example.org>, <linus@example.org>"),
            [
                Address::named("grace@example.org", "Grace"),
                Address::named("margaret@example.org", "Margaret"),
                Address::new("linus@example.org"),
            ]
        );
        assert_eq!(read("Grace <>"), [Address::new("Grace <>")], "said as it is typed");
    }

    #[test]
    fn an_address_has_a_name_an_at_and_a_dotted_host() {
        assert!(is_address("ada@example.org"));
        for wrong in [
            "ada@example",
            "ada example.org",
            "ada@@example.org",
            "@example.org",
            "ada@.org",
            "ada@",
            "",
        ] {
            assert!(!is_address(wrong), "{wrong}");
        }
    }

    #[test]
    fn contacts_are_offered_the_best_match_first() {
        let contacts = [
            Contact::new("Grace", "grace@example.org"),
            Contact::new("Ada", "ada@example.org"),
            Contact::new("Margaret", "mh@example.org"),
            Contact::new("Tidevann scheduler", "scheduler@tidevann.example.org"),
        ];
        let names = |text: &str, taken: &[Address]| {
            let found = suggest_contacts(&contacts, text, taken);
            found.into_iter().map(|one| one.name.to_string()).collect::<Vec<_>>()
        };
        assert!(names("  ", &[]).is_empty());
        assert_eq!(names("SCH", &[]), ["Tidevann scheduler"]);
        assert_eq!(names("mh", &[]), ["Margaret"]);
        assert_eq!(names("a", &[]), ["Ada", "Grace", "Margaret", "Tidevann scheduler"]);
        assert_eq!(
            names("a", &[Address::new("ADA@example.org")]),
            ["Grace", "Margaret", "Tidevann scheduler"]
        );
    }
}
