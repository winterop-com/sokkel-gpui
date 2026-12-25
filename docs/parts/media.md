# media

The parts of `sokkel-gpui-media`. Playing is the app's: a part is given frames as images and the position as a number. What sounds is played by
`sokkel-gpui-sound` ([sound.md](../sound.md)), which these parts do not need.
Numbers, speeds and days are written as the app's language does.

- playback-timeline: built; its axis is `TimeAxis` in the core, which the run timeline can share.
- clip-timeline: built.
- camera-control: built; the stop is told however a hold ends: let go, shut, the focus or the window gone, or the control itself.
- camera-wall: built. A `VideoPlayer` in a tile draws no controls, as the tile says what it shows.
  With no tile beside its lower half, its two rows are as tall as the large tile.
- detection-gallery: built; the clip shown on hover is the frame the app gives as `preview`.
- detection-overlay: built.
- detection-timeline: built.
- video-follow: built, over `VideoPicture`, a video's frame with what is drawn on it and a view that comes in; the banner's ground is not blurred, as gpui blurs no part of a window.

Beyond the contract:

- captions: built in the core, as a deck draws them too; the menu's submenus do not write the chosen value beside their names.
- media slider, audio scrubber: built in the core.
- artwork: built; a cover is an svg drawn at the next of six widths and scaled down from it. `seed_hash` is the hash its seeds go through, for an app that draws other things from the same seed.
- media card, media grid: built. A row of videos is as tall as its longest title.
- track list: built, long lists drawn only where they show; `follow` brings the track playing into view rather than to the middle. Its tracks' ids are unique: the same song twice in a list needs two.
- queue: built, logic only; the list a listener reorders is `TrackList::on_move`.
- lyrics: built; the app gives the position, so the line sung changes when the app draws again.
- sleep timer: built; the minutes left are the app's to count, with `SleepState`.
- media bar: built in its three layouts, on one line, in a narrow window and over the whole window, where the listener picks the visualizer's look from the names given as `looks`; the desktop's own now-playing panel and media keys are not told, as gpui has no way to.
- sound visualizer: built, over the levels and samples an app gives or a `SoundMeter` that hears them, as `SoundPlayer::heard` has them; a glow is laid up in layers rather than blurred, and trails keep the last few frames' shapes.
- video player: built; the app decodes and hands in the frame, plays the sound, and tries again itself, saying so as `VideoTrouble`. Full
  screen is over the whole window. Picture in picture is not there, as gpui has no window of that kind. The controls keep
  clear of nothing the app draws at the picture's foot; `controls(false)` takes them away while a layer needs all of
  the picture.
- speak button: built; the app fetches and plays the sound, with a `SoundPlayer` as the podcast example does, and gives the state.
- channel row: built; its viewer's actions are a `MediaActions`.
- media actions: built over the core's `Toolbar`; `ToolbarItem::drawn` puts a part of the app's in a button's place, such as a download that shows how far it is. Folded into More it is an entry again.
- up next: built.
- video stats overlay: built; its ground is not blurred.
- watch layout: built.
- chapter list: built over the track list; `follow` takes the scroller it follows in.
- transcript: built; the line said follows the position the app gives, as the lyrics do.
