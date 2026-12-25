use crate::Story;

mod buttons;
mod dialogs;
mod fields;
mod gallery;
mod menus;
mod selects;
mod splits;

pub fn stories() -> Vec<Story> {
    [
        buttons::stories(),
        fields::stories(),
        selects::stories(),
        splits::stories(),
        menus::stories(),
        dialogs::stories(),
        gallery::stories(),
    ]
    .concat()
}
