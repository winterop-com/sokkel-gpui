//! What would be heard, held in numbers. The output here is the test's own: it asks for sound as a
//! device's callback does and keeps what it is given. No device is opened.

use std::cell::RefCell;
use std::f64::consts::TAU;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use gpui::TestAppContext;

use crate::engine::{Engine, Opened, Outputs};
use crate::player::run;
use crate::shared::{Cue, RAMP, Shared, Voice, What};
use crate::{Sound, SoundEvent, SoundPlayer, play_aloud};

mod source;

/// The frames a callback asks for.
const ASKED: usize = 512;

/// The rates of the outputs to come, 0 for none, the last for good.
type Rates = Rc<RefCell<Vec<u32>>>;

struct Listed(Rates);

impl Outputs for Listed {
    fn open(&mut self, _: &Arc<Shared>) -> Option<Opened> {
        let mut rates = self.0.borrow_mut();
        let rate = if rates.len() > 1 { rates.remove(0) } else { rates[0] };
        (rate > 0).then(|| Opened {
            rate,
            start: Box::new(|| true),
            held: Box::new(()),
        })
    }
}

/// A player's inside with the test for its output.
struct Desk {
    shared: Arc<Shared>,
    engine: Engine,
    rates: Rates,
    /// The clock, in nanoseconds.
    now: u64,
    latency: u64,
    cues: u64,
    /// All that was given, with when it is heard.
    out: Vec<[f32; 2]>,
    starts: Vec<(u64, usize)>,
}

impl Desk {
    fn new(rate: u32) -> Self {
        let shared = Arc::new(Shared::new(Instant::now()));
        let rates = Rc::new(RefCell::new(vec![rate]));
        Self {
            engine: Engine::new(shared.clone(), Some(Box::new(Listed(rates.clone())))),
            shared,
            rates,
            now: 1,
            latency: 0,
            cues: 0,
            out: Vec::new(),
            starts: Vec::new(),
        }
    }

    /// One that plays `sound` from its start.
    fn playing(rate: u32, sound: &Sound) -> Self {
        let mut desk = Self::new(rate);
        desk.cue(sound, 0.0, 0.0);
        desk.play(true);
        desk
    }

    fn cue(&mut self, sound: &Sound, from: f64, fade: f64) {
        self.place(What::Sound(sound.clone()), from, fade);
    }

    fn place(&mut self, what: What, from: f64, fade: f64) {
        self.cues += 1;
        *self.shared.cue.lock().unwrap() = Some(Cue {
            id: self.cues,
            what,
            from,
            fade,
        });
        self.engine.turn(self.now);
    }

    fn play(&mut self, on: bool) {
        self.shared.playing.store(on, Relaxed);
        self.engine.turn(self.now);
    }

    fn rate(&self) -> u32 {
        self.shared.rate.load(Relaxed)
    }

    /// The output asks once.
    fn ask(&mut self) {
        let (rate, at) = (self.rate(), self.now + self.latency);
        self.starts.push((at, self.out.len()));
        self.shared.asked_at.store(self.now, Relaxed);
        let out = &mut self.out;
        self.shared
            .render(ASKED, rate, at, |_, left, right| out.push([left, right]));
        self.now += (ASKED as f64 * 1e9 / f64::from(rate)) as u64;
    }

    fn run(&mut self, seconds: f64) {
        let asks = seconds * f64::from(self.rate()) / ASKED as f64;
        for _ in 0..asks.round() as usize {
            self.engine.turn(self.now);
            self.ask();
        }
    }

    fn voice(&self) -> &Voice {
        let mut voices = self.shared.voices.iter();
        let current = voices.find(|voice| voice.is_live() && voice.cue.load(Relaxed) == self.cues);
        current.expect("a voice for the last cue")
    }

    fn position(&self) -> f64 {
        self.voice().position(self.now)
    }

    /// The sample that is heard at `now`.
    fn heard_at(&self, now: u64) -> f32 {
        let started = self.starts.iter().rfind(|(at, _)| *at <= now);
        let (at, first) = *started.expect("something was heard");
        let since = (now - at) as f64 * f64::from(self.rate()) / 1e9;
        self.out[(first + since as usize).min(self.out.len() - 1)][0]
    }

