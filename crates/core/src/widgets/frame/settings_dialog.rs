//! Settings dialog (sokkel-design `parts/settings-dialog`): the preferences of an app, on top of the page where the
//! user opened them. It has sections, with a search in all the settings. Draw it only while it is open. [`Panes`] does
//! the layout of its content, as for a settings page.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, Entity, FocusHandle, Focusable as _, Role, SharedString, Size, Subscription, Window,
    div, prelude::*, px,
};
use gpui_base::input::InputEvent;

use crate::widgets::values::Change;

use super::{SearchField, SettingCard, SettingLayout, SettingRow, pressable};
use crate::widgets::dialog::{Close, DialogState, backdrop, closing, on_top};
use crate::{
    Button, ConfirmDialog, DialogClose, DialogConfirm, Icon, IconButton, InputState, Layer, Outline, PaintExt, TextExt,
    TextRole, Tokens, col, icons, over_window, phrase, probe, prose, ring, row, scroll_area, spoken, tokens, word,
};

/// One setting: its words, which the search reads, and its control. Put it in a section, or draw it alone with
/// [`Setting::row`].
#[derive(IntoElement)]
pub struct Setting {
    title: SharedString,
    description: Option<SharedString>,
    note: Option<AnyElement>,
    keywords: Vec<SharedString>,
    layout: SettingLayout,
    error: Option<SharedString>,
    control: AnyElement,
}

impl Setting {
    pub fn new(title: impl Into<SharedString>, control: impl IntoElement) -> Self {
        Self {
            title: title.into(),
            description: None,
            note: None,
            keywords: Vec::new(),
            layout: SettingLayout::Auto,
            error: None,
            control: control.into_any_element(),
        }
    }

    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// A note at the bottom: what the setting needs, or what it changes in other places.
    pub fn note(mut self, words: impl Into<SharedString>) -> Self {
        self.note = Some(prose(words.into()).into_any_element());
        self
    }

    /// A note that is a component of its own, such as a sentence with links.
    pub fn note_element(mut self, note: impl IntoElement) -> Self {
        self.note = Some(note.into_any_element());
        self
    }

    /// More words for the search, which never show: "dark" for the scheme.
    pub fn keywords(mut self, words: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.keywords = words.into_iter().map(Into::into).collect();
        self
    }

    pub fn layout(mut self, layout: SettingLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Why the setting does not work now, below its words.
    pub fn error(mut self, words: impl Into<Option<SharedString>>) -> Self {
        self.error = words.into();
        self
    }

    /// The row of the setting, to draw outside a section.
    pub fn row(self, id: impl Into<ElementId>) -> SettingRow {
        SettingRow::new(id, self.title)
            .description(self.description)
            .note_element(self.note)
            .error(self.error)
            .layout(self.layout)
            .control(self.control)
    }
}

/// Known by its title, so two of one title are drawn with [`Setting::row`].
impl From<Setting> for SettingRow {
    fn from(setting: Setting) -> Self {
        let id = ElementId::from((ElementId::from("setting"), setting.title.clone()));
        setting.row(id)
    }
}

impl RenderOnce for Setting {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        SettingRow::from(self)
    }
}

pub struct SettingsSection {
    id: SharedString,
    label: SharedString,
    icon: Option<Icon>,
    heading: Option<SharedString>,
    lead: Option<AnyElement>,
    foot: Option<AnyElement>,
    settings: Vec<Setting>,
    parts: Vec<(SharedString, Vec<Setting>)>,
    reset: bool,
}

