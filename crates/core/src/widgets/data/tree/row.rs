//! One row of a tree.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Pixels, Role, SharedString, Toggled, Window, div, prelude::*, px,
};
use gpui_base::input::Input;

use super::nodes::{TreeDropPart, tail_starts};
use super::{Act, ROW, Renaming, Shown, TreeMode, TreeRow, TreeStatus, TreeToggled};
use crate::widgets::data::{DragData, DragPreview, RangePress, drop_place, press};
use crate::widgets::text_field::{name_input, style_input};
use crate::{
    Align, ControlSize, Icon, IconButton, IconElement, Menu, Paint, PaintExt, Place, Side, TextExt, TextRole, Tokens,
    Tooltip, Weight, attach, context_menu, dot, focus, icons, marked_text, phrase, probe, ring, row, spinner, spoken,
    text_width, word,
};

/// The head's least room in a label cut in the middle.
const HEAD: Pixels = px(24.0);

impl Shown {
    #[expect(clippy::too_many_arguments)]
    pub(super) fn draw(
        &self,
        nth: usize,
        stop: bool,
        keyboard: bool,
        mixed: bool,
        width: Pixels,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let each = &self.rows[nth];
        let indent = px(16.0 * (each.level - 1) as f32 + 4.0);
        if let Some(status) = each.status {
            return self.draw_status(each, status, indent, t, window, cx);
        }
        let tree = &self.tree;
        let node = &each.node;
        let id = &node.id;
        let key = ElementId::from(id.clone());
        let state = self.state.read(cx);
        let branch = each.trail.is_none() && node.is_branch();
        let open = tree.searching() || state.open.contains(id);
        let chosen = tree.selected.contains(id);
        let shut = tree.shut(node);
        let boxed = tree.mode == TreeMode::Boxes;
        let dragging = cx.has_active_drag();
        let on = state
            .drop
            .as_ref()
            .filter(|drop| dragging && drop.on.as_ref() == Some(id))
            .map(|drop| drop.part);
        let menu_open = state.menu.as_ref() == Some(id);
        let lit = (state.over.as_ref() == Some(id) && !dragging) || (stop && keyboard) || menu_open;
        let renaming = state
            .renaming
            .as_ref()
            .filter(|renaming| renaming.node.id == *id)
            .map(|Renaming { input, refusal, .. }| (input.clone(), refusal.clone()));

        let paint = |piece: &str| t.paint(&format!("tree.base.{piece}"));
        let washed = chosen && !boxed && tree.mode != TreeMode::None;
        let (rest, hover) = if washed {
            (paint("chosen.row"), paint("chosen+hover.row"))
        } else if shut.is_some() && !chosen {
            (paint("shut.row"), paint("hover.row"))
        } else {
            (paint("rest.row"), paint("hover.row"))
        };
        let quiet = paint("rest.meta");
        let inset = match on {
            Some(TreeDropPart::Inside) => paint("dropInside.row").ring,
            _ => paint("rowFocus.row")
                .ring
                .filter(|_| stop && keyboard && renaming.is_none()),
        };

        let icon = node.open_icon.filter(|_| branch && open).or(node.icon);
        let items = tree
            .actions
            .as_ref()
            .map(|actions| {
                let (shown, each) = (self.clone(), each.clone());
                actions(node, Rc::new(move |window, cx| shown.start_rename(&each, window, cx)))
            })
            .filter(|items| !items.is_empty());
        let toggles = if each.trail.is_none() {
            tree.toggles.as_slice()
        } else {
            &[]
        };

        // what stands beside the label, to tell whether it is cut
        let mut taken = indent + px(8.0 + 20.0 + 6.0);
        taken += if icon.is_some() { px(22.0) } else { px(0.0) };
        taken += if boxed { px(22.0) } else { px(0.0) };
        taken += node
            .meta
            .as_ref()
            .map_or(px(0.0), |meta| text_width(meta, TextRole::Help, t, window) + px(6.0));
        taken += if toggles.is_empty() {
            px(0.0)
        } else {
            px(24.0 * toggles.len() as f32 + 6.0)
        };
        taken += if node.mark.is_some() { px(20.0) } else { px(0.0) };
        taken += if node.dot.is_some() { px(12.0) } else { px(0.0) };
        taken += if items.is_some() && lit { px(24.0) } else { px(0.0) };
        let mut room = width - taken;
        if let Some(reason) = &shut {
            room -= text_width(reason, TextRole::Help, t, window).min(room / 2.0) + px(6.0);
        }
        let cut = text_width(&node.label, TextRole::Body, t, window) > room;

        let words = match &renaming {
            Some((input, refusal)) => self
                .draw_field(each, input, refusal.is_some(), t, cx)
                .into_any_element(),
            None => row()
                .flex_1()
                .min_w_0()
                .gap(px(6.0))
                .child(label(
                    &node.label,
                    &tree.query,
                    (cut && tree.cut_middle).then_some(room),
                    t,
                    window,
                ))
                .when_some(each.trail.clone().filter(|trail| !trail.is_empty()), |el, trail| {
                    el.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_role(t, TextRole::Help)
                            .paint(paint("rest.trailPath"))
                            .child(trail),
                    )
                })
                .into_any_element(),
        };

