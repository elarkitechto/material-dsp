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
    stream: Option<cpal::Stream>,
    pub paused: Arc<AtomicBool>,
    pub peaks: Vec<[(f32, f32); 2]>,
    data: Arc<[AtomicU32]>,
    count: Arc<AtomicUsize>,
    pub failed: Arc<AtomicBool>,
    pub sr: u32,
    pub ch: usize,
}
fn input_host(api:&str)->Result<cpal::Host>{
    if api=="MME" || api.is_empty(){Ok(cpal::default_host())}else{crate::output::host(api)}
}
pub fn inputs(api:&str)->Vec<(String,usize)> {
    let Ok(host)=input_host(api) else{return vec![]};
    let count=|d:&cpal::Device|d.default_input_config().map_or(0,|v|v.channels() as usize);
    let mut list=vec![(String::new(),host.default_input_device().as_ref().map_or(0,count))];
    if let Ok(devices)=host.input_devices(){
        for device in devices {
            if let Ok(desc)=device.description(){list.push((desc.name().to_owned(),count(&device)));}
        }
    }
    list
}
impl Capture {
    pub fn start(api:&str,name:&str,map:[usize;2],ch:usize) -> Result<Self> {
        let host=input_host(api)?;
        let device=if name.is_empty(){host.default_input_device()}else{host.input_devices()?.find(|v|v.description().is_ok_and(|d|d.name()==name))}.context("Choose an available input in Audio Hardware")?;
        let config = device.default_input_config()?;
        let sr = config.sample_rate();
        let inputs=config.channels() as usize;
        let map=if inputs==1 {[0,0]}else{map};
        ensure!(inputs>0 && map.iter().take(ch).all(|&v|v<inputs),"Check Audio Channel Mapping");
        ensure!(
            (1..=2).contains(&ch) && sr > 0 && sr <= 192000,
            "Choose a mono or stereo input up to 192 kHz"
        );
        let capacity = (sr as usize * 300).min(32_000_000 / ch) * ch;
        let data: Arc<[AtomicU32]> = (0..capacity).map(|_| AtomicU32::new(0)).collect();
        let count = Arc::new(AtomicUsize::new(0));
        let failed = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let pause = paused.clone();
        let error = failed.clone();
        let write = data.clone();
        let cursor = count.clone();
        macro_rules! input {
            ($t:ty) => {
                device.build_input_stream(
                    config.config(),
                    move |samples: &[$t], _| {
                        if pause.load(Relaxed) {
                            return;
                        }
                        let start = cursor.load(Relaxed);
                        let n = ((capacity-start)/ch).min(samples.len()/inputs)*ch;
                        for (i,dst) in write[start..start+n].iter().enumerate(){
                            let s=samples[i/ch*inputs+map[i%ch]];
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
            stream: Some(stream),
            paused,
            peaks: vec![],
            data,
            count,
            failed,
            sr,
            ch,
        })
    }
    #[cfg(test)]
    pub fn simulated(frames: usize, sr: u32) -> Self {
        Self {
            stream: None,
            paused: Default::default(),
            peaks: vec![],
            data: (0..frames * 2).map(|_| AtomicU32::new(0.5f32.to_bits())).collect(),
            count: Arc::new(AtomicUsize::new(frames * 2)),
            failed: Default::default(),
            sr,
            ch: 2,
        }
    }
    pub fn update(&mut self) -> [f32; 2] {
        let mut now = [0f32; 2];
        let end = self.frames() / 256;
        for block in self.peaks.len()..end {
            let mut peak = [(0f32, 0f32); 2];
            for i in block * 256 * self.ch..(block + 1) * 256 * self.ch {
                let c = i % self.ch;
                let v = f32::from_bits(self.data[i].load(Relaxed));
                peak[c].0 = peak[c].0.min(v);
                peak[c].1 = peak[c].1.max(v);
                now[c] = now[c].max(v.abs());
            }
            self.peaks.push(peak);
        }
        now
    }
    pub fn frames(&self) -> usize {
        self.count.load(Acquire) / self.ch
    }
    pub fn limit(&self) -> usize {
        self.data.len() / self.ch
    }
    // Only read frames published by the callback before this paint started.
    pub fn bounds(&self, channel: usize, mut i: usize, end: usize) -> (f32, f32) {
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        while i < end {
            if i % 256 == 0 && i + 256 <= end && i / 256 < self.peaks.len() {
                let (a, b) = self.peaks[i / 256][channel];
                lo = lo.min(a);
                hi = hi.max(b);
                i += 256;
            } else {
                let v = f32::from_bits(self.data[i * self.ch + channel].load(Relaxed));
                lo = lo.min(v);
                hi = hi.max(v);
                i += 1;
            }
        }
        (lo, hi)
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
