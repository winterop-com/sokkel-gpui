//! The order a form asks its questions in: its sections and their questions in a tree, dragged (or
//! moved with Alt and the arrows) into the order every later fill follows.

use gpui::{SharedString, prelude::*};
use sokkel_gpui::{
    ApiLink, Button, ControlSize, PageHeader, PageState, ReadOutcome, Section, ShellPage, Tree, TreeMode, TreeMove,
    TreeNode, icons,
};

use crate::app::{Hand, Records};
use crate::data::backend::{LayoutSection, arranged, layout_of};
use crate::data::forms::{Form, QuestionType, form_of, questions_of};
use crate::parts::{count, failed};

const SECTION: &str = "section:";
const QUESTION: &str = "question:";

/// The layout's page: the order just dragged, held while the server keeps it, so the tree never
/// jumps back between.
pub struct Layout {
    form: String,
    held: Option<Vec<LayoutSection>>,
    busy: bool,
}

impl Layout {
    pub fn new(form: &str) -> Self {
        Self {
            form: form.to_owned(),
            held: None,
            busy: false,
        }
    }
}

fn kind_words(kind: QuestionType) -> &'static str {
    match kind {
        QuestionType::Text => "Text",
        QuestionType::Multiline => "Long text",
        QuestionType::Integer => "Whole number",
        QuestionType::Decimal => "Number",
        QuestionType::Date => "Date",
        QuestionType::Time => "Time",
        QuestionType::YesNo => "Yes or no",
        QuestionType::Choice => "Choice",
        QuestionType::Computed => "Worked out",
    }
}

/// The form in the order it is shown now.
fn shown(app: &Records, id: &str) -> Option<Form> {
    let form = form_of(id)?;
    let held = app.held_by::<Layout>().and_then(|layout| layout.held.as_ref());
    Some(arranged(form, held.or(app.backend.layout_kept(id))))
}

pub fn foot(app: &Records, id: &str) -> Option<String> {
    let form = shown(app, id)?;
    let questions = questions_of(&form).count();
    Some(format!(
        "{} \u{b7} {}",
        count(form.sections.len(), "section"),
        count(questions, "question")
    ))
}

/// The layout with a section or a question let go in a new place, counted without itself.
fn moved(mut sections: Vec<LayoutSection>, to: &TreeMove) -> Vec<LayoutSection> {
    if let Some(id) = to.id.strip_prefix(SECTION) {
        if let Some(from) = sections.iter().position(|section| section.id == id) {
            let section = sections.remove(from);
            sections.insert(to.to.index.min(sections.len()), section);
        }
    } else if let Some(id) = to.id.strip_prefix(QUESTION) {
        for section in &mut sections {
            section.questions.retain(|question| question != id);
        }
        let into = to.to.parent.as_ref().and_then(|parent| parent.strip_prefix(SECTION));
        if let Some(section) = sections.iter_mut().find(|section| Some(section.id.as_str()) == into) {
            let at = to.to.index.min(section.questions.len());
            section.questions.insert(at, id.to_owned());
        }
    }
    sections
}

impl Records {
    fn keep_layout(&mut self, to: &TreeMove, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        let Some(id) = self.held_by::<Layout>().map(|layout| layout.form.clone()) else {
            return;
        };
        let Some(form) = shown(self, &id) else { return };
        let next = moved(layout_of(&form), to);
        if let Some(layout) = self.holds::<Layout>() {
            layout.held = Some(next.clone());
        }
        let (saved, form) = (next.clone(), id.clone());
        self.ask(
            move |backend, _| backend.save_layout(&form, saved),
            move |app, answer, window, cx| {
                // a later move is held until its own answer
                let mine = |layout: &&mut Layout| layout.form == id && layout.held.as_ref() == Some(&next);
                if let Some(layout) = app.holds::<Layout>().filter(mine) {
                    layout.held = None;
                }
                if let Err(why) = answer {
                    failed("The order was not kept", why.to_string()).show(window, cx);
                }
            },
            window,
            cx,
        );
    }

    fn reset_layout(&mut self, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        let Some(layout) = self.holds::<Layout>() else { return };
        layout.busy = true;
        let form = layout.form.clone();
        self.ask(
            move |backend, _| backend.reset_layout(&form),
            |app, answer, window, cx| {
                if let Some(layout) = app.holds::<Layout>() {
                    layout.busy = false;
                }
                match answer {
                    Ok(()) => sokkel_gpui::Toast::new("Back in the form\u{2019}s own order")
                        .kind(sokkel_gpui::ToastKind::Success),
                    Err(why) => failed("Not reset", why.to_string()),
                }
                .show(window, cx);
            },
            window,
            cx,
        );
    }
}

