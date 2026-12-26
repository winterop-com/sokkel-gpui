//! Captions on top of the picture of a video: their look, the current track, and the words for the current time. The
//! button that sets the track and the look is also here.

use std::rc::Rc;

use crate::numbers::percent;
use crate::{
    Align, ControlSize, IconButton, Menu, MenuItem, PaintExt, Side, TextExt, TextRole, Tokens, icons, row, tokens, word,
};
use gpui::{App, ElementId, Hsla, SharedString, Window, container_query, div, prelude::*, px};

macro_rules! choices {
    ($(#[$doc:meta])* $name:ident: $($(#[$first:meta])* $one:ident = $key:literal),*) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub enum $name {
            $($(#[$first])* $one,)*
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$one,)*];

            /// Its name in the tokens, in the words and in a saved setting.
            pub fn key(self) -> &'static str {
                match self { $(Self::$one => $key,)* }
            }

            fn read(key: Option<&str>) -> Self {
                Self::ALL.iter().copied().find(|one| Some(one.key()) == key).unwrap_or_default()
            }
        }
    };
}

choices! {
    /// The inks a viewer may pick.
    CaptionColor: #[default] White = "white", Yellow = "yellow", Green = "green", Cyan = "cyan", Magenta = "magenta"
}

choices! {
    /// What stands behind the words.
    CaptionBackground: #[default] None = "none", Translucent = "translucent", Solid = "solid"
}

choices! {
    /// What holds the words against a bright picture.
    CaptionEdge: #[default] Outline = "outline", Shadow = "shadow", None = "none"
}

/// The sizes in the menu, as shares of the normal size.
pub const CAPTION_SIZES: [f32; 5] = [0.5, 0.75, 1.0, 1.5, 2.0];

/// The smallest and the largest share of the usual size a kept setting may ask for.
const SIZES: std::ops::RangeInclusive<f32> = 0.25..=4.0;

/// The look of the captions. By default, the words have an outline on the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaptionStyle {
    /// A share of the normal size.
    pub size: f32,
    pub color: CaptionColor,
    pub background: CaptionBackground,
    pub edge: CaptionEdge,
}

impl Default for CaptionStyle {
    fn default() -> Self {
        Self {
            size: 1.0,
            color: CaptionColor::default(),
            background: CaptionBackground::default(),
            edge: CaptionEdge::default(),
        }
    }
}

impl CaptionStyle {
    /// Reads a style that was saved as words, possibly by an older version. If a field is not a valid choice any more,
    /// only that field gets its default.
    pub fn read(size: Option<f32>, color: Option<&str>, background: Option<&str>, edge: Option<&str>) -> Self {
        Self {
            size: size.filter(|size| SIZES.contains(size)).unwrap_or(1.0),
            color: CaptionColor::read(color),
            background: CaptionBackground::read(background),
            edge: CaptionEdge::read(edge),
        }
    }

    fn ink(&self, t: &Tokens) -> Hsla {
        t.color(&format!("caption-{}", self.color.key()))
    }

    fn ground(&self, t: &Tokens) -> Option<Hsla> {
        match self.background {
            CaptionBackground::None => None,
            CaptionBackground::Translucent => Some(t.color_at("caption-ground", 0.62)),
            CaptionBackground::Solid => Some(t.color("caption-ground")),
        }
    }

    /// The size of the words in a picture of this width.
    pub fn text_size(&self, t: &Tokens, width: f32) -> f32 {
        // the token is a share of the picture's width, such as `2.2cqw`
        let share = t.word("caption-size").and_then(|word| word.strip_suffix("cqw"));
        let share: f32 = share.and_then(|share| share.parse().ok()).unwrap_or(2.2);
        (width * share / 100.0 * self.size).max(t.length("caption-size-min").into())
    }
}

/// A caption track of a video.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptionTrack {
    pub label: SharedString,
    /// The language of the track, as `en` or `en-GB`.
    pub language: Option<SharedString>,
    /// Shows this track until the viewer chooses one.
    pub first: bool,
}

