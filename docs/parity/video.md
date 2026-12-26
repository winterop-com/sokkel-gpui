# Video: sokkel-ui's video site

`examples/video` is a port of sokkel-ui's `examples/video/web`, one to one. It uses only the public parts of
sokkel-gpui. Nothing in it is a file: the app paints every clip from its scene while it plays.

These have exactly the values of the web:

- the channels and videos, and the seeds of the scenes
- when each caption comes, and the rows at the start of the demo
- the order of the home page, of the videos of a channel, of the comments, of a search and of what plays next
- the days of the history

The unit tests compare them with `examples/video/tests/web.json`, which the web's own modules and pages made under bun
with a constant clock. The pictures in `examples/video/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=video       # the app in a window
make snap NAME=video      # its pictures
```

## The moving pictures and the sound

The web encodes a clip in the browser the first time that it plays, and gives the file to a video element. Here, the app
paints the picture of a second on a background thread at the size of the rendition, 24 times a second. It gives the
picture to `VideoPlayer`. It paints one picture at a time. If a picture becomes due during that time, the app counts it
as dropped, as a slow decoder does.

We measured a release build on an Apple laptop while other builds ran. A picture takes 6 ms on average at 480p, which is
what Auto plays, and 10 ms at 720p. The slowest video takes 24 and 32 ms, and the next picture is due after 42 ms. Thus
a playing video uses a seventh of one core in addition to the window, and the slowest uses more than half of one core.
Each new picture makes the window draw once, which takes 3.5 ms. These times do not include the work of the graphics
card.

When the page of a clip opens, the app makes its sound on a background thread, and also the sound of the video after it.
`sokkel-gpui-sound` ([sound.md](../sound.md)) plays it at the selected speed with the same pitch. The playhead follows
the sound that a person hears, and the picture follows the playhead. While the app makes its sound, a video thus stays
at its position.

The app keeps the last three sounds, about twenty megabytes a minute. No person has listened to it yet:
[by-hand.md](../by-hand.md) tells you what to listen for.

The app paints a still once, in 2 ms on a background thread, the first time that its card shows. It keeps each still,
half a megabyte each, and never more than those of the twenty videos. Home with its stills takes 1.7 ms to draw, and the
app does not draw it while nothing changes.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | If the system has no sound output, a note says so once, and the video continues in silence. | On the web, the browser controls the output. |
| Everywhere | There is no cover that says that the app makes the video, and no error if it cannot make it. | The app encodes no clip. It makes only the sound, in a moment. |
| Everywhere | The app keeps its data in `sokkel-gpui-video/settings.json` in the config folder of the person. The data is the settings, the look and the rail. It is also what the person followed, liked, watched, listed, wrote and downloaded, after it changes. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | There is no address bar. A video has an address, `watch/night-train/list/later`, but a person can go to it only from inside the app. | A window has no address bar. |
| A video | There is no Picture in picture, and the app does not tell the system's own player panel what plays. | The library has no picture in picture, and gpui cannot tell the system. |
| Stats | "Picture: Painted as it plays" is in the place where the web names the codecs and the time to make the clip. | The app uses no codec. |
| Stats | The app calculates the size of a clip from its bitrate and its length. The web gives the size of the file that it made. | There is no file. The web asks its encoder for the same bitrates. |
| A video | The menu for the order of the comments shows its icon beside both of its entries, and not only on the button. | `Select` draws the icon of the selected entry itself. |
| Downloads | "Save the file" is disabled, and says why. | There is no file to save. |
| Downloads | A row grows until it has room for its still. On the web, the still is 5 pixels taller than its row and is on top of the next row. | A person must see the full still. |
| Downloads | A download always takes two seconds. | If it takes longer to make the clip, the web waits for that. |
| Search | The words of a search can contain a slash. | The web writes them into its address. |
| Settings | Under Storage, "Stills" says how many stills of the videos the app keeps, and can clear them. The web has the videos that it made there. | Here, the stills are what the app makes once and keeps. |
| Settings | The section for the look and the question before a reset are the same in every example. | All examples share one section. |
