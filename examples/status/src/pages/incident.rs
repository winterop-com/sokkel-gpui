//! One incident: its updates in order, a form to post the next, and its facts, each changed in
//! place.

use gpui::{AnyElement, Context, Entity, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    AsideWidth, Button, ControlSize, DescriptionList, Empty, Fact, FactLayout, FormBar, InlineEdit, MetaLine,
    PageHeader, Section, Segment, Segmented, Select, Split, Switch, TagChips, TextField, TextareaState, Timeline,
    TimelineEvent, col, icons, now, row,
};

use crate::board::{Board, Hand, ME};
use crate::data::{Incident, PEOPLE, SEVERITIES, STATES, Severity, State};
use crate::parts::{Cx, people, person, state, to, when};
use crate::words::lasted;

/// The form that posts an update.
pub struct Post {
    message: Entity<TextareaState>,
    /// The state chosen for the update, and the incident it was chosen for as it stood then: a new
    /// update, from here or from the responder, moves the form on to the state after it.
    chosen: Option<(String, State, State)>,
}

impl Post {
    pub fn new(window: &mut Window, cx: &mut Context<Board>) -> Self {
        let message = cx.new(|cx| TextareaState::new(window, cx));
        cx.observe(&message, |_, _, cx| cx.notify()).detach();
        Self { message, chosen: None }
    }

    fn state(&self, row: &Incident) -> State {
        match &self.chosen {
            Some((id, was, chosen)) if *id == row.id && *was == row.state => *chosen,
            _ => STATES
                .into_iter()
                .find(|state| *state > row.state)
                .unwrap_or(State::Resolved),
        }
    }
}

/// Saves what an editor on the page gives into the incident.
fn save<V: ToOwned + ?Sized>(
    id: &str,
    hand: &Hand,
    put: impl Fn(&mut Incident, &V) + 'static,
) -> impl Fn(&V, &mut Window, &mut gpui::App) + 'static
where
    V::Owned: 'static,
{
    let id = id.to_owned();
    hand.hear(move |board, value: &V, window, cx| board.update_incident(&id, |row| put(row, value), window, cx))
}

fn header(row: &Incident, hand: &Hand, cx: &Cx) -> PageHeader {
    let title = InlineEdit::text("title", "Title", row.title.clone())
        .title()
        .check(|title| title.trim().is_empty().then_some("An incident needs a title."))
        .on_save(save(&row.id, hand, |row, title: &SharedString| {
            title.trim().clone_into(&mut row.title);
        }));
    let took = lasted(row.resolved.unwrap_or_else(|| now(cx)) - row.opened);
    let mut facts = MetaLine::new().item(format!("{} {took}", if row.open() { "Open for" } else { "Lasted" }));
    if row.cause.is_some() && row.open() {
        facts = facts.item("the on-call responder posts until you do");
    }
    let turned = row.id.clone();
    let turn = hand.press(move |board, window, cx| board.turn(&turned, window, cx));
    let turn = match row.open() {
        true => Button::new("turn", "Resolve").icon(icons::CHECK),
        false => Button::new("turn", "Reopen").icon(icons::ROTATE_CCW).outline(),
    }
    .on_click(turn);
    let header = PageHeader::new("header", row.title.clone())
        .title_element(title)
        .code(row.code.clone())
        .on_back(to(hand, "incidents"))
        .meta(
            sokkel_gpui::row()
                .flex_wrap()
                .gap(px(6.0))
                .child(state(&row.id, row.state.word(), cx))
                .child(state(&row.id, row.severity.word(), cx))
                .child(facts),
        );
    let header = match row.public {
        true => header.action(
            Button::new("status-page", "Status page")
                .outline()
                .icon(icons::EXTERNAL_LINK)
                .on_click(to(hand, "public")),
        ),
        false => header,
    };
    header.action(turn)
}

