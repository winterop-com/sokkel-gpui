//! The details of an event (after sokkel-ui's `EventDetails`), for its popover or a dialog.

use std::rc::Rc;

use gpui::{AnyElement, App, Div, ImageSource, Role, SharedString, Window, div, prelude::*, px};

use crate::dates::on_clock;
use crate::{
    AvatarSize, CalendarEvent, Icon, PersonAvatar, Segment, Segmented, TextExt, TextRole, Tokens, Weight, Zone, col,
    icons, phrase, row, tokens, word,
};

/// The answer of a person who has an invitation to an event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EventReply {
    Accepted,
    Tentative,
    Declined,
    /// No answer yet.
    #[default]
    Unanswered,
}

impl EventReply {
    const ALL: [Self; 4] = [Self::Accepted, Self::Tentative, Self::Declined, Self::Unanswered];

    fn key(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Tentative => "tentative",
            Self::Declined => "declined",
            Self::Unanswered => "none",
        }
    }

    /// The words of the reply in a list of people: `Going`, `Not answered`.
    pub fn label(self, cx: &App) -> SharedString {
        word(cx, &format!("eventDetails.{}", self.key()))
    }
}

/// A person at an event.
#[derive(Clone)]
pub struct EventPerson {
    pub name: SharedString,
    pub image: Option<ImageSource>,
    /// The person's answer. If it is given, the list shows the answer of each person.
    pub reply: Option<EventReply>,
    pub organizer: bool,
}

impl EventPerson {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            image: None,
            reply: None,
            organizer: false,
        }
    }

    pub fn image(mut self, image: impl Into<ImageSource>) -> Self {
        self.image = Some(image.into());
        self
    }

    pub fn reply(mut self, reply: impl Into<Option<EventReply>>) -> Self {
        self.reply = reply.into();
        self
    }

    /// The person who made the event, first in the list.
    pub fn organizer(mut self) -> Self {
        self.organizer = true;
        self
    }
}

type Answer = Rc<dyn Fn(&EventReply, &mut Window, &mut App)>;

/// The details of an event: its color and title above its time, a line for each fact about it, its place and its
/// people. Then come notes, the user's own answer and actions.
#[derive(IntoElement)]
pub struct EventDetails {
    event: CalendarEvent,
    zone: Option<Zone>,
    code: bool,
    facts: Vec<(Icon, AnyElement)>,
    location: Option<SharedString>,
    people: Vec<EventPerson>,
    shown: usize,
    reply: EventReply,
    answer: Option<Answer>,
    notes: Option<SharedString>,
    actions: Vec<AnyElement>,
}

impl EventDetails {
    pub fn new(event: &CalendarEvent) -> Self {
        Self {
            event: event.clone(),
            zone: None,
            code: false,
            facts: Vec::new(),
            location: None,
            people: Vec::new(),
            shown: 5,
            reply: EventReply::Unanswered,
            answer: None,
            notes: None,
            actions: Vec::new(),
        }
    }

    /// The time zone for the times. The default is the app's zone.
    pub fn zone(mut self, zone: Zone) -> Self {
        self.zone = Some(zone);
        self
    }

    /// Shows the title in the code face, as for the name of a job.
    pub fn code(mut self) -> Self {
        self.code = true;
        self
    }

    /// A line with its own icon: the calendar, the state of a run, or a host.
    pub fn fact(mut self, icon: Icon, content: impl IntoElement) -> Self {
        self.facts.push((icon, content.into_any_element()));
        self
    }

    pub fn location(mut self, place: impl Into<Option<SharedString>>) -> Self {
        self.location = place.into();
        self
    }

    pub fn people(mut self, people: impl IntoIterator<Item = EventPerson>) -> Self {
        self.people = people.into_iter().collect();
        self
    }

    /// The number of people that show before the list counts the others. The default is five.
    pub fn people_shown(mut self, most: usize) -> Self {
        self.shown = most;
        self
    }

    /// The user's own answer. [`Self::on_reply`] adds the question.
    pub fn reply(mut self, reply: EventReply) -> Self {
        self.reply = reply;
        self
    }

    /// Asks the user if they come to the event. Called with the answer.
    pub fn on_reply(mut self, answer: impl Fn(&EventReply, &mut Window, &mut App) + 'static) -> Self {
        self.answer = Some(Rc::new(answer));
        self
    }

