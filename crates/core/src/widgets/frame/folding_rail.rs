//! Folding rail (sokkel-ui `FoldingRail`): main content with a rail beside it, such as the examples of an editor or the
//! presets of a request builder. The user can resize the rail and fold it to a strip.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ElementId, Hsla, Pixels, Role, SharedString, TransformationMatrix, Window, canvas, div,
    point, prelude::*, px, size,
};

use super::{ResizeEdge, own_width, resize_edge::held_size};
use crate::{
    ControlSize, IconButton, Side, TextExt, TextRole, Tokens, Weight, col, focus, focus_outline, icons, probe, ring,
    tokens,
    widgets::{forms::Head, values::Change},
    word,
};

/// Its own box is as wide as the frame's `md` from here, and the rail stands beside the content.
const BESIDE: Pixels = px(768.0);
const STRIP: Pixels = px(36.0);

/// The content and its rail. Give the content as children, and the content of the rail in [`FoldingRail::rail`]. If the
/// container is too narrow for both, the rail goes below the content and folds to a bar.
#[derive(IntoElement)]
pub struct FoldingRail {
    id: ElementId,
    title: SharedString,
    side: Side,
    rail: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    folded: Option<bool>,
    default_folded: bool,
    folds: Option<Change<bool>>,
    size: Option<Pixels>,
    default_size: Pixels,
    limits: (Pixels, Pixels),
    sized: Option<Change<Pixels>>,
    words: [Option<SharedString>; 3],
    children: Vec<AnyElement>,
}

impl FoldingRail {
    /// `title` is the name of the rail, in its head and along its strip.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            side: Side::Right,
            rail: Vec::new(),
            actions: Vec::new(),
            folded: None,
            default_folded: false,
            folds: None,
            size: None,
            default_size: px(288.0),
            limits: (px(220.0), px(480.0)),
            sized: None,
            words: [None, None, None],
            children: Vec::new(),
        }
    }

    /// The content of the rail, which scrolls below its head.
    pub fn rail(mut self, content: impl IntoElement) -> Self {
        self.rail.push(content.into_any_element());
        self
    }

    /// The side of the content for the rail: `Left` or `Right`. The default is right.
    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    /// A control in the head of the rail, before its fold button.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// Whether the rail is folded, when the app controls it with [`FoldingRail::on_folded_change`]. Without it, the
    /// component controls this itself.
    pub fn folded(mut self, folded: bool) -> Self {
        self.folded = Some(folded);
        self
    }

    pub fn default_folded(mut self, folded: bool) -> Self {
        self.default_folded = folded;
        self
    }

    pub fn on_folded_change(mut self, folds: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.folds = Some(Rc::new(folds));
        self
    }

    /// The width, when the app controls it with [`FoldingRail::on_size`]. Without it, the component controls the width
    /// itself.
    pub fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.size = Some(size.into());
        self
    }

    pub fn on_size(mut self, sized: impl Fn(&Pixels, &mut Window, &mut App) + 'static) -> Self {
        self.sized = Some(Rc::new(sized));
        self
    }

    /// The width at the start, and after a reset.
    pub fn default_size(mut self, size: impl Into<Pixels>) -> Self {
        self.default_size = size.into();
        self
    }

    pub fn limits(mut self, least: impl Into<Pixels>, most: impl Into<Pixels>) -> Self {
        self.limits = (least.into(), most.into());
        self
    }

    /// The words of its fold button, its strip and its edge, in place of the default words.
    pub fn words(
        mut self,
        fold: impl Into<SharedString>,
        unfold: impl Into<SharedString>,
        resize: impl Into<SharedString>,
    ) -> Self {
        self.words = [Some(fold.into()), Some(unfold.into()), Some(resize.into())];
        self
    }
}

impl ParentElement for FoldingRail {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for FoldingRail {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (room, ruler) = own_width(self.id.clone(), window, cx);
        let beside = room.unwrap_or(window.viewport_size().width) >= BESIDE;
        let start = self.default_folded;
        let own = window.use_keyed_state((self.id.clone(), "folded"), cx, |_, _| start);
        let folded = self.folded.unwrap_or(*own.read(cx));
        let fold = {
            let (held, folds) = (self.folded.is_some(), self.folds);
            move |to: bool, window: &mut Window, cx: &mut App| {
                if !held {
                    own.update(cx, |own, cx| {
                        *own = to;
                        cx.notify();
                    });
                }
                if let Some(folds) = &folds {
                    folds(&to, window, cx);
                }
            }
        };
        let fixed = self.size.is_some() && self.sized.is_none();
        let (width, set) = held_size(
            self.id.clone(),
            self.size,
            self.default_size,
            self.limits,
            self.sized,
            window,
            cx,
        );
        let [say_fold, say_unfold, say_resize] = self.words;
        let left = self.side == Side::Left;
        let title = self.title;

