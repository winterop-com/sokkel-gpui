//! Schema form (sokkel-design `parts/schema-form`): a form drawn from a JSON Schema and checked
//! against it, a control for each property.

mod control;
mod draw;
mod issues;
mod map;
mod marks;
mod read;
mod state;
mod text;

use std::rc::Rc;

use gpui::{AnyElement, App, Entity, ScrollHandle, SharedString, Window, prelude::*, px};
use serde_json::Value;

pub use self::issues::schema_issues;
pub use self::read::initial_value;
pub use self::state::{SchemaFormEvent, SchemaFormState};
use crate::{Banner, BannerTone, IssueCount, IssueTone, Reference, RequiredMark, SearchSource, col, focus};

/// How a schema form lays out its fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SchemaFormLayout {
    /// A form's rows, short fields two to a row once it is wide enough.
    #[default]
    Grid,
    /// An inspector's compact rows, each nested object a section that folds.
    Inline,
}

/// What an app's own control for a field is given: where it is, what it holds and how to change it.
pub struct SchemaField {
    /// Its place in the value, a JSON Pointer.
    pub at: String,
    /// The field's schema, its references followed.
    pub schema: Value,
    pub value: Option<Value>,
    pub label: SharedString,
    pub invalid: bool,
    pub read_only: bool,
    /// Puts a value in, or takes it out; leaving the control is heard by the form.
    pub set: Set,
}

type Set = Rc<dyn Fn(Option<Value>, &mut Window, &mut App)>;

/// An app's own control, and what may stand with it: a note after the label, a line below.
pub struct SchemaFieldParts {
    pub control: AnyElement,
    pub note: Option<SharedString>,
    pub below: Option<AnyElement>,
}

impl SchemaFieldParts {
    pub fn new(control: impl IntoElement) -> Self {
        Self {
            control: control.into_any_element(),
            note: None,
            below: None,
        }
    }

    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub fn below(mut self, below: impl IntoElement) -> Self {
        self.below = Some(below.into_any_element());
        self
    }
}

type Own = Rc<dyn Fn(&SchemaField, &mut Window, &mut App) -> Option<SchemaFieldParts>>;

/// The fields of a [`SchemaFormState`]'s schema, in its order.
#[derive(IntoElement)]
pub struct SchemaForm {
    form: Entity<SchemaFormState>,
    layout: SchemaFormLayout,
    required_mark: RequiredMark,
    fallbacks: bool,
    fold: bool,
    drags: bool,
    references: Option<SearchSource<Reference>>,
    own: Option<Own>,
    scroll: Option<ScrollHandle>,
}

impl SchemaForm {
    pub fn new(form: &Entity<SchemaFormState>) -> Self {
        Self {
            form: form.clone(),
            layout: SchemaFormLayout::default(),
            required_mark: RequiredMark::default(),
            fallbacks: false,
            fold: false,
            drags: false,
            references: None,
            own: None,
            scroll: None,
        }
    }

    pub fn layout(mut self, layout: SchemaFormLayout) -> Self {
        self.layout = layout;
        self
    }

    /// How the grid marks its required fields; a row's always has the star.
    pub fn required_mark(mut self, mark: RequiredMark) -> Self {
        self.required_mark = mark;
        self
    }

    /// Says a field's default under it, as what applies when it is left empty.
    pub fn fallbacks(mut self) -> Self {
        self.fallbacks = true;
        self
    }

    /// The fields neither required nor set at the start wait behind one disclosure, which opens by
    /// itself when one of them has an issue to show.
    pub fn fold(mut self) -> Self {
        self.fold = true;
        self
    }

    /// The rows of a list of records have a grip to drag them by.
    pub fn drags(mut self) -> Self {
        self.drags = true;
        self
    }

    /// What a `reference` widget can point at, narrowed to its `x-accept` kinds.
    pub fn references(mut self, source: SearchSource<Reference>) -> Self {
        self.references = Some(source);
        self
    }

    /// The app's own control for a field, or none for the form's; it comes before every other.
    pub fn field(
        mut self,
        own: impl Fn(&SchemaField, &mut Window, &mut App) -> Option<SchemaFieldParts> + 'static,
    ) -> Self {
        self.own = Some(Rc::new(own));
        self
    }

    /// The area the form scrolls in: a strip along its edge marks where each issue sits, and a
    /// field gone to is brought into view.
    pub fn scrolls_in(mut self, scroll: &ScrollHandle) -> Self {
        self.scroll = Some(scroll.clone());
        self
    }
}

impl RenderOnce for SchemaForm {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let inline = self.layout == SchemaFormLayout::Inline;
        let (schema, shown) = {
            let form = self.form.read(cx);
            (form.schema().clone(), form.shown(cx))
        };
        let whole = shown.iter().find(|(at, _)| at.is_empty());
        let banners: Vec<_> = whole
            .into_iter()
            .flat_map(|(_, issues)| issues.iter().enumerate())
            .map(|(i, issue)| {
                let words = match &issue.detail {
                    Some(detail) => format!("{}\n{detail}", issue.text).into(),
                    None => issue.text.clone(),
                };
                Banner::new(("whole", i), words).tone(match issue.tone {
                    IssueTone::Critical => BannerTone::Critical,
                    IssueTone::Warning => BannerTone::Warning,
                })
            })
            .collect();
        let draw = draw::Draw {
            root: schema.clone(),
            form: self.form.clone(),
            inline,
            required_mark: self.required_mark,
            fallbacks: self.fallbacks,
            drags: self.drags,
            references: self.references,
            own: self.own,
            measured: self.scroll.is_some(),
            shown: shown.into(),
            following: Default::default(),
            unset: Default::default(),
        };
        // where the count and a refused submit lead when the value as a whole is wrong
        let handle = focus(("schema-form-whole", self.form.entity_id()), window, cx).handle;
        let whole = (!banners.is_empty()).then(|| {
            let bounds = self.form.update(cx, |form, _| {
                form.keep_banner(Some(&handle));
                form.boxes.entry(String::new()).or_default().clone()
            });
            col()
                .relative()
                .w_full()
                .gap(px(if inline { 8.0 } else { 16.0 }))
                .track_focus(&handle)
                .child(
                    gpui::canvas(move |now, _, _| bounds.set(now), |_, _, _, _| {})
                        .absolute()
                        .inset_0(),
                )
                .children(banners)
        });
        if whole.is_none() {
            self.form.update(cx, |form, _| form.keep_banner(None));
        }
        let fields = draw.form(&schema, self.fold, window, cx);
        if self.form.read(cx).going() {
            let (form, scroll) = (self.form.clone(), self.scroll.clone());
            window.defer(cx, move |window, cx| {
                form.update(cx, |form, cx| form.arrive(scroll.as_ref(), window, cx));
            });
        }
        let marks = self.scroll.map(|scroll| marks::IssueMarks {
            form: self.form.clone(),
            scroll,
        });
        col()
            .id(("schema-form", self.form.entity_id()))
            .relative()
            .w_full()
            .min_w_0()
            .gap(px(if inline { 8.0 } else { 16.0 }))
            .children(whole)
            .child(fields)
            .children(marks)
    }
}

/// How many shown issues the form has, for its footer beside the verb; it leads to each.
#[derive(IntoElement)]
pub struct SchemaIssueCount {
    form: Entity<SchemaFormState>,
}

impl SchemaIssueCount {
    pub fn new(form: &Entity<SchemaFormState>) -> Self {
        Self { form: form.clone() }
    }
}

impl RenderOnce for SchemaIssueCount {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        IssueCount::of(("schema-issues", self.form.entity_id()), self.form.read(cx).entries(cx))
    }
}