    pub fn notes(mut self, notes: impl Into<Option<SharedString>>) -> Self {
        self.notes = notes.into();
        self
    }

    /// A control at the bottom.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

/// `Thursday, December 3, 13:00 - 14:00`, a whole day, or the days it lasts.
fn when(event: &CalendarEvent, zone: &Zone, cx: &App) -> SharedString {
    let (start, end) = (on_clock(event.start, zone), on_clock(event.end, zone));
    let span = match (event.all_day, start.0 == end.0) {
        (false, _) => "time",
        (true, true) => "day",
        (true, false) => "days",
    };
    let args = [("span", span.into()), ("start", start.into()), ("end", end.into())];
    phrase(cx, "eventDetails.when", &args)
}

/// The mark on a picture for what its person answered.
fn mark(reply: EventReply, t: &Tokens) -> Option<Div> {
    let ink = t.color("on-fill");
    let (ground, sign) = match reply {
        EventReply::Accepted => ("good", icons::CHECK.size(px(8.0)).ink(ink).into_any_element()),
        EventReply::Declined => ("critical", icons::X.size(px(8.0)).ink(ink).into_any_element()),
        EventReply::Tentative => {
            let sign = div().text_role(t, TextRole::TwoXs).weight(t, Weight::Bold);
            ("warning", sign.line_height(px(12.0)).child("?").into_any_element())
        }
        EventReply::Unanswered => return None,
    };
    let apart = crate::Outline {
        color: t.color("popover"),
        width: px(1.0),
        offset: px(0.0),
    };
    Some(
        row()
            .absolute()
            .right(px(-2.0))
            .bottom(px(-2.0))
            .size(px(12.0))
            .justify_center()
            .rounded_full()
            .bg(t.color(ground))
            .text_color(ink)
            .child(crate::ring(apart, px(6.0), px(0.0)))
            .child(sign),
    )
}

impl RenderOnce for EventDetails {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let zone = self.zone.clone().unwrap_or_else(|| crate::zone(cx));
        let (muted, faint) = (t.color("muted-foreground"), t.color("faint"));
        let title = t.role(TextRole::Title);
        let head = row()
            .min_w_0()
            .items_start()
            .gap(px(8.0))
            .child(
                div()
                    .flex_none()
                    .mt(px((title.line_height - 10.0) / 2.0))
                    .size(px(10.0))
                    .rounded(t.length("radius-sm"))
                    .bg(self.event.color.fill(&t)),
            )
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        div()
                            .id("title")
                            .role(Role::Heading)
                            .aria_level(3)
                            .map(|el| {
                                if self.code {
                                    el.code_role(&t, TextRole::Title)
                                        .font_family(t.mono(t.weight(Weight::Semibold)))
                                } else {
                                    el.text_role(&t, TextRole::Title).weight(&t, Weight::Semibold)
                                }
                            })
                            .child(self.event.title.clone()),
                    )
                    .child(
                        row()
                            .items_start()
                            .gap(px(6.0))
                            .text_role(&t, TextRole::Body)
                            .text_color(muted)
                            .child(
                                row()
                                    .flex_none()
                                    .h(px(t.role(TextRole::Body).line_height))
                                    .child(icons::CLOCK.size(px(14.0)).ink(muted)),
                            )
                            .child(div().flex_1().min_w_0().child(when(&self.event, &zone, cx))),
                    ),
            );

        let line = |icon: Icon| row().min_w_0().gap(px(8.0)).child(icon.size(px(16.0)).ink(faint));
        let replied = self.people.iter().any(|person| person.reply.is_some());
        let rest = self.people.len().saturating_sub(self.shown);
        let mut lines: Vec<AnyElement> = Vec::new();
        for (icon, content) in self.facts {
            lines.push(
                line(icon)
                    .child(div().flex_1().min_w_0().child(content))
                    .into_any_element(),
            );
        }
        if let Some(place) = self.location {
            lines.push(
                line(icons::MAP_PIN)
                    .id("location")
                    .aria_label(word(cx, "eventDetails.location"))
                    .child(div().flex_1().min_w_0().truncate().child(place))
                    .into_any_element(),
            );
        }
        let more = || phrase(cx, "eventDetails.more", &[("count", rest.into())]);
        if !self.people.is_empty() {
            let own = line(icons::USERS)
                .id("people")
                .aria_label(word(cx, "eventDetails.people"));
            let own = if replied {
                let counts = EventReply::ALL.into_iter().filter_map(|reply| {
                    let given = |person: &&EventPerson| person.reply.unwrap_or_default() == reply;
                    let count = self.people.iter().filter(given).count();
                    let id = format!("eventDetails.{}Count", reply.key());
                    (count > 0).then(|| phrase(cx, &id, &[("count", count.into())]).to_string())
                });
                let counts = counts.collect::<Vec<_>>().join(", ");
                own.child(div().flex_1().min_w_0().text_color(muted).child(counts))
            } else {
                let faces = self.people.iter().take(self.shown).map(|person| {
                    PersonAvatar::new(person.name.clone())
                        .image(person.image.clone())
                        .size(AvatarSize::Xs)
                });
                let count = (rest > 0).then(|| {
                    row()
                        .h(px(20.0))
                        .min_w(px(20.0))
                        .justify_center()
                        .rounded_full()
                        .px(px(4.0))
                        .bg(t.color("muted"))
                        .text_role(&t, TextRole::TwoXs)
                        .weight(&t, Weight::Medium)
                        .text_color(muted)
                        .child(more())
                });
                let names: Vec<_> = self.people.iter().map(|person| person.name.to_string()).collect();
                own.child(row().flex_none().gap(px(2.0)).children(faces).children(count))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(muted)
                            .child(names.join(", ")),
                    )
            };
            lines.push(own.into_any_element());
        }
        let listed = replied.then(|| {
            let mut people = self.people.clone();
            people.sort_by_key(|person| !person.organizer);
            let small = |words: SharedString| {
                div()
                    .flex_none()
                    .text_role(&t, TextRole::Xs)
                    .text_color(muted)
                    .child(words)
            };
            let rows: Vec<_> = people
                .into_iter()
                .take(self.shown)
                .map(|person| {
                    let reply = person.reply.unwrap_or_default();
                    let said = (!person.organizer || person.reply.is_some()).then(|| small(reply.label(cx)));
                    let face = PersonAvatar::new(person.name.clone())
                        .image(person.image)
                        .size(AvatarSize::Xs);
                    row()
                        .min_w_0()
                        .gap(px(8.0))
                        .child(div().relative().flex_none().child(face).children(mark(reply, &t)))
                        .child(
                            row()
                                .flex_1()
                                .min_w_0()
                                .gap(px(8.0))
                                .child(div().min_w_0().truncate().child(person.name))
                                .children(person.organizer.then(|| small(word(cx, "eventDetails.organizer")))),
                        )
                        .children(said)
                })
                .collect();
            col()
                .min_w_0()
                .gap(px(4.0))
                .pl(px(24.0))
                .children(rows)
                .children((rest > 0).then(|| small(more())))
        });
        let foot = || {
            row()
                .flex_wrap()
                .gap(px(8.0))
                .border_t_1()
                .border_color(t.color("border"))
                .pt(px(12.0))
        };
        let question = self.answer.map(|answer| {
            let words = word(cx, "eventDetails.reply");
            let options = [
                Segment::new("accepted", word(cx, "eventDetails.yes")),
                Segment::new("tentative", word(cx, "eventDetails.maybe")),
                Segment::new("declined", word(cx, "eventDetails.no")),
            ];
            let value = (self.reply != EventReply::Unanswered).then(|| self.reply.key().into());
            foot()
                .justify_between()
                .child(div().text_role(&t, TextRole::Action).child(words.clone()))
                .child(
                    Segmented::new("reply", words, options)
                        .value(value)
                        .on_change(move |value, window, cx| {
                            let given = EventReply::ALL.into_iter().find(|reply| value.as_ref() == reply.key());
                            if let Some(reply) = given {
                                answer(&reply, window, cx);
                            }
                        }),
                )
        });
        let actions = (!self.actions.is_empty()).then(|| foot().justify_end().children(self.actions));
        col()
            .id("event-details")
            .min_w_0()
            .gap(px(12.0))
            .text_role(&t, TextRole::Body)
            .child(head)
            .children((!lines.is_empty()).then(|| col().min_w_0().gap(px(6.0)).children(lines)))
            .children(listed)
            .children(self.notes.map(|notes| div().line_height(px(20.0)).child(notes)))
            .children(question)
            .children(actions)
    }
}
