//! People filter (sokkel-ui `PeopleFilter`): people as pictures that overlap. They filter a board or a list.

use std::rc::Rc;

use gpui::{App, ElementId, ImageSource, Role, SharedString, Window, div, prelude::*, px};

use crate::{
    AvatarSize, KindColor, PersonAvatar, Tooltip, focus_outline, phrase, pressable, ring, row, tokens,
    widgets::values::Change, word,
};

/// One of the people, by name.
#[derive(Clone)]
pub struct FilterPerson {
    name: SharedString,
    color: Option<KindColor>,
    image: Option<ImageSource>,
}

impl FilterPerson {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            color: None,
            image: None,
        }
    }

    /// The person's color. Without it, the color comes from the name.
    pub fn color(mut self, color: KindColor) -> Self {
        self.color = Some(color);
        self
    }

    pub fn image(mut self, image: impl Into<Option<ImageSource>>) -> Self {
        self.image = image.into();
        self
    }
}

/// The pictures of the people. A press on one shows only that person's things. The user can select more than one
/// person, and the pictures of the others are then faint.
#[derive(IntoElement)]
pub struct PeopleFilter {
    id: ElementId,
    people: Vec<FilterPerson>,
    selected: Vec<SharedString>,
    select: Option<Change<[SharedString]>>,
    label: Option<SharedString>,
}

impl PeopleFilter {
    pub fn new(id: impl Into<ElementId>, people: impl IntoIterator<Item = FilterPerson>) -> Self {
        Self {
            id: id.into(),
            people: people.into_iter().collect(),
            selected: Vec::new(),
            select: None,
            label: None,
        }
    }

    /// The names of the selected people. If it is empty, the things of all people show.
    pub fn selected(mut self, names: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.selected = names.into_iter().map(Into::into).collect();
        self
    }

    pub fn on_select(mut self, select: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }

    /// The name of the group. The default is "People".
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

/// How far one stands over the one before it, and the ring around each.
const OVERLAP: f32 = 4.0;
const RING: f32 = 2.0;

impl RenderOnce for PeopleFilter {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let side = AvatarSize::Md.side() + px(2.0 * RING);
        let step = side - px(2.0 * RING + OVERLAP);
        let over = window.use_keyed_state((self.id.clone(), "over"), cx, |_, _| None::<usize>);
        let hovered = *over.read(cx);
        let any = !self.selected.is_empty();
        let label = self.label.unwrap_or_else(|| word(cx, "peopleFilter.label"));
        // the pictures lie under what is pressed, the ones chosen or pointed at last, so that they
        // stand over their neighbors while the keyboard still goes from first to last
        let (mut pictures, mut raised, mut presses) = (Vec::new(), Vec::new(), Vec::new());
        for (at, person) in self.people.into_iter().enumerate() {
            let on = self.selected.contains(&person.name);
            let says = if on { "peopleFilter.stop" } else { "peopleFilter.show" };
            let says = phrase(cx, says, &[("name", (&person.name).into())]);
            let id = (self.id.clone(), at.to_string());
            let (face, focus) = pressable(id.clone(), says.clone(), window, cx);
            let lifted = hovered == Some(at) || focus.visible;
            let picture = PersonAvatar::new(person.name.clone())
                .size(AvatarSize::Md)
                .image(person.image);
            let picture = match person.color {
                Some(color) => picture.color(color),
                None => picture,
            };
            let ground = t.color("background");
            let picture = div()
                .absolute()
                .left(step * at as f32)
                .size(side)
                .p(px(RING))
                .rounded_full()
                .bg(t.color(if on { "primary" } else { "background" }))
                .child(div().rounded_full().bg(ground).child(picture))
                // a wash over it: an opacity would show the letters under a picture
                .when(any && !on && !lifted, |face| {
                    face.child(div().absolute().inset_0().rounded_full().bg(ground.opacity(0.5)))
                });
            if on || lifted {
                raised.push(picture);
            } else {
                pictures.push(picture);
            }
            let (select, held, name) = (self.select.clone(), self.selected.clone(), person.name);
            let over = over.clone();
            let face = face
                .aria_toggled(on.into())
                .size(side)
                .rounded_full()
                .when(focus.visible, |face| {
                    face.child(ring(focus_outline(&t), side / 2.0, px(0.0)))
                })
                .on_hover(move |inside, _, cx| {
                    over.update(cx, |over, cx| {
                        match inside {
                            true => *over = Some(at),
                            false if *over == Some(at) => *over = None,
                            false => {}
                        }
                        cx.notify();
                    })
                })
                .on_click(move |_, window, cx| {
                    let Some(select) = &select else { return };
                    let mut names = held.clone();
                    match names.iter().position(|held| *held == name) {
                        Some(at) => drop(names.remove(at)),
                        None => names.push(name.clone()),
                    }
                    select(&names, window, cx);
                });
            let face = Tooltip::new(says).on(id, focus.visible, face, window, cx);
            presses.push(div().flex_none().when(at > 0, |face| face.ml(step - side)).child(face));
        }
        row()
            .id(self.id)
            .role(Role::Group)
            .aria_label(label)
            .relative()
            .flex_none()
            .children(pictures)
            .children(raised)
            .children(presses)
    }
}