impl SettingsSection {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        settings: impl IntoIterator<Item = Setting>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            heading: None,
            lead: None,
            foot: None,
            settings: settings.into_iter().collect(),
            parts: Vec::new(),
            reset: true,
        }
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// The heading above its rows, if the label is too short for this.
    pub fn heading(mut self, heading: impl Into<SharedString>) -> Self {
        self.heading = Some(heading.into());
        self
    }

    /// Content between the heading and the rows: the purpose of the section.
    pub fn lead(mut self, lead: impl IntoElement) -> Self {
        self.lead = Some(lead.into_any_element());
        self
    }

    /// Content below the rows: a refusal, or the other places where these settings apply.
    pub fn foot(mut self, foot: impl IntoElement) -> Self {
        self.foot = Some(foot.into_any_element());
        self
    }

    /// Adds more settings under a title of their own, after the settings of the section. You can call it again for
    /// each part. A part without settings does not show.
    pub fn part(mut self, title: impl Into<SharedString>, settings: impl IntoIterator<Item = Setting>) -> Self {
        self.parts.push((title.into(), settings.into_iter().collect()));
        self
    }

    /// Nothing in this section has a default to go back to.
    pub fn no_reset(mut self) -> Self {
        self.reset = false;
        self
    }

    /// Keeps the settings that hold every word searched for; whether any is left.
    fn narrow(&mut self, words: &[String]) -> bool {
        let own = format!("{}\n{}", self.label, self.heading.as_deref().unwrap_or_default());
        let keep = |settings: &mut Vec<Setting>, part: &str| {
            settings.retain(|setting| {
                let text = format!(
                    "{own}\n{part}\n{}\n{}\n{}",
                    setting.title,
                    setting.description.as_deref().unwrap_or_default(),
                    setting.keywords.join("\n"),
                )
                .to_lowercase();
                words.iter().all(|word| text.contains(word))
            });
            !settings.is_empty()
        };
        let own_left = keep(&mut self.settings, "");
        self.parts.retain_mut(|(title, settings)| keep(settings, title));
        own_left || !self.parts.is_empty()
    }
}

pub struct SettingsGroup {
    title: Option<SharedString>,
    sections: Vec<SettingsSection>,
}

impl SettingsGroup {
    pub fn new(title: impl Into<Option<SharedString>>, sections: impl IntoIterator<Item = SettingsSection>) -> Self {
        Self {
            title: title.into(),
            sections: sections.into_iter().collect(),
        }
    }
}

/// The groups a search leaves, those with nothing left dropped.
fn narrowed(groups: Vec<SettingsGroup>, search: &str) -> Vec<SettingsGroup> {
    let words: Vec<String> = search.to_lowercase().split_whitespace().map(str::to_owned).collect();
    if words.is_empty() {
        return groups;
    }
    groups
        .into_iter()
        .filter_map(|mut group| {
            group.sections.retain_mut(|section| section.narrow(&words));
            (!group.sections.is_empty()).then_some(group)
        })
        .collect()
}

/// The settings that Reset to defaults changes back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResetScope {
    /// The section that shows now.
    #[default]
    Section,
    All,
}

type Reset = Change<Option<SharedString>>;

/// What a settings dialog and a settings page share: the sections, the search and the reset.
pub(super) struct Panes {
    pub(super) groups: Vec<SettingsGroup>,
    pub(super) value: Option<SharedString>,
    pub(super) default_value: Option<SharedString>,
    pub(super) change: Option<Change<SharedString>>,
    pub(super) search: Option<Entity<InputState>>,
    pub(super) into: bool,
    pub(super) footer: Option<SharedString>,
    pub(super) reset: Option<Reset>,
    pub(super) scope: ResetScope,
}

impl Panes {
    pub(super) fn new(groups: impl IntoIterator<Item = SettingsGroup>) -> Self {
        Self {
            groups: groups.into_iter().collect(),
            value: None,
            default_value: None,
            change: None,
            search: None,
            into: false,
            footer: None,
            reset: None,
            scope: ResetScope::Section,
        }
    }
}