        let inside = if folded {
            let name: SharedString = format!(
                "{} {title}",
                say_unfold.unwrap_or_else(|| word(cx, "foldingRail.unfold"))
            )
            .into();
            let own = focus((self.id.clone(), "strip"), window, cx);
            let (muted, ink, hover) = (t.color("muted-foreground"), t.color("foreground"), t.color("hover"));
            let icon = if left {
                icons::PANEL_LEFT_OPEN
            } else {
                icons::PANEL_RIGHT_OPEN
            };
            let words = match beside {
                true => written_down(&title, muted, &t, window).into_any_element(),
                false => div().min_w_0().truncate().child(title.clone()).into_any_element(),
            };
            div()
                .id("strip")
                .role(Role::Button)
                .aria_label(name.clone())
                .aria_expanded(false)
                .track_focus(&own.handle.clone().tab_stop(true))
                .relative()
                .flex()
                .flex_1()
                .min_h(px(40.0))
                .items_center()
                .gap(px(8.0))
                .map(|el| {
                    if beside {
                        el.flex_col().py(px(8.0))
                    } else {
                        el.px(px(12.0))
                    }
                })
                .rounded(t.radius("surface"))
                .text_role(&t, TextRole::Sm)
                .weight(&t, Weight::Medium)
                .text_color(muted)
                .hover(|el| el.bg(hover).text_color(ink))
                .cursor_pointer()
                .on_click(move |_, window, cx| fold(false, window, cx))
                .child(icon.size(px(16.0)))
                .child(words)
                .child(probe(name))
                .when(own.visible, |el| {
                    el.child(ring(focus_outline(&t), t.radius("surface"), px(0.0)))
                })
                .into_any_element()
        } else {
            let icon = if left {
                icons::PANEL_LEFT_CLOSE
            } else {
                icons::PANEL_RIGHT_CLOSE
            };
            let mut actions = self.actions;
            actions.push(
                IconButton::new("fold", icon, say_fold.unwrap_or_else(|| word(cx, "foldingRail.fold")))
                    .size(ControlSize::Xs)
                    .on_click(move |_, window, cx| fold(true, window, cx))
                    .into_any_element(),
            );
            let head = Head {
                title: title.clone(),
                mono: false,
                meta: None,
                description: None,
                start: None,
                actions,
                bar: true,
            };
            col()
                .flex_1()
                .min_w_0()
                .child(
                    head.draw(&t, window)
                        .rounded_t((t.radius("surface") - px(1.0)).max(px(0.0))),
                )
                .child(col().flex_1().min_w_0().children(self.rail))
                .into_any_element()
        };
        let edge = (beside && !folded && !fixed).then(|| {
            let words = say_resize.unwrap_or_else(|| word(cx, "foldingRail.resize"));
            ResizeEdge::new((self.id.clone(), "edge"), words, width)
                .side(if left { Side::Right } else { Side::Left })
                .limits(self.limits.0, self.limits.1)
                .reset(self.default_size)
                .on_change(move |size, window, cx| set(size, window, cx))
        });
        let rail = col()
            .id("rail")
            .role(Role::Complementary)
            .aria_label(title)
            .relative()
            .flex_none()
            .map(|el| match (beside, folded) {
                (false, _) => el.w_full(),
                (true, true) => el.w(STRIP),
                (true, false) => el.w(width),
            })
            .rounded(t.radius("surface"))
            .border_1()
            .border_color(t.color("border-strong"))
            .bg(t.color("card"))
            .text_color(t.color("card-foreground"))
            .child(inside)
            .children(edge);
        let content = col().flex_1().min_w_0().children(self.children);
        let (first, last) = match left {
            true => (rail.into_any_element(), content.into_any_element()),
            false => (content.into_any_element(), rail.into_any_element()),
        };
        div()
            .id(self.id)
            .relative()
            .w_full()
            .min_w_0()
            .flex()
            .map(|el| match beside {
                true => el.items_stretch().gap(px(16.0)),
                false => el.flex_col().gap(px(16.0)),
            })
            .child(ruler)
            .child(first)
            .child(last)
    }
}

/// Words read from the top down, as a strip too narrow for them has them. gpui's glyphs stand
/// upright, so they are a picture, its text in the same face.
fn written_down(words: &SharedString, ink: Hsla, t: &Tokens, window: &Window) -> impl IntoElement + use<> {
    let mut spec = t.role(TextRole::Sm);
    spec.weight = t.weight(Weight::Medium);
    let long = f32::from(spec.width(words, t, window)).ceil() + 2.0;
    let family = t.sans(spec.weight);
    let escaped = words.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let half = long / 2.0;
    let (size_, down) = (spec.size, half + spec.size * 0.36);
    let svg: SharedString = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{long}\" height=\"{long}\" viewBox=\"0 0 {long} {long}\">\
         <text x=\"{half}\" y=\"{down}\" text-anchor=\"middle\" font-family=\"'{family}'\" font-size=\"{size_}\" \
         transform=\"rotate(90 {half} {half})\">{escaped}</text></svg>"
    )
    .into();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let side = px(long);
            let at = point(bounds.center().x - side / 2.0, bounds.top());
            let bounds = Bounds::new(at, size(side, side));
            let unit = TransformationMatrix::unit();
            window
                .paint_svg(bounds, svg.clone(), Some(svg.as_bytes()), unit, ink, cx)
                .ok();
        },
    )
    .w(px(spec.line_height))
    .h(px(long))
}
