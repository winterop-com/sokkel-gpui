# Cameras: sokkel-ui's camera watch

`examples/cameras` is sokkel-ui's `examples/cameras/web`, ported one to one with the public parts of sokkel-gpui only.
Nothing in it is a camera: every picture is painted from a simulated world. What moves past each camera and when, what
the finder sees of it, what the zones are hit by, the rows the watch starts with, what a tile says of its camera and how
a time is written are the web's to the value: the unit tests hold them against `examples/cameras/tests/web.json`, which
the web's own modules gave. The pictures in `examples/cameras/tests/snapshots` are taken at 2026-11-18 10:16:30 UTC,
seconds after someone walked in at the gate.

```sh
make app NAME=cameras       # the app in a window
make snap NAME=cameras      # its pictures
```

## The live pictures

A feed is painted on the CPU, 640 by 360 pixels, and handed to the parts as an image, since a player, a tile and a
gallery that crops all take one. It is painted again fifteen times a second, as the web's canvases are.

Built for release on an Apple laptop with other builds running, a picture of the land takes 0.9 ms and one of the water
1.9 ms, and 0.2 ms more to hand over. The wall with its four live cameras so takes 6 ms to paint and 2 ms to lay out for
each new set of pictures, about an eighth of one core, and 2 ms for a frame between them. That leaves out what the
graphics card does. A page with no live picture is not drawn between the seconds.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The cameras, zones, alerts and tags (once they have changed), the settings, the camera taken large, what the wall and the sightings show, the look and the rail are kept in `sokkel-gpui-cameras/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | No address bar: a place has an address, `cameras/harbor-gate/review`, but it can only be gone to from inside. An address with more to it than its page takes, such as `wall/more`, is not found, where the web shows the page. | A window has none, and a wrong address should say so. |
| Everywhere | A camera that was connecting as the app closed is on at the next start, and one that runs on a battery is asleep. On the web either stays as it was for good. | What would have ended it was a timer, which is gone with the page. |
| Live pictures | The finder's boxes move with each picture, fifteen times a second, and not with each frame of the screen in between. | A box glides ahead of what it is round on the web. |
| Tour | The wall's step says to press the button in a camera's corner to take it large; the web's says its name. | Neither has a name that can be pressed. |
| Notices | A critical alert that came while the notices were off is not told once they are on again. | It is no news by then, and it is in the bell's list. |
| A camera | A zone chosen on another camera, or removed on the zones page, does not hide the finder's boxes here. | The web takes any chosen zone for one that is edited on this picture. |
| A camera | The player's controls step aside while a zone is drawn or its corners are moved. | On the web they lie over the part's hint and over the lowest corners, which cannot be reached there. |
| A camera | The live picture has no Picture in picture button. | gpui has no window of that kind. |
| Review, Sightings | A thing that leaves the picture and comes back is two sightings that are picked one at a time. An alert or a tag is on both. | The web gives both one id, so both are marked. |
| Review | One that began to record within this minute says a stretch of no length, from the minute to the minute. | The web's begins after it ends. |
| Settings | The section on the look and the question before a reset are the ones every example has. | One section serves every example. |
