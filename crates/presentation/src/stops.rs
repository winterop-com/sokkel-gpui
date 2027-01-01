//! The position of a deck: its stops, the cues that move it, and the actions of its keys.

use std::rc::Rc;

use gpui::{AnyElement, App, IntoElement, Keystroke, SharedString, Window};

use crate::SlideView;

pub(crate) type DrawSlide = Rc<dyn Fn(&SlideView, &mut Window, &mut App) -> AnyElement>;

/// One slide of a deck, with its data for the deck.
#[derive(Clone)]
pub struct DeckSlide {
    pub(crate) draw: DrawSlide,
    pub(crate) overlay: Option<DrawSlide>,
    pub(crate) steps: usize,
    pub(crate) notes: Option<SharedString>,
    pub(crate) title: Option<SharedString>,
}

impl DeckSlide {
    /// A slide. `draw` returns it each time it shows: one of the layouts, or the app's own content.
    pub fn new<E: IntoElement>(draw: impl Fn(&SlideView, &mut Window, &mut App) -> E + 'static) -> Self {
        Self {
            draw: drawn(draw),
            overlay: None,
            steps: 1,
            notes: None,
            title: None,
        }
    }

    /// Sets the number of steps that the slide shows one by one. A steps slide needs one for each
    /// item.
    pub fn steps(mut self, steps: usize) -> Self {
        self.steps = steps.max(1);
        self
    }

    /// Sets the notes of the speaker, for the view of the presenter.
    pub fn notes(mut self, notes: impl Into<SharedString>) -> Self {
        self.notes = Some(notes.into());
        self
    }

    /// Sets the name of the slide for a screen reader: "Slide 3 of 10: The plan".
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Draws content on top of only this slide.
    pub fn overlay<E: IntoElement>(
        mut self,
        overlay: impl Fn(&SlideView, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.overlay = Some(drawn(overlay));
        self
    }
}

pub(crate) fn drawn<E: IntoElement>(draw: impl Fn(&SlideView, &mut Window, &mut App) -> E + 'static) -> DrawSlide {
    Rc::new(move |view, window, cx| draw(view, window, cx).into_any_element())
}

/// A slide and one of its steps, both counted from 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeckStop {
    pub slide: usize,
    pub step: usize,
}

impl DeckStop {
    pub fn new(slide: usize, step: usize) -> Self {
        Self { slide, step }
    }
}

/// A moment of a narration that moves the deck. From `start`, in seconds, the deck shows `stop`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeckCue {
    pub start: f64,
    pub stop: DeckStop,
}

impl DeckCue {
    pub fn new(start: f64, slide: usize, step: usize) -> Self {
        Self {
            start,
            stop: DeckStop { slide, step },
        }
    }
}

/// One caption of a narration. Its text shows from `start` up to but not including `end`, in
/// seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct DeckCaption {
    pub start: f64,
    pub end: f64,
    pub text: SharedString,
}

impl DeckCaption {
    pub fn new(start: f64, end: f64, text: impl Into<SharedString>) -> Self {
        Self {
            start,
            end,
            text: text.into(),
        }
    }
}

/// The stops of a deck whose slides have these many steps each.
pub(crate) struct Stops(pub Vec<usize>);

impl Stops {
    pub fn count(&self) -> usize {
        self.0.iter().sum()
    }

    /// The stop nearest `stop` that the deck has.
    pub fn held(&self, stop: DeckStop) -> DeckStop {
        let Some(last) = self.0.len().checked_sub(1) else {
            return DeckStop::default();
        };
        let slide = stop.slide.min(last);
        let step = stop.step.min(self.0[slide] - 1);
        DeckStop { slide, step }
    }

    /// Where a stop stands among all of them, from 0.
    pub fn index(&self, stop: DeckStop) -> usize {
        self.0.iter().take(stop.slide).sum::<usize>() + stop.step
    }

    /// The stop `by` on from `stop`, or back, held at the first and the last.
    pub fn moved(&self, stop: DeckStop, by: isize) -> DeckStop {
        let last = self.count().saturating_sub(1);
        let mut left = self.index(stop).saturating_add_signed(by).min(last);
        for (slide, steps) in self.0.iter().enumerate() {
            if left < *steps {
                return DeckStop { slide, step: left };
            }
            left -= steps;
        }
        DeckStop::default()
    }
}

