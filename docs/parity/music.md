# Music: sokkel-ui's music library

`examples/music` is a port of sokkel-ui's `examples/music/web`, one to one. It uses the public parts of sokkel-gpui and
its media, and the code that all examples share (`examples/shared`).

These have exactly the values of the web:

- the 28 albums and 268 songs, and the sound that a synthesizer makes of each song
- the words of the songs, and when each line is sung
- what a station plays next, and what a search finds
- how the queue, the playlists, the favorites and the downloads change

The tests compare them with `examples/music/tests/web/data.json`, and a session of 86 steps is a part of it. The web's
own modules made that file for `inputs.json`, with a constant clock and constant random numbers. The pictures in
`examples/music/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=music         # the app in a window
make snap NAME=music        # its pictures
```

## Sound

`sokkel-gpui-sound` ([sound.md](../sound.md)) plays a song through the output of the system. The speed is the selected
speed, the pitch stays the same, and the volume is that of the player. The playhead, the words and the picture of the
sound follow the sound that a person hears. The playhead thus waits until the app makes the song.

In a crossfade, a person hears the two songs at the same time. One becomes quieter while the other becomes louder, for
the number of seconds in the setting. No person has listened to it yet: [by-hand.md](../by-hand.md) tells you what to
listen for.

The app makes a song off the main thread when a person selects it, and makes the next song while it plays. We measured a
release build on an Apple laptop while other work ran. To make a song took 71 ms, the median of 30. The longest song, a
minute of music, took 138 ms. A frame of the window while a song played took 2 to 4 ms of the main thread. This includes
the picture of the sound over the full window.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | A song cannot fail to play, and there is no notice for that. If the system has no sound output, a note says so once, and the song continues in silence. | A song is samples, not a file that the app reads. On the web, the browser controls the output. |
| Everywhere | A pause in the middle of a crossfade stops both songs. | The web pauses the song that starts, and the other song fades out by the clock. |
| Everywhere | If the next song is not made when a crossfade must begin, it starts at the end of the last song. | If the crossfade began, no song would become louder while the last song became quieter. |
| Everywhere | The app keeps its data in `sokkel-gpui-music/settings.json` in the config folder of the person. The data is the library, the settings, the queue and its position, the look and the rail. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | There is no address bar. A page has an address, `albums/open-water`, but a person can go to it only from inside the app. Back goes to the page before, or to the albums if there is none. | A window has no address bar. |
| Everywhere | The app does not show the first load of what the listener keeps, and nothing can refuse a change. | The app reads it before it draws the window. There is no backend between them, and the backend of the web is simulated. A change shows immediately in both. |
| Settings | The description of "Pick up where I left off" is about the time when the window was closed. That of the web is about the time when the person left the page. | A window has no page. |
| Settings | The section for the look and the question before a reset are the same in every example. | All examples share one section. |
