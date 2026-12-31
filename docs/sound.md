# Sound

`sokkel-gpui-sound` plays samples that an app made or decoded, all at once or in pieces. It is a separate crate, so a
program without sound does not contain [cpal](https://crates.io/crates/cpal) or [wsola](https://crates.io/crates/wsola).
The crate cpal connects to the output of the system. The crate wsola changes the speed and keeps the pitch.

```rust
let mut player = SoundPlayer::new(cx);
player.cue(&Sound::mono(samples, 32_000), 12.5);  // from second 12.5
player.set_playing(true);

// on each beat of the app's own timer, for as long as it plays
for event in player.tick() {
    match event {
        SoundEvent::Ended => {}      // heard to its end, told once
        SoundEvent::NoOutput => {}   // nothing to be heard through, told once
        SoundEvent::Waiting => {}    // a source has no more for now
        SoundEvent::Resumed => {}    // and now it has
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
- `heard(ago)` gives the last samples that the person heard, for a `SoundMeter`. `heard_at_full_volume(ago)` gives them
  before the volume and the mute, for a picture that also moves while the sound is off.
- A player holds the output during playback and for 20 seconds after it. It releases the output when it is dropped.

## Sound that comes in pieces

A `Sound` holds all its samples: a song of four minutes takes about 90 MB. For a long recording, a file from the network
or a radio station, implement `SoundSource` and give it to the player. The player then holds three seconds of it.

```rust
struct Radio {
    ready: rtrb::Consumer<f32>,   // the decoder fills it, on a thread of the app
    decoder: Decoder,             // what tells that thread to go to another place
}

impl SoundSource for Radio {
    fn rate(&self) -> u32 { 44_100 }
    fn channels(&self) -> usize { 2 }
    fn read(&mut self, out: &mut [f32]) -> SoundRead {
        // whole frames only, as many as are ready
        match self.take(out) {
            0 if self.decoder.is_over() => SoundRead::End,
            0 => SoundRead::Waiting,
            frames => SoundRead::Frames(frames),
        }
    }
    fn seek(&mut self, to: f64) { self.decoder.go_to(to) }
}

player.cue_source(radio, 0.0);
```

- The thread that feeds the output calls the source, so the source must not wait for a lock, a file or the network. The
  app gets and decodes the sound on its own thread.
- The source gives one rate and one or two channels, from the start to the end.
- `cue_source(source, from)` does not call `seek`. The app opens the source at second `from` before that.
- After `player.seek(to)`, `position` is `to` immediately. The source answers `Waiting` until it has frames from there.
  It must not give frames from before the seek.
- If a source can only start at some places, such as the start of a packet, give the true second in `starts_at`. It can
  be earlier or later than the second asked for. The position is then correct from the first frame.
- A source has no answer for a failure, because the app knows the reason. If the connection is lost, answer `Waiting`
  while the app tries again, and `End` when it stops.
- When all that the source gave has been heard, `tick` gives `Waiting`, and `Resumed` when it plays again. The position
  stands still between the two. There are no events while the player is paused.
- A fade runs by the clock, also while a source has no frames. Call `fade_to_source` when the next source has its first
  frames.
- If the output changes, the player continues from the frames that it holds. It does not call `seek`, so this is also
  correct for a radio station.

## Aloud or not

A player opens the output of the system only after the app calls `play_aloud(cx)`. Without that call, it makes the same
sound by the app's own clock and discards it. Tests and pictures run this way, also on a machine with no output. An
example calls `play_aloud` in `Demo::opened`, which only a window asks for. Never call it in a test.

## How it is built

1. The app cues sounds.
2. A thread reads the sounds and the sources, stretches them and converts them to the rate of the output. It writes them
   one sixth of a second ahead.
3. The callback of the output mixes the sounds that are there.

The data that the three share is in atomics: the callback takes no lock, allocates nothing and never waits. A seek, a
different song and a crossfade use the same method. A new voice becomes louder while the voices before it become
quieter.

- If the output changes, the sound continues. macOS moves the stream by itself.
- If the output is gone or must be opened again, the player opens the output that is available now. It continues from
  the last sound that the person heard, at the rate of the new output.
- If there is no output, the sound continues in silence by the clock. The player reports `NoOutput` once. It looks for
  an output every three seconds during playback.
- If the thread is late, or a source has no frames, the last sound fades out. The sound then fades in again at the
  position where the data ended.

`crates/sound/src/tests.rs` and `tests/source.rs` test these with numbers. The test itself is the output.
