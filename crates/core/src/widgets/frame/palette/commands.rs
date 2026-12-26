//! The commands of the palette, in groups. The palette merges groups with the same title, and filters the commands by
//! their match with the query.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, IntoElement, SharedString, Task, Window};

use super::score::command_score;
use crate::{
    Appearance, Icon, RailEntry, RailGroup, Scheme, StatusColor, appearance, densities, icons, set_appearance,
    text_sizes, themes, word,
};

type Runs = Rc<dyn Fn(&mut Window, &mut App) -> Task<Result<(), SharedString>>>;

#[derive(Clone)]
pub(super) enum Run {
    Now(Rc<dyn Fn(&mut Window, &mut App)>),
    Later(Runs),
}

/// One command in the palette: go to a place, run an action or open a record.
#[derive(Clone)]
pub struct PaletteCommand {
    pub(super) id: SharedString,
    pub(super) label: SharedString,
    pub(super) icon: Option<Icon>,
    pub(super) hint: Option<SharedString>,
    pub(super) code: Option<SharedString>,
    pub(super) meta: Option<SharedString>,
    pub(super) meta_tone: Option<StatusColor>,
    pub(super) mono: bool,
    pub(super) keys: Option<SharedString>,
    pub(super) keywords: Vec<SharedString>,
    pub(super) detail: Option<SharedString>,
    pub(super) tone: Option<StatusColor>,
    pub(super) artwork: Option<Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>>,
    pub(super) round: bool,
    pub(super) disabled: bool,
    pub(super) reason: Option<SharedString>,
    pub(super) verb: Option<SharedString>,
    pub(super) kind: Option<SharedString>,
    /// The query it answers, marked in its words.
    pub(super) found_by: Option<SharedString>,
    pub(super) run: Run,
    /// What Tab does on it, and the foot's word for that.
    pub(super) tab: Option<(SharedString, Rc<dyn Fn(&mut Window, &mut App)>)>,
}

impl PaletteCommand {
    fn with(id: impl Into<SharedString>, label: impl Into<SharedString>, run: Run) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            hint: None,
            code: None,
            meta: None,
            meta_tone: None,
            mono: false,
            keys: None,
            keywords: Vec::new(),
            detail: None,
            tone: None,
            artwork: None,
            round: false,
            disabled: false,
            reason: None,
            verb: None,
            kind: None,
            found_by: None,
            run,
            tab: None,
        }
    }

    /// The palette closes when the command runs.
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self::with(id, label, Run::Now(Rc::new(run)))
    }

    /// A command that gives its result later. The palette stays open until the task is done. If the task fails, the
    /// palette shows the reason, in the words of the task or, if they are empty, in its own words.
    ///
    /// If the palette closes before the end, it drops the task, which stops it. For work that must continue, start a
    /// detached task.
    pub fn later(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) -> Task<Result<(), SharedString>> + 'static,
    ) -> Self {
        Self::with(id, label, Run::Later(Rc::new(run)))
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// A muted fact after the label: what the place contains, or where the command leads.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// A code after the label, such as the id of a record.
    pub fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// A muted summary at the end of the row: a count, a size, or the time of the last run.
    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    /// Shows the summary in the color of a status.
    pub fn meta_tone(mut self, tone: StatusColor) -> Self {
        self.meta_tone = Some(tone);
        self
    }

    /// The label is a code, so it shows in the code face.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// The keys that run the command outside the palette, in the form of a `Shortcut`.
    pub fn keys(mut self, keys: impl Into<SharedString>) -> Self {
        self.keys = Some(keys.into());
        self
    }

    /// More words for the search. They never show.
    pub fn keywords<S: Into<SharedString>>(mut self, words: impl IntoIterator<Item = S>) -> Self {
        self.keywords = words.into_iter().map(Into::into).collect();
        self
    }

    /// A second line below the label.
    pub fn detail(mut self, words: impl Into<SharedString>) -> Self {
        self.detail = Some(words.into());
        self
    }

    /// Shows the second line in the color of a status. For a row of one line, this is the hint.
    pub fn tone(mut self, tone: StatusColor) -> Self {
        self.tone = Some(tone);
        self
    }

    /// A picture that fills the tile at the start of the row.
    pub fn artwork<E: IntoElement>(mut self, draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.artwork = Some(Rc::new(move |window, cx| draw(window, cx).into_any_element()));
        self
    }

    /// Makes the picture round, as for a person.
    pub fn round(mut self) -> Self {
        self.round = true;
        self
    }

    /// Shows the command faint. It never runs.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Disables the command, and shows the reason in place of the hint.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    pub(super) fn shut(&self) -> bool {
        self.disabled || self.reason.is_some()
    }

    /// The word at the bottom of the palette for the action of the row: Open, Switch or Run.
    pub fn verb(mut self, verb: impl Into<SharedString>) -> Self {
        self.verb = Some(verb.into());
        self
    }

    /// The action of Tab on the row, in addition to Enter, such as to continue with the result. `verb` is the word for
    /// it at the bottom. The palette stays open. On a row without it, Tab moves the focus, as in other places.
    pub fn tab(mut self, verb: impl Into<SharedString>, act: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.tab = Some((verb.into(), Rc::new(act)));
        self
    }

    /// The kind of the command, shown at the end of the row where the group does not show it: Page, Form, Receipt.
    pub fn kind(mut self, kind: impl Into<SharedString>) -> Self {
        self.kind = Some(kind.into());
        self
    }

    /// What the chosen row is known by.
    pub(super) fn value(&self) -> SharedString {
        format!("{} {}", self.label, self.id).into()
    }

    pub(super) fn two_lines(&self) -> bool {
        self.detail.is_some() || self.artwork.is_some()
    }
}

