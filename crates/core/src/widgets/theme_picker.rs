//! Theme picker (sokkel-ui `ThemePicker` and `useThemeSettings`): the appearance in the settings of an app. It has the
//! theme, the scheme, the density, the text size and the motion.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, SharedString, Window, div, prelude::*, px};

use crate::{
    Appearance, Motion, Scheme, Segment, Segmented, Select, SelectOption, Setting, TextExt, TextRole, Weight,
    appearance, col, densities, set_appearance, text_sizes, themes, tokens, word,
};

type Change = Rc<dyn Fn(&Appearance, &mut Window, &mut App)>;

/// The picker. It reads the app's own appearance and applies each choice to it, unless the app sets both
/// [`ThemePicker::value`] and [`ThemePicker::on_change`].
#[derive(IntoElement)]
pub struct ThemePicker {
    id: ElementId,
    value: Option<Appearance>,
    themes: Option<Vec<SharedString>>,
    system: bool,
    motion: bool,
    change: Change,
}

/// One choice: its place in the catalog, what finds it, and its control.
struct Row {
    name: &'static str,
    hint: SharedString,
    keywords: Vec<SharedString>,
    control: AnyElement,
}

impl ThemePicker {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            value: None,
            themes: None,
            system: false,
            motion: false,
            change: Rc::new(|appearance, _, cx| set_appearance(appearance.clone(), cx)),
        }
    }

    /// The appearance that shows, for an app that keeps it itself.
    pub fn value(mut self, value: Appearance) -> Self {
        self.value = Some(value);
        self
    }

    /// The names of the themes to choose from. The default is all the themes.
    pub fn themes(mut self, names: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.themes = Some(names.into_iter().map(Into::into).collect());
        self
    }

    /// Adds the scheme of the device beside dark and light.
    pub fn system(mut self) -> Self {
        self.system = true;
        self
    }

    /// Adds a choice for motion: whether parts move.
    pub fn motion(mut self) -> Self {
        self.motion = true;
        self
    }

    /// Called with the full appearance after each change, in place of applying it.
    pub fn on_change(mut self, change: impl Fn(&Appearance, &mut Window, &mut App) + 'static) -> Self {
        self.change = Rc::new(change);
        self
    }

    /// The choices as rows of a [`crate::SettingsSection`], each with a line about its effect.
    pub fn settings(self, cx: &App) -> Vec<Setting> {
        let rows = self.rows(false, cx).into_iter().map(|row| {
            Setting::new(word(cx, &format!("themePicker.{}", row.name)), row.control)
                .description(row.hint)
                .keywords(row.keywords)
        });
        rows.collect()
    }

    fn rows(self, fill: bool, cx: &App) -> Vec<Row> {
        let now = self.value.unwrap_or_else(|| appearance(cx).clone());
        let say = |name: &str| word(cx, &format!("themePicker.{name}"));
        let offered: Vec<_> = themes()
            .filter(|theme| {
                let named = self.themes.as_ref();
                named.is_none_or(|names| names.iter().any(|name| *name == theme.name))
            })
            .collect();
        let change = self.change;
        let options = offered.iter().map(|theme| {
            let option = SelectOption::new(theme.name.clone(), theme.label.clone()).theme(theme.name.clone());
            match &theme.description {
                Some(words) => option.detail(words.clone()),
                None => option,
            }
        });
        let picked = {
            let (now, change) = (now.clone(), change.clone());
            move |theme: &SharedString, window: &mut Window, cx: &mut App| {
                let next = Appearance {
                    theme: theme.to_string(),
                    ..now.clone()
                };
                change(&next, window, cx)
            }
        };
        let select = Select::new((self.id.clone(), "theme"), say("theme"), options)
            .under()
            .value(SharedString::from(now.theme.clone()))
            .detail_below()
            .on_change(picked);
        let select = if fill { select.full() } else { select.width(px(224.0)) };
        let mut rows = vec![Row {
            name: "theme",
            hint: say("themeHint"),
            keywords: offered.iter().map(|theme| theme.label.clone().into()).collect(),
            control: select.into_any_element(),
        }];

        let mut segments = |name: &'static str,
                            hint: &str,
                            offered: Vec<(SharedString, SharedString)>,
                            chosen: SharedString,
                            put: fn(&mut Appearance, &str)| {
            if offered.is_empty() {
                return;
            }
            let (now, change) = (now.clone(), change.clone());
            let choices = offered
                .iter()
                .map(|(value, label)| Segment::new(value.clone(), label.clone()));
            let control = Segmented::new((self.id.clone(), name), say(name), choices)
                .value(chosen)
                .when(fill, |control| control.fill())
                .on_change(move |value, window, cx| {
                    let mut next = now.clone();
                    put(&mut next, value);
                    change(&next, window, cx);
                });
            rows.push(Row {
                name,
                hint: say(hint),
                keywords: offered.into_iter().map(|(_, label)| label).collect(),
                control: control.into_any_element(),
            });
        };
        let named = |names: &[&'static str]| -> Vec<(SharedString, SharedString)> {
            names.iter().map(|name| ((*name).into(), say(name))).collect()
        };

        let schemes: &[&str] = if self.system {
            &["dark", "light", "system"]
        } else {
            &["dark", "light"]
        };
        let hint = if self.system { "schemeSystemHint" } else { "schemeHint" };
        let scheme = match now.scheme {
            Scheme::Dark => "dark",
            Scheme::Light => "light",
            Scheme::System => "system",
        };
        segments("scheme", hint, named(schemes), scheme.into(), |look, value| {
            look.scheme = match value {
                "dark" => Scheme::Dark,
                "light" => Scheme::Light,
                _ => Scheme::System,
            }
        });
        let density = SharedString::from(now.density.clone());
        segments("density", "densityHint", named(&densities()), density, |look, value| {
            look.density = value.into()
        });
        let size = SharedString::from(now.text_size.clone());
        segments("textSize", "textSizeHint", named(&text_sizes()), size, |look, value| {
            look.text_size = value.into()
        });
        if self.motion {
            let choices = [("system", "motionSystem"), ("on", "motionOn"), ("off", "motionOff")];
            let choices = choices.map(|(value, name)| (value.into(), say(name))).to_vec();
            let chosen = match now.motion {
                Motion::System => "system",
                Motion::On => "on",
                Motion::Off => "off",
            };
            segments("motion", "motionHint", choices, chosen.into(), |look, value| {
                look.motion = match value {
                    "on" => Motion::On,
                    "off" => Motion::Off,
                    _ => Motion::System,
                }
            });
        }
        rows
    }
}

impl RenderOnce for ThemePicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let id = self.id.clone();
        let rows = self.rows(true, cx).into_iter().map(|row| {
            col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_role(&t, TextRole::Help)
                        .weight(&t, Weight::Medium)
                        .text_color(t.color("muted-foreground"))
                        .child(word(cx, &format!("themePicker.{}", row.name))),
                )
                .child(row.control)
        });
        col().id(id).w_full().gap(px(16.0)).children(rows)
    }
}