impl CaptionTrack {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            language: None,
            first: false,
        }
    }

    pub fn language(mut self, language: impl Into<SharedString>) -> Self {
        self.language = Some(language.into());
        self
    }

    pub fn first(mut self) -> Self {
        self.first = true;
        self
    }

    /// The name to save for the choice of this track. It is the language, so that the next video uses it too, or else
    /// the label.
    pub fn key(&self) -> SharedString {
        self.language.clone().unwrap_or_else(|| self.label.clone())
    }
}

/// The viewer's choice for captions, in the form that an app saves.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum CaptionChoice {
    /// No choice yet. The track with [`CaptionTrack::first`] shows.
    #[default]
    Unset,
    Off,
    /// The [`CaptionTrack::key`] of a track, or the label of a track if an earlier one has the same key.
    Track(SharedString),
}

impl CaptionChoice {
    /// The choice for the track at `nth`. If two tracks have the same language, such as one that also describes the
    /// sounds, the second one uses its label.
    pub fn of(tracks: &[CaptionTrack], nth: usize) -> Self {
        let key = tracks[nth].key();
        let first = tracks[..nth].iter().all(|track| track.key() != key);
        Self::Track(if first { key } else { tracks[nth].label.clone() })
    }
}

/// The track in `tracks` that shows. It is the chosen one, or one in its language (`en` finds `en-GB`), or else the one
/// with [`CaptionTrack::first`].
pub fn chosen_caption_track(tracks: &[CaptionTrack], choice: &CaptionChoice) -> Option<usize> {
    let first = || tracks.iter().position(|track| track.first);
    let key = match choice {
        CaptionChoice::Off => return None,
        CaptionChoice::Unset => return first(),
        CaptionChoice::Track(key) => key,
    };
    let language = |tag: &str| tag.split('-').next().unwrap_or_default().to_lowercase();
    let same = |track: &CaptionTrack| {
        track
            .language
            .as_ref()
            .is_some_and(|tag| language(tag) == language(key))
    };
    tracks
        .iter()
        .position(|track| track.key() == *key)
        .or_else(|| tracks.iter().position(|track| track.label == *key))
        .or_else(|| tracks.iter().position(same))
        .or_else(first)
}

/// The words for the current time, at the bottom of the `relative()` picture below them.
#[derive(IntoElement)]
pub struct Captions {
    words: SharedString,
    style: CaptionStyle,
    lift: gpui::Pixels,
    foot: Option<gpui::Pixels>,
    widest: f32,
}

impl Captions {
    pub fn new(words: impl Into<SharedString>) -> Self {
        Self {
            words: words.into(),
            style: CaptionStyle::default(),
            lift: px(0.0),
            foot: None,
            widest: 0.9,
        }
    }

    pub fn style(mut self, style: CaptionStyle) -> Self {
        self.style = style;
        self
    }

    /// The distance above the normal position, such as above the controls at the bottom of the picture.
    pub fn lift(mut self, lift: impl Into<gpui::Pixels>) -> Self {
        self.lift = lift.into();
        self
    }

    /// The distance from the bottom of the picture. The default is a twentieth of its height.
    pub fn foot(mut self, foot: impl Into<gpui::Pixels>) -> Self {
        self.foot = Some(foot.into());
        self
    }

    /// The maximum share of the picture's width, from 0 to 1.
    pub fn widest(mut self, share: f32) -> Self {
        self.widest = share;
        self
    }
}

/// Where copies of the words stand around them, in shares of the outline's width.
const OUTLINE: [(f32, f32); 8] = [
    (-1.0, 0.0),
    (1.0, 0.0),
    (0.0, -1.0),
    (0.0, 1.0),
    (-0.7, -0.7),
    (0.7, -0.7),
    (-0.7, 0.7),
    (0.7, 0.7),
];