/// The options a settings dialog and a settings page both take, in the one impl of each.
macro_rules! pane_options {
    () => {
        /// The section shown, by its id, held by the app; without it this holds its own.
        pub fn value(mut self, id: impl Into<Option<SharedString>>) -> Self {
            self.panes.value = id.into();
            self
        }

        /// The section shown at the start, else the first.
        pub fn default_value(mut self, id: impl Into<SharedString>) -> Self {
            self.panes.default_value = Some(id.into());
            self
        }

        pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
            self.panes.change = Some(Rc::new(change));
            self
        }

        /// The app's own search text; one is kept here without this.
        pub fn search(mut self, search: &Entity<InputState>) -> Self {
            self.panes.search = Some(search.clone());
            self
        }

        /// Opens in its section where there is no room for the list beside it, not in the list.
        pub fn starts_in_section(mut self) -> Self {
            self.panes.into = true;
            self
        }

        /// What the footer says, in place of that changes are saved as they are made.
        pub fn footer(mut self, words: impl Into<SharedString>) -> Self {
            self.panes.footer = Some(words.into());
            self
        }

        /// Adds Reset to defaults, which asks once more; it hears the section, or none for every one.
        pub fn on_reset(mut self, reset: impl Fn(&Option<SharedString>, &mut Window, &mut App) + 'static) -> Self {
            self.panes.reset = Some(Rc::new(reset));
            self
        }

        pub fn reset_scope(mut self, scope: ResetScope) -> Self {
            self.panes.scope = scope;
            self
        }
    };
}
pub(super) use pane_options;

#[derive(IntoElement)]
pub struct SettingsDialog {
    id: ElementId,
    close: Close,
    panes: Panes,
}

impl SettingsDialog {
    pub fn new(id: impl Into<ElementId>, groups: impl IntoIterator<Item = SettingsGroup>) -> Self {
        Self {
            id: id.into(),
            close: Rc::new(|_, _, _| {}),
            panes: Panes::new(groups),
        }
    }

    /// Called when the dialog asks to close. The app must then stop drawing it.
    pub fn on_close(mut self, close: impl Fn(&DialogClose, &mut Window, &mut App) + 'static) -> Self {
        self.close = Rc::new(close);
        self
    }

    pane_options!();
}

/// What the panes keep themselves while they are drawn.
pub(super) struct Own {
    active: Option<SharedString>,
    search: Entity<InputState>,
    /// Without room for both: a section is shown, not the list.
    inside: bool,
    asking: bool,
    settled: bool,
    _typed: Subscription,
}

/// The panes' pieces, for the box or the page to put in place.
pub(super) struct Laid {
    /// The way back to the list, where a section is shown in its place.
    pub inside: Option<IconButton>,
    pub column: Option<AnyElement>,
    pub pane: Option<AnyElement>,
    pub reset: Option<Button>,
    pub note: SharedString,
    pub asking: Option<ConfirmDialog>,
}

