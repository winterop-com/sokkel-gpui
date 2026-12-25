# Control: sokkel-ui's control site

`examples/control` is sokkel-ui's `examples/control/web`, ported one to one with the public parts of sokkel-gpui, its
maps, its timeline and its source engine, on the ground every example stands on (`examples/shared`): a wall for a
screen nobody sits at, an operator's map, the sources with their checks, the settings, and the wall in a window of its
own. The unit tests compare it with what the web's own sources, engine and picture give at the same moments: each
source's first latency, how much is on the map at the start, after a quarter of an hour and after two, the alerts of
those two hours, the order of the incidents and the words of the roster. The pictures in
`examples/control/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=control      # the app in a window
make snap NAME=control     # its pictures
```

## Simulated until a person says otherwise

On the web a source is live until it is switched off. Here every source is simulated until a person chooses Live for
it, under Settings, Sources or with the switch on the source's own panel: an app that is opened to be looked at asks
nobody for anything. The choice is kept for the next start.

Six sources can be read live: earthquakes, disasters, weather warnings, flights, satellites and the space station. Each
is asked at its one fixed address and by the rules of the web's proxy:

| Source | Asked at most | Besides |
|:--|:--|:--|
| Earthquakes | once a minute | |
| Disasters | every 5 minutes | |
| Weather warnings | every 2 minutes, never before the answer expires | asks whether anything changed since |
| Flights | once a minute, 480 times in any 24 hours | not while the app is hidden; an old answer stands in for 10 minutes at most |
| Satellites | every 2 hours, 15 minutes after a failure | the answer is kept for the next start |
| Space station | every 5 seconds | not while the app is hidden |

A request carries the app's name, `tidevann-control-example`, and nothing of the person. An answer kept is given again
until its source may be asked anew, and while it does not answer. Where nothing is kept the simulation stands in, and
the source's note, its checks and the banner say so and why.

Two sources the web reads live are simulated alone here:

- **Vessels.** The web's proxy holds a TCP stream of AIS sentences open to a coastal station. That is a connection held
  for as long as the app runs, not a question asked now and then, and the tracking crate reads feeds over HTTPS only.
- **The demo server.** Its checks are asked of a public server with a person's sign-in. An example should not hold a
  password, nor send one. The page to type it in stands, with the checks it adds; what is typed is dropped as the
  button is pressed, and the page says so.

No test and no picture reaches the network: the tests answer the reads themselves. No live source has been tried from
this app.

## Windows

Browser windows share nothing, so the web's elect one to read the sources, and tell each other what is read, selected
and acknowledged through a lock, a channel and the browser's storage. The windows of this app share one `Site`: one
engine reads for all of them, and a pick, an acknowledgment, a moment played back or a setting is the same in each at
once. Each window has its own page, hidden layers and panel tab, as on the web. No window can be behind, so the strip
at the foot never says that it follows another, and closing one never hands the reading over.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The settings, the satellites' last live answer, the look and the rail are kept in `sokkel-gpui-control/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | No address bar: a page has an address, `sources/quakes`, but it can only be gone to from inside. | A window has none. |
| Maps | The ground is the dark world the maps carry with them. There is no choice of street maps or of satellite pictures, and the coasts are rough up close. | The web's come over the network. No example here needs the network for its ground. |
| Live | An answer is fresh for so long after the request; the web counts from when the answer came. | The web's sources ask as often as an answer is fresh, so each second question finds the last answer still fresh by the time the request took, and the data is twice as old as it need be. The source is asked no more often than it allows either way. |
| Live | A source that cannot be reached is said to be so by its name; an answer that is not 200 is said by its status. | The web's proxy turns both into an answer of its own, 502, which the checks then show instead of the reason. |
| Live | An answer that sends the reader on to another address is a failed read. | The app asks the hosts it names, and no others. |
| Settings | The notes under a source speak of this app: no word of the site's own server or its proxy. | They would name what is not here. |
| Settings | The links of a source's note carry no mark that they lead outside. | A sentence with links wraps as one text here, and has no place for a drawing among its words. |
| Settings | A reset puts everything back at once, in every window, each on the page it shows. What the live sources gave is kept, as their limits go on. | The web loads the page again; a window has no page to load. |
