//! What is being edited, after the web's `editing.ts`: each resource's unsaved text and the version
//! it was read at, kept for the next start, and the server's last word on each.

use serde::{Deserialize, Serialize};

use crate::data::model::Issue;

/// An unsaved edit and the version it started from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub text: String,
    pub read_at: f64,
}

/// The edits and the server's words, by the key of what they are about.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Editing {
    pub drafts: Vec<(String, Draft)>,
    answers: Vec<(String, Vec<Issue>)>,
}

impl Editing {
    pub fn draft(&self, key: &str) -> Option<&Draft> {
        self.drafts.iter().find(|(one, _)| one == key).map(|(_, draft)| draft)
    }

    pub fn set_draft(&mut self, key: &str, draft: Option<Draft>) {
        let at = self.drafts.iter().position(|(one, _)| one == key);
        match (draft, at) {
            (None, Some(at)) => {
                self.drafts.remove(at);
            }
            (None, None) => {}
            (Some(draft), Some(at)) => self.drafts[at].1 = draft,
            (Some(draft), None) => self.drafts.push((key.to_owned(), draft)),
        }
    }

    pub fn answer(&self, key: &str) -> &[Issue] {
        self.answers
            .iter()
            .find(|(one, _)| one == key)
            .map_or(&[], |(_, issues)| issues.as_slice())
    }

    pub fn set_answer(&mut self, key: &str, issues: Vec<Issue>) {
        match self.answers.iter().position(|(one, _)| one == key) {
            Some(at) => self.answers[at].1 = issues,
            None => self.answers.push((key.to_owned(), issues)),
        }
    }
}