/// Commands below a heading.
#[derive(Clone)]
pub struct PaletteGroup {
    pub(super) title: SharedString,
    pub(super) commands: Vec<PaletteCommand>,
    pub(super) rank: i32,
    pub(super) verb: Option<SharedString>,
    pub(super) kind: Option<SharedString>,
}

impl PaletteGroup {
    pub fn new(title: impl Into<SharedString>, commands: impl IntoIterator<Item = PaletteCommand>) -> Self {
        Self {
            title: title.into(),
            commands: commands.into_iter().collect(),
            rank: 0,
            verb: None,
            kind: None,
        }
    }

    /// Another heading, or no heading for an empty text, as above the one list of a launcher. An example is "Lists"
    /// above the places that [`place_commands`] gives.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = title.into();
        self
    }

    /// The position among the other groups, with the lowest first.
    pub fn rank(mut self, rank: i32) -> Self {
        self.rank = rank;
        self
    }

    /// The word at the bottom of the palette for each row that has no word of its own.
    pub fn verb(mut self, verb: impl Into<SharedString>) -> Self {
        self.verb = Some(verb.into());
        self
    }

    /// The kind of every row in the group.
    pub fn kind(mut self, kind: impl Into<SharedString>) -> Self {
        self.kind = Some(kind.into());
        self
    }
}

type Score = Rc<dyn Fn(&PaletteCommand, &str, &str) -> f64>;

/// How the palette matches the commands with the typed text.
#[derive(Clone, Default)]
pub enum PaletteFilter {
    /// By the typed letters in their order, with the best match first.
    #[default]
    Fuzzy,
    /// Every typed word must be in the text of the command.
    Terms,
    /// The app's own score, from a command, the query and the title of its group. With 0, the command does not show.
    Score(Score),
    /// No filter. The app has already matched and sorted the commands, from earlier use or with its own search.
    AsGiven,
}

impl PaletteFilter {
    fn score(&self, command: &PaletteCommand, query: &str, group: &str) -> f64 {
        match self {
            Self::Fuzzy => {
                let words: Vec<&str> = command
                    .keywords
                    .iter()
                    .chain(&command.detail)
                    .map(|word| word.trim())
                    .collect();
                command_score(command.value().trim(), query, &words)
            }
            Self::Terms => term_score(command, query, group),
            Self::Score(score) => score(command, query, group),
            Self::AsGiven => 1.0,
        }
    }
}

/// 0 when a word typed is found nowhere, else 4 for a label starting with the query, 3 for one
/// holding it, 2 for one holding every word and 1 for the rest.
fn term_score(command: &PaletteCommand, query: &str, group: &str) -> f64 {
    let asked = query.trim().to_lowercase();
    if asked.is_empty() {
        return 1.0;
    }
    let terms: Vec<&str> = asked.split_whitespace().collect();
    let label = command.label.to_lowercase();
    let found = [label.as_str(), group]
        .into_iter()
        .chain(
            [&command.hint, &command.code, &command.detail]
                .into_iter()
                .flatten()
                .chain(&command.keywords)
                .map(|words| words.as_ref()),
        )
        .collect::<Vec<_>>()
        .join("\n")
        .to_lowercase();
    if !terms.iter().all(|term| found.contains(term)) {
        0.0
    } else if label.starts_with(&asked) {
        4.0
    } else if label.contains(&asked) {
        3.0
    } else if terms.iter().all(|term| label.contains(term)) {
        2.0
    } else {
        1.0
    }
}

