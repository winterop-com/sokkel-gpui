use crate::Story;

mod buttons;
mod dialogs;
mod fields;
mod gallery;
mod menus;
mod selects;

pub fn stories() -> Vec<Story> {
    [
        buttons::stories(),
        fields::stories(),
        selects::stories(),
        menus::stories(),
        dialogs::stories(),
        gallery::stories(),
    ]
    .concat()
}
