use crate::Story;

mod access;
mod avatars;
mod dates;
mod groups;
mod inspector;
mod letters;
mod places;
mod ranges;
mod references;
mod repeats;
mod schedules;
mod schemas;
mod searches;
mod sections;
mod uploads;
mod wizards;

pub fn stories() -> Vec<Story> {
    [
        sections::stories(),
        schedules::stories(),
        wizards::stories(),
        access::stories(),
        avatars::stories(),
        dates::stories(),
        groups::stories(),
        inspector::stories(),
        letters::stories(),
        places::stories(),
        ranges::stories(),
        references::stories(),
        repeats::stories(),
        schemas::stories(),
        searches::stories(),
        uploads::stories(),
    ]
    .concat()
}
