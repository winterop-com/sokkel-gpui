//! The app's state: the server it makes believe it has, the version that runs, and what the page
//! shown holds while it is open.

use std::rc::{Rc, Weak};
use std::time::Duration;

use gpui::{App, Context, Entity, SharedString, Window, prelude::*};
use serde::{Deserialize, Serialize};
use sokkel_gpui::plugins::register_plugins;
use sokkel_gpui::{
    CodeEditorEvent, CodeEditorState, InputEvent, InputState, TextareaState, Toast, ToastKind, set_statuses,
};
use sokkel_gpui_dhis2::dhis2_plugin;
use tidevann_shared::backend::{Collection, LATENCY};
use tidevann_shared::{Demo, Frame};

use crate::data::check::CheckContext;
use crate::data::expression::Language;
use crate::data::program::{ProgramRule, rule_seed};
use crate::data::server::{Indicator, ValidationRule, indicator_seed, rules_seed};
use crate::data::versions::{LATEST, Version, names_of, version_named};
use crate::pages::indicator::{IndicatorEditor, Worked};
use crate::pages::org_units::Hierarchy;
use crate::pages::program_rules::ProgramPage;
use crate::pages::validation_rule::RuleEditor;
use crate::ui::{Memo, Reader, Reading, statuses};

/// What the rail, the palette and the window call it.
pub const NAME: &str = "DHIS2 Workbench";

pub type Hand = tidevann_shared::Hand<Workbench>;

pub struct Workbench {
    pub frame: Frame,
    /// The version the simulated server runs, which every check and every editor reads.
    pub version: Version,
    pub indicators: Collection<Indicator>,
    pub validation_rules: Collection<ValidationRule>,
    pub program_rules: Collection<ProgramRule>,
    pub reader: Reader,
    /// Indicators worked out, by their expressions, type, unit and month.
    pub worked: Memo<(String, String, &'static str, String, String), Worked>,
    /// How many violations a rule has over every site and month, by all it is run with.
    pub violations: Memo<[String; 5], usize>,
    pub open: Open,
    /// A new row is on its way.
    making: bool,
    /// Goes with the app when the demo is reset, and with it what the old server still answers.
    alive: Rc<()>,
}

/// What the page shown holds, made when it opens and dropped when it is left.
pub enum Open {
    None,
    Listing(Listing),
    Indicator(Box<IndicatorEditor>),
    Rule(Box<RuleEditor>),
    Program(Box<ProgramPage>),
    Hierarchy(Hierarchy),
}

/// What keeps the rows of a page's table: the words searched for and the filters' choices.
pub struct Listing {
    page: &'static str,
    pub search: Entity<InputState>,
    pub filters: [Vec<SharedString>; 2],
}

/// What is kept for the next start.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    version: Option<String>,
    indicators: Option<Vec<Indicator>>,
    validation_rules: Option<Vec<ValidationRule>>,
    program_rules: Option<Vec<ProgramRule>>,
}

impl Demo for Workbench {
    const NAME: &'static str = "dhis2";
    const THEMES: &'static [&'static str] = &["tidevann", "indigo", "paper", "contrast", "steel"];
    type Kept = Kept;

    fn title() -> String {
        NAME.to_owned()
    }

    fn init(cx: &mut App) {
        set_statuses(cx, statuses());
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut app = Self {
            frame: Frame::new("appearance", window, cx),
            version: LATEST,
            indicators: Collection::new("indicator", indicator_seed()),
            validation_rules: Collection::new("validation rule", rules_seed()),
            program_rules: Collection::new("program rule", rule_seed()),
            reader: Reader::default(),
            worked: Memo::default(),
            violations: Memo::default(),
            open: Open::None,
            making: false,
            alive: Rc::new(()),
        };
        app.run_as(LATEST, cx);
        app
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        Kept {
            version: Some(self.version.to_owned()),
            indicators: self.indicators.kept(),
            validation_rules: self.validation_rules.kept(),
            program_rules: self.program_rules.kept(),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, cx: &mut Context<Self>) {
        self.indicators.restore(kept.indicators);
        self.validation_rules.restore(kept.validation_rules);
        self.program_rules.restore(kept.program_rules);
        self.run_as(version_named(&kept.version.unwrap_or_default()), cx);
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        if section == "server" {
            self.run_as(LATEST, cx);
        }
    }
}

/// Where the address leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Indicators,
    Indicator(String),
    ValidationRules,
    ValidationRule(String),
    /// The program's rules, one of them shown.
    ProgramRules(Option<String>),
    /// The data elements, one of them open.
    DataElements(Option<String>),
    OrgUnits(Option<String>),
    Functions,
    Missing,
}

impl Workbench {
    pub fn place(&self) -> Place {
        let second = self.frame.path.get(1).cloned();
        match self.frame.page() {
            "" | "indicators" => second.map_or(Place::Indicators, Place::Indicator),
            "validation-rules" => second.map_or(Place::ValidationRules, Place::ValidationRule),
            "program-rules" => Place::ProgramRules(second),
            "data-elements" => Place::DataElements(second),
            "org-units" => Place::OrgUnits(second),
            "functions" => Place::Functions,
            _ => Place::Missing,
        }
    }