    /// Plays on to the end. Says how many seconds that took.
    fn run_out(&mut self) -> f64 {
        let from = self.now;
        while !self.voice().is_over(self.now) {
            self.engine.turn(self.now);
            self.ask();
            assert!(self.now - from < 60_000_000_000, "it never ends");
        }
        (self.now - from) as f64 / 1e9
    }

    fn left(&self) -> Vec<f32> {
        self.out.iter().map(|[left, _]| *left).collect()
    }
}

fn tone(hz: f64, loud: f64, seconds: f64, rate: u32) -> Vec<f32> {
    let frames = (seconds * f64::from(rate)) as usize;
    let sample = |at: usize| (TAU * hz * at as f64 / f64::from(rate)).sin() * loud;
    (0..frames).map(|at| sample(at) as f32).collect()
}

fn sine(hz: f64, seconds: f64, rate: u32) -> Sound {
    Sound::mono(tone(hz, 0.5, seconds, rate), rate)
}

/// Samples that say what second they are from: a tenth for each.
fn seconds_told(seconds: f64, rate: u32) -> Sound {
    let frames = (seconds * f64::from(rate)) as usize;
    let sample = |at: usize| (at as f64 / f64::from(rate) / 10.0) as f32;
    Sound::mono((0..frames).map(sample).collect::<Vec<_>>(), rate)
}

/// The frequency of a tone, by its rises through zero.
fn pitch(samples: &[f32], rate: u32) -> f64 {
    let rises = (1..samples.len()).filter(|at| samples[at - 1] < 0.0 && samples[*at] >= 0.0);
    let places = rises.map(|at| {
        let (before, after) = (f64::from(samples[at - 1]), f64::from(samples[at]));
        at as f64 - after / (after - before)
    });
    let places: Vec<f64> = places.collect();
    let turns = (places.len() - 1) as f64;
    turns * f64::from(rate) / (places[places.len() - 1] - places[0])
}

fn largest_jump(samples: &[f32]) -> f32 {
    samples
        .windows(2)
        .map(|two| (two[1] - two[0]).abs())
        .fold(0.0, f32::max)
}

/// The most a 440 Hz tone at half loudness moves between two samples at 48,000 a second is 0.029;
/// a cut in its middle would be up to 1.
const SMOOTH: f32 = 0.035;

fn near(ours: f64, meant: f64, by: f64, what: &str) {
    assert!((ours - meant).abs() <= by, "{what}: {ours}, not {meant}");
}

#[test]
fn a_sound_lasts_as_long_as_its_speed_has_it_and_keeps_its_pitch() {
    for rate in [16_000, 32_000, 48_000] {
        for speed in [0.5, 0.8, 1.0, 1.25, 1.5, 2.0] {
            let mut desk = Desk::new(48_000);
            desk.shared.speed.set(speed);
            desk.cue(&sine(440.0, 6.0, rate), 0.0, 0.0);
            desk.play(true);
            let what = format!("{rate} samples a second at {speed}");
            near(desk.run_out(), 6.0 / speed, 0.05, &what);
            let middle = &desk.left()[24_000..(5.0 / speed * 48_000.0) as usize];
            near(pitch(middle, 48_000), 440.0, 1.0, &what);
            let loudest = middle.iter().fold(0.0f32, |most, one| most.max(one.abs()));
            near(loudest.into(), 0.5, 0.02, &what);
        }
    }
}

