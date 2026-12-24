//! How conversations behave, how lively the teammates are, and the look.

use gpui::{Context, IntoElement, SharedString};
use sokkel_gpui::{Segment, Segmented, Setting, SettingsGroup, SettingsSection, Switch, icons};
use tidevann_shared::{appearance_section, settings_dialog};

use crate::app::{Chat, Hand, Prefs};
use crate::teammates::Pace;

const PACES: [(Pace, &str, &str); 3] = [
    (Pace::Off, "off", "Only answer"),
    (Pace::Calm, "calm", "Calm"),
    (Pace::Busy, "busy", "Busy"),
];

pub fn draw(app: &Chat, section: SharedString, hand: &Hand, cx: &Context<Chat>) -> impl IntoElement + use<> {
    let switch = |id: &'static str, title: &'static str, about: &'static str, on, put: fn(&mut Prefs, bool)| {
        let control = Switch::new(id, title)
            .checked(on)
            .on_change(hand.hear(move |app, on: &bool, _, _| put(&mut app.prefs, *on)));
        Setting::new(title, control).description(about)
    };
    let conversations = [
        switch(
            "formatting",
            "Formatting toolbar",
            "Show bold, lists, links and code above the message box when a conversation opens.",
            app.prefs.formatting,
            |prefs, on| prefs.formatting = on,
        ),
        switch(
            "typing",
            "Who is typing",
            "Say under the messages who is writing in the conversation or the thread.",
            app.prefs.typing,
            |prefs, on| prefs.typing = on,
        ),
    ];
    let pace = PACES.iter().find(|(pace, ..)| *pace == app.prefs.pace);
    let pace = Segmented::new(
        "pace",
        "How lively",
        PACES.map(|(_, id, label)| Segment::new(id, label)),
    )
    .value(pace.map(|(_, id, _)| SharedString::from(*id)))
    .on_change(hand.hear(|app, to: &SharedString, _, _| {
        if let Some((pace, ..)) = PACES.iter().find(|(_, id, _)| to == id) {
            app.prefs.pace = *pace;
        }
    }));
    let pace = Setting::new("How lively", pace).description(
        "How often ada’s teammates post, reply and react on their own. Whatever is chosen, they answer when written to or mentioned.",
    );
    let chat = [
        SettingsSection::new("conversations", "Conversations", conversations).icon(icons::MESSAGE_SQUARE),
        SettingsSection::new("teammates", "Teammates", [pace]).icon(icons::USERS),
    ];
    let groups = [
        SettingsGroup::new(Some("Chat".into()), chat),
        SettingsGroup::new(Some("You".into()), [appearance_section::<Chat>(cx)]),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}