    /// Has the server run another version: the plugin learns the names it knows, and every open
    /// editor takes them.
    pub fn run_as(&mut self, version: Version, cx: &mut Context<Self>) {
        self.version = version;
        self.reader.clear();
        register_plugins(cx, [dhis2_plugin(&names_of(version).plugin())]);
        cx.notify();
    }

    /// An aggregate expression as the server reads it.
    pub fn read(&self, source: &str) -> Rc<Reading> {
        self.reader.read(source, Language::Expression, || CheckContext {
            version: self.version,
            variables: Vec::new(),
            evaluated_variables: Vec::new(),
            indicators: self.indicators.rows().iter().map(|one| one.id.clone()).collect(),
        })
    }

    /// Does something as the server's answer arrives.
    pub fn later(
        &self,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let alive: Weak<()> = Rc::downgrade(&self.alive);
        cx.spawn_in(window, async move |app, cx| {
            cx.background_executor().timer(Duration::from_millis(LATENCY)).await;
            let answered = app.update_in(cx, |app, window, cx| {
                if alive.upgrade().is_some() {
                    then(app, window, cx);
                    cx.notify();
                }
            });
            answered.ok();
        })
        .detach();
    }

    /// Has the server make a row, one at a time.
    pub fn make(
        &mut self,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !std::mem::replace(&mut self.making, true) {
            let made = |app: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                app.making = false;
                then(app, window, cx);
            };
            self.later(made, window, cx);
        }
    }

    pub fn listing(&self) -> Option<&Listing> {
        match &self.open {
            Open::Listing(listing) => Some(listing),
            _ => None,
        }
    }

    /// Makes what the page shown holds, where another page was shown before.
    pub fn arrive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let listed = |page: &'static str, app: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            if app.listing().is_none_or(|listing| listing.page != page) {
                app.open = Open::Listing(Listing {
                    page,
                    search: Frame::input(window, cx),
                    filters: Default::default(),
                });
            }
        };
        match self.place() {
            Place::Indicators => listed("indicators", self, window, cx),
            Place::ValidationRules => listed("validation-rules", self, window, cx),
            Place::DataElements(_) => listed("data-elements", self, window, cx),
            Place::Functions => listed("functions", self, window, cx),
            Place::Indicator(id) => {
                if !matches!(&self.open, Open::Indicator(open) if open.id == id) {
                    let saved = self.indicators.get(&id);
                    self.open = saved.map_or(Open::None, |saved| {
                        Open::Indicator(Box::new(IndicatorEditor::new(saved, window, cx)))
                    });
                }
            }
            Place::ValidationRule(id) => {
                if !matches!(&self.open, Open::Rule(open) if open.id == id) {
                    let saved = self.validation_rules.get(&id);
                    self.open = saved.map_or(Open::None, |saved| {
                        Open::Rule(Box::new(RuleEditor::new(saved, window, cx)))
                    });
                }
            }
            Place::ProgramRules(_) => {
                if !matches!(self.open, Open::Program(_)) {
                    self.open = Open::Program(Box::new(ProgramPage::new(window, cx)));
                }
                self.show_program_rule(window, cx);
            }
            Place::OrgUnits(_) => {
                if !matches!(self.open, Open::Hierarchy(_)) {
                    self.open = Open::Hierarchy(Hierarchy::new(window, cx));
                }
            }
            Place::Missing => self.open = Open::None,
        }
    }

    /// What the foot says, on the pages that report their own state.
    pub fn foot(&self, cx: &App) -> Option<String> {
        match &self.open {
            Open::Indicator(open) => Some(self.indicator_foot(open, cx)),
            Open::Rule(open) => Some(open.foot()),
            Open::Program(open) => self.program_foot(open),
            _ => None,
        }
    }
}

/// A line of text the app hears.
pub fn line(text: &str, window: &mut Window, cx: &mut Context<Workbench>) -> Entity<InputState> {
    let text = SharedString::from(text.to_owned());
    let line = cx.new(|cx| InputState::new(window, cx).default_value(text));
    cx.subscribe(&line, |_, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    })
    .detach();
    line
}

/// A text of several lines the app hears.
pub fn area(text: &str, window: &mut Window, cx: &mut Context<Workbench>) -> Entity<TextareaState> {
    let text = SharedString::from(text.to_owned());
    let area = cx.new(|cx| TextareaState::new(window, cx).default_value(text));
    cx.observe(&area, |_, _, cx| cx.notify()).detach();
    area
}

/// An expression's editor the app hears.
pub fn code(text: &str, window: &mut Window, cx: &mut Context<Workbench>) -> Entity<CodeEditorState> {
    let code = cx.new(|cx| CodeEditorState::new(text.to_owned(), window, cx));
    cx.subscribe(&code, |_, _, event: &CodeEditorEvent, cx| {
        if matches!(event, CodeEditorEvent::Change) {
            cx.notify();
        }
    })
    .detach();
    code
}

pub fn told(toast: Toast, window: &mut Window, cx: &mut App) {
    toast.show(window, cx);
}

pub fn saved(name: String, window: &mut Window, cx: &mut App) {
    let toast = Toast::new("Saved").kind(ToastKind::Success).description(name);
    told(toast, window, cx);
}

pub fn refused(title: &'static str, why: SharedString, window: &mut Window, cx: &mut App) {
    let toast = Toast::new(title).kind(ToastKind::Error).description(why);
    told(toast, window, cx);
}
