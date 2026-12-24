# media

The parts of `sokkel-gpui-media`. Playing is the app's: a part is given frames as images and the position as a number.

- playback-timeline: built; its axis is `TimeAxis` in the core, which the run timeline can share.
- clip-timeline: built; what a change did is told to the app alone, as gpui has no way to say it to a screen reader.
- camera-control: built; the stop is told however a hold ends: let go, shut, the focus or the window gone, or the control itself.
- camera-wall: built.
- detection-gallery: built; the clip shown on hover is the frame the app gives as `preview`.
- detection-overlay: built.
- detection-timeline: built.
- video-follow: built, over `VideoPicture`, a video's frame with what is drawn on it and a view that comes in; the banner's ground is not blurred, as gpui blurs no part of a window.

Beyond the contract:

- captions: built in the core, as a deck draws them too; the menu's submenus do not write the chosen value beside their names.
- media slider, audio scrubber: built in the core.
- artwork: built; a cover is an svg drawn at the next of six widths and scaled down from it.
- media card, media grid: built; a card dragged out has no keyboard way to do the same.
- track list: built, long lists drawn only where they show; `follow` brings the track playing into view rather than to the middle; a track dragged out has no keyboard way to do the same. Its tracks' ids are unique: the same song twice in a list needs two.
- queue: built, logic only; the list a listener reorders is `TrackList::on_move`.
- lyrics: built; the app gives the position, so the line sung changes when the app draws again.
- sleep timer: built; the minutes left are the app's to count, with `SleepState`.
- media bar: built in its three layouts, on one line, in a narrow window and over the whole window; missing the choice of a visualizer over the whole window, as there is no sound visualizer here (`visualizer` takes the app's own).
