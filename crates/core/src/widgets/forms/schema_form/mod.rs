//! Schema form (sokkel-design `parts/schema-form`): a form that comes from a JSON Schema, with a control for each
//! property. The schema also checks the value.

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

/// The layout of the fields in a schema form.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SchemaFormLayout {
    /// The rows of a form. If the form is wide enough, a row has two short fields.
    #[default]
    Grid,
    /// The compact rows of an inspector. Each nested object is a section that folds.
    Inline,
}

/// The data for an app's own control: the place of the field, its value and the function that changes it.
pub struct SchemaField {
    /// The place in the value, as a JSON Pointer.
    pub at: String,
    /// The schema of the field, after its references are followed.
    pub schema: Value,
    pub value: Option<Value>,
    pub label: SharedString,
    pub invalid: bool,
    pub read_only: bool,
    /// Sets a value, or removes it. The form itself detects when the user leaves the control.
    pub set: Set,
}

type Set = Rc<dyn Fn(Option<Value>, &mut Window, &mut App)>;

/// An app's own control, with an optional note after the label and an optional line below.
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

/// The fields from the schema of a [`SchemaFormState`], in the order of the schema.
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

    /// How the grid marks its required fields. The inline layout always uses the star.
    pub fn required_mark(mut self, mark: RequiredMark) -> Self {
        self.required_mark = mark;
        self
    }

    /// Shows the default of a field below it, as the value that applies if the field is empty.
    pub fn fallbacks(mut self) -> Self {
        self.fallbacks = true;
        self
    }

    /// Puts the fields that are not required and have no value at the start behind one disclosure. It opens
    /// automatically when one of them has an issue to show.
    pub fn fold(mut self) -> Self {
        self.fold = true;
        self
    }

    /// Adds a grip to the rows of a list of records, so that the user can drag them.
    pub fn drags(mut self) -> Self {
        self.drags = true;
        self
    }

    /// The things that a `reference` widget can refer to, limited to its `x-accept` kinds.
    pub fn references(mut self, source: SearchSource<Reference>) -> Self {
        self.references = Some(source);
        self
    }

    /// The app's own control for a field, or `None` for the control of the form. It has priority over all the others.
    pub fn field(
        mut self,
        own: impl Fn(&SchemaField, &mut Window, &mut App) -> Option<SchemaFieldParts> + 'static,
    ) -> Self {
        self.own = Some(Rc::new(own));
        self
    }

    /// The area that the form scrolls in. A strip along its edge marks the place of each issue. A field that gets the
    /// focus scrolls into view.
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

/// The number of issues that the form shows now, for its footer beside the button. It leads to each issue.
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