impl RenderOnce for Captions {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self {
            words,
            style,
            lift,
            foot,
            widest,
        } = self;
        let drawn = container_query(move |room, window, cx| {
            let t = tokens(window, cx);
            let size = style.text_size(&t, room.width.into());
            let edge = t.color("caption-edge");
            // gpui draws no text shadow: the edge is the words again, behind and a little aside
            let copies: Vec<(f32, f32, Hsla)> = match style.edge {
                CaptionEdge::Outline => {
                    let width = (size * 0.055).max(1.0);
                    OUTLINE.iter().map(|(x, y)| (x * width, y * width, edge)).collect()
                }
                CaptionEdge::Shadow => vec![(size * 0.05, size * 0.07, edge.opacity(0.9))],
                CaptionEdge::None => Vec::new(),
            };
            let copies = copies.into_iter().map(|(x, y, ink)| {
                div()
                    .absolute()
                    .left(px(x))
                    // no narrower than the words themselves, or its lines could break elsewhere
                    .right(px(-x - 1.0))
                    .top(px(y))
                    .text_color(ink)
                    .child(words.clone())
            });
            let copies: Vec<_> = copies.collect();
            row()
                .size_full()
                .justify_center()
                .items_end()
                .pb(foot.unwrap_or(room.height * 0.05) + lift)
                .child(
                    div()
                        .max_w(room.width * widest)
                        .px(px(size * 0.3))
                        .py(px(size * 0.05))
                        .corner(&t, "mini")
                        .when_some(style.ground(&t), |c, ground| c.bg(ground))
                        .text_role(&t, TextRole::Body)
                        .text_size(px(size))
                        .line_height(px(size * 1.3))
                        .text_center()
                        .child(
                            div()
                                .relative()
                                .children(copies)
                                .child(div().relative().text_color(style.ink(&t)).child(words)),
                        ),
                )
        });
        div().absolute().inset_0().child(drawn)
    }
}

type Choose = Rc<dyn Fn(&CaptionChoice, &mut Window, &mut App)>;
type Restyle = Rc<dyn Fn(&CaptionStyle, &mut Window, &mut App)>;

/// The captions button on a video, and its menu: off and the tracks, and then the size, color, background and edge of
/// the words.
#[derive(IntoElement)]
pub struct CaptionsMenu {
    id: ElementId,
    tracks: Vec<CaptionTrack>,
    choice: CaptionChoice,
    style: CaptionStyle,
    choose: Option<Choose>,
    restyle: Option<Restyle>,
    change: Option<Rc<dyn Fn(&bool, &mut Window, &mut App)>>,
}

impl CaptionsMenu {
    pub fn new(id: impl Into<ElementId>, tracks: impl IntoIterator<Item = CaptionTrack>) -> Self {
        Self {
            id: id.into(),
            tracks: tracks.into_iter().collect(),
            choice: CaptionChoice::default(),
            style: CaptionStyle::default(),
            choose: None,
            restyle: None,
            change: None,
        }
    }

    pub fn choice(mut self, choice: CaptionChoice) -> Self {
        self.choice = choice;
        self
    }

    pub fn style(mut self, style: CaptionStyle) -> Self {
        self.style = style;
        self
    }

    pub fn on_choose(mut self, choose: impl Fn(&CaptionChoice, &mut Window, &mut App) + 'static) -> Self {
        self.choose = Some(Rc::new(choose));
        self
    }

    /// Called with the full style after the viewer changes one thing in it.
    pub fn on_style(mut self, restyle: impl Fn(&CaptionStyle, &mut Window, &mut App) + 'static) -> Self {
        self.restyle = Some(Rc::new(restyle));
        self
    }

    /// Called when the menu opens or closes.
    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    fn sub<T: Copy + PartialEq>(
        &self,
        name: &str,
        now: T,
        options: impl IntoIterator<Item = (T, SharedString)>,
        with: impl Fn(CaptionStyle, T) -> CaptionStyle,
        cx: &App,
    ) -> MenuItem {
        let items = options.into_iter().map(|(option, label)| {
            let (style, restyle) = (with(self.style, option), self.restyle.clone());
            MenuItem::radio(label, option == now, move |_, window, cx| {
                if let Some(restyle) = &restyle {
                    restyle(&style, window, cx);
                }
            })
        });
        MenuItem::sub(word(cx, name), items.collect::<Vec<_>>())
    }
}

