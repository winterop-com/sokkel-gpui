# Podcast: sokkel-ui's podcasts

`examples/podcast` is sokkel-ui's `examples/podcast/web`, ported one to one with the public parts of sokkel-gpui and
its media, on the ground every example stands on (`examples/shared`). Its ten shows and their episodes, the script of
each episode with its chapters and its transcript, the voices a synthesizer speaks it in, what a search and a category
find, the time listened and how the shows, the queue, New, the downloads, the sleep timer and the playhead change are
the web's to the value: the tests hold them against `examples/podcast/tests/web/data.json`, which the web's own modules
gave for `inputs.json` with the clock held. The pictures in `examples/podcast/tests/snapshots` are taken at 2026-11-18
09:00 UTC.

```sh
make app NAME=podcast       # the app in a window
make snap NAME=podcast      # its pictures
```

## Sound

An episode plays through the system's output with `sokkel-gpui-sound` ([sound.md](../sound.md)), at the speed set with
the voices' pitch kept. The playhead goes by what is heard, so the skips, the chapters, the sleep timer and the
transcript do; it waits until an episode's voices are made. The sleep timer pauses, with no fade, as the web's does.
"Hear the summary" plays through a player of its own and pauses the episode meanwhile. Nobody has listened to it yet:
[by-hand.md](../by-hand.md) says what to listen for.

An episode's voices, a minute or two at 16,000 samples a second, are made on a thread of their own, and the bar draws a
line until its waveform is there; the last two stay made. Built for release on an Apple laptop with other builds
running, one of the 41 episodes takes 34 ms and the longest 43 ms, and a frame of the window 2 ms, the picture of the
sound over the whole window included. That leaves out what the graphics card does.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | Where the system has no sound output, a note says so once and the episode goes on in silence. | The browser sees to the output itself. |
| Everywhere | What plays is not told to the system, so its media keys and its lock screen do not move it, and the skip setting's description leaves the lock screen out. | gpui has nothing for it. |
| Everywhere | The shows, the episodes, the queue, the settings, the time listened, the look and the rail are kept in `sokkel-gpui-podcast/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | No address bar: a page has an address, `episode/low-tide-hours-3`, but it can only be gone to from inside. | A window has none. |
| Everywhere | Nothing waits for the backend but the check for new episodes, the downloads and the clearing of the stats: no page shows a first load. | The web's other waits are made up, to show the parts' busy states; the storybook has those. |
| Everywhere | A button that is an icon alone has a tooltip of the library's, also where the web leaves it to the browser. | gpui has no tooltip of the system's. |
| Settings | The section on the look and the question before the demo is reset are the ones every example has, and the page is not loaded again. | One section serves every example; a window has no page to load. |
