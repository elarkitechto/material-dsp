//! Análisis de un clip completo fuera del callback de audio.
use anyhow::{Result, ensure};
use ebur128::{EbuR128, Mode};

#[derive(Clone, Copy, Default, Debug)]
pub struct Stats {
    pub lra: f32,
    pub peak: f32,
    pub rms: f32,
    pub tp: f32,
    pub lufs: f32,
    pub clips: usize,
    pub dc: [f32; 2],
}

pub struct Clip<'a> {
    x: &'a [f32],
    ch: usize,
    sr: u32,
}
impl<'a> Clip<'a> {
    pub fn new(x: &'a [f32], ch: usize, sr: u32) -> Result<Self> {
        ensure!(
            matches!(ch, 1 | 2) && x.len() % ch == 0 && !x.is_empty() && sr > 0,
            "Invalid PCM format"
        );
        Ok(Self { x, ch, sr })
    }
    pub fn delivery_stats(&self) -> Result<(f32, f32)> {
        let mut m = Meter::delivery(self.ch, self.sr)?;
        m.push(self.x)?;
        m.delivery_stats()
    }
    pub fn stats(&self) -> Result<Stats> {
        let mut m = Meter::full(self.ch, self.sr)?;
        m.push(self.x)?;
        m.stats()
    }
}

/// Medidor offline. Un estado EBU por programa, incluso entre segmentos de disco.
pub struct Meter {
    ebu: EbuR128,
    ch: usize,
    samples: usize,
    pcm: Option<PcmStats>,
}
impl Meter {
    pub fn full(ch: usize, sr: u32) -> Result<Self> {
        Self::new(ch, sr, true)
    }
    pub fn delivery(ch: usize, sr: u32) -> Result<Self> {
        Self::new(ch, sr, false)
    }
    fn new(ch: usize, sr: u32, full: bool) -> Result<Self> {
        ensure!(matches!(ch, 1 | 2) && sr > 0, "Invalid PCM format");
        let extra = if full { Mode::LRA } else { Mode::empty() };
        Ok(Self {
            ebu: EbuR128::new(ch as u32, sr, Mode::I | Mode::TRUE_PEAK | extra)?,
            ch,
            samples: 0,
            pcm: full.then(PcmStats::default),
        })
    }
    pub fn push(&mut self, x: &[f32]) -> Result<()> {
        ensure!(x.len() % self.ch == 0, "Incomplete PCM frame");
        if x.is_empty() {
            return Ok(());
        }
        self.ebu.add_frames_f32(x)?;
        if let Some(pcm) = &mut self.pcm {
            pcm.push(x, self.ch);
        }
        self.samples += x.len();
        Ok(())
    }
    pub fn delivery_stats(&self) -> Result<(f32, f32)> {
        ensure!(self.samples > 0, "Empty PCM");
        let mut tp = 0f32;
        for i in 0..self.ch {
            tp = tp.max(self.ebu.true_peak(i as u32)? as f32);
        }
        Ok((self.ebu.loudness_global()? as f32, tp))
    }
    pub fn stats(&self) -> Result<Stats> {
        let (lufs, tp) = self.delivery_stats()?;
        let mut t = self
            .pcm
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Full metering required"))?
            .finish(self.samples, self.ch);
        t.lufs = lufs;
        t.tp = tp;
        t.lra = self.ebu.loudness_range()? as f32;
        Ok(t)
    }
}

// Total compensado por bloque para mantener señales débiles entre sumas opuestas.
#[derive(Default, Copy, Clone)]
struct Total {
    sum: f64,
    residual: f64,
}
impl Total {
    fn add(&mut self, x: f64) {
        let t = self.sum + x;
        self.residual += if self.sum.abs() >= x.abs() {
            (self.sum - t) + x
        } else {
            (x - t) + self.sum
        };
        self.sum = t;
    }
    fn value(self) -> f64 {
        self.sum + self.residual
    }
}

