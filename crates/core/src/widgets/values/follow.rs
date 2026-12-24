//! A value the app holds, followed by a part that keeps something of its own beside it.

/// Tells a value changed from outside from one the part told the app itself.
pub(crate) struct Follow<V> {
    seen: V,
    said: Option<V>,
}

impl<V: Clone + PartialEq> Follow<V> {
    pub fn new(seen: V) -> Self {
        Self { seen, said: None }
    }

    /// The value as the app was last told it, or as it last came.
    pub fn now(&self) -> &V {
        self.said.as_ref().unwrap_or(&self.seen)
    }

    pub fn say(&mut self, value: V) {
        self.said = Some(value);
    }

    /// Asked at each draw: whether `value` is one the app chose.
    pub fn changed(&mut self, value: &V) -> bool {
        let said = self.said.take();
        if self.seen == *value {
            return false;
        }
        self.seen = value.clone();
        said.as_ref() != Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_value_from_outside_counts_as_changed() {
        let mut follow = Follow::new(None);
        assert!(follow.changed(&Some(3)), "the first one");
        assert!(!follow.changed(&Some(3)));
        follow.say(None);
        assert!(!follow.changed(&None), "its own, answered");
        follow.say(Some(5));
        assert!(!follow.changed(&None), "its own, not taken over");
        assert!(follow.changed(&Some(7)));
    }
}
