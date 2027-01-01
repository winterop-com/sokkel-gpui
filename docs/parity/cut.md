# Cut: sokkel-ui's video editor

`examples/cut` is a port of sokkel-ui's `examples/cut/web`, one to one. It uses only the public parts of sokkel-gpui.
Nothing in its bin is a file. A picture is a scene that the app paints at any second, and the app makes a sound sample
by sample.

These have exactly the values of the web:

- the projects, and every edit with its undo and redo
- the playhead at its rates, and what is under a moment
- the scenes, the sound and the mix
- the number of frames in an export

`examples/cut/tests/web.rs` compares them with `tests/web/data.json`, which the web's own modules made under bun with a
constant clock. `tests/window.rs` compares the projects with it after each action on them. The pictures in
`examples/cut/tests/snapshots` are taken at 2026-11-18 09:00:00 UTC.

```sh
make app NAME=cut       # the app in a window
make snap NAME=cut      # its pictures
```

## Sound

When the edit starts to play, the app mixes its sound off the main thread. Each clip has its own volume, and the mix
does not include the muted tracks. An export contains the same mix. `sokkel-gpui-sound` ([sound.md](../sound.md)) plays
it. As on the web, a person hears it only forward and at the edit's own speed, and the mute button silences it.

While the sound plays, the playhead follows it. At any other speed, and while the app makes a mix, the playhead follows
the clock. If a change affects the sound, the app makes a new mix and starts it at the playhead. If a change affects
only the picture, the sound does not change. No person has listened to it yet: [by-hand.md](../by-hand.md) tells you
what to listen for.

## What playing costs

We measured a release build on an Apple laptop while other builds ran. A picture of an edit takes 7 ms to paint at 960
by 540. It takes 2 ms at 480 by 270, the size for "Light preview". The app paints the pictures off the main thread, one
at a time. For each step of the playhead, the window takes 3 to 4 ms on the main thread to lay out and draw.

The export of an edit of 26 seconds takes 5 s at 360p, 9 s at 480p and 18 s at 720p. The app paints each still of the
bin and of the projects once, and keeps the last 48 of them. It measures the levels of the four sounds once.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps the preferences and the panes in `sokkel-gpui-cut/settings.json` in the config folder of the person. It also keeps the projects there, after one of them changes. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | There is no address bar. A place has an address, `p/harbor`, but a person can go to it only from inside the app. | A window has no address bar. |
| Everywhere | If a person makes, renames or deletes a project, the change shows immediately. The line at the foot says when it is saved. The dialog of the web waits for the answer. | Every example here shows a change immediately. |
| Projects, the bin | If a picture is not painted yet, it is a plain gray field for a moment. | The app paints it off the main thread, so the page never waits for it. |
| Preview | If the system has no sound output, a note says so once, and the edit continues in silence. | On the web, the browser controls the output. |
| Preview | While the app mixes a change, the sound from before the change continues. | The web mixes its clips while they play, and starts them again at each change. |
| Preview | The app paints pictures one after another off the main thread. Each picture is always for the position of the playhead at that time. | On a slow machine, the app drops pictures and the window stays fast. The web draws each frame of the screen before it shows it. |
| Preview, export | A title is in the font of the interface, semibold. | The web asks for the bold font of the system. The picture must be the same on every machine, and the fonts of the library have no bolder weight. |
| Export | The export is a QuickTime movie, `.mov`. Each frame is a JPEG, and the sound is plain 16-bit samples. The dialog says so. At 480p it takes 9.4 Mbit a second, about seven times what the web asks of its encoder. Both macOS and ffmpeg read it without an additional codec. | The web writes WebM with the browser's own VP8 and Opus encoders. A window has no encoder, and an encoder is a large dependency. |
| Export | Download, in the note at the end, opens the system's dialog, and the person selects the place. | A window has no downloads. |
| Export | There is no message for a browser without an encoder. | The app can always write the movie. |
| Inspector | If a clip is on a locked track, its volume shows as disabled. | The web lets a person move it, and then discards the change. |
| Settings | The section for the look and the question before a reset are the same in every example. | All examples share one section. |
