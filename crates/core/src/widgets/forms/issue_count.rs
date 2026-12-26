//! Issue count (sokkel-design `parts/issue-count`): the issues of a form as one control beside its button. It opens a
//! list that leads to each field.

use std::rc::Rc;

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use crate::widgets::{dialog::first_stop, values::Change};
use crate::{
    Align, ControlSize, Issue, IssueTone, PaintExt, Place, Popover, Side, TextExt, TextRole, Weight, col, focus,
    focus_outline, phrase, popover_state, popup_surface, probe, ring, row, scroll_area, tokens,
};

type Go = Rc<dyn Fn(&mut Window, &mut App)>;

/// One issue in the list of a form: its field, its text, and the function that goes there.
#[derive(Clone)]
pub struct IssueEntry {
    label: SharedString,
    issue: Issue,
    go: Go,
}

impl IssueEntry {
    pub fn new(
        label: impl Into<SharedString>,
        issue: impl Into<Issue>,
        go: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            issue: issue.into(),
            go: Rc::new(go),
        }
    }
}

/// The count of issues. It shows nothing at zero.
#[derive(IntoElement)]
pub struct IssueCount {
    id: ElementId,
    critical: usize,
    warning: usize,
    list: Vec<IssueEntry>,
    open: Option<bool>,
    default_open: bool,
    open_change: Option<Change<bool>>,
}

impl IssueCount {
    /// Two counts with no list to open: only a status.
    pub fn new(id: impl Into<ElementId>, critical: usize, warning: usize) -> Self {
        Self {
            id: id.into(),
            critical,
            warning,
            list: Vec::new(),
            open: None,
            default_open: false,
            open_change: None,
        }
    }

    /// The counts of these issues, with a list of them.
    pub fn of(id: impl Into<ElementId>, list: impl IntoIterator<Item = IssueEntry>) -> Self {
        let list: Vec<_> = list.into_iter().collect();
        let count = |tone| list.iter().filter(|entry| entry.issue.tone == tone).count();
        Self {
            list: list.clone(),
            ..Self::new(id, count(IssueTone::Critical), count(IssueTone::Warning))
        }
    }

    /// Whether the list is open, when the app controls it. Use it together with [`IssueCount::on_open_change`].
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
}

