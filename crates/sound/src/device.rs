//! The output of the system, through cpal. Its callback only reads the sound that the feeder has
//! made.

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    Device, Error, ErrorKind, FromSample, I24, OutputCallbackInfo, SampleFormat, SizedSample, Stream, StreamConfig,
};

use crate::engine::{Opened, Outputs};
use crate::shared::Shared;

/// The output the system has chosen, and the one it chooses after that.
pub(crate) struct SystemOutput;

impl Outputs for SystemOutput {
    fn open(&mut self, shared: &Arc<Shared>) -> Option<Opened> {
        let device = cpal::default_host().default_output_device()?;
        let chosen = device.default_output_config().ok()?;
        let config = chosen.config();
        let stream = match chosen.sample_format() {
            SampleFormat::F32 => stream::<f32>(&device, config, shared),
            SampleFormat::F64 => stream::<f64>(&device, config, shared),
            SampleFormat::I16 => stream::<i16>(&device, config, shared),
            SampleFormat::I24 => stream::<I24>(&device, config, shared),
            SampleFormat::I32 => stream::<i32>(&device, config, shared),
            SampleFormat::U8 => stream::<u8>(&device, config, shared),
            SampleFormat::U16 => stream::<u16>(&device, config, shared),
            _ => return None,
        };
        let stream = Arc::new(stream.ok()?);
        let starts = stream.clone();
        Some(Opened {
            rate: config.sample_rate,
            start: Box::new(move || starts.play().is_ok()),
            held: Box::new(stream),
        })
    }
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: StreamConfig,
    shared: &Arc<Shared>,
) -> Result<Stream, Error> {
    let (heard, told) = (shared.clone(), shared.clone());
    let (channels, rate) = (usize::from(config.channels.max(1)), config.sample_rate);
    let play = move |out: &mut [T], info: &OutputCallbackInfo| {
        let (now, moment) = (heard.nanos(Instant::now()), info.timestamp());
        let latency = moment.playback.duration_since(moment.callback);
        let frames = out.len() / channels;
        heard.asked_at.store(now, Relaxed);
        heard.most.fetch_max(frames, Relaxed);
        heard.render(frames, rate, now + latency.as_nanos() as u64, |nth, left, right| {
            let frame = &mut out[nth * channels..][..channels];
            match frame {
                [one] => *one = T::from_sample((left + right) / 2.0),
                [first, second, rest @ ..] => {
                    (*first, *second) = (T::from_sample(left), T::from_sample(right));
                    rest.fill(T::EQUILIBRIUM);
                }
                [] => {}
            }
        });
    };
    // may be called from the callback's own thread, so it only leaves word
    let hear = move |error: Error| match error.kind() {
        // the system moved the stream to another output, where it plays on
        ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
        _ => told.broken(),
    };
    device.build_output_stream(config, play, hear, None)
}
