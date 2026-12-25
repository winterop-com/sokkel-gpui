# Sound

`sokkel-gpui-sound` plays samples an app has made or decoded. It is a crate of its own, so a program that makes no
sound carries neither [cpal](https://crates.io/crates/cpal), which reaches the system's output, nor
[wsola](https://crates.io/crates/wsola), which changes the speed and keeps the pitch.

```rust
let mut player = SoundPlayer::new(cx);
player.cue(&Sound::mono(samples, 32_000), 12.5);  // from second 12.5
player.set_playing(true);

// on each beat of the app's own timer, for as long as it plays
for event in player.tick() {
    match event {
        SoundEvent::Ended => {}      // heard to its end, told once
        SoundEvent::NoOutput => {}   // nothing to be heard through, told once
    }
}
let at = player.position();
```

- A `Sound` is one channel or two at any rate, and is brought to the output's. Copies share the samples. Make it on a
  background thread: `cue` before it is made has nothing to play.
- `position` is what is heard: the time a sound takes from the program to the ear, as the system tells it, is counted.
  Let the picture follow it, not a clock.
- `fade_to(&next, seconds)` starts a sound under the one that plays. `seek`, `set_volume`, `set_muted`, `set_speed` (a
  quarter to four, the pitch kept) and `set_playing` take a few milliseconds each, so none is a click.
- `heard(ago)` gives the last samples that were heard, for a `SoundMeter`.
- A player holds the output while it plays and for twenty seconds after, and lets go of it as it is dropped.

## Aloud or not

A player opens the system's output only after the app has called `play_aloud(cx)`. Without that it makes the same sound,
by the app's own clock, and lets it go: that is how tests and pictures run, on a machine with no output as well. An
example calls it in `Demo::opened`, which only a window asks for. Never call it in a test.

## How it is built

The app cues sounds; a thread reads them, stretches them, brings them to the output's rate and lays them a sixth of a
second ahead; the output's callback mixes what lies there. What the three share is in atomics: the callback takes no
lock, allocates nothing and never waits. A seek, another song and a crossfade are one thing, a new voice that comes up
as the ones before it go.

- The output changed (macOS moves the stream by itself): it plays on.
- The output is gone or asks to be opened again: the player opens the one there is now and goes on from what was heard
  last, at its rate.
- There is none: the sound goes on in silence by the clock, `NoOutput` is told once, and the player looks for an output
  every three seconds while it plays.
- The feeder falls behind: what was heard last dies away, and the sound comes up again where it ran dry.

`crates/sound/src/tests.rs` holds these in numbers, with the test itself as the output.
