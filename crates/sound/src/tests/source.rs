//! A source that gives its frames in pieces: how it sounds, how it waits and where it says it is.

use std::sync::Mutex;

use super::*;
use crate::{SoundRead, SoundSource};

/// What the source has, and what the player asked of it.
#[derive(Default)]
struct Store {
    /// How many frames there are to read, counted from the start of the sound.
    ready: usize,
    seeks: Vec<f64>,
    /// How much later than the place asked for it starts again, as where a file has a gap.
    late: usize,
    dropped: bool,
}

/// A source over a sound that is all there, of which the test says how much has come.
struct Pieces {
    sound: Sound,
    store: Arc<Mutex<Store>>,
    next: usize,
    /// The place is moved back to a whole number of these frames, as packets are.
    packet: usize,
    starts: Option<f64>,
    turn: usize,
}

impl Pieces {
    fn of(sound: &Sound) -> (Self, Arc<Mutex<Store>>) {
        let store = Arc::new(Mutex::new(Store::default()));
        let pieces = Self {
            sound: sound.clone(),
            store: store.clone(),
            next: 0,
            packet: 1,
            starts: None,
            turn: 0,
        };
        (pieces, store)
    }

    /// One that has all its frames from the start.
    fn ready(sound: &Sound) -> (Self, Arc<Mutex<Store>>) {
        let (pieces, store) = Self::of(sound);
        store.lock().unwrap().ready = usize::MAX;
        (pieces, store)
    }
}

impl Drop for Pieces {
    fn drop(&mut self) {
        // a test that fails holds the lock as it goes
        if let Ok(mut store) = self.store.lock() {
            store.dropped = true;
        }
    }
}

impl SoundSource for Pieces {
    fn rate(&self) -> u32 {
        self.sound.rate
    }

    fn channels(&self) -> usize {
        self.sound.channels()
    }

    fn read(&mut self, out: &mut [f32]) -> SoundRead {
        let ready = self.store.lock().unwrap().ready.min(self.sound.len());
        if self.next == self.sound.len() {
            return SoundRead::End;
        }
        // never the same number twice, and at times fewer than there is room for
        self.turn += 1;
        let channels = self.channels();
        let most = (out.len() / channels).min(1 + self.turn * 97 % 700);
        let to = (self.next + most).min(ready);
        if to <= self.next {
            return SoundRead::Waiting;
        }
        for (at, frame) in (self.next..to).zip(out.chunks_exact_mut(channels)) {
            frame.copy_from_slice(&self.sound.frame(at)[..channels]);
        }
        let frames = to - self.next;
        self.next = to;
        SoundRead::Frames(frames)
    }

    fn seek(&mut self, to: f64) {
        let mut store = self.store.lock().unwrap();
        store.seeks.push(to);
        let rate = f64::from(self.sound.rate);
        self.next = ((to * rate) as usize / self.packet * self.packet + store.late).min(self.sound.len());
        self.starts = (self.packet > 1 || store.late > 0).then_some(self.next as f64 / rate);
    }

    fn starts_at(&self) -> Option<f64> {
        self.starts
    }
}

/// How many frames have come after `seconds`.
fn come(store: &Mutex<Store>, seconds: f64, rate: u32) {
    store.lock().unwrap().ready = (seconds * f64::from(rate)) as usize;
}

fn playing(source: Pieces) -> Desk {
    let mut desk = Desk::new(48_000);
    desk.place(What::Source(Box::new(source)), 0.0, 0.0);
    desk.play(true);
    desk
}

#[test]
fn a_source_sounds_as_the_same_samples_do() {
    let left = tone(440.0, 0.5, 2.5, 44_100);
    let stereo = Sound::stereo(left, tone(330.0, 0.4, 2.5, 44_100), 44_100);
    for sound in [stereo, sine(440.0, 2.5, 48_000), sine(300.0, 0.02, 32_000)] {
        for speed in [0.5, 1.0, 1.75, 4.0] {
            let mut whole = Desk::new(48_000);
            whole.shared.speed.set(speed);
            whole.cue(&sound, 0.0, 0.0);
            whole.play(true);
            let mut pieces = Desk::new(48_000);
            pieces.shared.speed.set(speed);
            pieces.place(What::Source(Box::new(Pieces::ready(&sound).0)), 0.0, 0.0);
            pieces.play(true);
            let (one, other) = (whole.run_out(), pieces.run_out());
            assert_eq!(one, other, "as long, at {speed}");
            assert!(whole.out == pieces.out, "every sample, at {speed}");
        }
    }
}

