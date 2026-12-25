# Music: sokkel-ui's music library

`examples/music` is sokkel-ui's `examples/music/web`, ported one to one with the public parts of sokkel-gpui and its
media, on the ground every example stands on (`examples/shared`). Its 28 albums and 268 songs, the sound a synthesizer
makes of each song, their words and when each line is sung, what a station plays next, what a search finds, and how the
queue, the playlists, the favorites and the downloads change are the web's to the value: the tests hold them against
`examples/music/tests/web/data.json`, which the web's own modules gave for `inputs.json` with the clock and the chance
held, a session of 86 steps among them. The pictures in `examples/music/tests/snapshots` are taken at 2026-11-18
09:00 UTC.

```sh
make app NAME=music         # the app in a window
make snap NAME=music        # its pictures
```

## Sound

A song plays through the system's output with `sokkel-gpui-sound` ([sound.md](../sound.md)), at the speed set with its
pitch kept, as loud as the player says. The playhead, the words and the picture of the sound go by what is heard, so the
playhead waits until a song is made. Songs that fade into each other are heard over each other, one going as the other
comes, as many seconds as is set. Nobody has listened to it yet: [by-hand.md](../by-hand.md) says what to listen for.

A song is made off the main thread when it is chosen, and the next one while it plays. In a release build on an Apple
laptop, with other work running beside it, a song took 71 ms to make at the median of 30 and the longest, a minute of
music, 138 ms. A frame of the window while a song played took 2 to 4 ms of the main
thread, the picture of the sound over the whole window included.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | A song cannot fail to play, and there is no notice of one. Where the system has no sound output, a note says so once and the song goes on in silence. | A song is samples, not a file to be read; the browser sees to the output itself. |
| Everywhere | A pause in the middle of a crossfade holds both songs. | The web pauses the one that comes and lets the other fade out by the clock. |
| Everywhere | Where the next song is not made as a crossfade is to begin, it starts at the end of the last one. | Nothing would come up as that one goes. |
| Everywhere | The library, the settings, the queue and its place, the look and the rail are kept in `sokkel-gpui-music/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | No address bar: a page has an address, `albums/open-water`, but it can only be gone to from inside. Back leads to the page before, or to the albums where there is none. | A window has none. |
| Everywhere | The first load of what the listener keeps is not shown, and a change cannot be refused. | It is read before the window is drawn, with no backend between, which the web makes up; a change shows at once in both. |
| Settings | "Pick up where I left off" says when the window was closed, where the web's says when the page was left. | A window has no page. |
| Settings | The section on the look and the question before a reset are the ones every example has. | One section serves every example. |
