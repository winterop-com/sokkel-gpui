//! The reactions below a message or a comment, as in `ReactionBar` of sokkel-ui. Each is an emoji
//! with its name, its count, and whether the viewer gave it. `toggle_reaction` adds or removes the
//! reaction of the viewer.

use gpui::SharedString;
use serde::{Deserialize, Serialize};

/// One reaction: the emoji as its id, its name, its count, and whether the viewer gave it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reaction {
    pub id: SharedString,
    pub label: SharedString,
    pub count: i64,
    pub mine: bool,
}

/// The reactions after the viewer adds or removes `emoji`, with the name `name`. A reaction that
/// nobody gives anymore is removed. A new reaction is added at the end, with the emoji as its id.
pub fn toggle_reaction(reactions: &[Reaction], emoji: &str, name: &str) -> Vec<Reaction> {
    let Some(at) = reactions.iter().position(|one| one.id == emoji) else {
        let mut next = reactions.to_vec();
        next.push(Reaction {
            id: emoji.to_owned().into(),
            label: name.to_owned().into(),
            count: 1,
            mine: true,
        });
        return next;
    };
    let reaction = &reactions[at];
    let mine = !reaction.mine;
    let count = reaction.count + if mine { 1 } else { -1 };
    if count <= 0 {
        return reactions
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != at)
            .map(|(_, one)| one.clone())
            .collect();
    }
    reactions
        .iter()
        .enumerate()
        .map(|(index, one)| {
            if index == at {
                Reaction {
                    count,
                    mine,
                    ..one.clone()
                }
            } else {
                one.clone()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reaction_is_given_and_taken_back() {
        let given = toggle_reaction(&[], "+1", "wave");
        assert_eq!(given.len(), 1);
        assert!(given[0].mine);
        assert!(toggle_reaction(&given, "+1", "wave").is_empty());
    }
}