impl RenderOnce for CaptionsMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let shown = chosen_caption_track(&self.tracks, &self.choice);
        let track = |label: SharedString, on: bool, choice: CaptionChoice| {
            let choose = self.choose.clone();
            MenuItem::radio(label, on, move |_, window, cx| {
                if let Some(choose) = &choose {
                    choose(&choice, window, cx);
                }
            })
        };
        let mut items = vec![track(
            word(cx, "videoPlayer.captionsOff"),
            shown.is_none(),
            CaptionChoice::Off,
        )];
        for (at, one) in self.tracks.iter().enumerate() {
            let choice = CaptionChoice::of(&self.tracks, at);
            items.push(track(one.label.clone(), shown == Some(at), choice));
        }
        let style = self.style;
        let named = |group: &str, key: &str| word(cx, &format!("videoPlayer.{group}.{key}"));
        let sizes = CAPTION_SIZES.map(|size| (size, percent(f64::from(size), cx).into()));
        let colors = CaptionColor::ALL
            .iter()
            .map(|one| (*one, named("captionColors", one.key())));
        let grounds = CaptionBackground::ALL
            .iter()
            .map(|one| (*one, named("captionBackgrounds", one.key())));
        let edges = CaptionEdge::ALL
            .iter()
            .map(|one| (*one, named("captionEdges", one.key())));
        items.extend([
            MenuItem::Separator,
            self.sub(
                "videoPlayer.captionSize",
                style.size,
                sizes,
                |s, size| CaptionStyle { size, ..s },
                cx,
            ),
            self.sub(
                "videoPlayer.captionColor",
                style.color,
                colors,
                |s, color| CaptionStyle { color, ..s },
                cx,
            ),
            self.sub(
                "videoPlayer.captionBackground",
                style.background,
                grounds,
                |s, background| CaptionStyle { background, ..s },
                cx,
            ),
            self.sub(
                "videoPlayer.captionEdge",
                style.edge,
                edges,
                |s, edge| CaptionStyle { edge, ..s },
                cx,
            ),
        ]);
        let ink = shown.map(|_| t.color("terminal-accent"));
        let (id, name) = (self.id.clone(), word(cx, "videoPlayer.captions"));
        Menu::new((self.id, "menu"), items)
            .side(Side::Top)
            .align(Align::End)
            .min_width(px(192.0))
            .when_some(self.change, |menu, change| {
                menu.on_open_change(move |open, window, cx| change(open, window, cx))
            })
            .trigger(move |menu, _, cx| {
                IconButton::new((id, "button"), icons::CAPTIONS, name)
                    .size(ControlSize::Md)
                    .on_picture()
                    .ink(ink)
                    .menu(menu.is_open(cx))
                    .on_click(menu.toggles())
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_field_falls_back_alone() {
        let style = CaptionStyle::read(Some(9.0), Some("yellow"), Some("glass"), None);
        let expected = CaptionStyle {
            color: CaptionColor::Yellow,
            ..Default::default()
        };
        assert_eq!(style, expected);
    }

    #[test]
    fn the_chosen_track_or_its_language_or_the_first() {
        let tracks = [
            CaptionTrack::new("English").language("en-GB"),
            CaptionTrack::new("Norsk").language("nb").first(),
        ];
        let shown = |choice| chosen_caption_track(&tracks, &choice);
        assert_eq!(shown(CaptionChoice::Track("en".into())), Some(0));
        assert_eq!(shown(CaptionChoice::Track("de".into())), Some(1));
        assert_eq!(shown(CaptionChoice::Off), None);
        assert_eq!(shown(CaptionChoice::Unset), Some(1));
    }

    #[test]
    fn two_tracks_in_one_language_are_each_chosen() {
        let tracks = ["Norsk", "Norsk, lyder beskrevet"].map(|label| CaptionTrack::new(label).language("nb"));
        for nth in 0..tracks.len() {
            assert_eq!(
                chosen_caption_track(&tracks, &CaptionChoice::of(&tracks, nth)),
                Some(nth)
            );
        }
    }
}
