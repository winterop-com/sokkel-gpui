# Cameras: sokkel-ui's camera watch

`examples/cameras` is a port of sokkel-ui's `examples/cameras/web`, one to one. It uses only the public parts of
sokkel-gpui. It uses no real camera: it paints every picture from a simulated world.

These have exactly the values of the web:

- what moves past each camera, and when
- what the finder sees of it, and what hits the zones
- the rows at the start of the watch
- what a tile says of its camera, and how a time is written

The unit tests compare them with `examples/cameras/tests/web.json`, which the web's own modules made. The pictures in
`examples/cameras/tests/snapshots` are taken at 2026-11-18 10:16:30 UTC, seconds after a person walked in at the gate.

```sh
make app NAME=cameras       # the app in a window
make snap NAME=cameras      # its pictures
```

## The live pictures

The app paints a feed on the CPU, 640 by 360 pixels, and gives it to the parts as an image. A player, a tile and a
gallery that crops all take an image. The app paints the feed again fifteen times a second, as the web does with its
canvases.

We measured a release build on an Apple laptop while other builds ran. A picture of the land takes 0.9 ms and a picture
of the water takes 1.9 ms. To give a picture to the parts takes 0.2 ms more. For each new set of pictures, the wall with
its four live cameras thus takes 6 ms to paint and 2 ms to lay out. This is about an eighth of one core. A frame between
two sets takes 2 ms.

These times do not include the work of the graphics card. A page with no live picture is not drawn between the seconds.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps its data in `sokkel-gpui-cameras/settings.json` in the config folder of the person. The data is the settings, the camera that is shown large, what the wall and the sightings show, the look and the rail. It is also the cameras, zones, alerts and tags, after they change. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | There is no address bar. A place has an address, `cameras/harbor-gate/review`, but a person can go to it only from inside the app. If an address has more in it than its page takes, such as `wall/more`, the app says that it is not found. The web shows the page. | A window has no address bar, and an incorrect address must say that it is incorrect. |
| Everywhere | If a camera was connecting when the app closed, it is on at the next start. If that camera runs on a battery, it is asleep. On the web, each of them stays as it was permanently. | A timer ends these states, and the timer goes away with the page. |
| Live pictures | The boxes of the finder move with each picture, fifteen times a second. They do not move with each frame of the screen between two pictures. | On the web, a box moves ahead of the thing that it is around. |
| Tour | The step for the wall tells the person to press the button in the corner of a camera to show it large. The step of the web tells the person to press the name of the camera. | In both apps, a person cannot press the name. |
| Notices | If a critical alert came while the notices were off, the app does not show a notice for it when they are on again. | The alert is old at that time, and it is in the list of the bell. |
| A camera | If a person selected a zone on another camera, or removed the zone on the zones page, the boxes of the finder stay visible here. | The web uses any selected zone as a zone that the person edits on this picture. |
| A camera | While a person draws a zone or moves its corners, the controls of the player go away. | On the web, the controls are on top of the part's hint and the lowest corners, and a person cannot get to those corners. |
| A camera | The live picture has no Picture in picture button. | The library has no picture in picture. |
| Review, Sightings | If a thing leaves the picture and comes back, it is two sightings, and a person selects one at a time. An alert or a tag is on both. | The web gives both the same id, so it marks both. |
| Review | If a recording began within this minute, its stretch has no length: it starts and ends at the same minute. | On the web, the stretch begins after it ends. |
| Settings | The section for the look and the question before a reset are the same in every example. | All examples share one section. |