impl Panes {
    pub(super) fn own(&self, id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<Own> {
        let (given, into, first) = (self.search.clone(), self.into, self.default_value.clone());
        window.use_keyed_state((id.clone(), "own"), cx, |window, cx| {
            let search = given.unwrap_or_else(|| cx.new(|cx| InputState::new(window, cx)));
            let typed = cx.subscribe(&search, |_: &mut Own, _, _: &InputEvent, cx| cx.notify());
            Own {
                active: first,
                search,
                inside: into,
                asking: false,
                settled: false,
                _typed: typed,
            }
        })
    }

    /// `narrow` has room for the list or a section, not both; `card` gathers a section's rows.
    pub(super) fn lay(
        self,
        own: &Entity<Own>,
        narrow: bool,
        card: bool,
        t: &Rc<Tokens>,
        window: &mut Window,
        cx: &mut App,
    ) -> Laid {
        let (search, inside, asking, kept) = {
            let own = own.read(cx);
            (own.search.clone(), own.inside, own.asking, own.active.clone())
        };
        let groups = narrowed(self.groups, &search.read(cx).value());
        let active = self.value.clone().or(kept);
        let sections = || groups.iter().flat_map(|group| &group.sections);
        let shown = sections()
            .find(|section| Some(&section.id) == active.as_ref())
            .or_else(|| sections().next())
            .map(|section| (section.id.clone(), section.label.clone(), section.reset));
        let inside = inside && narrow;

        let choose = {
            let (own, held, change) = (own.clone(), self.value.is_some(), self.change);
            Rc::new(move |id: &SharedString, window: &mut Window, cx: &mut App| {
                own.update(cx, |own, cx| {
                    own.inside = true;
                    if !held {
                        own.active = Some(id.clone());
                    }
                    cx.notify();
                });
                if let Some(change) = &change {
                    change(id, window, cx);
                }
            })
        };
        let shown_id = shown.as_ref().map(|(id, ..)| id.clone());
        let entries = groups
            .iter()
            .map(|group| Entries {
                title: group.title.clone(),
                rows: group
                    .sections
                    .iter()
                    .map(|section| (section.id.clone(), section.label.clone(), section.icon))
                    .collect(),
            })
            .collect();
        let column = (!inside).then(|| column(&search, entries, shown_id.clone(), choose, narrow, t, window, cx));
        let section = groups
            .into_iter()
            .flat_map(|group| group.sections)
            .find(|section| Some(&section.id) == shown_id.as_ref());
        let pane = (!narrow || inside).then(|| pane(section, narrow, card, t, window, cx));

        let scope = self.scope;
        let resets = match scope {
            ResetScope::All => true,
            ResetScope::Section => shown.as_ref().is_some_and(|(_, _, resets)| *resets) && (!narrow || inside),
        };
        let (out, ask) = (own.clone(), own.clone());
        let reset = (self.reset.is_some() && resets).then(|| {
            Button::new("reset", word(cx, "settings.reset"))
                .ghost()
                .on_click(move |_, _, cx| {
                    ask.update(cx, |own, cx| {
                        own.asking = true;
                        cx.notify();
                    })
                })
        });
        Laid {
            inside: inside.then(|| {
                IconButton::new("back", icons::ARROW_LEFT, word(cx, "settingsDialog.back")).on_click(move |_, _, cx| {
                    out.update(cx, |own, cx| {
                        own.inside = false;
                        cx.notify();
                    })
                })
            }),
            column,
            pane,
            reset,
            note: self.footer.unwrap_or_else(|| word(cx, "settings.saved")),
            asking: self.reset.filter(|_| asking).zip(shown).map(|(reset, (id, label, _))| {
                confirm(
                    own.clone(),
                    reset,
                    (scope == ResetScope::Section).then_some((id, label)),
                    cx,
                )
            }),
        }
    }
}

impl RenderOnce for SettingsDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state((self.id.clone(), "dialog"), cx, DialogState::new);
        let own = self.panes.own(&self.id, window, cx);
        over_window(Layer::Dialog, move |room, window, cx| {
            window.with_id(self.id.clone(), |window| self.draw(state, own, room, window, cx))
        })
    }
}

impl SettingsDialog {
    fn draw(
        self,
        state: Entity<DialogState>,
        own: Entity<Own>,
        room: Size<gpui::Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("settings-dialog.base.{state}.{piece}"));
        let trap = state.read(cx).focus.clone();
        let search = own.read(cx).search.clone();
        settle(&own, &trap, &search, t.phone, window, cx);
        let laid = self.panes.lay(&own, t.phone, false, &t, window, cx);

        let rule = |piece: &str| paint("rest", piece).rule.unwrap_or_else(|| t.color("border"));
        let (shut, done) = (
            closing(&self.close, DialogClose::Cancel),
            closing(&self.close, DialogClose::Done),
        );
        let title = word(cx, "settings.title");
        let head = row()
            .flex_none()
            .h(px(48.0))
            .gap(px(4.0))
            .pl(px(if laid.inside.is_some() { 8.0 } else { 16.0 }))
            .pr(px(if t.phone { 8.0 } else { 12.0 }))
            .border_b_1()
            .border_color(rule("head"))
            .children(laid.inside)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(&t, TextRole::DetailTitle)
                    .child(title.clone()),
            )
            .child(
                IconButton::new("close", icons::X, word(cx, "settingsDialog.close"))
                    .on_click(move |_, window, cx| shut(window, cx)),
            );

        let saved = laid.note;
        let foot = row()
            .flex_none()
            .gap(px(8.0))
            .p(px(16.0))
            .border_t_1()
            .paint(paint("rest", "footer"))
            .border_color(rule("footer"))
            .children(laid.reset)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_role(&t, TextRole::Help)
                    .paint(paint("rest", "saved"))
                    .child(spoken("saved", saved.clone()).changes().around(saved)),
            )
            .child(Button::new("done", word(cx, "settings.done")).on_click(move |_, window, cx| done(window, cx)));

        let radius = t.radius("surface");
        let inner = radius - px(1.0);
        let nested = !on_top(&state, window, cx);
        let sheet = col()
            .id("box")
            .role(Role::Dialog)
            .aria_label(title.clone())
            .relative()
            .occlude()
            .child(probe(format!("{title} dialog")))
            .text_role(&t, TextRole::Body)
            .paint(paint("rest", "box"))
            .map(|b| match t.phone {
                true => b.size_full(),
                false => b
                    .w(px(896.0).min(room.width - px(32.0)))
                    .h(px(704.0).min(room.height - px(64.0)))
                    .border_1()
                    .rounded(radius)
                    .elevation(&t, "dialog"),
            })
            .child(head)
            .child(
                row()
                    .items_stretch()
                    .flex_1()
                    .min_h_0()
                    .children(laid.column)
                    .children(laid.pane),
            )
            .child(foot.when(!t.phone, |f| f.rounded_b(inner)))
            .when(nested, |b| {
                b.child(
                    div()
                        .absolute()
                        .inset_0()
                        .when(!t.phone, |s| s.rounded(inner))
                        .paint(t.paint("dialog.base.nested.nestedShade")),
                )
            })
            .children(laid.asking);
        backdrop(
            "settings".into(),
            &trap,
            room,
            &t,
            true,
            Some(closing(&self.close, DialogClose::Outside)),
            Some(closing(&self.close, DialogClose::Escape)),
            sheet.on_click(|_, _, cx| cx.stop_propagation()).into_any_element(),
        )
    }
}

