//! The viewer's settings: playback, captions, history, the look, and what this device keeps.

use gpui::{App, IntoElement, SharedString};
use sokkel_gpui::{
    Button, CAPTION_SIZES, CaptionBackground, CaptionColor, CaptionEdge, CaptionStyle, ControlSize, Segment, Segmented,
    Select, SelectOption, Setting, SettingLayout, SettingsGroup, SettingsSection, Switch, icons,
};
use sokkel_gpui_media::MEDIA_RATES;
use tidevann_shared::{Demo as _, appearance_section, demo_section, settings_dialog};

use crate::app::{Hand, VideoSite, say};
use crate::clips::Rendition;
use crate::data::Prefs;
use crate::format::{bytes_of, plural};

fn color_word(color: CaptionColor) -> &'static str {
    match color {
        CaptionColor::White => "White",
        CaptionColor::Yellow => "Yellow",
        CaptionColor::Green => "Green",
        CaptionColor::Cyan => "Cyan",
        CaptionColor::Magenta => "Magenta",
    }
}

fn background_word(background: CaptionBackground) -> &'static str {
    match background {
        CaptionBackground::None => "None",
        CaptionBackground::Translucent => "Translucent",
        CaptionBackground::Solid => "Solid",
    }
}

fn edge_word(edge: CaptionEdge) -> &'static str {
    match edge {
        CaptionEdge::Outline => "Outline",
        CaptionEdge::Shadow => "Drop shadow",
        CaptionEdge::None => "None",
    }
}

/// A setting that is on or off.
fn switch(
    hand: &Hand,
    id: &'static str,
    title: &'static str,
    says: &'static str,
    on: bool,
    put: fn(&mut Prefs, bool),
) -> Setting {
    let turn = hand.hear(move |app, on: &bool, _, _| put(&mut app.prefs, *on));
    Setting::new(title, Switch::new(id, title).checked(on).on_change(turn)).description(says)
}

pub fn draw(app: &VideoSite, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let puts_back = "Puts back the channels followed, the history, playlists, likes, comments and these settings as \
                     the demo started, and lets the downloads go.";
    let groups = [
        SettingsGroup::new(Some("Player".into()), [playback(app, hand), captions(app, hand)]),
        SettingsGroup::new(
            Some("You".into()),
            [history(app, hand), appearance_section::<VideoSite>(cx)],
        ),
        SettingsGroup::new(
            Some("This device".into()),
            [storage(app, hand), demo_section(puts_back, hand)],
        ),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}

fn playback(app: &VideoSite, hand: &Hand) -> SettingsSection {
    let prefs = &app.prefs;
    let speeds = MEDIA_RATES.map(|rate| {
        let word = match rate {
            1.0 => "Normal".to_owned(),
            rate => format!("{rate}×"),
        };
        SelectOption::new(rate.to_string(), word)
    });
    let speed = Select::new("speed", "Speed", speeds)
        .value(SharedString::from(prefs.rate.to_string()))
        .on_change(hand.hear(|app, to: &SharedString, _, _| {
            if let Ok(rate) = to.parse() {
                app.prefs.rate = rate;
            }
        }));
    let sizes = Rendition::ALL.map(|one| Segment::new(one.key(), one.label()));
    let sizes = [Segment::new("auto", "Auto")].into_iter().chain(sizes);
    let quality = Segmented::new("quality", "Quality", sizes)
        .value(SharedString::from(prefs.quality.map_or("auto", Rendition::key)))
        .on_change(hand.hear(|app, to: &SharedString, _, _| app.choose_quality(to)));
    let settings = [
        switch(
            hand,
            "autoplay",
            "Autoplay",
            "When a video ends, Up next counts down and plays the next one. Off, it waits for Play now.",
            prefs.autoplay,
            |prefs, on| prefs.autoplay = on,
        )
        .keywords(["next", "up next", "countdown"]),
        switch(
            hand,
            "theater",
            "Theater mode",
            "The player as wide as the page, with what plays next under it.",
            prefs.theater,
            |prefs, on| prefs.theater = on,
        )
        .keywords(["wide", "cinema"]),
        Setting::new("Speed", speed)
            .description("The speed every video starts at. Picking one in the player keeps it here too.")
            .keywords(["rate", "faster", "slower"]),
        Setting::new("Quality", quality)
            .description(
                "Auto plays 480p where the window is wide and 360p on a phone; a higher quality takes longer to paint.",
            )
            .keywords(["resolution", "rendition", "720p", "480p"])
            .layout(SettingLayout::Below),
        switch(
            hand,
            "stats",
            "Stats over the picture",
            "The picture size, bitrate, link speed, buffer and dropped frames while a video plays. The I key turns \
             them on and off.",
            prefs.stats,
            |prefs, on| prefs.stats = on,
        )
        .keywords(["nerd", "bitrate", "debug"]),
    ];
    SettingsSection::new("playback", "Playback", settings).icon(icons::PLAY)
}

/// Hears a way the captions look, by its key, and puts it in their style.
fn restyle<V: 'static>(
    hand: &Hand,
    read: impl Fn(&str) -> Option<V> + 'static,
    put: fn(&mut CaptionStyle, V),
) -> impl Fn(&SharedString, &mut gpui::Window, &mut App) + 'static {
    hand.hear(move |app, to: &SharedString, _, _| {
        if let Some(value) = read(to) {
            let mut style = app.prefs.captions.style();
            put(&mut style, value);
            app.prefs.captions.restyle(style);
        }
    })
}

