//! Setup (sokkel-ui `Setup`): the first screen of a new installation. It is the form of [`crate::SignUp`], with the
//! settings of the installation first and the first account after them.

use gpui::{App, ElementId, Entity, SharedString, Window, prelude::*};

use super::door::{Door, door_options};
use super::sign_up::{Account, AccountWords, account_options};
use crate::{SignUpState, word};

/// The screen that sets up an installation and makes its first account. The app's own fields are below one heading,
/// and those of the account are below another. It has no link to sign in, because there is no account yet.
#[derive(IntoElement)]
pub struct Setup {
    account: Account,
}

impl Setup {
    /// The setup screen of the app `name`. Its values are those of a [`SignUpState`].
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, state: &Entity<SignUpState>) -> Self {
        let words = AccountWords {
            title: "setup.title",
            submit: "setup.submit",
            busy: "setup.busy",
        };
        Self {
            account: Account::new(id, name, state, words),
        }
    }

    door_options!(account.door);
    account_options!(account);
}

impl RenderOnce for Setup {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.account.fields_title = Some(word(cx, "setup.fields"));
        self.account.account_title = Some(word(cx, "setup.account"));
        let seam = word(cx, "signUp.seam");
        Door::draw(self.account, |page| &mut page.door, seam, Account::form, window, cx)
    }
}
