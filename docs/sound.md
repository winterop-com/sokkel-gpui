# Sound

`sokkel-gpui-sound` plays samples that an app made or decoded. It is a separate crate, so a program without sound does
not contain [cpal](https://crates.io/crates/cpal) or [wsola](https://crates.io/crates/wsola). The crate cpal connects to
the output of the system. The crate wsola changes the speed and keeps the pitch.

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

- A `Sound` has one or two channels at any rate. The player converts it to the rate of the output. Copies share the
  samples. Make the sound on a background thread. If you call `cue` before the sound is made, there is nothing to play.
- `position` is the position that the person hears. It includes the time that a sound takes from the program to the ear,
  as the system reports it. Make the picture follow `position`, not a clock.
- `fade_to(&next, seconds)` starts a sound under the sound that plays now.
- `seek`, `set_volume`, `set_muted`, `set_speed` (0.25 to 4, with the same pitch) and `set_playing` take a few
  milliseconds each, so none of them makes a click.
- `heard(ago)` gives the last samples that the person heard, for a `SoundMeter`.
- A player holds the output during playback and for 20 seconds after it. It releases the output when it is dropped.

## Aloud or not

A player opens the output of the system only after the app calls `play_aloud(cx)`. Without that call, it makes the same
sound by the app's own clock and discards it. Tests and pictures run this way, also on a machine with no output. An
example calls `play_aloud` in `Demo::opened`, which only a window asks for. Never call it in a test.

## How it is built

1. The app cues sounds.
2. A thread reads the sounds, stretches them and converts them to the rate of the output. It writes them one sixth of a
   second ahead.
3. The callback of the output mixes the sounds that are there.

The data that the three share is in atomics: the callback takes no lock, allocates nothing and never waits. A seek, a
different song and a crossfade use the same method. A new voice becomes louder while the voices before it become quieter.

- If the output changes, the sound continues. macOS moves the stream by itself.
- If the output is gone or must be opened again, the player opens the output that is available now. It continues from
  the last sound that the person heard, at the rate of the new output.
- If there is no output, the sound continues in silence by the clock. The player reports `NoOutput` once. It looks for an
  output every three seconds during playback.
- If the thread is late, the last sound fades out. The sound then fades in again at the position where the data ended.

`crates/sound/src/tests.rs` tests these with numbers. The test itself is the output.
