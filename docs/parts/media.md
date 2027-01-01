# media

The parts of `sokkel-gpui-media`. The app controls playback: it gives a part the frames as images and the position as a
number. On macOS it can also give a frame as the video decoder made it (see the video player). `sokkel-gpui-sound`
([sound.md](../sound.md)) plays the sound, and these parts do not need it. Numbers, speeds and days are in the language
of the app.

- playback-timeline: built. Its axis is `TimeAxis` in the core, which the run timeline can share.
- clip-timeline: built.
- camera-control: built. The control reports the stop for every end of a hold. A hold ends when the person releases it, or
  when the control is disabled. It also ends when the focus, the window or the control itself goes away.
- camera-wall: built. A `VideoPlayer` in a tile draws no controls, because the tile says what it shows.
  If no tile is beside its lower half, its two rows are as tall as the large tile.
- detection-gallery: built. The clip on hover is the frame that the app gives as `preview`.
- detection-overlay: built.
- detection-timeline: built.
- video-follow: built, over `VideoPicture`: a video frame with drawings on it and a view that zooms in. The background of
  the banner is not blurred, because gpui blurs no part of a window.

Beyond the contract:

- captions: built in the core, because a deck also draws them. The submenus of the menu do not write the selected value
  beside their names.
- media slider, audio scrubber: built in the core.
- artwork: built. A cover is an svg that is drawn at the next of six widths and then scaled down. `seed_hash` is the hash
  for its seeds, for an app that draws other things from the same seed.
- media card, media grid: built. A row of videos is as tall as its longest title.
- track list: built. It draws only the visible rows of a long list. `follow` scrolls the current track into view, not to
  the middle. The ids of its tracks are unique: if a song is in a list twice, it needs two ids.
- queue: built, logic only. `TrackList::on_move` is for the list that a listener reorders.
- lyrics: built. The app gives the position, so the current line changes when the app draws again.
- sleep timer: built. The app counts the minutes that remain, with `SleepState`.
- media bar: built in its three layouts: on one line, in a narrow window and over the full window. In the full-window
  layout, the listener selects the look of the visualizer from the names in `looks`. The part does not update the
  now-playing panel or the media keys of the desktop, because gpui has no function for that.
- sound visualizer: built, over the levels and samples that an app gives, or over a `SoundMeter` that gets them, for
  example from `SoundPlayer::heard`. A glow is a set of layers, not a blur. Trails keep the shapes of the last few frames.
- video player: built. The app decodes, gives the frame, plays the sound, and tries again itself, which it reports as
  `VideoTrouble`.
  - On macOS, `VideoPicture::surface` takes a `CVPixelBuffer` from the video decoder, and no copy of the frame is made.
    `VideoSurface::new` accepts only the format that gpui draws: `420YpCbCr8BiPlanarFullRange`, with an `IOSurface`.
    The picture and its player have square corners, because gpui cannot round such a frame. gpui reads the colors by
    BT.601. If the video uses BT.709, as most video in high definition does, the app must convert the colors.
    The shape of the picture is that of the buffer. If the pixels of a film are not square, as on a DVD, the app must
    scale the frame first.
  - `fill()` makes the player as large as its box, with square corners, for a window that is only the player. This is
    separate from full screen: the button says which of the two is on.
  - Full screen covers the full window. With `in_place()`, the player stays in its box, and nothing is over the app.
    This is for an app that makes the window itself full screen. There is no picture in picture. The player does not use
    the window that shows above other programs (`desktop::Panel`).
  - `sound_tracks()` adds a menu of sound tracks. The app plays the chosen track, which it gets as
    `VideoChange::SoundTrack`.
  - When the controls have no room on one line, the title gives way first. Then the buttons use a second line, and the
    captions stay above it.
  - The controls do not avoid items that the app draws at the bottom of the picture. `controls(false)` removes the
    controls while a layer needs all of the picture.
- audio player: built, a recording on one line: plain or as a card, with its waveform or a thin slider.
  - It draws the position that the app gives, and reports a press as an `AudioChange`. The web's part plays the file
    itself.
  - Only one sound plays at a time if the app plays all its sounds with one `SoundPlayer`. The part cannot pause another
    player, as the web's `exclusive` does.
  - The app reads the loudness for `waveform` from the file, as on the web. It can give the length before the sound loads.
- speak button: built. The app fetches and plays the sound and gives the state. The podcast example does this with a
  `SoundPlayer`.
- channel row: built. The actions of its viewer are a `MediaActions`.
- media actions: built over the core's `Toolbar`. `ToolbarItem::drawn` puts a part of the app in the place of a button,
  such as a download that shows its progress. When it folds into More, it is an entry again.
- up next: built.
- video stats overlay: built. Its background is not blurred.
- watch layout: built.
- chapter list: built over the track list. `follow` takes the scroller in which it follows.
- transcript: built. The current line follows the position that the app gives, as in the lyrics.
