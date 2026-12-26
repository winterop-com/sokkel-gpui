# Podcast: sokkel-ui's podcasts

`examples/podcast` is a port of sokkel-ui's `examples/podcast/web`, one to one. It uses the public parts of sokkel-gpui
and its media, and the code that all examples share (`examples/shared`).

These have exactly the values of the web:

- the ten shows and their episodes
- the script of each episode, with its chapters and its transcript
- the voices of the synthesizer that speaks the script
- what a search and a category find, and the time that a person listened
- how the shows, the queue, New, the downloads, the sleep timer and the playhead change

The tests compare them with `examples/podcast/tests/web/data.json`. The web's own modules made that file for
`inputs.json`, with a constant clock. The pictures in `examples/podcast/tests/snapshots` are taken at 2026-11-18 09:00
UTC.

```sh
make app NAME=podcast       # the app in a window
make snap NAME=podcast      # its pictures
```

## Sound

`sokkel-gpui-sound` ([sound.md](../sound.md)) plays an episode through the output of the system, at the selected speed
and with the same pitch of the voices. The playhead follows the sound that a person hears. The skips, the chapters, the
sleep timer and the transcript thus follow it too. The playhead waits until the app makes the voices of an episode.

The sleep timer pauses the episode without a fade, as on the web. "Hear the summary" plays through a player of its own,
and pauses the episode during that time. No person has listened to it yet: [by-hand.md](../by-hand.md) tells you what to
listen for.

The voices of an episode are a minute or two at 16,000 samples a second. The app makes them on a thread of their own,
and the bar shows a line until its waveform is there. The app keeps the voices of the last two episodes.

We measured a release build on an Apple laptop while other builds ran. One of the 41 episodes takes 34 ms, and the
longest takes 43 ms. A frame of the window takes 2 ms, and this includes the picture of the sound over the full window.
These times do not include the work of the graphics card.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | If the system has no sound output, a note says so once, and the episode continues in silence. | On the web, the browser controls the output. |
| Everywhere | The app does not tell the system what plays, so the media keys and the lock screen of the system do not control it. The description of the skip setting does not name the lock screen. | gpui has no function for it. |
| Everywhere | The app keeps its data in `sokkel-gpui-podcast/settings.json` in the config folder of the person. The data is the shows, the episodes, the queue, the settings, the time listened, the look and the rail. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | There is no address bar. A page has an address, `episode/low-tide-hours-3`, but a person can go to it only from inside the app. | A window has no address bar. |
| Everywhere | Only the check for new episodes, the downloads and the clearing of the stats wait for the backend. No page shows a first load. | The other waits of the web are simulated, to show the busy states of the parts. The storybook has those states. |
| Everywhere | If a button is only an icon, it has a tooltip of the library, also where the web uses the tooltip of the browser. | gpui has no tooltip of the system. |
| Settings | The section for the look and the question before a reset of the demo are the same in every example. The app does not load the page again. | All examples share one section. A window has no page to load. |