/// The groups as the palette lists them: those of one title as one, the first command of an id
/// kept, by rank, none empty.
pub(super) fn merge(groups: Vec<PaletteGroup>) -> Vec<PaletteGroup> {
    let mut merged: Vec<PaletteGroup> = Vec::new();
    for mut group in groups {
        for command in &mut group.commands {
            if command.verb.is_none() {
                command.verb.clone_from(&group.verb);
            }
        }
        match merged.iter_mut().find(|held| held.title == group.title) {
            Some(held) => {
                held.rank = held.rank.min(group.rank);
                held.kind = held.kind.take().or(group.kind);
                for command in group.commands {
                    if !held.commands.iter().any(|known| known.id == command.id) {
                        held.commands.push(command);
                    }
                }
            }
            None => merged.push(group),
        }
    }
    merged.retain(|group| !group.commands.is_empty());
    merged.sort_by_key(|group| group.rank);
    merged
}

/// What a query leaves: each group's commands best first, the groups by their best.
pub(super) fn narrow(groups: Vec<PaletteGroup>, query: &str, filter: &PaletteFilter) -> Vec<PaletteGroup> {
    if query.trim().is_empty() {
        return groups;
    }
    let mut kept: Vec<(f64, PaletteGroup)> = groups
        .into_iter()
        .filter_map(|mut group| {
            let mut scored: Vec<(f64, PaletteCommand)> = group
                .commands
                .into_iter()
                .map(|command| (filter.score(&command, query, &group.title), command))
                .filter(|(score, _)| *score > 0.0)
                .collect();
            scored.sort_by(|(a, _), (b, _)| b.total_cmp(a));
            let best = scored.first()?.0;
            group.commands = scored.into_iter().map(|(_, command)| command).collect();
            Some((best, group))
        })
        .collect();
    kept.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    kept.into_iter().map(|(_, group)| group).collect()
}

/// The places of the rail as the "Go to" group of the palette.
pub fn place_commands(groups: &[RailGroup], cx: &App) -> Vec<PaletteGroup> {
    fn add(entry: &RailEntry, above: &str, parent: Option<&RailEntry>, commands: &mut Vec<PaletteCommand>) {
        let own = format!("{above}/{}", entry.id);
        if let Some(go) = entry.click() {
            // the id is searched too, so only a second entry of one id says where it stands
            let plain = format!("place-{}", entry.id);
            let id = match commands.iter().any(|command| *command.id == *plain) {
                true => format!("place-{own}"),
                false => plain,
            };
            let mut command = PaletteCommand::new(id, entry.label.clone(), move |window, cx| {
                go(&ClickEvent::default(), window, cx);
            });
            command.icon = entry.icon.or(parent.and_then(|parent| parent.icon));
            command.hint = entry
                .description
                .clone()
                .or_else(|| parent.map(|parent| parent.label.clone()));
            command.keywords.clone_from(&entry.keywords);
            commands.push(command);
        }
        for child in &entry.entries {
            add(child, &own, Some(entry), commands);
        }
    }
    let mut commands = Vec::new();
    for group in groups {
        for entry in &group.entries {
            add(entry, group.id(), None, &mut commands);
        }
    }
    if commands.is_empty() {
        return Vec::new();
    }
    vec![PaletteGroup::new(word(cx, "placeCommand.title"), commands)]
}

