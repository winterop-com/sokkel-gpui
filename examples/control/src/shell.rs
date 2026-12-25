//! What stands around the pages: the rail, the palette, the trail, the side panel, the banner over a
//! page while a source is down and the strip at the foot. The wall stands alone, without any of it.

use gpui::{AnyElement, App, Context, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Banner, BannerTone, Button, ControlSize, Crumb, Icon, IconButton, NotFound, PaletteCommand, PaletteFilter,
    PaletteGroup, Rail, RailEntry, RailGroup, Shell, ShellPage, StatusItem, StatusLine, StatusTone, TextLink,
    TextLinkVariant, TopBar, icons, now, place_commands, row, tokens,
};
use sokkel_gpui_tracking::SourceMode;
use tidevann_shared::{Demo as _, MARK, account_menu, demo_commands, reset_question};

use crate::app::{Control, Hand};
use crate::sources::{SOURCES, about};
use crate::words::status_key;
use crate::{pages, settings};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Operator,
    Sources,
    Wall,
}

impl Page {
    const ALL: [Self; 3] = [Self::Operator, Self::Sources, Self::Wall];

    fn id(self) -> &'static str {
        match self {
            Self::Operator => "operator",
            Self::Sources => "sources",
            Self::Wall => "wall",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Operator => "Operator",
            Self::Sources => "Sources",
            Self::Wall => "Wall",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Operator => icons::MAP,
            Self::Sources => icons::RADIO,
            Self::Wall => icons::MONITOR_PLAY,
        }
    }

    fn holds(self) -> &'static str {
        match self {
            Self::Operator => "The map, the roster and the alerts",
            Self::Sources => "Each source, its checks and its history",
            Self::Wall => "The site for a screen on a wall",
        }
    }
}

impl Control {
    /// The page the address names, the operator's at the app's own.
    fn page(&self) -> Option<Page> {
        match self.frame.page() {
            "" => Some(Page::Operator),
            name => Page::ALL.into_iter().find(|page| page.id() == name),
        }
    }

    /// The source whose page this is, by its id.
    fn opened(&self) -> Option<&str> {
        let id = self.frame.path.get(1)?;
        (self.page() == Some(Page::Sources)).then_some(id.as_str())
    }

    fn places(&self, here: Option<Page>, hand: &Hand, cx: &App) -> [RailGroup; 2] {
        let entry = |id: &'static str, label: &'static str, icon, holds: &'static str| {
            let go = hand.go(id);
            RailEntry::new(id, label)
                .icon(icon)
                .description(holds)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let open = self.site.read(cx).open_alerts(cx).len();
        let site = Page::ALL.map(|page| {
            let entry = entry(page.id(), page.label(), page.icon(), page.holds()).active(here == Some(page));
            match page {
                Page::Sources => entry.count(open),
                _ => entry,
            }
        });
        let settings = entry("settings", "Settings", icons::SETTINGS, "Sources, wall, map");
        [RailGroup::new("site", site), RailGroup::new("system", [settings])]
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
        let site = self.site.read(cx);
        let open = hand.act(|app, _, cx| app.open_wall(cx));
        let open = PaletteCommand::new("wall-window", "Open wall in new window", open).icon(icons::MONITOR_PLAY);
        let acknowledge = (!site.open_alerts(cx).is_empty()).then(|| {
            let all = hand.act(|app, _, cx| app.site.update(cx, |site, cx| site.acknowledge_all(cx)));
            PaletteCommand::new("acknowledge", "Acknowledge every alert", all).icon(icons::BELL_OFF)
        });
        let live = site.playhead().map(|_| {
            let live = hand.act(|app, _, cx| app.site.update(cx, |site, cx| site.play(None, cx)));
            PaletteCommand::new("live", "Return to live", live).icon(icons::RADIO)
        });
        let first = [Some(open), acknowledge, live].into_iter().flatten();
        let sources = SOURCES.iter().map(|source| {
            let id = source.id;
            let go = hand.act(move |app, _, _| app.go(&format!("sources/{id}")));
            let command = PaletteCommand::new(format!("source-{id}"), source.label, go).icon(source.icon);
            match site.source(id, cx) {
                Some(state) => command.hint(status_key(state.status())),
                None => command,
            }
        });
        [PaletteGroup::new("Site", first.collect::<Vec<_>>())]
            .into_iter()
            .chain(place_commands(places, cx))
            .chain([PaletteGroup::new("Sources", sources.collect::<Vec<_>>())])
            .chain(demo_commands(hand, cx))
            .collect()
    }

    fn top(&self, page: Option<Page>, hand: &Hand) -> TopBar {
        let to = |label: &'static str, address: &'static str| {
            let go = hand.go(address);
            Crumb::new(label).on_click(move |_, window, cx| go(window, cx))
        };
        let mut trail = vec![to("Control site", "operator")];
        match (page, self.opened().and_then(about)) {
            (Some(Page::Sources), Some(source)) => {
                trail.push(to("Sources", "sources"));
                trail.push(Crumb::new(source.label));
            }
            (Some(page), _) => trail.push(Crumb::new(page.label())),
            (None, _) => trail.push(Crumb::new("Not found")),
        }
        let open = IconButton::new("wall-window", icons::MONITOR_PLAY, "Open wall in new window")
            .size(ControlSize::Sm)
            .on_click(hand.press(|app, _, cx| app.open_wall(cx)));
        TopBar::new("top").trail(trail).action(open)
    }

