//! The palette: the pages, every form, what can be run, and a search over the responses and the
//! households.

use gpui::{App, SharedString, Task};
use sokkel_gpui::{
    CommandPalette, PaletteCommand, PaletteFoot, PaletteGroup, PaletteSearch, RailGroup, icons, place_commands,
};
use tidevann_shared::{MARK, demo_commands};

use crate::app::{Hand, Records};
use crate::data::forms::{form_of, forms};

/// How many of a kind a search shows.
const SHOWN: usize = 8;

pub fn commands(places: &[RailGroup], hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
    let forms = forms().iter().map(|form| {
        PaletteCommand::new(
            format!("form-{}", form.id),
            form.title,
            hand.go(format!("forms/{}", form.id)),
        )
        .icon(icons::CLIPBOARD_LIST)
        .code(form.id)
        .keywords([form.kind.label()])
    });
    let send = hand.act(|app, window, cx| app.send_all_on(window, cx));
    let check = hand.act(|app, _, cx| app.check(cx));
    let actions = [
        PaletteCommand::new("send-on", "Send on every received response", send)
            .icon(icons::SEND)
            .keywords(["forward"]),
        PaletteCommand::new("check-server", "Check the server again", check).icon(icons::SERVER_CRASH),
    ];
    place_commands(places, cx)
        .into_iter()
        .map(|group| group.title("Pages"))
        .chain([
            PaletteGroup::new("Forms", forms),
            PaletteGroup::new("Actions", actions).verb("Run"),
        ])
        .chain(demo_commands(hand, cx))
        .collect()
}

impl Records {
    /// The responses whose receipt starts with what is typed, and the households whose identifier
    /// holds it.
    fn find(&self, asked: &str, hand: &Hand) -> Vec<PaletteGroup> {
        let asked = asked.trim().to_lowercase();
        let receipts = self.backend.receipts.rows().iter();
        let responses = receipts
            .filter(|receipt| receipt.receipt.starts_with(&asked))
            .take(SHOWN);
        let responses = responses.map(|receipt| {
            let form = form_of(&receipt.form_id).map_or(receipt.form_id.clone(), |form| form.title.to_owned());
            let go = hand.go(format!("responses/{}", receipt.receipt));
            PaletteCommand::new(receipt.receipt.clone(), form, go)
                .icon(icons::FILE_TEXT)
                .meta(receipt.receipt[..12].to_owned())
                .detail(receipt.state.key())
        });
        let homes = self.backend.households.rows().iter();
        let homes = homes
            .filter(|home| home.identifier.to_lowercase().contains(&asked))
            .take(SHOWN);
        let homes = homes.map(|home| {
            PaletteCommand::new(
                home.id.clone(),
                home.identifier.clone(),
                hand.go(format!("people/{}", home.id)),
            )
            .icon(icons::USERS)
            .detail(format!("{} people", home.size))
        });
        vec![
            PaletteGroup::new("Responses", responses),
            PaletteGroup::new("Households", homes),
        ]
    }
}

/// What the palette says and searches beside its commands.
pub fn dress(hand: &Hand) -> impl FnOnce(CommandPalette) -> CommandPalette + 'static {
    let hand = hand.clone();
    move |palette| {
        let ask = move |asked: &SharedString, cx: &mut App| {
            let found = hand.read(cx, |app| app.find(asked, &hand));
            Task::ready(Ok(found.unwrap_or_default()))
        };
        palette
            .placeholder("Go to a page, open a form, find a response")
            .foot(PaletteFoot::new().mark(MARK).name("Records"))
            .search(PaletteSearch::new(ask).least(2))
    }
}