#[derive(Default)]
struct PcmStats {
    dc: [Total; 2],
    energy: Total,
    peak: [f32; 4],
    clips: [usize; 4],
}
impl PcmStats {
    fn push(&mut self, x: &[f32], ch: usize) {
        let Self {
            dc,
            energy,
            peak,
            clips,
        } = self;
        for block in x.chunks(1024) {
            let mut sum = [0f64; 4];
            let mut sq = [0f64; 4];
            let mut consume = |i: usize, v: f32| {
                let d = f64::from(v);
                sum[i] += d;
                sq[i] += d * d;
                peak[i] = peak[i].max(v.abs());
                clips[i] += (v.abs() >= 1.) as usize;
            };
            let mut groups = block.chunks_exact(4);
            for group in &mut groups {
                for i in 0..4 {
                    consume(i, group[i]);
                }
            }
            for (i, &v) in groups.remainder().iter().enumerate() {
                consume(i, v);
            }
            for i in 0..4 {
                dc[i % ch].add(sum[i]);
                energy.add(sq[i]);
            }
        }
    }
    fn finish(&self, len: usize, ch: usize) -> Stats {
        let Self {
            dc,
            energy,
            peak,
            clips,
        } = *self;
        Stats {
            peak: peak.into_iter().fold(0., f32::max),
            clips: clips.iter().sum(),
            dc: dc.map(|v| (v.value() / (len / ch) as f64) as f32),
            rms: (energy.value() / len as f64).sqrt() as f32,
            ..Stats::default()
        }
    }
}
#[cfg(test)]
fn pcm_stats(x: &[f32], ch: usize) -> Stats {
    let mut m = PcmStats::default();
    m.push(x, ch);
    m.finish(x.len(), ch)
}
#[test]
fn validates_frames_and_matches_delivery() -> Result<()> {
    assert!(Clip::new(&[], 2, 48000).is_err());
    assert!(Clip::new(&[0.], 2, 48000).is_err());
    assert!(Clip::new(&[0.; 3], 3, 48000).is_err());
    let x: Vec<_> = (0..48000)
        .flat_map(|i| [(i as f32 * 0.1).sin() * 0.5, 0.])
        .collect();
    let clip = Clip::new(&x, 2, 48000)?;
    let stats = clip.stats()?;
    assert_eq!(clip.delivery_stats()?, (stats.lufs, stats.tp));
    assert!(stats.lufs.is_finite() && stats.tp >= stats.peak);
    assert_eq!(stats.dc[1], 0.);
    Ok(())
}

#[test]
fn stereo_reference_and_silence() -> Result<()> {
    let mut pcm = vec![0.; 96000];
    let silent = Clip::new(&pcm, 2, 48000)?.stats()?;
    assert_eq!(silent.tp, 0.);
    assert_eq!(silent.lufs, f32::NEG_INFINITY);
    for (i, pair) in pcm.chunks_exact_mut(2).enumerate() {
        pair.fill(0.1 * (std::f64::consts::TAU * i as f64 / 48.).sin() as f32);
    }
    let s = Clip::new(&pcm, 2, 48000)?.stats()?;
    assert!((s.lufs + 20.).abs() < 0.1, "{}", s.lufs);
    assert!((s.rms - 0.1 / std::f32::consts::SQRT_2).abs() < 1e-6);
    assert!((s.tp - 0.1).abs() < 0.001);
    Ok(())
}

#[test]
fn dc_cancellation_and_partial_blocks() {
    let mut x = vec![1.; 65536];
    x.extend(vec![1e-12; 65536]);
    x.extend(vec![-1.; 65536]);
    let s = pcm_stats(&x, 1);
    assert_eq!(s.dc, [1e-12f32 / 3., 0.]);
    assert_eq!(s.rms, (2f64 / 3.).sqrt() as f32);
    for ch in [1, 2] {
        for frames in [1, 2, 3, 4, 5, 511, 512, 513, 1023, 1024, 1025, 1026, 1027] {
            let x: Vec<f32> = (0..ch * frames)
                .map(|i| ((i * 17 % 43) as f32 - 21.) / 16.)
                .collect();
            let s = pcm_stats(&x, ch);
            assert_eq!(s.clips, x.iter().filter(|v| v.abs() >= 1.).count());
            assert_eq!(s.peak, x.iter().map(|v| v.abs()).fold(0., f32::max));
            let sq = x.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>();
            assert_eq!(s.rms, (sq / x.len() as f64).sqrt() as f32);
            for c in 0..ch {
                let sum = x
                    .iter()
                    .skip(c)
                    .step_by(ch)
                    .map(|&v| f64::from(v))
                    .sum::<f64>();
                assert_eq!(s.dc[c], (sum / frames as f64) as f32);
            }
        }
    }
}

#[test]
fn streaming_matches_full_program() -> Result<()> {
    for ch in [1, 2] {
        let mut x: Vec<_> = (0..48000 * 4 * ch)
            .map(|i| ((i as f32) * 0.13).sin() * 0.3)
            .collect();
        x[65535] = 1.4;
        x[65536] = -1.25;
        x.resize(48000 * 5 * ch, 0.);
        let expected = Clip::new(&x, ch, 48000)?.stats()?;
        for frames in [513, 32768] {
            let mut m = Meter::full(ch, 48000)?;
            assert!(m.stats().is_err());
            if ch == 2 {
                assert!(m.push(&[0.]).is_err());
            }
            for block in x.chunks(frames * ch) {
                m.push(block)?;
            }
            let t = m.stats()?;
            assert_eq!(
                (t.lufs, t.tp, t.lra, t.peak, t.rms, t.clips, t.dc),
                (
                    expected.lufs,
                    expected.tp,
                    expected.lra,
                    expected.peak,
                    expected.rms,
                    expected.clips,
                    expected.dc
                )
            );
        }
    }
    Ok(())
}
