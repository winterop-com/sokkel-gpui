//! Series scope dialog (sokkel-design `parts/series-scope-dialog`): asks which events of a repeating event a change
//! applies to.

use std::rc::Rc;

use gpui::{App, ElementId, IntoElement, KeyDownEvent, SharedString, Window, div, prelude::*};

use crate::{ChoiceList, ChoiceOption, Dialog, DialogClose, DialogConfirm, DialogWidth, phrase, word};

/// The events of a repeating event that a change applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeriesScope {
    This,
    Following,
    All,
}

impl SeriesScope {
    pub const ALL: [Self; 3] = [Self::This, Self::Following, Self::All];

    fn name(self) -> &'static str {
        match self {
            Self::This => "this",
            Self::Following => "following",
            Self::All => "all",
        }
    }
}

/// The action on the event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SeriesAction {
    #[default]
    Change,
    Delete,
}

type Selects = Rc<dyn Fn(&SeriesScope, &mut Window, &mut App)>;
type Closes = Rc<dyn Fn(&DialogClose, &mut Window, &mut App)>;

/// The dialog. Draw it only while the question is open. Each time it opens, it starts from its first scope again.
#[derive(IntoElement)]
pub struct SeriesScopeDialog {
    id: ElementId,
    event: SharedString,
    action: SeriesAction,
    scopes: Vec<SeriesScope>,
    default: Option<SeriesScope>,
    select: Option<Selects>,
    close: Option<Closes>,
}

impl SeriesScopeDialog {
    /// `event` is the title of the event.
    pub fn new(id: impl Into<ElementId>, action: SeriesAction, event: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            event: event.into(),
            action,
            scopes: SeriesScope::ALL.to_vec(),
            default: None,
            select: None,
            close: None,
        }
    }

    /// The scopes that the user can choose, in this order.
    pub fn scopes(mut self, scopes: impl IntoIterator<Item = SeriesScope>) -> Self {
        self.scopes = scopes.into_iter().collect();
        self
    }

    /// The scope that is chosen when the dialog opens. The default is the first one.
    pub fn default_scope(mut self, scope: SeriesScope) -> Self {
        self.default = Some(scope);
        self
    }

    /// Called with the scope when the user confirms the change or the delete.
    pub fn on_select(mut self, select: impl Fn(&SeriesScope, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }

    /// Called when the dialog closes without a change.
    pub fn on_close(mut self, close: impl Fn(&DialogClose, &mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(close));
        self
    }
}

impl RenderOnce for SeriesScopeDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            event,
            action,
            scopes,
            default,
            select,
            close,
        } = self;
        let first = default
            .filter(|scope| scopes.contains(scope))
            .or(scopes.first().copied())
            .unwrap_or(SeriesScope::This);
        let chosen = window.use_keyed_state((id.clone(), "scope"), cx, |_, _| first);
        let scope = *chosen.read(cx);
        let confirms: Selects = select.unwrap_or_else(|| Rc::new(|_, _, _| {}));
        let deletes = action == SeriesAction::Delete;
        let verb = if deletes { "delete" } else { "change" };
        let question = word(cx, "seriesScopeDialog.question");
        let confirm = {
            let confirms = confirms.clone();
            let words = word(cx, &format!("seriesScopeDialog.{verb}"));
            DialogConfirm::new(words, move |_, window, cx| confirms(&scope, window, cx))
        };
        let choices = scopes
            .iter()
            .map(|scope| ChoiceOption::new(scope.name(), word(cx, &format!("seriesScopeDialog.{}", scope.name()))));
        let list = ChoiceList::new((id.clone(), "scopes"), question.clone(), choices)
            .value(SharedString::from(scope.name()))
            .on_change(move |value, _, cx| {
                if let Some(scope) = SeriesScope::ALL
                    .into_iter()
                    .find(|scope| scope.name() == value.as_ref())
                {
                    chosen.update(cx, |chosen, cx| {
                        *chosen = scope;
                        cx.notify();
                    });
                }
            });
        let title = phrase(
            cx,
            "seriesScopeDialog.title",
            &[("action", verb.into()), ("event", event.into())],
        );
        Dialog::new(id, title)
            .description(question)
            .width(DialogWidth::Sm)
            .fit_on_phone()
            .confirm(if deletes { confirm.destructive() } else { confirm })
            .when_some(close, |dialog, close| {
                dialog.on_close(move |why, window, cx| close(why, window, cx))
            })
            // Enter on a choice makes a change, as Save does; a delete waits for a press on Delete
            .child(div().w_full().child(list).when(!deletes, |el| {
                el.capture_key_down(move |event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "enter" && !event.keystroke.modifiers.modified() {
                        cx.stop_propagation();
                        confirms(&scope, window, cx);
                    }
                })
            }))
    }
}
