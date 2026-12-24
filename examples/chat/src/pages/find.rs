//! The workspace searched: messages, conversations and people.

use gpui::{AnyElement, Context, SharedString};
use sokkel_gpui::{
    AvatarSize, PageHeader, PersonAvatar, SearchChosen, SearchFacet, SearchGroup, SearchHit, SearchResult,
    SearchResults, count_facets, filter_groups, icons, query_words,
};
use tidevann_shared::Demo as _;

use super::page;
use crate::app::{Chat, Hand};
use crate::model::{Kind, PEOPLE, Talks};
use crate::words::{Clock, excerpt};

const MESSAGES: &str = "messages";
const CONVERSATIONS: &str = "conversations";

/// Everything holding every word of a query: messages, the newest first, conversations by name and
/// topic, and people by name, handle, role and team, each message faceted by its conversation and
/// author.
pub fn searched(talks: &Talks, query: &str, clock: &Clock) -> Vec<SearchGroup> {
    let words = query_words(query);
    if words.is_empty() {
        return Vec::new();
    }
    let holds = |text: String| {
        let text = text.to_lowercase();
        words.iter().all(|word| text.contains(word.as_str()))
    };
    let said = talks.said().rev().filter(|message| {
        let files: Vec<&str> = message.files.iter().map(|file| file.name.as_str()).collect();
        holds(format!("{} {}", message.text, files.join(" ")))
    });
    let messages = said.map(|message| {
        let channel = talks.title(&message.channel);
        let title = match (excerpt(&message.text, 100), message.files.first()) {
            (none, Some(file)) if none.is_empty() => file.name.clone(),
            (title, _) => title,
        };
        let thread = if message.parent.is_some() { ", in a thread" } else { "" };
        SearchResult::new(message.id.clone(), title)
            .detail(Some(format!("{} in {channel}{thread}", message.author).into()))
            .meta(Some(clock.listed(message.at).into()))
            .icon(icons::MESSAGE_SQUARE)
            .facet("channel", channel)
            .facet("person", message.author.clone())
    });
    let rooms = talks.channels.rows().iter();
    let rooms = rooms.filter(|channel| holds(format!("{} {}", channel.name, channel.topic)));
    let rooms = rooms.map(|channel| {
        let (icon, detail) = match channel.kind {
            Kind::Private => (icons::LOCK, channel.topic.clone()),
            Kind::Channel => (icons::HASH, channel.topic.clone()),
            Kind::Direct => (icons::MESSAGE_SQUARE, "Direct message".to_owned()),
        };
        SearchResult::new(channel.id.clone(), channel.title())
            .detail(Some(detail.into()))
            .icon(icon)
    });
    let people = PEOPLE
        .iter()
        .filter(|person| holds(format!("{} {} {} {}", person.name, person.id, person.role, person.team)));
    let people = people.map(|person| {
        SearchResult::new(person.id, person.name)
            .detail(Some(format!("@{}, {}", person.id, person.role).into()))
            .artwork(move |_, _| PersonAvatar::new(person.id).size(AvatarSize::Sm))
            .round()
    });
    vec![
        SearchGroup::new(MESSAGES, "Messages", messages),
        SearchGroup::new(CONVERSATIONS, "Conversations", rooms),
        SearchGroup::new("people", "People", people),
    ]
}

impl Chat {
    /// Opens what a search found: a message where it was said, a conversation, or a person.
    pub fn open_found(&mut self, hit: &SearchHit, cx: &gpui::App) {
        let id = &hit.result.id;
        match hit.kind.as_ref() {
            MESSAGES => self.land(id, cx),
            CONVERSATIONS => self.go(&format!("c/{id}")),
            _ => self.go(&format!("people/{id}")),
        }
    }
}

/// Everything found, narrowed by kind, conversation and author.
pub fn draw(app: &Chat, hand: &Hand, cx: &Context<Chat>) -> Vec<AnyElement> {
    let query = app.find.read(cx).value();
    let groups = searched(&app.talks, &query, &app.clock(cx));
    let facets = [
        SearchFacet::new("channel", "Conversation"),
        SearchFacet::new("person", "From"),
    ];
    let empty: SharedString = match query.trim() {
        "" => "Type a word to search every conversation.".into(),
        said => format!("Nothing holds “{said}”.").into(),
    };
    let head =
        PageHeader::new("find", "Search").description("Every message, conversation and person holding all the words.");
    let results = SearchResults::new("results", &app.find, filter_groups(&groups, &app.chosen))
        .facets(count_facets(&groups, facets, &app.chosen, "Found"))
        .chosen(app.chosen.clone())
        .on_chosen_change(hand.hear(|app, chosen: &SearchChosen, _, _| app.chosen = chosen.clone()))
        .on_open(hand.hear(|app, hit: &SearchHit, _, cx| app.open_found(hit, cx)))
        .placeholder("Search")
        .empty(empty);
    page(head, results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sokkel_gpui::Zone;

    #[test]
    fn a_search_finds_what_holds_every_word() {
        let clock = Clock {
            now: 1_794_992_400_000,
            zone: Zone::utc(),
        };
        let talks = Talks::seeded(clock.now);
        let found = |query: &str| {
            let groups = searched(&talks, query, &clock);
            let ids = |group: &SearchGroup| group.results.iter().map(|one| one.id.to_string()).collect::<Vec<_>>();
            groups.iter().map(ids).collect::<Vec<_>>()
        };
        assert!(found("  ").is_empty());
        assert_eq!(
            found("Validate"),
            [vec!["r-2", "m-8", "m-harbor-starter", "m-20"], vec![], vec![]]
        );
        assert_eq!(found("orders csv")[0], ["m-9"], "by a file's name");
        assert_eq!(found("dahl engineer")[2], ["linus"]);
        assert_eq!(found("call only")[1], ["on-call"]);
        let reply = searched(&talks, "strict", &clock).remove(0).results.remove(0);
        assert_eq!(reply.detail.as_deref(), Some("linus in #harbor, in a thread"));
    }
}