#[test]
fn a_tone_comes_through_every_change_of_rate_as_it_was() {
    let rates = [
        (16_000, 48_000),
        (32_000, 48_000),
        (44_100, 48_000),
        (48_000, 44_100),
        (48_000, 48_000),
    ];
    for (from, to) in rates {
        for hz in [100.0, 1000.0, 5000.0] {
            let mut desk = Desk::playing(to, &sine(hz, 2.0, from));
            near(desk.run_out(), 2.0, 0.012, "its length");
            let (mut off, mut whole) = (0.0, 0.0);
            // past the first ramp
            for (at, [ours, _]) in desk.out.iter().enumerate().take(to as usize).skip(1000) {
                let meant = (TAU * hz * at as f64 / f64::from(to)).sin() * 0.5;
                off += (f64::from(*ours) - meant).powi(2);
                whole += meant * meant;
            }
            let decibels = 10.0 * (off / whole).log10();
            assert!(
                decibels < -60.0,
                "{hz} Hz from {from} to {to}: {decibels:.0} dB of it is wrong"
            );
        }
    }
    // what the lower rate cannot hold is not folded back
    let mut desk = Desk::playing(16_000, &sine(11_000.0, 1.0, 48_000));
    desk.run(0.8);
    let loudest = desk.left()[1000..].iter().fold(0.0f32, |most, one| most.max(one.abs()));
    assert!(loudest < 0.001, "{loudest}");
}

#[test]
fn nothing_that_is_done_while_it_plays_is_a_click() {
    let sound = sine(440.0, 30.0, 44_100);
    type Does = fn(&mut Desk, &Sound);
    let does: [(&str, Does); 7] = [
        ("a seek", |desk, sound| desk.cue(sound, 12.3456, 0.0)),
        ("a pause", |desk, _| desk.play(false)),
        ("a start", |desk, _| desk.play(true)),
        ("silence", |desk, _| desk.shared.volume.set(0.0)),
        ("the volume", |desk, _| desk.shared.volume.set(0.9)),
        ("faster", |desk, _| desk.shared.speed.set(1.75)),
        ("its own speed", |desk, _| desk.shared.speed.set(1.0)),
    ];
    let mut desk = Desk::playing(48_000, &sound);
    desk.run(0.5);
    for (what, does) in does.iter().cycle().take(21) {
        let from = desk.out.len() - 1;
        does(&mut desk, &sound);
        desk.run(0.3217);
        let jump = largest_jump(&desk.left()[from..]);
        assert!(jump < SMOOTH, "{what} jumps by {jump}");
    }
    // over and over, faster than the voices go
    for nth in 0..200 {
        desk.cue(&sound, f64::from(nth) / 9.0, 0.0);
        if nth % 3 == 0 {
            desk.ask();
        }
    }
    let from = desk.out.len() - 200 * ASKED / 3;
    desk.run(0.1);
    assert!(largest_jump(&desk.left()[from..]) < SMOOTH);
    near(desk.position(), 199.0 / 9.0 + 0.1, 0.03, "the last seek counts");
}

#[test]
fn a_sound_fades_into_the_next_evenly() {
    let (none, full) = (vec![0.0; 48_000 * 5], vec![0.5; 48_000 * 5]);
    let first = Sound::stereo(full.clone(), none.clone(), 48_000);
    let second = Sound::stereo(none, full, 48_000);
    let mut desk = Desk::playing(48_000, &first);
    desk.run(1.0);
    let from = desk.out.len();
    desk.cue(&second, 0.0, 2.0);
    desk.run(2.5);
    for tenth in 0..=20 {
        let share = f64::from(tenth) / 20.0;
        let [left, right] = desk.out[from + (share * 96_000.0) as usize];
        near(left.into(), 0.5 * (1.0 - share), 0.001, "the one that goes");
        near(right.into(), 0.5 * share, 0.001, "the one that comes");
    }
    assert_eq!(desk.out.last(), Some(&[0.0, 0.5]));
    let live = desk.shared.voices.iter().filter(|voice| voice.is_live()).count();
    assert_eq!(live, 1, "the first has let go of its voice");
    // a seek under a fade leaves the second alone at once
    desk.cue(&first, 0.0, 2.0);
    desk.run(0.5);
    desk.cue(&first, 1.0, 0.0);
    desk.run(0.05);
    let [left, right] = desk.out[desk.out.len() - 1];
    assert_eq!((left, right), (0.5, 0.0));
}