fn details(board: &Board, incident: &Incident, hand: &Hand, cx: &Cx) -> Section {
    let clock = board.clock(cx);
    let severity = Segmented::new(
        "severity",
        "Severity",
        SEVERITIES.map(|one| Segment::new(one.word(), one.label())),
    )
    .value(SharedString::from(incident.severity.word()))
    .on_change(save(&incident.id, hand, |row, word: &SharedString| {
        row.severity = Severity::of(word).unwrap_or(row.severity);
    }));
    let assignee = Select::new("assignee", "Assignee", people(PEOPLE))
        .value(SharedString::from(incident.assignee.clone()))
        .full()
        .on_change(save(&incident.id, hand, |row, name: &SharedString| {
            row.assignee = name.to_string();
        }));
    let on_call = board.on_call_now().to_owned();
    let give = (on_call != incident.assignee).then(|| {
        let id = incident.id.clone();
        Button::new("give", format!("Assign to {on_call}, on call"))
            .outline()
            .size(ControlSize::Sm)
            .icon(icons::PHONE_CALL)
            .on_click(hand.press(move |board, window, cx| {
                board.update_incident(&id, |row| row.assignee.clone_from(&on_call), window, cx);
            }))
    });
    let public = Switch::new("public", "On the status page")
        .checked(incident.public)
        .on_change(save(&incident.id, hand, |row, shown: &bool| row.public = *shown));
    let resolved = incident
        .resolved
        .map_or_else(|| "Not yet".into(), |at| clock.moment(at));
    Section::new("details", "Details").child(
        DescriptionList::new([
            Fact::element("Severity", div().flex().child(severity)),
            Fact::element("Assignee", col().w_full().gap(px(6.0)).child(assignee).children(give)),
            Fact::element("Touches", TagChips::new("touches", incident.touches()).wrap()),
            Fact::new("Opened", clock.moment(incident.opened)).numeric(),
            Fact::new("Resolved", resolved).numeric(),
            Fact::element("On the status page", public),
        ])
        .layout(FactLayout::Stacked),
    )
}

fn post(board: &Board, incident: &Incident, hand: &Hand, cx: &Cx) -> Section {
    let form = &board.post;
    let next = form.state(incident);
    let message = form.message.read(cx).value();
    let (id, was) = (incident.id.clone(), incident.state);
    let states = Segmented::new(
        "state",
        "State after the update",
        STATES.map(|state| Segment::new(state.word(), state.label())),
    )
    .value(SharedString::from(next.word()))
    .on_change(hand.hear(move |board, word: &SharedString, _, _| {
        board.post.chosen = State::of(word).map(|state| (id.clone(), was, state));
    }));
    let field = TextField::area(&form.message, "Update")
        .rows(3)
        .placeholder(match next {
            State::Resolved => "What fixed it.",
            _ => "What you know now, and what happens next.",
        });
    let id = incident.id.clone();
    let send = Button::new("post", "Post")
        .icon(icons::SEND)
        .reason(message.trim().is_empty().then(|| "Write what changed first.".into()))
        .on_click(hand.press(move |board, window, cx| {
            let message = board.post.message.read(cx).value().trim().to_owned();
            board.post_update(&id, next, &message, window, cx);
            let field = board.post.message.clone();
            field.update(cx, |field, cx| field.set_value("", window, cx));
        }));
    Section::new("post-update", "Post an update")
        .description("It goes on the timeline, and on the status page while the incident is shown there.")
        .child(
            col()
                .gap(px(12.0))
                .child(div().flex().child(states))
                .child(field)
                .child(FormBar::new().at_end().note(format!("Posted as {ME}")).child(send)),
        )
}

fn updates(board: &Board, incident: &Incident, cx: &Cx) -> Section {
    let clock = board.clock(cx);
    let posted = incident.updates.len();
    let events = incident.updates.iter().enumerate().map(|(back, update)| {
        let id = SharedString::from(format!("update-{}", posted - back));
        let words = format!("\u{b7} {} \u{b7} {}", update.state.label(), clock.moment(update.at));
        let detail = row().flex_wrap().gap(px(4.0)).child(person(&update.by)).child(words);
        TimelineEvent::new(id.clone(), update.message.clone())
            .at(when(&id, update.at))
            .detail(detail)
            .tone(update.state.word())
    });
    Section::new("updates", "Updates")
        .meta(posted.to_string())
        .child(Timeline::new("updates-list", events.collect::<Vec<_>>()))
}

pub fn draw(board: &Board, id: &str, hand: &Hand, _: &mut Window, cx: &mut Cx) -> Vec<AnyElement> {
    let Some(incident) = board.incident(id) else {
        let every = Button::new("every", "Every incident")
            .outline()
            .on_click(to(hand, "incidents"));
        let missing = Empty::new("missing", "No such incident")
            .icon(icons::FILE_QUESTION)
            .description("It may have been removed when the demo data was reset.")
            .action(every);
        return vec![missing.into_any_element()];
    };
    let main = Stacked([
        post(board, incident, hand, cx).into_any_element(),
        updates(board, incident, cx).into_any_element(),
    ]);
    vec![
        header(incident, hand, cx).into_any_element(),
        Split::new("split", main, details(board, incident, hand, cx))
            .width(AsideWidth::Lg)
            .into_any_element(),
    ]
}

/// Sections under each other, as far apart as the density has them.
#[derive(IntoElement)]
pub struct Stacked<const N: usize>(pub [AnyElement; N]);

impl<const N: usize> RenderOnce for Stacked<N> {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let gap = sokkel_gpui::tokens(window, cx).density("section-gap");
        col().w_full().min_w_0().gap(gap).children(self.0)
    }
}