/// The current cue at `position`: the last cue that has started, or `None` before the first.
pub fn cue_at(cues: &[DeckCue], position: f64) -> Option<usize> {
    crate::chapter_at(cues.iter().map(|cue| cue.start), position)
}

/// The caption at `position`, or `None` between captions.
pub fn caption_at(captions: &[DeckCaption], position: f64) -> Option<&DeckCaption> {
    captions
        .iter()
        .find(|caption| caption.start <= position && position < caption.end)
}

/// The start of the cue `by` on from the one in force at `position`, or back, held at the first and
/// the last.
pub(crate) fn cue_seek(cues: &[DeckCue], position: f64, by: isize) -> Option<f64> {
    let last = cues.len().checked_sub(1)?;
    let at = cue_at(cues, position).map_or(-1, |at| at as isize);
    let to = at.saturating_add(by).clamp(0, last as isize);
    Some(cues[to as usize].start)
}

/// What a key or a button does in a deck.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeckAct {
    Next,
    Previous,
    First,
    Last,
    Fullscreen,
    Presenter,
    Captions,
}

pub(crate) fn keyed(key: &Keystroke) -> Option<DeckAct> {
    let held = key.modifiers;
    if held.control || held.alt || held.platform || held.function {
        return None;
    }
    Some(match key.key.as_str() {
        "space" if held.shift => DeckAct::Previous,
        "right" | "down" | "pagedown" | "space" => DeckAct::Next,
        "left" | "up" | "pageup" => DeckAct::Previous,
        "home" => DeckAct::First,
        "end" => DeckAct::Last,
        "f" => DeckAct::Fullscreen,
        "p" => DeckAct::Presenter,
        "c" => DeckAct::Captions,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stops_walk_every_step_of_every_slide() {
        let stops = Stops(vec![1, 4, 1]);
        let at = DeckStop::new;
        assert_eq!(stops.count(), 6);
        assert_eq!(stops.index(at(1, 3)), 4);
        assert_eq!(stops.moved(at(1, 3), 1), at(2, 0));
        assert_eq!(stops.moved(at(2, 0), -1), at(1, 3));
        assert_eq!(stops.moved(at(0, 0), -1), at(0, 0));
        assert_eq!(stops.moved(at(0, 0), 99), at(2, 0));
        assert_eq!(stops.held(at(7, 9)), at(2, 0));
        assert_eq!(stops.held(at(1, 9)), at(1, 3));
        assert_eq!(Stops(Vec::new()).held(at(2, 2)), at(0, 0));
        assert_eq!(Stops(Vec::new()).moved(at(0, 0), 1), at(0, 0));
    }

    #[test]
    fn the_cue_in_force_sets_the_stop_and_a_seek_lands_on_a_cue() {
        let cues = [
            DeckCue::new(0.0, 0, 0),
            DeckCue::new(6.0, 1, 0),
            DeckCue::new(9.0, 1, 1),
        ];
        assert_eq!(cue_at(&cues, 7.0), Some(1));
        assert_eq!(cue_at(&cues[2..], 1.0), None);
        assert_eq!(cue_seek(&cues, 7.0, 1), Some(9.0));
        assert_eq!(cue_seek(&cues, 7.0, -1), Some(0.0));
        assert_eq!(cue_seek(&cues, 9.5, 1), Some(9.0));
        assert_eq!(cue_seek(&[], 1.0, 1), None);
        let captions = [DeckCaption::new(0.0, 5.5, "One"), DeckCaption::new(6.0, 8.0, "Two")];
        assert_eq!(caption_at(&captions, 5.7), None);
        assert_eq!(caption_at(&captions, 6.0), Some(&captions[1]));
    }

    #[test]
    fn the_keys_are_the_webs() {
        let act = |key: &'static str| keyed(&Keystroke::parse(key).unwrap());
        assert_eq!(act("right"), Some(DeckAct::Next));
        assert_eq!(act("pageup"), Some(DeckAct::Previous));
        assert_eq!(act("shift-space"), Some(DeckAct::Previous));
        assert_eq!(act("end"), Some(DeckAct::Last));
        assert_eq!(act("p"), Some(DeckAct::Presenter));
        assert_eq!(act("ctrl-right"), None);
        assert_eq!(act("k"), None);
    }
}
