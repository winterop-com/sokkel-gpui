use crate::Story;

mod avatars;
mod dates;
mod groups;
mod inspector;
mod letters;
mod places;
mod ranges;
mod references;
mod repeats;
mod schemas;
mod searches;
mod sections;

pub fn stories() -> Vec<Story> {
    [
        sections::stories(),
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
    ]
    .concat()
}