#[test]
fn it_says_where_it_is_by_what_is_heard() {
    // a stretched sound is laid from pieces moved up to 12 ms to fit, on the whole neither way
    for latency in [0.0, 0.012, 0.18] {
        for (speed, by) in [(1.0, 0.001), (0.5, 0.016), (1.5, 0.016), (2.0, 0.016)] {
            let mut off = 0.0;
            let mut desk = Desk::new(48_000);
            desk.latency = (latency * 1e9) as u64;
            desk.shared.speed.set(speed);
            desk.cue(&seconds_told(8.0, 32_000), 1.0, 0.0);
            desk.play(true);
            assert_eq!(desk.position(), 1.0, "where it starts, until it is heard");
            desk.run(0.3);
            for _ in 0..100 {
                desk.run(0.0213);
                // at any moment, not only as the output asks
                let now = desk.now + 3_456_789;
                let told = f64::from(desk.heard_at(now)) * 10.0;
                let what = format!("at {speed}, {latency} s late");
                let ours = desk.voice().position(now);
                near(ours, told, by, &what);
                off += (ours - told) / 100.0;
            }
            near(off, 0.0, 0.006, "on the whole");
        }
    }
}

#[test]
fn a_pause_holds_it_and_nothing_is_lost() {
    let mut desk = Desk::playing(48_000, &seconds_told(8.0, 48_000));
    desk.run(1.0);
    desk.play(false);
    desk.run(1.0);
    let held = desk.position();
    near(held, 1.0 + RAMP, 0.012, "a ramp past where it was stopped");
    desk.run(1.0);
    assert_eq!(desk.position(), held);
    assert_eq!(desk.out.last(), Some(&[0.0; 2]));
    desk.play(true);
    let from = desk.out.len();
    desk.run(0.1);
    near(
        f64::from(desk.out[from + 480][0]) * 10.0,
        held + 0.01,
        0.001,
        "it goes on from there",
    );
    // late to be heard, as through headphones without a wire, it stands until it is
    let mut desk = Desk::playing(48_000, &seconds_told(8.0, 48_000));
    desk.latency = 200_000_000;
    desk.run(1.0);
    desk.play(false);
    desk.run(0.5);
    let held = desk.position();
    desk.play(true);
    for _ in 0..20 {
        assert!(desk.position() >= held - 0.001);
        desk.run(0.0213);
    }
}

#[test]
fn a_change_of_speed_is_heard_soon_and_the_playhead_with_it() {
    let mut desk = Desk::playing(48_000, &seconds_told(9.0, 32_000));
    desk.run(1.0);
    desk.shared.speed.set(2.0);
    desk.run(1.0);
    // no more than what was made ahead is still at the old speed
    let at = desk.position();
    assert!((2.8..=3.0).contains(&at), "{at}");
    desk.shared.speed.set(1.0);
    desk.run(0.3);
    let from = desk.position();
    desk.run(1.0);
    near(desk.position() - from, 1.0, 0.015, "its own speed again");
}

#[test]
fn an_output_that_breaks_is_opened_anew_and_plays_on() {
    let mut desk = Desk::playing(48_000, &sine(440.0, 20.0, 44_100));
    desk.latency = 20_000_000;
    desk.run(2.0);
    let before = desk.position();
    *desk.rates.borrow_mut() = vec![44_100];
    desk.shared.broken();
    desk.engine.turn(desk.now);
    assert_eq!(desk.rate(), 44_100);
    let from = desk.out.len();
    desk.run(0.03);
    near(desk.position(), before, 0.02, "from where it was heard last");
    desk.run(1.0);
    near(desk.position(), before + 1.0, 0.04, "and on");
    near(
        pitch(&desk.left()[from + 2000..], 44_100),
        440.0,
        0.5,
        "at its own pitch",
    );
    assert!(!desk.shared.silent.load(Relaxed));
    // one that asks for nothing any more, as after a sleep
    desk.now += 5_000_000_000;
    *desk.rates.borrow_mut() = vec![48_000];
    desk.engine.turn(desk.now);
    assert_eq!(desk.rate(), 48_000);
}