/// The form's sections as branches and their questions as rows, in the order it asks them.
fn nodes(form: &Form) -> Vec<TreeNode> {
    let sections = form.sections.iter().map(|section| {
        let questions = section.questions.iter().map(|question| {
            TreeNode::new(format!("{QUESTION}{}", question.id), question.label)
                .meta(kind_words(question.kind))
                .icon(icons::FILE_TEXT)
        });
        TreeNode::new(format!("{SECTION}{}", section.id), section.title)
            .meta(count(section.questions.len(), "question"))
            .icon(icons::FOLDER)
            .open_icon(icons::FOLDER_OPEN)
            .has_children()
            .children(questions)
    });
    sections.collect()
}

pub fn draw(app: &Records, id: &str, hand: &Hand) -> ShellPage {
    let form = shown(app, id);
    let kept = app.backend.layout_kept(id).is_some();
    let path = format!("forms/{id}");
    let (back, fill) = (path.clone(), path);
    let header = PageHeader::new("header", "Layout")
        .code(id.to_owned())
        .on_back(hand.press(move |app, _, _| app.go_to(&back)))
        .description(
            "The order the form asks its questions in. Drag a question within its section or into another, or a \
             section among the sections; from the keyboard, Alt (Option) and the arrows move the focused row. Every \
             fill of the form follows the order kept here.",
        );
    let Some(form) = form else {
        let why = format!("The server serves no form called {id}.");
        return ShellPage::new()
            .child(header)
            .child(PageState::failed("missing", why).outcome(ReadOutcome::Status(404)));
    };
    let reset = Button::new("reset", "Reset")
        .size(ControlSize::Sm)
        .outline()
        .icon(icons::ROTATE_CCW)
        .busy(app.held_by::<Layout>().is_some_and(|layout| layout.busy))
        .reason((!kept).then(|| "The form is in its own order.".into()))
        .on_click(hand.press(|app, window, cx| app.reset_layout(window, cx)));
    let fill = Button::new("fill", "Fill in")
        .size(ControlSize::Sm)
        .icon(icons::PEN_LINE)
        .on_click(hand.press(move |app, _, _| app.go_to(&fill)));
    let page = ShellPage::new().child(
        header
            .action(ApiLink::new("api", format!("/forms/{id}/layout")))
            .action(reset)
            .action(fill),
    );
    if form.sections.is_empty() {
        let why = "The form is a grid of counts, laid out by its rows and cells; it has no sections to order.";
        return page.child(PageState::failed("grid", why));
    }
    let open: Vec<String> = form
        .sections
        .iter()
        .map(|section| format!("{SECTION}{}", section.id))
        .collect();
    let tree = Tree::new("tree", format!("Layout of {}", form.title), nodes(&form))
        .mode(TreeMode::None)
        .default_open(open)
        .on_move(hand.hear(|app, to: &TreeMove, window, cx| app.keep_layout(to, window, cx)))
        .can_move(|id: &SharedString, into: Option<&SharedString>| {
            if id.starts_with(SECTION) {
                into.is_none()
            } else {
                into.is_some_and(|into| into.starts_with(SECTION))
            }
        });
    page.child(
        Section::new("order", form.title)
            .meta(if kept {
                "Arranged"
            } else {
                "The form\u{2019}s own order"
            })
            .description("Sections in the order they are filled, each with its questions.")
            .flush()
            .child(tree),
    )
}

#[cfg(test)]
mod tests {
    use sokkel_gpui::TreeSpot;

    use super::*;

    #[test]
    fn a_question_moves_into_another_section() {
        let form = form_of("FRM-SITE").expect("a form");
        let spot = |parent: Option<&str>, index| TreeSpot {
            parent: parent.map(|parent| parent.to_owned().into()),
            index,
        };
        let to = |id: &str, to: TreeSpot| TreeMove {
            id: id.to_owned().into(),
            from: spot(None, 0),
            to,
        };
        let next = moved(layout_of(form), &to("question:ph", spot(Some("section:check"), 1)));
        assert_eq!(next[1].questions[..3], ["access", "ph", "weather"]);
        assert!(!next[0].questions.contains(&"ph".to_owned()));
        let next = moved(next, &to("section:notes", spot(None, 0)));
        assert_eq!(next[0].id, "notes");
        // every question is still asked
        let whole = arranged(form, Some(&next));
        assert_eq!(questions_of(&whole).count(), questions_of(form).count());
    }
}