/// Puts the focus where the reader starts: in the search, but on a phone, where it would raise
/// the keyboard, on the box.
fn settle(
    own: &Entity<Own>,
    trap: &FocusHandle,
    search: &Entity<InputState>,
    phone: bool,
    window: &mut Window,
    cx: &mut App,
) {
    if own.read(cx).settled {
        return;
    }
    own.update(cx, |own, _| own.settled = true);
    let start = if phone { trap.clone() } else { search.focus_handle(cx) };
    window.defer(cx, move |window, cx| window.focus(&start, cx));
}

struct Entries {
    title: Option<SharedString>,
    rows: Vec<(SharedString, SharedString, Option<Icon>)>,
}

/// The search over the sections under their groups' titles.
#[allow(clippy::too_many_arguments)]
fn column(
    search: &Entity<InputState>,
    groups: Vec<Entries>,
    shown: Option<SharedString>,
    choose: Rc<impl Fn(&SharedString, &mut Window, &mut App) + 'static>,
    narrow: bool,
    t: &Rc<Tokens>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let paint = |state: &str, piece: &str| t.paint(&format!("settings-dialog.base.{state}.{piece}"));
    let radius = t.length("radius-md");
    let none = groups.is_empty();
    let groups: Vec<_> = groups
        .into_iter()
        .map(|group| {
            let rows: Vec<_> = group
                .rows
                .into_iter()
                .map(|(id, label, icon)| {
                    let on = !narrow && shown.as_ref() == Some(&id);
                    let (face, focus) = pressable(
                        ElementId::from((ElementId::from("entry"), id.clone())),
                        label.clone(),
                        window,
                        cx,
                    );
                    let look = match (narrow, on) {
                        (true, _) => paint("phoneList", "entry"),
                        (_, true) => paint("shown", "entry"),
                        _ => paint("rest", "entry"),
                    };
                    let choose = choose.clone();
                    let outline = paint("focus", "entry").ring.map(|(color, width)| Outline {
                        color,
                        width,
                        offset: px(0.0),
                    });
                    face.flex()
                        .items_center()
                        .gap(px(10.0))
                        .px(px(8.0))
                        .py(px(6.0))
                        .min_h(t.target(px(34.0)))
                        .rounded(radius)
                        .text_role(t, if on { TextRole::Action } else { TextRole::Body })
                        .paint(look)
                        .aria_selected(on)
                        .when(!on, |f| f.hover(|f| f.paint(paint("hover", "entry"))))
                        .on_click(move |_, window, cx| choose(&id, window, cx))
                        .children(icon.map(|icon| icon.size(px(16.0))))
                        .child(div().flex_1().min_w_0().truncate().child(label))
                        .when(narrow, |f| {
                            f.child(
                                icons::CHEVRON_RIGHT
                                    .size(px(16.0))
                                    .ink(paint("phoneList", "chevron").ink),
                            )
                        })
                        .children(
                            outline
                                .filter(|_| focus.visible)
                                .map(|outline| ring(outline, radius, px(0.0))),
                        )
                })
                .collect();
            col()
                .gap(px(4.0))
                .children(group.title.map(|title| {
                    div()
                        .px(px(8.0))
                        .text_role(t, TextRole::Badge)
                        .paint(paint("rest", "groupTitle"))
                        .child(title)
                }))
                .child(col().gap(px(2.0)).children(rows))
        })
        .collect();
    let empty = (none && narrow).then(|| {
        div()
            .px(px(8.0))
            .paint(paint("rest", "noMatch"))
            .child(word(cx, "settings.noMatch"))
    });
    let field = SearchField::new(search)
        .label(word(cx, "settings.searchLabel"))
        .placeholder(word(cx, "settings.search"))
        .shortcut(false);
    let area = scroll_area("sections", window, cx, |area| {
        area.p(px(12.0))
            .gap(px(16.0))
            .child(field)
            .children(groups)
            .children(empty)
    });
    let rule = paint("rest", "column").rule;
    div()
        .flex()
        .flex_col()
        .map(|c| match narrow {
            true => c.w_full(),
            false => c
                .flex_none()
                .w(px(224.0))
                .border_r_1()
                .when_some(rule, |c, rule| c.border_color(rule)),
        })
        .child(area.flex_1())
        .into_any_element()
}