#[test]
fn without_an_output_it_goes_by_the_clock_until_there_is_one() {
    let mut desk = Desk::playing(48_000, &seconds_told(20.0, 32_000));
    desk.run(1.0);
    *desk.rates.borrow_mut() = vec![0];
    desk.shared.broken();
    let (since, from) = (desk.now, desk.position());
    let lost = |desk: &mut Desk| {
        desk.now += 10_000_000;
        desk.engine.turn(desk.now);
    };
    (0..200).for_each(|_| lost(&mut desk));
    assert!(desk.shared.silent.load(Relaxed));
    near(desk.position() - from, 2.0, 0.02, "by the clock");
    assert!(
        !desk.shared.heard(desk.now, Duration::ZERO, 2048, false).is_empty(),
        "a picture still moves"
    );
    // headphones again
    *desk.rates.borrow_mut() = vec![44_100];
    (0..500).for_each(|_| {
        if desk.rate() == 48_000 {
            lost(&mut desk);
        }
    });
    assert_eq!(desk.rate(), 44_100);
    let gone = (desk.now - since) as f64 / 1e9;
    let start = desk.out.len();
    desk.run(0.2);
    let told = f64::from(desk.out[start + 441][0]) * 10.0;
    near(told, from + gone + 0.01, 0.02, "heard from where the clock was");
}

#[test]
fn an_idle_output_is_closed_and_a_slow_feeder_dies_away() {
    let mut desk = Desk::playing(48_000, &sine(440.0, 30.0, 48_000));
    desk.run(1.0);
    let from = desk.out.len();
    // half a second in which nothing is made
    (0..47).for_each(|_| desk.ask());
    assert!(desk.out[desk.out.len() - 1][0].abs() < 1e-3);
    let held = desk.position();
    desk.run(0.5);
    assert!(largest_jump(&desk.left()[from..]) < SMOOTH);
    near(desk.position() - held, 0.5, 0.015, "it goes on where it ran dry");
    desk.play(false);
    desk.run(1.0);
    assert!(!desk.engine.rests());
    desk.now += 30_000_000_000;
    desk.engine.turn(desk.now);
    assert!(desk.engine.rests(), "nothing is left to do");
}

#[test]
fn a_picture_at_full_volume_moves_while_the_sound_is_off() {
    let mut desk = Desk::playing(48_000, &sine(440.0, 8.0, 32_000));
    let loudest = |desk: &Desk, full: bool| {
        let heard = desk.shared.heard(desk.now, Duration::ZERO, 2048, full);
        heard.iter().fold(0.0f32, |most, one| most.max(*one))
    };
    for volume in [1.0, 0.2, 0.0] {
        desk.shared.volume.set(volume);
        desk.run(1.0);
        near(loudest(&desk, false).into(), volume * 0.5, 0.01, "at its volume");
        near(loudest(&desk, true).into(), 0.5, 0.01, "before the volume");
    }
    desk.now += 1_000_000_000;
    assert!(desk.shared.heard(desk.now, Duration::ZERO, 2048, true).is_empty());
}

#[test]
fn what_is_drawn_is_what_is_heard() {
    let mut desk = Desk::playing(48_000, &sine(440.0, 5.0, 32_000));
    desk.latency = 150_000_000;
    desk.shared.volume.set(0.5);
    desk.run(2.0);
    let heard = desk.shared.heard(desk.now, Duration::ZERO, 2048, false);
    assert_eq!(heard.len(), 2048);
    // 0.15 s of what was made is still to be heard
    let end = desk.out.len() - 7200;
    let meant: Vec<f32> = desk.left()[end - 2048..end].to_vec();
    let off = heard.iter().zip(&meant).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
    // a sample to one side for the clock's rounding
    assert!(off < SMOOTH / 2.0, "{off}");
    let loudest = heard.iter().fold(0.0f32, |most, one| most.max(*one));
    near(loudest.into(), 0.25, 0.01, "as loud as it is");
    let before = desk.shared.heard(desk.now, Duration::from_millis(100), 2048, false);
    let end = end - 4800;
    near(
        before[2047].into(),
        desk.out[end - 1][0].into(),
        SMOOTH.into(),
        "a while ago",
    );
    desk.now += 1_000_000_000;
    assert!(desk.shared.heard(desk.now, Duration::ZERO, 2048, false).is_empty());
}

