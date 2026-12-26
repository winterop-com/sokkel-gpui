# Presentation parts

`crates/presentation` (`sokkel-gpui-presentation`) contains slides, the deck that shows them, and the titles over a
picture. Picture zones are in core, because a camera shows them without a deck.

gpui does not scale an element, so a slide is drawn at the size of its space. Every length and word on it goes through
`SlideView::px`. The line breaks come from the slide's own size of 1024 by 576, so they are the same at any scale. If
an app draws on a slide, it must do the same: read `SlideView::of(cx)`.

| Part | State |
|:--|:--|
| deck | Built (`Deck`, `DeckSlide`, `DeckStop`, `DeckCue`, `DeckCaption`, `DeckView`), with the presenter's own window. The app controls full screen: F and its button ask for it through `on_fullscreen_change`. |
| deck-player | Built (`DeckPlayer`). The app plays the sound. The part keeps the clock. |
| slide | Built (`Slide`, on a `Stage`). |
| title-slide | Built (`TitleSlide`). |
| statement-slide | Built (`StatementSlide`). |
| steps-slide | Built (`StepsSlide`, `StepsLater`). |
| quote-slide | Built (`QuoteSlide`). |
| picture-slide | Built (`PictureSlide`, `PictureFit`), from a picture or from an element of the app. |
| comparison-slide | Built (`ComparisonSlide`). |
| picture-zones | Built in core (`PictureZones`, `PictureZone`). |
| lower-third | Built (`LowerThird`). Its background does not blur the picture behind it, because gpui has no backdrop blur. |
| chapter-badge | Built (`ChapterBadge`). It also has no backdrop blur. |