#[test]
fn a_source_that_has_nothing_is_waited_for_without_a_click() {
    for (rate, speed) in [(48_000, 1.0), (44_100, 1.0), (44_100, 1.5)] {
        let sound = sine(440.0, 20.0, rate);
        let (source, store) = Pieces::of(&sound);
        let mut desk = Desk::new(48_000);
        desk.shared.speed.set(speed);
        desk.place(What::Source(Box::new(source)), 0.0, 0.0);
        desk.play(true);
        desk.run(0.5);
        assert!(desk.voice().is_dry(desk.now), "nothing has come");
        assert_eq!(desk.position(), 0.0);
        assert!(desk.out.iter().all(|frame| *frame == [0.0; 2]));
        for come_to in [1.0, 2.5, 4.0] {
            come(&store, come_to, rate);
            desk.run(0.2);
            assert!(!desk.voice().is_dry(desk.now), "it plays again");
            desk.run(2.0);
            assert!(desk.voice().is_dry(desk.now));
            assert!(!desk.voice().is_over(desk.now), "it waits, and is not at its end");
            // a stretched sound is made in pieces, and the last one is not whole yet
            let by = if speed == 1.0 { 0.001 } else { 0.08 };
            near(desk.position(), come_to, by, "it stands where the frames end");
        }
        assert!(largest_jump(&desk.left()) < SMOOTH, "{rate} at {speed}");
        store.lock().unwrap().ready = usize::MAX;
        desk.run_out();
        near(desk.position(), 20.0, 0.001, "and to its end");
    }
}

#[test]
fn a_seek_says_the_new_place_at_once_and_plays_nothing_from_before_it() {
    let sound = seconds_told(9.0, 44_100);
    let (mut source, store) = Pieces::of(&sound);
    source.packet = 1024;
    come(&store, 3.0, 44_100);
    let mut desk = playing(source);
    desk.run(1.0);
    desk.place(What::Again, 5.0, 0.0);
    assert_eq!(desk.position(), 5.0, "at once");
    desk.run(0.5);
    assert_eq!(desk.position(), 5.0, "and while it waits");
    assert!(desk.voice().is_dry(desk.now));
    assert!(desk.out[desk.out.len() - 1][0].abs() < 1e-3, "what played has faded");
    let from = desk.out.len();
    store.lock().unwrap().ready = usize::MAX;
    desk.run(0.3);
    let heard = |desk: &Desk| f64::from(desk.heard_at(desk.now)) * 10.0;
    near(desk.position(), heard(&desk), 0.001, "by the start of its packet");
    near(desk.position(), 5.3, 0.045, "which is a little before");
    // 5 ms to come up
    let told = desk.out[from + ASKED..].iter().map(|frame| f64::from(frame[0]) * 10.0);
    assert!(told.into_iter().all(|second| second > 4.9), "nothing from before");
    // forward, back, and over and over, faster than the voices go
    for nth in 0..100 {
        desk.place(What::Again, f64::from(nth % 8), 0.0);
        if nth % 3 == 0 {
            desk.ask();
        }
    }
    desk.run(0.2);
    near(desk.position(), 3.2, 0.06, "the last one counts");
    near(desk.position(), heard(&desk), 0.001, "and is what is heard");
    let live = desk.shared.voices.iter().filter(|voice| voice.is_live()).count();
    assert_eq!(live, 1, "the voices before it are free again");
    assert!(!store.lock().unwrap().dropped);
}

#[test]
fn a_source_that_starts_later_than_asked_is_where_it_says() {
    let sound = seconds_told(9.0, 44_100);
    let (source, store) = Pieces::ready(&sound);
    store.lock().unwrap().late = 44_100 * 3 / 2;
    let mut desk = playing(source);
    desk.run(0.5);
    for speed in [1.0, 2.0] {
        desk.shared.speed.set(speed);
        desk.place(What::Again, 2.0, 0.0);
        assert_eq!(desk.position(), 2.0, "the place asked for, until it is heard");
        desk.run(0.3);
        near(desk.position(), 3.5 + 0.3 * speed, 0.03, "and then the true one");
        let heard = f64::from(desk.heard_at(desk.now)) * 10.0;
        near(desk.position(), heard, 0.016, "which is what is heard");
    }
}

#[test]
fn a_new_output_goes_on_where_it_was_heard_without_a_seek() {
    for speed in [1.0, 4.0] {
        let sound = seconds_told(10.0, 48_000);
        let (source, store) = Pieces::ready(&sound);
        let mut desk = playing(source);
        desk.shared.speed.set(speed);
        // headphones without a wire
        desk.latency = 200_000_000;
        desk.run(2.0);
        let before = desk.position();
        *desk.rates.borrow_mut() = vec![44_100];
        desk.shared.broken();
        desk.engine.turn(desk.now);
        assert_eq!(desk.rate(), 44_100);
        let from = desk.out.len();
        desk.run(0.5);
        let told = f64::from(desk.out[from + 441][0]) * 10.0;
        near(told, before + 0.01 * speed, 0.06, "from where it was heard last");
        assert!(store.lock().unwrap().seeks.is_empty(), "a radio could not go back");
    }
}

