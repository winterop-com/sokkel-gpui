use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::press;
use crate::{StatusColor, TextExt, TextRole, Tokens, col, dot, focus, focus_outline, icons, ring, row, tokens};

/// The result of a check. A worse result is greater.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CheckVerdict {
    #[default]
    Ok,
    Warn,
    Fail,
}

impl CheckVerdict {
    fn color(self) -> StatusColor {
        match self {
            CheckVerdict::Ok => StatusColor::Good,
            CheckVerdict::Warn => StatusColor::Warning,
            CheckVerdict::Fail => StatusColor::Critical,
        }
    }
}

/// One health check: its name, its result, and what to do if it is not ok.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckItem {
    name: SharedString,
    verdict: CheckVerdict,
    detail: Option<SharedString>,
    hint: Option<SharedString>,
    group: Option<SharedString>,
}

impl CheckItem {
    /// The name must be unique in the list.
    pub fn new(name: impl Into<SharedString>, verdict: CheckVerdict) -> Self {
        Self {
            name: name.into(),
            verdict,
            detail: None,
            hint: None,
            group: None,
        }
    }

    /// The details of the result.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// What to do about the result.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// The name of the check above this one.
    pub fn group(mut self, name: impl Into<SharedString>) -> Self {
        self.group = Some(name.into());
        self
    }

    pub fn name(&self) -> &SharedString {
        &self.name
    }

    pub fn verdict(&self) -> CheckVerdict {
        self.verdict
    }
}

/// The checks in two levels by their groups, in the given order. A check goes below the topmost check that its groups
/// lead to. If its group is not in the list, or its groups make a circle, the check stays at the top and is not lost.
pub fn check_tree(checks: &[CheckItem]) -> Vec<(&CheckItem, Vec<&CheckItem>)> {
    let place = |name: &SharedString| checks.iter().position(|check| check.name == *name);
    let parent = |at: usize| place(checks[at].group.as_ref()?).filter(|up| *up != at);
    let top = |at: usize| {
        let mut seen = vec![at];
        let mut up = parent(at)?;
        while !seen.contains(&up) {
            seen.push(up);
            match parent(up) {
                Some(next) => up = next,
                None => return Some(up),
            }
        }
        None
    };
    let homes: Vec<_> = (0..checks.len()).map(top).collect();
    let under = |home: usize| {
        let children = checks.iter().zip(&homes).filter(|(_, own)| **own == Some(home));
        children.map(|(check, _)| check).collect()
    };
    let tops = (0..checks.len()).filter(|at| homes[*at].is_none());
    tops.map(|at| (&checks[at], under(at))).collect()
}

/// The worst verdict among some checks, `Ok` for none.
pub fn worst_verdict<'a>(checks: impl IntoIterator<Item = &'a CheckItem>) -> CheckVerdict {
    checks.into_iter().map(CheckItem::verdict).max().unwrap_or_default()
}

/// A check's dot, name, finding and hint.
fn line(check: &CheckItem, verdict: CheckVerdict, t: &Tokens) -> gpui::Div {
    let small = |words: SharedString, ink: &str| div().text_role(t, TextRole::Xs).text_color(t.color(ink)).child(words);
    row()
        .w_full()
        .items_start()
        .gap(px(10.0))
        .px(px(12.0))
        .child(dot(px(8.0), verdict.color().color(t)).flex_none().mt(px(6.0)))
        .child(
            col()
                .flex_1()
                .min_w_0()
                .child(div().text_role(t, TextRole::Sm).child(check.name.clone()))
                .children(check.detail.clone().map(|words| small(words, "muted-foreground")))
                .children(check.hint.clone().map(|words| small(words, "warning-ink"))),
        )
}

/// A health report. Each check has its result as a dot, the details, and a hint when it needs attention. A check with
/// others below it shows the worst of their results, and opens to show them. A check that is not ok is open at the
/// start.
#[derive(IntoElement)]
pub struct CheckList {
    id: ElementId,
    checks: Vec<CheckItem>,
    label: Option<SharedString>,
}

impl CheckList {
    pub fn new(id: impl Into<ElementId>, checks: impl IntoIterator<Item = CheckItem>) -> Self {
        Self {
            id: id.into(),
            checks: checks.into_iter().collect(),
            label: None,
        }
    }