#[test]
fn short_and_empty_sounds_end() {
    for frames in [0, 1, 100, 700, 1500, 3000] {
        for speed in [1.0, 2.0] {
            let mut desk = Desk::new(48_000);
            desk.shared.speed.set(speed);
            desk.cue(&Sound::mono(vec![0.2; frames], 32_000), 0.0, 0.0);
            desk.play(true);
            assert!(desk.run_out() < 0.15, "{frames} frames at {speed}");
        }
    }
    let uneven = Sound::stereo(vec![0.0; 10], vec![0.0; 7], 10);
    assert_eq!(uneven.duration(), 0.7);
}

#[gpui::test]
fn a_player_on_the_apps_clock(cx: &mut TestAppContext) {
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
    assert_eq!((player.position(), player.is_playing()), (0.0, false));
    let sound = sine(440.0, 3.0, 32_000);
    player.cue(&sound, 1.0);
    assert_eq!(wait(&mut player, 500), []);
    assert_eq!(player.position(), 1.0, "it stands until it is played");
    player.set_playing(true);
    wait(&mut player, 1000);
    near(player.position(), 2.0, 0.001, "by the clock");
    assert_eq!(
        (player.heard(Duration::ZERO).len(), player.heard_rate()),
        (2048, 48_000.0)
    );
    player.seek(0.5);
    assert_eq!(player.position(), 0.5);
    player.set_speed(2.0);
    wait(&mut player, 1000);
    near(player.position(), 2.4, 0.11, "twice as fast");
    assert_eq!(wait(&mut player, 1000), [SoundEvent::Ended], "told once");
    assert_eq!(player.position(), 3.0);
    // the same again, and from its end as a start does
    player.seek(0.0);
    assert_eq!(player.position(), 0.0);
    assert_eq!(wait(&mut player, 3000), [SoundEvent::Ended]);
    player.set_playing(false);
    player.set_playing(true);
    assert_eq!(player.position(), 0.0);
    player.set_speed(1.0);
    player.cue(&sound, 9.0);
    assert_eq!(player.position(), 3.0, "no further than its end");
    player.fade_to(&sine(220.0, 4.0, 32_000), 1.0);
    wait(&mut player, 500);
    near(player.position(), 0.5, 0.001, "the one that comes says where it is");
    player.set_playing(false);
    let at = player.position();
    wait(&mut player, 500);
    near(player.position(), at, RAMP + 0.001, "paused");
    player.set_volume(0.5);
    player.set_muted(true);
    player.set_playing(true);
    wait(&mut player, 200);
    assert!(player.heard(Duration::ZERO).iter().all(|sample| *sample == 0.0));
    player.set_muted(false);
    wait(&mut player, 200);
    let loudest = player.heard(Duration::ZERO).into_iter().fold(0.0, f32::max);
    assert!((0.1..=0.26).contains(&loudest), "{loudest}");
    player.clear();
    assert_eq!(player.position(), 0.0);
}

struct NoOutputs;

impl Outputs for NoOutputs {
    fn open(&mut self, _: &Arc<Shared>) -> Option<Opened> {
        None
    }
}

#[test]
fn the_feeders_thread_plays_by_the_clock_and_ends_with_the_player() {
    let shared = Arc::new(Shared::new(Instant::now()));
    let fed = shared.clone();
    let feeder = std::thread::spawn(move || run(&fed, Box::new(NoOutputs)));
    *shared.cue.lock().unwrap() = Some(Cue {
        id: 1,
        what: What::Sound(sine(440.0, 60.0, 32_000)),
        from: 0.0,
        fade: 0.0,
    });
    shared.playing.store(true, Relaxed);
    feeder.thread().unpark();
    let until = Instant::now() + Duration::from_secs(20);
    let at = |shared: &Shared| shared.voices[0].position(shared.nanos(Instant::now()));
    while at(&shared) < 0.05 {
        assert!(Instant::now() < until, "it does not play");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(shared.silent.load(Relaxed));
    shared.playing.store(false, Relaxed);
    shared.closing.store(true, Relaxed);
    feeder.thread().unpark();
    feeder.join().unwrap();
}

/// Nothing opens a device by itself: only an app that asked for it does.
#[gpui::test]
fn a_test_is_never_aloud(cx: &mut TestAppContext) {
    let _: fn(&mut gpui::App) = play_aloud;
    cx.update(|cx| assert!(SoundPlayer::new(cx).is_on_clock()));
}
