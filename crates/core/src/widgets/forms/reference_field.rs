//! Reference field (sokkel-design `parts/reference-field`): a link to one object or asset. The user picks it from a
//! search list or drops it on the field.

use std::rc::Rc;

use gpui::{App, DragMoveEvent, ElementId, Hsla, Role, SharedString, Window, div, prelude::*, px};

use crate::widgets::{
    field::explain,
    values::{Change, FrameButton},
};
use crate::{
    Align, ControlSize, DragData, Icon, Lead, PaintExt, Place, Popover, SearchList, SearchPage, SearchSource, Searched,
    SelectOption, Side, TextExt, TextRole, drop_place, focus, icons, phrase, popup_surface, probe, row, tokens, word,
};

/// A thing that a field can refer to.
#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    pub id: SharedString,
    pub label: SharedString,
    /// The kind of the thing, `texture` or `prefab`. A field uses it to decide whether it accepts the thing.
    pub kind: Option<SharedString>,
    pub icon: Option<Icon>,
    pub ink: Option<Hsla>,
}

impl Reference {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: None,
            icon: None,
            ink: None,
        }
    }

    pub fn kind(mut self, kind: impl Into<SharedString>) -> Self {
        self.kind = Some(kind.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// The color of the icon, such as the color of a kind of file, in place of the color of the field.
    pub fn ink(mut self, ink: impl Into<Option<Hsla>>) -> Self {
        self.ink = ink.into();
        self
    }
}

impl From<&DragData> for Reference {
    fn from(drag: &DragData) -> Self {
        Self::new(drag.id.clone(), drag.label.clone())
            .kind(drag.what.as_ref().unwrap_or(&drag.kind).clone())
            .icon(drag.icon)
    }
}

impl Searched for Reference {
    fn option(&self) -> SelectOption {
        let option = SelectOption::new(self.id.clone(), self.label.clone());
        match (self.icon, self.ink) {
            (Some(icon), Some(ink)) => SelectOption {
                lead: Lead::picture(move || icon.size(px(16.0)).ink(ink)),
                ..option
            },
            (icon, _) => option.icon(icon),
        }
    }
}

/// The kinds a field takes; every kind when empty.
#[derive(Clone, Default)]
struct Accepts(Rc<Vec<SharedString>>);

impl Accepts {
    fn takes(&self, reference: &Reference) -> bool {
        self.0.is_empty() || reference.kind.as_ref().is_some_and(|kind| self.0.contains(kind))
    }

    /// The things it takes of those a source gives.
    fn narrow(self, source: SearchSource<Reference>) -> SearchSource<Reference> {
        match source {
            SearchSource::Held(items) => SearchSource::held(items.iter().filter(|item| self.takes(item)).cloned()),
            SearchSource::Asked(load) => SearchSource::asked(move |ask, cx| {
                let (page, accepts) = (load(ask, cx), self.clone());
                cx.spawn(async move |_| {
                    let mut page: SearchPage<Reference> = page.await?;
                    page.items.retain(|item| accepts.takes(item));
                    Ok(page)
                })
            }),
        }
    }
}

#[derive(IntoElement)]
pub struct ReferenceField {
    id: ElementId,
    label: SharedString,
    value: Option<Reference>,
    source: SearchSource<Reference>,
    accepts: Accepts,
    size: ControlSize,
    disabled: bool,
    reason: Option<SharedString>,
    invalid: bool,
    open: Option<bool>,
    default_open: bool,
    open_change: Option<Change<bool>>,
    change: Option<Change<Option<Reference>>>,
}

impl ReferenceField {
    /// `label` is the name for a screen reader, where there is no label beside the field.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, source: SearchSource<Reference>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value: None,
            source,
            accepts: Accepts::default(),
            size: ControlSize::Md,
            disabled: false,
            reason: None,
            invalid: false,
            open: None,
            default_open: false,
            open_change: None,
            change: None,
        }
    }

    pub fn value(mut self, value: impl Into<Option<Reference>>) -> Self {
        self.value = value.into();
        self
    }

    /// The kinds that the field accepts, from the list and from a drop. The default is every kind.
    pub fn accept(mut self, kinds: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.accepts = Accepts(Rc::new(kinds.into_iter().map(Into::into).collect()));
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Why the user cannot change the field now, in a tooltip. Tab still reaches the field.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Whether the list is open, when the app controls it. Use it together with [`ReferenceField::on_open_change`].
    pub fn open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.open = open.into();
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.open_change = Some(Rc::new(change));
        self
    }

    /// Called with the thing that the user picks or drops, or with `None` from the clear button.
    pub fn on_change(mut self, change: impl Fn(&Option<Reference>, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for ReferenceField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("reference-field.base.{state}.{piece}"));
        let (id, size, value) = (self.id, self.size, self.value);
        let change: Change<Option<Reference>> = self.change.unwrap_or_else(|| Rc::new(|_, _, _| {}));

        let over = window.use_keyed_state((id.clone(), "over"), cx, |_, _| None::<Reference>);
        let shut = self.disabled || self.reason.is_some();
        // one let go of or called off here leaves no drop behind it
        if !cx.has_active_drag() && over.read(cx).is_some() {
            over.update(cx, |over, _| *over = None);
        }
        let coming = over.read(cx).clone().filter(|_| cx.has_active_drag() && !shut);
        let (pad, pad_end, gap, icon, text) = match size {
            ControlSize::Xs => (6.0, 1.0, 2.0, 14.0, TextRole::Xs),
            ControlSize::Sm => (8.0, 2.0, 4.0, 16.0, TextRole::Xs),
            _ => (8.0, 2.0, 6.0, 16.0, TextRole::Sm),
        };
        let height = size.height(&t);
        let name = match (&coming, &value) {
            (Some(coming), _) => phrase(cx, "referenceField.drop", &[("item", (&coming.label).into())]),
            (_, Some(value)) => value.label.clone(),
            _ => word(cx, "referenceField.none"),
        };
        let shown = coming.as_ref().or(value.as_ref());
        let clear = value.is_some() && !shut && coming.is_none();
        let look = paint(
            match (&coming, shut) {
                (Some(_), _) => "dropOver",
                (_, true) => "disabled",
                _ => "rest",
            },
            "field",
        );
        let invalid = t.paint("text-field.base.invalid.control").edge.filter(|_| self.invalid);
        let field = row()
            .id(id.clone())
            .role(Role::Group)
            .aria_label(format!("{}, {name}", self.label))
            .relative()
            .w_full()
            .min_w_0()
            .h(match size {
                ControlSize::Xs => height,
                _ => t.target(height),
            })
            .pl(px(pad))
            .pr(px(pad_end))
            .gap(px(gap))
            .border_1()
            .rounded(t.radius("control"))
            .text_role(&t, text)
            .text_size(px(t.typed(text).size))
            .paint(look)
            .when_some(invalid, |f, edge| f.border_color(edge))
            .when(coming.is_some(), |f| f.border_dashed())
            .when(shut, |f| f.opacity(t.number("disabled-opacity")).cursor_not_allowed())
            .children(
                shown
                    .and_then(|thing| Some((thing.icon?, thing.ink)))
                    .map(|(face, own)| {
                        let ink = match coming.is_some() {
                            true => look.ink,
                            false => own.or(paint("rest", "icon").ink),
                        };
                        face.size(px(icon)).ink(ink)
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(shown.is_none(), |n| n.text_color(t.color("muted-foreground")))
                    .child(name),
            )
            .children(clear.then(|| {
                let change = change.clone();
                // the button goes with the thing it clears
                let pick = focus((id.clone(), "pick"), window, cx).handle;
                FrameButton::new((id.clone(), "clear"), icons::X, word(cx, "referenceField.clear"))
                    .size(size)
                    .on_click(move |window, cx| {
                        change(&None, window, cx);
                        window.focus(&pick, cx);
                    })
            }))
            .child(probe(self.label.clone()));
        let pick = FrameButton::new((id.clone(), "pick"), icons::CROSSHAIR, word(cx, "referenceField.pick")).size(size);
        if shut {
            let field = field.child(pick.shut(true));
            let whole = div().w_full().min_w_0().child(field);
            return explain((&id, &self.label), self.reason, whole, window, cx);
        }

        let field = {
            let (accepts, drops, change) = (self.accepts.clone(), self.accepts.clone(), change.clone());
            let reached = self.accepts.clone();
            field
                .child(drop_place(self.label.clone(), move |drag| reached.takes(&drag.into())))
                .on_drag_move(move |event: &DragMoveEvent<DragData>, _, cx| {
                    let thing = Reference::from(event.drag(cx));
                    let on = event.bounds.contains(&event.event.position) && accepts.takes(&thing);
                    let now = on.then_some(thing);
                    if *over.read(cx) != now {
                        over.update(cx, |over, cx| {
                            *over = now;
                            cx.notify();
                        });
                    }
                })
                .on_drop(move |drag: &DragData, window, cx| {
                    let thing = Reference::from(drag);
                    if drops.takes(&thing) {
                        change(&Some(thing), window, cx);
                    }
                })
        };
        let source = self.accepts.narrow(self.source);
        let chosen = value.map(|value| value.id);
        let place = Place::new(Side::Bottom, Align::Start).gap(px(6.0));
        let part = id.clone();
        let list = Popover::new((id, "list"))
            .place(place)
            .default_open(self.default_open)
            .when_some(self.open, |list, open| list.open(open))
            .when_some(self.open_change, |list, change| {
                list.on_open_change(move |open, window, cx| change(open, window, cx))
            })
            .trigger(move |list, _, cx| {
                let toggle = list.clone();
                field.child(
                    pick.open(list.is_open(cx))
                        .on_click(move |window, cx| toggle.toggle(window, cx)),
                )
            })
            .content(move |list, room, window, cx| {
                let t = tokens(window, cx);
                let list = list.clone();
                popup_surface(&t)
                    .min_w(room.trigger.size.width.max(px(288.0)))
                    .max_w(room.window.width - px(32.0))
                    .child(
                        SearchList::new((part, "search"), source, move |thing: &Reference, window, cx| {
                            list.hide(window, cx);
                            change(&Some(thing.clone()), window, cx);
                        })
                        .chosen(chosen)
                        .max_height(room.height(&place).min(px(392.0))),
                    )
            });
        div().w_full().min_w_0().child(list).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_takes_the_kinds_it_names() {
        let texture = Reference::new("wood-albedo", "wood_albedo").kind("texture");
        let bare = Reference::new("beam", "beam");
        assert!(Accepts::default().takes(&bare));
        let textures = Accepts(Rc::new(vec!["texture".into()]));
        assert!(textures.takes(&texture) && !textures.takes(&bare));
        let dropped = Reference::from(&DragData::new("audio", "gulls", "gulls"));
        assert_eq!(dropped.kind.as_deref(), Some("audio"));
        assert!(!textures.takes(&dropped));
    }

    #[test]
    fn an_icon_keeps_its_own_ink_in_the_list() {
        let beam = Reference::new("beam", "beam.lua").icon(icons::FILE_CODE);
        assert_eq!(beam.option().lead, Lead::Icon(icons::FILE_CODE));
        assert!(matches!(beam.ink(gpui::red()).option().lead, Lead::Picture(_)));
    }
}