impl RenderOnce for IssueCount {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        if self.critical + self.warning == 0 {
            return div().into_any_element();
        }
        let critical = self.critical > 0;
        let paint = |state: &str| {
            let key = match (critical, state) {
                (true, state) => state.to_owned(),
                (false, "rest") => "warning".to_owned(),
                (false, state) => format!("warning+{state}"),
            };
            t.paint(&format!("issue-count.base.{key}.face"))
        };
        let mut said = Vec::new();
        for (id, count) in [
            ("issueCount.errors", self.critical),
            ("issueCount.warnings", self.warning),
        ] {
            if count > 0 {
                said.push(phrase(cx, id, &[("count", count.into())]).to_string());
            }
        }
        let name = SharedString::from(said.join(", "));
        let kinds = [
            (IssueTone::Critical, self.critical, "rest"),
            (IssueTone::Warning, self.warning, "warning"),
        ];
        let figures =
            kinds
                .into_iter()
                .filter(|(_, count, _)| *count > 0)
                .enumerate()
                .map(|(i, (tone, count, state))| {
                    let ink = t.paint(&format!("issue-count.base.{state}.figure")).ink;
                    row()
                        .px(px(8.0))
                        .gap(px(4.0))
                        .when_some(ink, |f, ink| {
                            f.text_color(ink)
                                .when(i > 0, |f| f.border_l_1().border_color(ink.opacity(0.25)))
                        })
                        .child(tone.icon().size(px(14.0)))
                        .child(count.to_string())
                });
        let radius = ControlSize::Sm.radius(&t);
        let opens = !self.list.is_empty();
        let height = t.density("control-sm");
        let face = row()
            .id(self.id.clone())
            .aria_label(name.clone())
            .relative()
            .flex_none()
            .h(if opens { t.target(height) } else { height })
            .border_1()
            .rounded(radius)
            .text_role(&t, TextRole::Xs)
            .weight(&t, Weight::Medium)
            .tabular()
            .paint(paint("rest"))
            .children(figures)
            .child(probe(name));
        if !opens {
            return face.role(Role::Status).into_any_element();
        }
        let own = focus(self.id.clone(), window, cx);
        let held = popover_state(self.id.clone(), window, cx);
        let open = held.is_open(cx);
        let (hover, opened) = (paint("hover"), paint("open"));
        let outline = focus_outline(&t);
        let face = face
            .role(Role::Button)
            .aria_expanded(open)
            .track_focus(&own.handle.tab_stop(true))
            .cursor_pointer()
            .when(open, |f| f.paint(opened))
            .hover(|f| f.paint(hover))
            .when(own.visible, |f| f.child(ring(outline, radius, px(1.0))));
        let list = self.list;
        let place = Place::new(Side::Top, Align::Start).gap(px(6.0));
        Popover::new(self.id)
            .place(place)
            .held_by(&held)
            .default_open(self.default_open)
            .when_some(self.open, |list, open| list.open(open))
            .when_some(self.open_change, |list, change| {
                list.on_open_change(move |open, window, cx| change(open, window, cx))
            })
            .trigger(move |handle, _, _| face.on_click(handle.toggles()))
            .content(move |handle, room, window, cx| {
                let t = tokens(window, cx);
                let settled = window.use_keyed_state("settled", cx, |_, _| false);
                if !settled.read(cx) {
                    settled.update(cx, |settled, _| *settled = true);
                    let within = handle.focus_handle(cx);
                    window.defer(cx, move |window, cx| first_stop(&within, window, cx));
                }
                let width = px(352.0).min(room.window.width - px(32.0));
                let entries: Vec<_> = list
                    .into_iter()
                    .enumerate()
                    .map(|(i, entry)| {
                        let focus = focus(("entry", i), window, cx);
                        let wash = t.paint("issue-count.base.hover.entry");
                        let ink = if entry.issue.tone == IssueTone::Critical {
                            "critical-ink"
                        } else {
                            "warning-ink"
                        };
                        let shut = handle.clone();
                        let name = SharedString::from(format!("{}, {}", entry.label, entry.issue.text));
                        row()
                            .id(("entry", i))
                            .role(Role::Button)
                            .aria_label(name.clone())
                            .track_focus(&focus.handle.tab_stop(true))
                            .relative()
                            .items_start()
                            .gap(px(8.0))
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(t.length("radius-md"))
                            .cursor_pointer()
                            .when(focus.visible, |e| e.paint(t.paint("issue-count.base.focus.entry")))
                            .hover(|e| e.paint(wash))
                            .on_click(move |_, window, cx| {
                                shut.hide(window, cx);
                                (entry.go)(window, cx);
                            })
                            .child(
                                div()
                                    .pt(px(2.0))
                                    .child(entry.issue.tone.icon().size(px(16.0)).ink(t.color(ink))),
                            )
                            .child(
                                col()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_role(&t, TextRole::Xs)
                                            .text_color(t.color("muted-foreground"))
                                            .child(entry.label),
                                    )
                                    .child(
                                        div()
                                            .text_role(&t, TextRole::Sm)
                                            .line_height(px(20.0))
                                            .child(entry.issue.text),
                                    ),
                            )
                            .child(probe(name))
                    })
                    .collect();
                popup_surface(&t).w(width).child(
                    scroll_area("issues", window, cx, |area| {
                        area.p(px(6.0)).gap(px(4.0)).children(entries)
                    })
                    .max_h(room.height(&place)),
                )
            })
            .into_any_element()
    }
}