        let press = self.clone();
        let pressed = each.clone();
        let over = self.state.clone();
        let hovered = id.clone();
        let mut el = row()
            .id(id.clone())
            .role(Role::TreeItem)
            .aria_label(node.label.clone())
            .aria_level(each.level)
            .when(branch, |el| el.aria_expanded(open))
            .when(tree.mode != TreeMode::None, |el| el.aria_selected(chosen))
            .when(stop, |el| el.aria_active_descendant())
            .relative()
            .h(px(ROW))
            .w_full()
            .pl(indent)
            .pr(px(8.0))
            .gap(px(6.0))
            .corner(t, "md")
            .paint(rest)
            .when(washed, |el| el.weight(t, Weight::Medium))
            .hover(|el| el.paint(hover))
            .on_hover(move |inside, _, cx| {
                over.update(cx, |state, cx| {
                    if *inside {
                        state.over = Some(hovered.clone());
                    } else if state.over.as_ref() == Some(&hovered) {
                        state.over = None;
                    }
                    cx.notify();
                });
            })
            .on_click(move |event: &ClickEvent, window, cx| {
                if event.click_count() == 2 && press.tree.rename.is_some() {
                    press.start_rename(&pressed, window, cx);
                } else {
                    press.choose(&pressed, RangePress::held(event.modifiers(), cx), window, cx);
                }
            })
            .child(self.draw_toggle(each, branch, open, t))
            .children(icon.map(|icon| inked(icon, px(16.0), paint("rest.icon"))))
            .when(boxed, |el| {
                let mixed = mixed && !chosen;
                el.child(self.draw_box(each, chosen, mixed, shut.is_some(), t))
            })
            .child(words)
            .when_some(shut.clone(), |el, reason| {
                el.child(
                    div()
                        .max_w_1_2()
                        .min_w_0()
                        .truncate()
                        .text_role(t, TextRole::Help)
                        .paint(paint("rest.reason"))
                        .child(reason),
                )
            })
            .children(node.dot.as_ref().map(|(color, _)| dot(px(6.0), *color)))
            .children(node.mark.as_ref().map(|(icon, _)| inked(*icon, px(14.0), quiet)))
            .children(node.meta.clone().map(|meta| {
                div()
                    .flex_none()
                    .text_role(t, TextRole::Help)
                    .tabular()
                    .paint(quiet)
                    .child(meta)
            }))
            .when(!toggles.is_empty(), |el| {
                el.child(row().flex_none().children(toggles.iter().map(|toggle| {
                    let set = (toggle.value)(node);
                    let (change, id) = (toggle.change.clone(), id.clone());
                    let button = IconButton::new(
                        toggle.id.clone(),
                        if set { toggle.icon } else { toggle.icon_off },
                        toggle.label.clone(),
                    )
                    .size(ControlSize::Xs)
                    .tab_stop(stop)
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        if let Some(change) = &change {
                            let flipped = TreeToggled {
                                id: id.clone(),
                                on: !set,
                            };
                            change(&flipped, window, cx);
                        }
                    });
                    div()
                        .flex_none()
                        .paint(paint("rest.rowToggles"))
                        .when(!set && !lit && !t.phone, |el| el.invisible())
                        .child(button)
                })))
            })
            .when_some(items.clone(), |el, items| {
                let (state, own) = (self.state.clone(), id.clone());
                let actions = word(cx, "tree.actions");
                el.when(lit, |el| el.child(div().flex_none().w(px(18.0)))).child(
                    div()
                        .absolute()
                        .right(px(4.0))
                        .top(px(4.0))
                        .when(!lit, |el| el.invisible())
                        .child(
                            Menu::new("actions", items)
                                .align(Align::End)
                                .min_width(px(192.0))
                                .on_open_change(move |open, _, cx| {
                                    state.update(cx, |state, cx| {
                                        state.menu = open.then(|| own.clone());
                                        cx.notify();
                                    });
                                })
                                .trigger(move |menu, _, cx| {
                                    let toggles = menu.toggles();
                                    IconButton::new("more", icons::ELLIPSIS, actions)
                                        .size(ControlSize::Xs)
                                        .tab_stop(false)
                                        .menu(menu.is_open(cx))
                                        .on_click(move |event, window, cx| {
                                            cx.stop_propagation();
                                            toggles(event, window, cx);
                                        })
                                }),
                        ),
                )
            })
            .when_some(renaming.and_then(|(_, refusal)| refusal), |el, refusal| {
                let says = div()
                    .px(px(6.0))
                    .py(px(4.0))
                    .border_1()
                    .corner(t, "sm")
                    .elevation(t, "pop")
                    .text_role(t, TextRole::Help)
                    .paint(paint("rest.refusal"))
                    .child(spoken("refusal", refusal.clone()).urgent(true).around(refusal));
                // over the rows under it, as wide as the row's own words may go
                let foot = div().absolute().top(px(ROW - 2.0)).left(indent).right(px(4.0));
                let place = Place::new(Side::Bottom, Align::Start).gap(px(0.0));
                let foot = foot.child(
                    attach(div().w_full().h_0())
                        .place(place)
                        .popup(move |room, _, _| says.w(room.trigger.size.width)),
                );
                el.child(foot)
            })
            .when_some(on.filter(|part| *part != TreeDropPart::Inside), |el, part| {
                let line = div()
                    .absolute()
                    .left(indent)
                    .right_0()
                    .h(px(2.0))
                    .rounded_full()
                    .paint(paint("rest.dropLine"));
                el.child(if part == TreeDropPart::Before {
                    line.top(px(-1.0))
                } else {
                    line.bottom(px(-1.0))
                })
            })
            .when_some(inset, |el, (color, width)| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .corner(t, "md")
                        .border(width)
                        .border_color(color),
                )
            })
            .child(probe(node.label.clone()))
            .when(
                (tree.moved.is_some() || tree.dropped.is_some()) && each.trail.is_none(),
                |el| {
                    let tree = self.clone();
                    el.child(drop_place(node.label.clone(), move |drag| tree.takes(drag)))
                },
            );

        if tree.moved.is_some() && each.trail.is_none() && self.state.read(cx).renaming.is_none() {
            let drag = DragData::new(tree.drag_kind.clone(), id.clone(), node.label.clone())
                .icon(node.icon)
                .from(&tree.id);
            el = el.on_drag(drag, DragPreview::new);
            if dragging && self.state.read(cx).dragged.as_ref() == Some(id) {
                el = el.paint(paint("dragging.row"));
            }
        }
        if let Some(items) = items {
            el = context_menu((key.clone(), "context"), el, items, window, cx);
        }
        if cut {
            return Tooltip::new(node.label.clone())
                .on((key, "whole"), stop && keyboard, el, window, cx)
                .into_any_element();
        }
        el.into_any_element()
    }

    fn draw_toggle(&self, each: &TreeRow, branch: bool, open: bool, t: &Tokens) -> AnyElement {
        if !branch {
            return div().square(px(20.0)).into_any_element();
        }
        let (shown, id) = (self.clone(), each.node.id.clone());
        let icon = if open {
            icons::CHEVRON_DOWN
        } else {
            icons::CHEVRON_RIGHT
        };
        div()
            .id("toggle")
            .flex()
            .items_center()
            .justify_center()
            .square(px(20.0))
            .corner(t, "sm")
            .paint(t.paint("tree.base.rest.toggle"))
            .hover(|el| el.paint(t.paint("tree.base.hover.toggle")))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                if shown.tree.searching() {
                    return;
                }
                shown.open(&id, !open, window, cx);
            })
            .child(icon.size(px(14.0)))
            .child(probe(SharedString::from(format!("{} toggle", each.node.label))))
            .into_any_element()
    }

    fn draw_box(&self, each: &TreeRow, chosen: bool, mixed: bool, shut: bool, t: &Tokens) -> impl IntoElement + use<> {
        let on = chosen || mixed;
        let state = match (chosen, mixed) {
            (true, _) => "checked",
            (_, true) => "mixed",
            _ if shut => "shut",
            _ => "rest",
        };
        let mark = if chosen { icons::CHECK } else { icons::MINUS };
        let (shown, each) = (self.clone(), each.clone());
        div()
            .id("box")
            .aria_toggled(if mixed { Toggled::Mixed } else { chosen.into() })
            .flex()
            .items_center()
            .justify_center()
            .square(px(16.0))
            .border_1()
            .corner(t, "sm")
            .paint(t.paint(&format!("tree.base.{state}.checkbox")))
            .when(on, |el| el.child(mark.size(px(14.0))))
            // a press on the box flips it, whatever is held
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                let flip = RangePress {
                    range: false,
                    toggle: true,
                };
                shown.choose(&each, flip, window, cx);
            })
    }

    fn draw_field(
        &self,
        each: &TreeRow,
        input: &gpui::Entity<super::InputState>,
        refused: bool,
        t: &Tokens,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let paint = t.paint(if refused {
            "tree.base.refused.renameField"
        } else {
            "tree.base.rest.renameField"
        });
        style_input(input, paint, t, cx);
        let name = phrase(cx, "tree.rename", &[("item", each.node.label.clone().into())]);
        name_input(input, Role::TextInput, name.clone(), cx);
        let shown = self.clone();
        row()
            .id("rename")
            .aria_label(name)
            .flex_1()
            .min_w_0()
            .h(px(24.0))
            .px(px(4.0))
            .border_1()
            .corner(t, "sm")
            .paint(paint)
            .on_click(|_, _, cx| cx.stop_propagation())
            .on_key_down(move |event, window, cx| match event.keystroke.key.as_str() {
                "escape" => {
                    cx.stop_propagation();
                    shown.end_rename(window, cx);
                }
                "enter" => cx.stop_propagation(),
                _ => {}
            })
            .child(div().flex_1().min_w_0().child(Input::new(input)))
    }

    fn draw_status(
        &self,
        each: &TreeRow,
        status: TreeStatus,
        indent: Pixels,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let line = row().h(px(ROW)).w_full().pl(indent).pr(px(8.0)).gap(px(6.0));
        let room = || div().flex().items_center().justify_center().square(px(20.0));
        let words = |words| div().flex_1().min_w_0().truncate().child(words);
        let node = &each.node;
        match status {
            TreeStatus::Loading => line
                .paint(t.paint("tree.base.rest.loadingRow"))
                .child(room().child(spinner((ElementId::from(node.id.clone()), "loading"), px(14.0))))
                .child(words(word(cx, "tree.loading"))),
            TreeStatus::Empty => line
                .paint(t.paint("tree.base.rest.emptyRow"))
                .child(room())
                .child(words(word(cx, "tree.emptyBranch"))),
            TreeStatus::Failed => {
                let again = self.tree.load.clone().map(|load| {
                    let wanted = node.clone();
                    let act: Act = Rc::new(move |window, cx| load(&wanted, window, cx));
                    retry(node.id.clone().into(), act, t, window, cx)
                });
                line.child(room())
                    .child(words(word(cx, "tree.failed")).paint(t.paint("tree.base.rest.failedRow")))
                    .children(again)
            }
        }
        .into_any_element()
    }
}