    /// Whether the sources are read or played back, the alerts open and whose data is live.
    fn foot(&self, window: &mut Window, cx: &App) -> StatusLine {
        let site = self.site.read(cx);
        let line = match site.playhead() {
            Some(at) => StatusLine::new().note(format!("Played back, {}", site.clock(at, cx))),
            None => {
                let tone = match site.down(cx).is_empty() {
                    true => StatusTone::Live,
                    false => StatusTone::Warn,
                };
                StatusLine::new()
                    .live()
                    .tone(tone)
                    .note(format!("Reading the sources, {}", site.clock(now(cx), cx)))
            }
        };
        let open = site.open_alerts(cx).len();
        let line = line.item(StatusItem::new(open.to_string()).label("open alerts"));
        let live = site
            .sources(cx)
            .into_iter()
            .filter(|source| source.mode == SourceMode::Live);
        let credits: Vec<_> = live.filter_map(|source| about(&source.id)?.credit.as_ref()).collect();
        if credits.is_empty() {
            return line;
        }
        let quiet = tokens(window, cx).color("muted-foreground");
        let data = credits.into_iter().map(|credit| {
            TextLink::new(credit.short, credit.short)
                .variant(TextLinkVariant::Aside)
                .external(credit.feed.page)
        });
        line.child(
            row()
                .gap(px(6.0))
                .child(div().text_color(quiet).child("data"))
                .children(data),
        )
    }

    /// Which sources are down, over the page.
    fn banner(&self, hand: &Hand, cx: &App) -> Option<Banner> {
        let down = self.site.read(cx).down(cx);
        if down.is_empty() {
            return None;
        }
        let names: Vec<&str> = down.iter().map(|source| source.label.as_ref()).collect();
        let are = if down.len() == 1 { "is" } else { "are" };
        let rest = match down.iter().any(|source| source.fallback) {
            true => "; the simulation is shown in its place.",
            false => ".",
        };
        let sources = Button::new("sources", "Sources")
            .outline()
            .size(ControlSize::Sm)
            .on_click(hand.press(|app, _, _| app.go("sources")));
        Some(
            Banner::new("down", format!("{} {are} down{rest}", names.join(", ")))
                .tone(BannerTone::Warning)
                .action(sources),
        )
    }

    /// Opens the map of the page shown, and drops the others'.
    fn open(&mut self, page: Option<Page>, cx: &mut Context<Self>) {
        match page {
            Some(Page::Operator) => pages::operator::open(self, cx),
            _ => self.map = None,
        }
        match page {
            Some(Page::Wall) => pages::wall::open(self, cx),
            _ => self.wall = None,
        }
    }

    fn shell(&self, page: Option<Page>, hand: &Hand, window: &mut Window, cx: &App) -> Shell {
        let drawn: AnyElement = match page {
            Some(Page::Sources) => pages::sources::draw(self, self.opened(), hand, cx).into_any_element(),
            Some(_) => pages::operator::draw(self, hand, cx).into_any_element(),
            None => {
                let address = format!("#/{}", self.frame.path.join("/"));
                let missing = NotFound::new("missing", address).on_home(hand.press(|app, _, _| app.go("")));
                ShellPage::new().child(missing).into_any_element()
            }
        };
        let places = self.places(page, hand, cx);
        let commands = self.commands(&places, hand, cx);
        let (home, account) = (hand.go("operator"), hand.clone());
        let rail = Rail::new("rail", "Control site", places)
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, "grace", &account));
        let mut shell = Shell::new("control")
            .rail(rail)
            .top(self.top(page, hand))
            .foot(self.foot(window, cx))
            .route(SharedString::from(self.frame.path.join("/")))
            .commands(commands)
            .palette(|palette| palette.filter(PaletteFilter::Terms));
        if let Some(banner) = self.banner(hand, cx) {
            shell = shell.banner(banner);
        }
        match page {
            Some(Page::Sources) => shell = shell.panel(pages::sources::panel(self, self.opened(), hand, cx)),
            Some(_) => shell = shell.panel(pages::operator::panel(self, hand, cx)),
            None => {}
        }
        shell.child(drawn)
    }
}

impl Render for Control {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        let page = self.page();
        self.open(page, cx);
        let drawn = match page {
            Some(Page::Wall) => pages::wall::draw(self, &hand, window, cx).into_any_element(),
            _ => self.shell(page, &hand, window, cx).into_any_element(),
        };
        let section = self.frame.settings.clone();
        div()
            .size_full()
            .child(drawn)
            .children(section.map(|section| settings::draw(self, section, &hand, cx)))
            .children(reset_question(&self.frame, &hand))
    }
}