fn pane(
    section: Option<SettingsSection>,
    narrow: bool,
    card: bool,
    t: &Rc<Tokens>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let paint = |piece: &str| t.paint(&format!("settings-dialog.base.rest.{piece}"));
    // named by its section, so a new one starts at its top
    let id = match &section {
        Some(section) => ElementId::from((ElementId::from("pane"), section.id.clone())),
        None => "pane".into(),
    };
    let content = match section {
        None => div()
            .paint(paint("noMatch"))
            .child(word(cx, "settings.noMatch"))
            .into_any_element(),
        Some(section) => {
            let rule = paint("rowRule").rule.unwrap_or_else(|| t.color("border"));
            // one count over all the parts, so no two rows of a section have the same id
            let mut count = 0..;
            let mut gather = |settings: Vec<Setting>| {
                let rows = settings.into_iter().zip(&mut count);
                let rows = rows.map(|(setting, i): (_, usize)| setting.row(("setting", i)));
                if card {
                    return div().py(px(8.0)).child(SettingCard::new(rows));
                }
                let ruled = rows
                    .enumerate()
                    .map(|(i, row)| div().when(i > 0, |r| r.border_t_1().border_color(rule)).child(row));
                col().children(ruled)
            };
            let parts: Vec<_> = section.parts.into_iter().filter(|(_, rows)| !rows.is_empty()).collect();
            let first = section.settings.is_empty() && !parts.is_empty();
            let rows = (!first).then(|| gather(section.settings));
            let parts: Vec<_> = parts
                .into_iter()
                .enumerate()
                .map(|(i, (title, settings))| {
                    let head = div()
                        .id(("part", i))
                        .role(Role::Heading)
                        .aria_level(3)
                        .aria_label(title.clone())
                        .relative()
                        .child(probe(format!("{title} part")))
                        // 16 in all: a card has 8 of them under it
                        .pt(px(if card || (first && i == 0) { 8.0 } else { 16.0 }))
                        .text_role(t, TextRole::Badge)
                        .paint(paint("partTitle"))
                        .child(title);
                    col().child(head).child(gather(settings))
                })
                .collect();
            let heading = section.heading.unwrap_or(section.label);
            col()
                .child(
                    div()
                        .id("heading")
                        .role(Role::Heading)
                        .aria_level(2)
                        .aria_label(heading.clone())
                        .pb(px(4.0))
                        .text_role(t, TextRole::DetailTitle)
                        .child(heading),
                )
                .children(section.lead.map(|lead| div().paint(paint("lead")).child(lead)))
                .children(rows)
                .children(parts)
                .children(section.foot)
                .into_any_element()
        }
    };
    let across = px(if narrow { 16.0 } else { 32.0 });
    scroll_area(id, window, cx, |area| area.px(across).py(px(20.0)).child(content))
        .flex_1()
        .min_w_0()
        .into_any_element()
}

