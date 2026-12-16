//! Toma acotada. Sin reservas ni bloqueos en el callback.
use crate::{audio::Audio, pcm::Pcm};
use anyhow::{Context, Result, ensure};
use cpal::{
    SampleFormat,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::*},
};
pub struct Capture {
    stream: cpal::Stream,
    data: Arc<[AtomicU32]>,
    count: Arc<AtomicUsize>,
    pub failed: Arc<AtomicBool>,
    pub sr: u32,
    pub ch: usize,
}
impl Capture {
    pub fn start() -> Result<Self> {
        let device = cpal::default_host()
            .default_input_device()
            .context("No default audio input")?;
        let config = device.default_input_config()?;
        let sr = config.sample_rate();
        let ch = config.channels() as usize;
        ensure!(
            (1..=2).contains(&ch) && sr > 0 && sr <= 192000,
            "Choose a mono or stereo input up to 192 kHz"
        );
        let capacity = (sr as usize * 300).min(32_000_000 / ch) * ch;
        let data: Arc<[AtomicU32]> = (0..capacity).map(|_| AtomicU32::new(0)).collect();
        let count = Arc::new(AtomicUsize::new(0));
        let failed = Arc::new(AtomicBool::new(false));
        let error = failed.clone();
        let write = data.clone();
        let cursor = count.clone();
        macro_rules! input {
            ($t:ty) => {
                device.build_input_stream(
                    config.config(),
                    move |samples: &[$t], _| {
                        let start = cursor.load(Relaxed);
                        let n = (capacity - start).min(samples.len()) / ch * ch;
                        for (dst, &s) in write[start..start + n].iter().zip(samples) {
                            dst.store(
                                <f32 as cpal::FromSample<$t>>::from_sample_(s).to_bits(),
                                Relaxed,
                            );
                        }
                        cursor.store(start + n, Release);
                    },
                    move |_| error.store(true, Release),
                    None,
                )?
            };
        }
        let stream = match config.sample_format() {
            SampleFormat::F32 => input!(f32),
            SampleFormat::I16 => input!(i16),
            SampleFormat::I32 => input!(i32),
            SampleFormat::U16 => input!(u16),
            _ => anyhow::bail!("Unsupported input sample format"),
        };
        stream.play()?;
        Ok(Self {
            stream,
            data,
            count,
            failed,
            sr,
            ch,
        })
    }
    pub fn frames(&self) -> usize {
        self.count.load(Acquire) / self.ch
    }
    pub fn limit(&self) -> usize {
        self.data.len() / self.ch
    }
    pub fn finish(self) -> Audio {
        drop(self.stream);
        let samples = self.data[..self.count.load(Acquire)]
            .iter()
            .map(|v| f32::from_bits(v.load(Relaxed)))
            .collect();
        Audio {
            x: Pcm::new(samples),
            sr: self.sr,
            ch: self.ch,
            format: "32-bit float".into(),
            ..Default::default()
        }
    }
}