#[test]
fn one_that_waits_still_fades_out_and_is_let_go() {
    let (source, store) = Pieces::of(&sine(440.0, 9.0, 48_000));
    come(&store, 1.0, 48_000);
    let mut desk = playing(source);
    desk.run(2.0);
    assert!(desk.voice().is_dry(desk.now));
    desk.cue(&sine(440.0, 9.0, 48_000), 0.0, 1.0);
    desk.run(0.9);
    assert!(!store.lock().unwrap().dropped, "it could still have come back");
    desk.run(0.2);
    assert!(store.lock().unwrap().dropped);
    let live = desk.shared.voices.iter().filter(|voice| voice.is_live()).count();
    assert_eq!(live, 1);
    // both give frames under a fade
    let (first, _) = Pieces::ready(&Sound::mono(vec![0.5; 48_000 * 9], 48_000));
    let (second, _) = Pieces::ready(&Sound::mono(vec![0.1; 48_000 * 9], 48_000));
    let mut desk = playing(first);
    desk.run(1.0);
    let from = desk.out.len();
    desk.place(What::Source(Box::new(second)), 0.0, 2.0);
    desk.run(2.5);
    near(desk.out[from + 48_000][0].into(), 0.3, 0.001, "half of each");
    near(desk.out[desk.out.len() - 1][0].into(), 0.1, 0.001, "the second alone");
}

/// Ten hours from the middle of a book of twenty, or a radio.
struct Endless {
    given: u64,
}

impl SoundSource for Endless {
    fn rate(&self) -> u32 {
        8_000
    }

    fn channels(&self) -> usize {
        1
    }

    fn read(&mut self, out: &mut [f32]) -> SoundRead {
        self.given += out.len() as u64;
        out.fill(f32::NAN);
        SoundRead::Frames(out.len())
    }

    fn seek(&mut self, _: f64) {}
}

#[test]
fn a_long_one_is_exact_and_holds_little() {
    let mut desk = Desk::new(48_000);
    let from = 36_000.25;
    desk.place(What::Source(Box::new(Endless { given: 0 })), from, 0.0);
    desk.play(true);
    desk.run(20.0);
    let (first, second) = (desk.position(), {
        desk.run(0.0107);
        desk.position()
    });
    near(first, from + 20.0, 0.012, "at any second");
    let asked = ASKED as f64 / 48_000.0;
    near(second - first, asked, 1.0 / 8_000.0, "to a frame of the source");
    assert!(
        desk.out.iter().flatten().all(|sample| *sample == 0.0),
        "no number, no sound"
    );
    let mut stream = crate::source::Stream::new(Box::new(Endless { given: 0 }), 0.0);
    let held = stream.held_after(8_000 * 60);
    assert!(held <= 8_000 * 3, "{held} frames of a minute");
}

#[gpui::test]
fn a_player_says_when_its_source_runs_dry(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let mut player = SoundPlayer::on_clock(clock.clone());
    let wait = |player: &mut SoundPlayer, millis: u64| {
        let mut events = Vec::new();
        for _ in 0..millis / 20 {
            clock.advance_clock(Duration::from_millis(20));
            events.extend(player.tick());
        }
        events
    };
    let sound = sine(440.0, 4.0, 32_000);
    let (source, store) = Pieces::of(&sound);
    player.cue_source(source, 0.0);
    assert!(player.is_loaded());
    assert_eq!(wait(&mut player, 200), [], "not while it is paused");
    player.set_playing(true);
    assert_eq!(wait(&mut player, 500), [SoundEvent::Waiting], "told once");
    come(&store, 1.0, 32_000);
    assert_eq!(wait(&mut player, 500), [SoundEvent::Resumed]);
    near(player.position(), 0.5, 0.021, "it plays");
    assert_eq!(wait(&mut player, 1000), [SoundEvent::Waiting]);
    player.seek(3.0);
    assert_eq!(player.position(), 3.0);
    assert_eq!(wait(&mut player, 500), [], "it waits still");
    assert_eq!(player.position(), 3.0);
    store.lock().unwrap().ready = usize::MAX;
    assert_eq!(wait(&mut player, 2000), [SoundEvent::Resumed, SoundEvent::Ended]);
    near(player.position(), 4.0, 0.001, "at its end");
    player.set_playing(false);
    player.set_playing(true);
    assert_eq!(player.position(), 0.0, "again from the start");
    wait(&mut player, 1000);
    near(player.position(), 1.0, 0.021, "and on");
    assert_eq!(store.lock().unwrap().seeks, [3.0, 0.0]);
    // a seek before the source has started
    let (later, asked) = Pieces::ready(&sound);
    let (faded, _) = Pieces::ready(&sound);
    player.fade_to_source(faded, 0.5);
    wait(&mut player, 1000);
    near(player.position(), 1.0, 0.021, "the one that comes says where it is");
    assert!(store.lock().unwrap().dropped, "the one that went is let go");
    // all voices fade, so it has to wait for a free one
    (0..3).for_each(|_| player.fade_to(&sound, 0.5));
    player.cue_source(later, 0.0);
    player.seek(2.0);
    assert_eq!(player.position(), 2.0);
    wait(&mut player, 1000);
    near(player.position(), 2.75, 0.25, "from there");
    assert_eq!(asked.lock().unwrap().seeks, [2.0]);
    player.clear();
    wait(&mut player, 100);
    assert!(asked.lock().unwrap().dropped);
    assert_eq!((player.position(), player.is_loaded()), (0.0, false));
}