/// The look of the app as commands: its scheme, density, text size and theme. `offered` gives the themes by name. If it
/// is empty, every theme is there.
pub fn appearance_commands(offered: &[&str], cx: &App) -> Vec<PaletteGroup> {
    let now = appearance(cx).clone();
    let say = |name: &str| word(cx, &format!("appearanceCommand.{name}"));
    let group =
        |title: &str, commands: Vec<PaletteCommand>| PaletteGroup::new(say(title), commands).verb(say("switch"));
    let command = |id: String, label: SharedString, icon, words: &[&str], next: Appearance| {
        let used = (next == now).then(|| say("current"));
        let command = PaletteCommand::new(id, label, move |_, cx| set_appearance(next.clone(), cx))
            .icon(icon)
            .keywords(words.iter().map(|word| say(word)));
        match used {
            Some(words) => command.hint(words),
            None => command,
        }
    };
    let schemes = [
        ("light", icons::SUN, Scheme::Light),
        ("dark", icons::MOON, Scheme::Dark),
        ("system", icons::MONITOR, Scheme::System),
    ]
    .map(|(name, icon, scheme)| {
        let next = Appearance { scheme, ..now.clone() };
        command(format!("scheme-{name}"), say(name), icon, &["scheme", "theme"], next)
    });
    let dense = densities().into_iter().map(|name| {
        let next = Appearance {
            density: name.into(),
            ..now.clone()
        };
        command(format!("density-{name}"), say(name), icons::ROWS_3, &["density"], next)
    });
    let sizes = text_sizes().into_iter().map(|name| {
        let next = Appearance {
            text_size: name.into(),
            ..now.clone()
        };
        let icon = icons::A_LARGE_SMALL;
        command(format!("text-size-{name}"), say(name), icon, &["textSize"], next)
    });
    let dressed = themes()
        .filter(|theme| offered.is_empty() || offered.contains(&theme.name.as_str()))
        .map(|theme| {
            let next = Appearance {
                theme: theme.name.clone(),
                ..now.clone()
            };
            let label = theme.label.clone().into();
            command(format!("theme-{}", theme.name), label, icons::PALETTE, &["theme"], next)
        });
    vec![
        group("scheme", schemes.into()),
        group("density", dense.collect()),
        group("textSize", sizes.collect()),
        group("theme", dressed.collect()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(id: &str, label: &str) -> PaletteCommand {
        PaletteCommand::new(id.to_owned(), label.to_owned(), |_, _| {})
    }

    fn ids(groups: &[PaletteGroup]) -> Vec<Vec<&str>> {
        groups
            .iter()
            .map(|group| group.commands.iter().map(|c| c.id.as_ref()).collect())
            .collect()
    }

    #[test]
    fn terms_score_as_sokkel_ui_scores_them() {
        let item = command("open", "Open nightly-export")
            .hint("harbor")
            .detail("every night at 02:00")
            .keywords(["export"]);
        assert_eq!(term_score(&item, "open night", "Jobs"), 4.0);
        assert_eq!(term_score(&item, "nightly", "Jobs"), 3.0);
        assert_eq!(term_score(&item, "export open", "Jobs"), 2.0);
        assert_eq!(term_score(&item, "harbor jobs", "Jobs"), 1.0);
        assert_eq!(term_score(&item, "open juniper", "Jobs"), 0.0);
        assert_eq!(term_score(&item, "  ", "Jobs"), 1.0);
    }

    #[test]
    fn groups_of_one_title_are_one_and_go_by_rank() {
        let merged = merge(vec![
            PaletteGroup::new("Run", [command("a", "Run now")]).rank(1),
            PaletteGroup::new("Empty", []),
            PaletteGroup::new("Go to", [command("b", "Jobs")]).verb("Open"),
            PaletteGroup::new("Run", [command("a", "Again"), command("c", "Stop")]).rank(2),
        ]);
        assert_eq!(ids(&merged), [vec!["b"], vec!["a", "c"]]);
        assert_eq!(merged[0].commands[0].verb.as_deref(), Some("Open"));
        assert_eq!(merged[1].commands[0].label, "Run now");
    }

    #[test]
    fn what_the_app_sorted_stays_as_given() {
        let groups = || vec![PaletteGroup::new("", [command("b", "Runs"), command("a", "Open runs")])];
        let left = narrow(groups(), "open", &PaletteFilter::AsGiven);
        assert_eq!(ids(&left), [vec!["b", "a"]]);
        assert_eq!(ids(&narrow(groups(), "open", &PaletteFilter::Terms)), [vec!["a"]]);
    }

    #[test]
    fn a_query_sorts_rows_and_groups_by_the_best() {
        let groups = vec![
            PaletteGroup::new("Go to", [command("a", "Stations"), command("b", "Settings")]),
            PaletteGroup::new("Run", [command("c", "Set the scale")]),
        ];
        let left = narrow(groups, "set the", &PaletteFilter::Terms);
        assert_eq!(ids(&left), [vec!["c"]]);
    }
}