fn captions(app: &VideoSite, hand: &Hand) -> SettingsSection {
    let style = app.prefs.captions.style();
    let sizes = CAPTION_SIZES.map(|size| Segment::new(size.to_string(), format!("{:.0}%", size * 100.0)));
    let size = Segmented::new("caption-size", "Caption size", sizes)
        .value(SharedString::from(style.size.to_string()))
        .on_change(restyle(hand, |to| to.parse().ok(), |style, size| style.size = size));
    let colors = CaptionColor::ALL
        .iter()
        .copied()
        .map(|color| SelectOption::new(color.key(), color_word(color)));
    let color = Select::new("caption-color", "Caption color", colors)
        .value(SharedString::from(style.color.key()))
        .on_change(restyle(
            hand,
            |to| CaptionColor::ALL.iter().copied().find(|one| one.key() == to),
            |style, color| style.color = color,
        ));
    let grounds = CaptionBackground::ALL
        .iter()
        .copied()
        .map(|ground| Segment::new(ground.key(), background_word(ground)));
    let ground = Segmented::new("caption-background", "Caption background", grounds)
        .value(SharedString::from(style.background.key()))
        .on_change(restyle(
            hand,
            |to| CaptionBackground::ALL.iter().copied().find(|one| one.key() == to),
            |style, ground| style.background = ground,
        ));
    let edges = CaptionEdge::ALL
        .iter()
        .copied()
        .map(|edge| Segment::new(edge.key(), edge_word(edge)));
    let edge = Segmented::new("caption-edge", "Caption edge", edges)
        .value(SharedString::from(style.edge.key()))
        .on_change(restyle(
            hand,
            |to| CaptionEdge::ALL.iter().copied().find(|one| one.key() == to),
            |style, edge| style.edge = edge,
        ));
    let settings = [
        switch(
            hand,
            "captions-on",
            "Show captions",
            "Captions on every video that has them. The C key and the captions menu in the player set the same.",
            app.prefs.captions.on,
            |prefs, on| prefs.captions.on = on,
        )
        .keywords(["subtitles"]),
        Setting::new("Size", size).layout(SettingLayout::Below),
        Setting::new("Color", color),
        Setting::new("Background", ground).layout(SettingLayout::Below),
        Setting::new("Edge", edge).layout(SettingLayout::Below),
    ];
    SettingsSection::new("captions", "Captions", settings).icon(icons::CAPTIONS)
}

fn small(id: &'static str, label: &'static str) -> Button {
    Button::new(id, label).size(ControlSize::Sm).outline()
}

fn history(app: &VideoSite, hand: &Hand) -> SettingsSection {
    let count = app.keeps.history.rows().len();
    let clear = small("clear-history", "Clear")
        .disabled(count == 0)
        .on_click(hand.press(|app, _, _| app.go("history/clear")));
    let settings = [
        switch(
            hand,
            "keep",
            "Keep watch history",
            "Remembers what you watch and where you stopped, so a video picks up there.",
            app.prefs.history,
            |prefs, on| prefs.history = on,
        )
        .keywords(["resume", "pause history"]),
        Setting::new("Clear watch history", clear)
            .description(format!("{} in your history now.", plural(count, "video"))),
    ];
    SettingsSection::new("history", "History", settings).icon(icons::HISTORY)
}

fn storage(app: &VideoSite, hand: &Hand) -> SettingsSection {
    let (count, bytes) = app.stills.kept();
    let clear = small("clear-stills", "Clear").on_click(hand.press(|app, window, cx| {
        app.stills.clear(window, cx);
        say("Stills cleared", window, cx);
    }));
    let downloads = app.keeps.downloads.rows().len();
    let open = small("open-downloads", "Open").on_click(hand.press(|app, _, _| app.go("downloads")));
    let settings = [
        Setting::new("Stills", clear)
            .description(
                "Every video’s still is painted the first time it shows, then kept so it shows at once the next time. \
                 Clearing paints each again when next shown; downloads stay.",
            )
            .note(format!("{} kept, {}", plural(count, "still"), bytes_of(bytes)))
            .keywords(["cache", "space", "clips"]),
        Setting::new("Downloads", open).description(format!(
            "{}, {}, kept to watch without the site.",
            plural(downloads, "video"),
            bytes_of(app.keeps.downloaded())
        )),
    ];
    SettingsSection::new("storage", "Storage", settings)
        .icon(icons::HARD_DRIVE)
        .no_reset()
}
