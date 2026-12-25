# Video: sokkel-ui's video site

`examples/video` is sokkel-ui's `examples/video/web`, ported one to one with the public parts of sokkel-gpui only.
Nothing in it is a file: every clip is painted from its scene while it plays. The channels and videos, the scenes'
seeds, when each caption comes, the rows the demo starts with, the order of the home page, of a channel's videos, of the
comments, of a search and of what plays next, and the days of the history are the web's to the value: the unit tests
hold them against `examples/video/tests/web.json`, which the web's own modules and pages gave under bun with their clock
held. The pictures in `examples/video/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=video       # the app in a window
make snap NAME=video      # its pictures
```

## The moving pictures and the sound

The web encodes a clip in the browser the first time it plays and hands the file to a video element. Here the picture of
a second is painted on a background thread at the size of the rendition, 24 times a second, and handed to `VideoPlayer`.
One is painted at a time: what comes due meanwhile is counted as dropped, as a decoder that falls behind drops it.

Built for release on an Apple laptop with other builds running, a picture takes 6 ms on average at 480p, which is what
Auto plays, and 10 ms at 720p; the slowest video takes 24 and 32 ms, within the 42 there are before the next is due. So
a playing video keeps a seventh of one core busy beside the window, the slowest more than half of one, and each new
picture asks the window for a draw of 3.5 ms. That leaves out what the graphics card does.

A clip's sound is made on a background thread as its page opens, that of the video after it too, and played with
`sokkel-gpui-sound` ([sound.md](../sound.md)) at the speed set, its pitch kept. The playhead goes by what is heard and the
picture by the playhead, so a video stands at its place for the moment its sound is made. The last three stay made, some
twenty megabytes a minute. Nobody has listened to it yet: [by-hand.md](../by-hand.md) says what to listen for.

A still is painted once, in 2 ms on a background thread, the first time its card shows, and kept: half a megabyte each
and never more than the twenty videos have. Home with its stills takes 1.7 ms to draw, and is not drawn while nothing
changes.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | Where the system has no sound output, a note says so once and the video plays on in silence. | The browser sees to the output itself. |
| Everywhere | No cover that says the video is being made, and no error where it cannot be. | No clip is encoded; only its sound is made, in a moment. |
| Everywhere | What is followed, liked, watched, listed, said and downloaded (once it has changed), the settings, the look and the rail are kept in `sokkel-gpui-video/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | No address bar: a video has an address, `watch/night-train/list/later`, but it can only be gone to from inside. | A window has none. |
| A video | No Picture in picture, and the system's own player panel is not told what plays. | gpui has no window of that kind and no way to tell the system. |
| Stats | "Picture: Painted as it plays" stands where the web names the codecs and how long the clip took to make. | No codec is used. |
| Stats | The size of a clip is its bitrate over its length; the web gives the size of the file it made. | There is no file. The web asks its encoder for the same bitrates. |
| A video | The menu that orders the comments shows its icon beside both of its entries, and not only on the button. | `Select` draws the chosen entry's own icon. |
| Downloads | "Save the file" cannot be pressed, and says why. | There is no file to save. |
| Downloads | A row grows to hold its still. On the web the still is 5 pixels taller than its row and lies over the next. | It is meant to be seen whole. |
| Downloads | A download always takes two seconds. | The web waits for the clip to be made where that takes longer. |
| Search | A search's words may hold a slash. | The web writes them into its address. |
| Settings | Under Storage, "Stills" says how many of the videos' stills are kept and lets them go, where the web has the videos it made. | The stills are what is made once and kept here. |
| Settings | The section on the look and the question before a reset are the ones every example has. | One section serves every example. |
