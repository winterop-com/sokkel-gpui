# Presentation parts

`crates/presentation` (`sokkel-gpui-presentation`) holds slides, the deck that shows them and the titles
drawn over a picture. Picture zones are in core, since a camera shows them without a deck.

gpui scales no element, so a slide is drawn at its room's size: every length and word on it goes through
`SlideView::px`, and lines are broken at the slide's own size of 1024 by 576, so they break in the same
places at any scale. What an app draws on a slide itself has to do the same, reading `SlideView::of(cx)`.

| Part | State |
|:--|:--|
| deck | Built (`Deck`, `DeckSlide`, `DeckStop`, `DeckCue`, `DeckCaption`, `DeckView`), the presenter's own window included. Full screen is the app's to give: F and its button ask through `on_fullscreen_change`. |
| deck-player | Built (`DeckPlayer`). The app plays the sound; the part keeps the clock. |
| slide | Built (`Slide`, on a `Stage`). |
| title-slide | Built (`TitleSlide`). |
| statement-slide | Built (`StatementSlide`). |
| steps-slide | Built (`StepsSlide`, `StepsLater`). |
| quote-slide | Built (`QuoteSlide`). |
| picture-slide | Built (`PictureSlide`, `PictureFit`), from a picture or an element of the app's. |
| comparison-slide | Built (`ComparisonSlide`). |
| picture-zones | Built in core (`PictureZones`, `PictureZone`). |
| lower-third | Built (`LowerThird`). Its ground does not blur the picture behind it: gpui has no backdrop blur. |
| chapter-badge | Built (`ChapterBadge`). No backdrop blur either. |
