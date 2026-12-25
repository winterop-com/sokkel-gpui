//! What stands around the pages: the rail, the palette, the trail, the timeline that looks back and
//! the strip at the foot.

use gpui::{App, Context, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, Crumb, Icon, NotFound, PaletteCommand, PaletteFilter, PaletteGroup, Rail, RailEntry,
    RailGroup, Shell, ShellPage, StatusItem, StatusLine, StatusTone, TopBar, TrackAffiliation, TrackKind, Zone,
    affiliation_name, icons, place_commands,
};
use sokkel_gpui_media::PlaybackTimeline;
use tidevann_shared::{MARK, account_menu, demo_commands, reset_question};

use crate::app::{BACK, Hand, Harbor, name_of};
use crate::data::ME;
use crate::dialogs::Asked;
use crate::format::clock;
use crate::pages::Page;
use crate::{dialogs, map, pages, settings};

impl Harbor {
    fn places(&self, here: Option<Page>, hand: &Hand) -> [RailGroup; 2] {
        let entry = |id: &'static str, label: &'static str, icon: Icon, says: &'static str| {
            let go = hand.go(id);
            RailEntry::new(id, label)
                .icon(icon)
                .description(says)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let open = self.open_tasks().count();
        let watch = Page::ALL.map(|page| {
            let entry = entry(page.id(), page.label(), page.icon(), page.description()).active(here == Some(page));
            match page {
                Page::Tasks if open > 0 => entry.count(open),
                _ => entry,
            }
        });
        let settings = entry("settings", "Settings", icons::SETTINGS, "Units, feed, look");
        [RailGroup::new("watch", watch), RailGroup::new("system", [settings])]
    }

    /// What holds or resumes the feed: its words and its icon.
    fn turn_feed(&self) -> (&'static str, Icon) {
        match self.settings().paused {
            true => ("Resume the feed", icons::PLAY),
            false => ("Pause the feed", icons::PAUSE),
        }
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, window: &Window, cx: &App) -> Vec<PaletteGroup> {
        let new = hand.act(|app, window, cx| app.asked = Some(Asked::task(None, None, window, cx)));
        let (words, icon) = self.turn_feed();
        let feed = hand.act(|app, _, cx| app.set(|settings| settings.paused = !settings.paused, cx));
        let night = settings::is_night(window, cx);
        let (look, sky) = if night {
            ("Leave night watch", icons::SUN)
        } else {
            ("Night watch", icons::MOON)
        };
        let turn = move |_: &mut Window, cx: &mut App| settings::set_night(!night, cx);
        let live = self.shown_at().map(|_| {
            let live = hand.act(|app, _, _| app.show(None));
            PaletteCommand::new("live", "Back to live", live).icon(icons::RADAR)
        });
        let watch = [
            PaletteCommand::new("task", "New task", new).icon(icons::PLUS),
            PaletteCommand::new("feed", words, feed).icon(icon),
            PaletteCommand::new("night", look, turn)
                .icon(sky)
                .keywords(["darkroom", "red"]),
        ];
        let tracks = self.live().tracks.iter().map(|track| {
            let id = track.id.clone();
            let show = hand.act(move |app, _, _| app.show_track(id.clone()));
            PaletteCommand::new(format!("track-{}", track.id), name_of(track), show)
                .icon(icons::RADAR)
                .hint(affiliation_name(track.affiliation, cx))
                .keywords([track.id.clone(), TrackKind::name(track.kind, cx)])
        });
        [PaletteGroup::new("Watch", watch.into_iter().chain(live))]
            .into_iter()
            .chain(place_commands(places, cx))
            .chain([PaletteGroup::new("Tracks", tracks)])
            .chain(demo_commands(hand, cx))
            .collect()
    }