fn inked(icon: Icon, side: Pixels, paint: Paint) -> IconElement {
    icon.size(side).when_some(paint.ink, |icon, ink| icon.ink(ink))
}

/// A row's label with what the query matches marked; with `middle` its room, cut before its last
/// part.
fn label(text: &SharedString, query: &str, middle: Option<Pixels>, t: &Tokens, window: &Window) -> Div {
    let marked = |text: SharedString| marked_text(text, query, t);
    let tail = middle.and_then(|room| {
        let fits = |at: &usize| {
            let tail = SharedString::from(text[*at..].to_owned());
            text_width(&tail, TextRole::Body, t, window) + HEAD <= room
        };
        tail_starts(text).into_iter().find(fits)
    });
    match tail {
        None => div().min_w_0().truncate().child(marked(text.clone())),
        Some(at) => row()
            .min_w_0()
            .child(div().min_w_0().truncate().child(marked(text[..at].to_owned().into())))
            .child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .child(marked(text[at..].to_owned().into())),
            ),
    }
}

/// The line under a tree that says how its search stands.
pub(super) fn note(t: &Tokens) -> Div {
    row()
        .min_h(px(36.0))
        .px(px(8.0))
        .py(px(8.0))
        .gap(px(8.0))
        .paint(t.paint("tree.base.rest.note"))
}

/// The quiet button that asks for something again.
pub(super) fn retry(
    id: ElementId,
    act: Act,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let own = focus(id.clone(), window, cx);
    let words = word(cx, "tree.retry");
    let outline = t.paint("tree.base.rowFocus.retry").outline;
    press(
        row(),
        id,
        Role::Button,
        words.clone(),
        &own,
        Rc::new(move |_, window, cx| act(window, cx)),
    )
    .relative()
    .flex_none()
    .gap(px(4.0))
    .text_role(t, TextRole::Help)
    .paint(t.paint("tree.base.rest.retry"))
    .hover(|el| el.underline())
    .when_some(outline.filter(|_| own.visible), |el, outline| {
        el.child(ring(outline, t.radius("sm"), px(0.0)))
    })
    .child(icons::ROTATE_CW.size(px(14.0)))
    .child(words)
}
