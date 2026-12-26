# Control: sokkel-ui's control site

`examples/control` is a port of sokkel-ui's `examples/control/web`, one to one. It uses the public parts of sokkel-gpui,
its maps, its timeline and its source engine, and the code that all examples share (`examples/shared`). It has these
pages:

- a wall for a screen that nobody sits at
- a map for an operator
- the sources with their checks
- the settings
- the wall in a window of its own

The unit tests compare the app with the output of the web's own sources, engine and picture at the same moments. They
compare:

- the first latency of each source
- how much is on the map at the start, after a quarter of an hour and after two hours
- the alerts of those two hours
- the order of the incidents, and the words of the roster

The pictures in `examples/control/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=control      # the app in a window
make snap NAME=control     # its pictures
```

## Simulated until a person says otherwise

On the web, a source is live until a person switches it off. Here, every source is simulated until a person selects Live
for it. The person does this under Settings, Sources, or with the switch on the panel of the source. The reason is that
an app that a person opens only to look at it must not send requests. The app keeps the selection for the next start.

The app can read six sources live: earthquakes, disasters, weather warnings, flights, satellites and the space station.
It reads each source at its one fixed address, by the rules of the web's proxy:

| Source | Asked at most | Besides |
|:--|:--|:--|
| Earthquakes | once a minute | |
| Disasters | every 5 minutes | |
| Weather warnings | every 2 minutes, never before the answer expires | the app asks if there was a change since the last answer |
| Flights | once a minute, 480 times in any 24 hours | not while the app is hidden; the app uses an old answer for 10 minutes at most |
| Satellites | every 2 hours, 15 minutes after a failure | the app keeps the answer for the next start |
| Space station | every 5 seconds | not while the app is hidden |

A request contains the name of the app, `tidevann-control-example`, and nothing about the person. The app uses an answer
that it kept until it can ask the source again, and while the source does not answer. If the app kept no answer, it uses
the simulation. The note of the source, its checks and the banner then say this and the reason.

The web reads two more sources live. Here, they are only simulated:

- **Vessels.** The web's proxy keeps a TCP stream of AIS sentences open to a coastal station. Such a connection stays
  open for as long as the app runs, and is not a request from time to time. The tracking crate reads feeds over HTTPS
  only.
- **The demo server.** Its checks go to a public server with the sign-in of a person. An example must not keep a
  password, and must not send one. The page to type the sign-in is there, with the checks that it adds. When the person
  presses the button, the app discards the typed text, and the page says so.

No test and no picture uses the network: the tests answer the requests themselves. We have not tried a live source from
this app.

## Windows

Browser windows share nothing, so the web's windows select one window to read the sources. They tell each other what is
read, selected and acknowledged through a lock, a channel and the storage of the browser.

The windows of this app share one `Site`, and one engine reads for all of them. A selection, an acknowledgment, a moment
of the playback or a setting is the same in each window at the same time. Each window has its own page, hidden layers
and panel tab, as on the web. No window can be behind, so the strip at the foot never says that it follows another
window. If a window closes, no other window must start to read.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps its data in `sokkel-gpui-control/settings.json` in the config folder of the person. The data is the settings, the last live answer of the satellites, the look and the rail. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | There is no address bar. A page has an address, `sources/quakes`, but a person can go to it only from inside the app. | A window has no address bar. |
| Maps | The ground is the dark world that is in the maps crate. A person cannot select street maps or satellite pictures. | Those of the web come over the network. No example here needs the network for its ground. |
| Live | The time that an answer stays fresh starts at the request. On the web, it starts when the answer comes. | The web's sources ask as often as an answer is fresh. At each second request, the last answer is thus still fresh, by the time that the request took. The data is then twice as old as necessary. In both apps, the source gets no more requests than it permits. |
| Live | If the app cannot get to a source, it says so with the name of the source. If an answer is not 200, the app gives its status. | The web's proxy changes both into its own answer, 502. The checks then show that answer and not the reason. |
| Live | If an answer sends the reader to another address, the read fails. | The app asks only the hosts that it names. |
| Settings | The notes under a source are about this app. They do not name the site's own server or its proxy. | Such notes would name things that are not here. |
| Settings | A reset puts everything back immediately, in every window, and each window stays on its page. The app keeps the answers of the live sources, because their limits continue. | The web loads the page again. A window has no page to load. |
