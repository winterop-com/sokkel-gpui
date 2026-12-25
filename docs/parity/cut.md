# Cut: sokkel-ui's video editor

`examples/cut` is sokkel-ui's `examples/cut/web`, ported one to one with the public parts of sokkel-gpui only. Nothing
in its bin is a file: a picture is a scene painted at any second, a sound is made sample by sample. The projects, every
edit with its undo and redo, the playhead at its rates, what stands under a moment, the scenes and the sound, the mix
and the frames an export counts are the web's to the value: `examples/cut/tests/web.rs` holds them against
`tests/web/data.json`, which the web's own modules gave under bun with the clock held, and `tests/window.rs` holds the
projects against it after each thing done to them. The pictures in `examples/cut/tests/snapshots` are taken at
2026-11-18 09:00:00 UTC.

```sh
make app NAME=cut       # the app in a window
make snap NAME=cut      # its pictures
```

## Sound

The edit's sound is mixed off the main thread as it starts to play, each clip at its volume and the muted tracks left
out, the same mix an export carries, and played with `sokkel-gpui-sound` ([sound.md](../sound.md)). As on the web it is
heard forward at the edit's own speed only, and the mute button silences it. While it is heard the playhead goes by it;
at any other speed, and for the moment a mix takes, by the clock. A change to what is heard is mixed anew and laid in
where the playhead is; one that changes only the picture leaves the sound alone. Nobody has listened to it yet:
[by-hand.md](../by-hand.md) says what to listen for.

## What playing costs

Built for release on an Apple laptop with other builds running, a picture of an edit takes 7 ms to paint at 960 by 540,
and 2 ms at the 480 by 270 that "Light preview" asks for. It is painted off the main thread, one at a time. The window
takes 3 to 4 ms to lay out and draw for each step of the playhead, on the main one. An edit of 26 seconds is exported in
5 s at 360p, 9 s at 480p and 18 s at 720p. The stills of the bin and of the projects are painted once and the last 48
of them kept, and the levels of the four sounds are measured once.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The preferences, and the projects once one has changed, are kept in `sokkel-gpui-cut/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | No address bar: a place has an address, `p/harbor`, but it can only be gone to from inside. | A window has none. |
| Everywhere | A project made, renamed or deleted shows at once, and the line at the foot says when it is saved; the web's dialog waits for the answer. | Every example here shows a change at once. |
| Projects, the bin | A picture that is not painted yet is a plain gray field for a moment. | It is painted off the main thread, so the page never waits for it. |
| Preview | Where the system has no sound output, a note says so once and the edit plays on in silence. | The browser sees to the output itself. |
| Preview | While a change is mixed, the sound as it was plays on. | The web mixes its clips as they play and starts them again at each change. |
| Preview | Pictures are painted one after another off the main thread, always that of where the playhead is by then. | A slow machine drops pictures and the window stays quick; the web draws each frame of the screen before it shows it. |
| Preview, export | A title is written in the interface's own face, semibold. | The web asks for the system's bold; the picture has to be the same on every machine, and the library's faces have no bolder cut. |
| Export | A QuickTime movie, `.mov`: each frame a JPEG, and the sound as plain 16-bit samples. The dialog says so. At 480p it takes 9.4 Mbit a second, about seven times what the web asks of its encoder, and macOS and ffmpeg read it without a codec of their own to add. | The web writes WebM with the browser's own VP8 and Opus encoders. A window has none, and one would be a heavy dependency. |
| Export | Download, in the note at the end, asks the system's dialog for the place. | A window has no downloads. |
| Export | There is no word for a browser without an encoder. | The movie can always be written. |
| Inspector | The volume of a clip on a locked track is shown as shut. | The web lets it be moved and drops the change. |
| Settings | The section on the look and the question before a reset are the ones every example has. | One section serves every example. |