/// Asks once more before anything goes back to its default.
fn confirm(own: Entity<Own>, reset: Reset, section: Option<(SharedString, SharedString)>, cx: &App) -> ConfirmDialog {
    let (question, detail) = match &section {
        Some((_, label)) => {
            let name = [("section", label.clone().into())];
            (
                phrase(cx, "settings.resetSection", &name),
                phrase(cx, "settings.resetSectionDetail", &name),
            )
        }
        None => (word(cx, "settings.resetAll"), word(cx, "settings.resetAllDetail")),
    };
    let shut = |own: &Entity<Own>, cx: &mut App| {
        own.update(cx, |own, cx| {
            own.asking = false;
            cx.notify();
        })
    };
    let done = own.clone();
    let verb = DialogConfirm::new(word(cx, "settings.resetConfirm"), move |_, window, cx| {
        shut(&done, cx);
        reset(&section.as_ref().map(|(id, _)| id.clone()), window, cx);
    })
    .destructive();
    ConfirmDialog::new("confirm", question, verb)
        .detail(detail)
        .on_close(move |_, _, cx| shut(&own, cx))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn groups() -> Vec<SettingsGroup> {
        let setting = |title: &'static str| Setting::new(title, div());
        vec![
            SettingsGroup::new(
                None,
                [
                    SettingsSection::new("general", "General", [setting("Start page"), setting("Language")]),
                    SettingsSection::new("look", "Appearance", [setting("Scheme").keywords(["dark", "light"])]),
                ],
            ),
            SettingsGroup::new(
                Some("Account".into()),
                [SettingsSection::new("tokens", "Tokens", [setting("Expiry")])],
            ),
        ]
    }

    fn left(search: &str) -> Vec<(String, usize)> {
        let sections = narrowed(groups(), search).into_iter().flat_map(|group| group.sections);
        sections.map(|s| (s.id.to_string(), s.settings.len())).collect()
    }

    #[test]
    fn a_search_reads_titles_keywords_and_the_sections_name() {
        assert_eq!(left("").len(), 3);
        assert_eq!(left("start"), [("general".to_owned(), 1)]);
        assert_eq!(left("DARK"), [("look".to_owned(), 1)]);
        assert_eq!(left("general"), [("general".to_owned(), 2)]);
        assert_eq!(left("general language"), [("general".to_owned(), 1)]);
        assert!(left("nothing").is_empty());
    }

    #[test]
    fn a_search_keeps_only_the_parts_with_a_result() {
        let setting = |title: &'static str| Setting::new(title, div());
        let left = |own: Vec<Setting>, search: &str| {
            let section = SettingsSection::new("jobs", "Jobs", own)
                .part("Your jobs", [setting("sync-inventory"), setting("weekly-copy")])
                .part("Shared jobs", [setting("nightly-export").keywords(["copy"])]);
            let groups = narrowed(vec![SettingsGroup::new(None, [section])], search);
            let section = groups.into_iter().flat_map(|group| group.sections).next()?;
            let parts = section.parts.iter();
            let parts: Vec<_> = parts.map(|(title, rows)| (title.to_string(), rows.len())).collect();
            Some((section.settings.len(), parts))
        };
        let yours = |count| ("Your jobs".to_owned(), count);
        let shared = || ("Shared jobs".to_owned(), 1);
        assert_eq!(left(vec![], ""), Some((0, vec![yours(2), shared()])));
        assert_eq!(left(vec![], "copy"), Some((0, vec![yours(1), shared()])));
        assert_eq!(left(vec![], "nightly"), Some((0, vec![shared()])));
        assert_eq!(left(vec![], "your"), Some((0, vec![yours(2)])), "the title of a part");
        assert_eq!(left(vec![setting("Limit")], "jobs limit"), Some((1, vec![])));
        assert_eq!(left(vec![setting("Limit")], "nothing"), None);
    }
}