    /// The name of the list for a screen reader, if no heading names it.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl RenderOnce for CheckList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let mut items = Vec::new();
        for (check, children) in check_tree(&self.checks) {
            let item = col()
                .id((self.id.clone(), check.name.clone()))
                .role(Role::ListItem)
                .min_w_0();
            if children.is_empty() {
                items.push(item.child(line(check, check.verdict, &t).py(px(8.0))));
                continue;
            }
            let verdict = worst_verdict(children.iter().copied().chain([check]));
            let own = ElementId::from((self.id.clone(), format!("{}-head", check.name)));
            let state = window.use_keyed_state((own.clone(), "open"), cx, move |_, _| verdict != CheckVerdict::Ok);
            let open = *state.read(cx);
            let keyboard = focus(own.clone(), window, cx);
            let turned = gpui_base::motion::transition(
                ElementId::from((own.clone(), "turn")),
                if open { 90.0 } else { 0.0 },
                gpui_base::motion::Transition::new(t.duration("motion-fast")),
                window,
                cx,
            );
            let chevron = icons::CHEVRON_RIGHT.size(px(16.0)).turn(turned);
            let hover = t.color("hover");
            let face = line(check, verdict, &t).relative().py(px(8.0)).child(
                div()
                    .flex_none()
                    .mt(px(2.0))
                    .child(chevron.ink(t.color("muted-foreground"))),
            );
            let turn = std::rc::Rc::new(move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                state.update(cx, |open, cx| {
                    *open = !*open;
                    cx.notify();
                })
            });
            let head = press(face, own, Role::Button, check.name.clone(), &keyboard, turn)
                .aria_expanded(open)
                .hover(|el| el.bg(hover))
                // inside the row, whose edges are the list's
                .when(keyboard.visible, |el| {
                    let mut outline = focus_outline(&t);
                    outline.offset = -outline.width;
                    el.child(ring(outline, px(0.0), px(0.0)))
                });
            let under = open.then(|| {
                col()
                    .id((self.id.clone(), format!("{}-under", check.name)))
                    .role(Role::List)
                    .aria_label(check.name.clone())
                    .ml(px(17.0))
                    .border_l_1()
                    .border_color(t.color("border"))
                    .children(children.into_iter().map(|child| {
                        div()
                            .id(child.name.clone())
                            .role(Role::ListItem)
                            .child(line(child, child.verdict, &t).py(px(6.0)))
                    }))
            });
            items.push(item.child(head).children(under));
        }
        col()
            .id(self.id)
            .role(Role::List)
            .when_some(self.label, |list, label| list.aria_label(label))
            .w_full()
            .min_w_0()
            .children(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(name: &'static str, verdict: CheckVerdict, group: Option<&'static str>) -> CheckItem {
        let check = CheckItem::new(name, verdict);
        match group {
            Some(group) => check.group(group),
            None => check,
        }
    }

    fn names(checks: &[CheckItem]) -> Vec<(&str, Vec<&str>)> {
        check_tree(checks)
            .into_iter()
            .map(|(top, under)| {
                (
                    top.name.as_ref(),
                    under.iter().map(|check| check.name.as_ref()).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn a_check_stands_under_the_one_its_group_names() {
        use CheckVerdict::{Fail, Ok, Warn};
        let checks = [
            check("database", Ok, None),
            check("services", Ok, None),
            check("api", Warn, Some("services")),
            check("worker", Ok, Some("services")),
            check("orphan", Fail, Some("nowhere")),
        ];
        assert_eq!(
            names(&checks),
            [
                ("database", vec![]),
                ("services", vec!["api", "worker"]),
                ("orphan", vec![])
            ]
        );
        assert_eq!(worst_verdict(&checks[1..4]), Warn);
        assert_eq!(worst_verdict(&checks), Fail);
        assert_eq!(worst_verdict([]), Ok);
    }

    #[test]
    fn deeper_groups_go_to_the_top_one_and_a_circle_stays_at_the_top() {
        use CheckVerdict::Ok;
        let checks = [
            check("services", Ok, None),
            check("worker", Ok, Some("services")),
            check("queue", Ok, Some("worker")),
            check("api", Ok, Some("scheduler")),
            check("scheduler", Ok, Some("api")),
        ];
        assert_eq!(
            names(&checks),
            [
                ("services", vec!["worker", "queue"]),
                ("api", vec![]),
                ("scheduler", vec![])
            ]
        );
    }
}