    fn top(&self, page: Option<Page>, hand: &Hand) -> TopBar {
        let home = hand.go("watch");
        let home = Crumb::new("Harbor watch").on_click(move |_, window, cx| home(window, cx));
        let here = Crumb::new(page.map_or("Not found", Page::label));
        let (words, icon) = self.turn_feed();
        let feed = Button::new("feed", if self.settings().paused { "Paused" } else { "Live" })
            .named(words)
            .icon(icon)
            .ghost()
            .size(ControlSize::Sm)
            .on_click(hand.press(|app, _, cx| app.set(|settings| settings.paused = !settings.paused, cx)));
        TopBar::new("top").trail([home, here]).action(feed)
    }

    /// The moment shown, and how the watch stands now.
    fn foot(&self) -> StatusLine {
        let line = match (self.shown_at(), self.settings().paused) {
            (Some(at), _) => StatusLine::new().note(format!("Playing back {}", clock(at))),
            (None, true) => StatusLine::new().note(format!("Paused at {}", clock(self.now()))),
            (None, false) => StatusLine::new()
                .live()
                .tone(StatusTone::Live)
                .note(format!("Live {}", clock(self.now()))),
        };
        let tracks = &self.live().tracks;
        let hostile = tracks
            .iter()
            .filter(|track| track.affiliation == TrackAffiliation::Hostile);
        let item = |value: usize, label: &'static str| StatusItem::new(value.to_string()).label(label);
        line.item(item(tracks.len(), "tracks"))
            .item(item(hostile.count(), "hostile"))
            .item(item(self.open_tasks().count(), "open tasks"))
            .item(StatusItem::new(format!("{}×", self.settings().speed)).label("speed"))
    }

    /// Six hours back to the live edge, with how busy each stretch was.
    fn timeline(&self, hand: &Hand) -> PlaybackTimeline {
        let from = self.now() - BACK;
        PlaybackTimeline::new("timeline", from, self.now())
            .label("Harbor watch")
            .value(self.shown_at().map(|at| at.max(from)))
            .activity(self.activity.iter().copied())
            .rate(60.0)
            .zone(Zone::utc())
            .on_change(hand.hear(|app, at: &Option<i64>, _, _| app.show(*at)))
    }
}

impl Render for Harbor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        let page = self.page();
        if matches!(page, Some(Page::Watch | Page::Zones)) {
            map::open(self, cx);
        }
        let drawn = match page {
            Some(Page::Watch) => pages::watch::draw(self, &hand, cx).into_any_element(),
            Some(Page::Tasks) => pages::tasks::draw(self, &hand, window, cx).into_any_element(),
            Some(Page::Zones) => pages::zones::draw(self, &hand, cx).into_any_element(),
            Some(Page::Log) => pages::log::draw(self, &hand, cx).into_any_element(),
            None => {
                let home = hand.go("watch");
                let address = format!("#/{}", self.frame.path.join("/"));
                let missing = NotFound::new("missing", address).on_home(move |_, window, cx| home(window, cx));
                ShellPage::new().fill().child(missing).into_any_element()
            }
        };
        let places = self.places(page, &hand);
        let commands = self.commands(&places, &hand, window, cx);
        let (home, account) = (hand.go("watch"), hand.clone());
        let rail = Rail::new("rail", "Harbor watch", places)
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, ME, &account));
        let mut shell = Shell::new("harbor")
            .rail(rail)
            .top(self.top(page, &hand))
            .foot(self.foot())
            .route(SharedString::from(self.frame.path.join("/")))
            .commands(commands)
            .palette(|palette| palette.filter(PaletteFilter::Terms));
        if page == Some(Page::Watch) {
            shell = shell.bottom(self.timeline(&hand));
        }
        let section = self.frame.settings.clone();
        let settings = section.map(|section| settings::draw(self, section, &hand, window, cx));
        div()
            .size_full()
            .child(shell.child(drawn))
            .children(dialogs::draw(self, &hand, cx))
            .children(settings)
            .children(reset_question(&self.frame, &hand))
    }
}
