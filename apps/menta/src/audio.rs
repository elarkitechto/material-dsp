use crate::dsp;
use anyhow::{Context, Result, ensure};
use audio_engine::metering::Meter;
pub use audio_engine::{amp, db, metering::Stats};
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub fn home() -> PathBuf {
    let p = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_DATA_HOME").map(PathBuf::from))
        .or_else(|| {
            std::env::home_dir().map(|h| {
                h.join(if cfg!(target_os = "macos") {
                    "Library/Application Support"
                } else {
                    ".local/share"
                })
            })
        })
        .unwrap_or_else(std::env::temp_dir)
        .join("Menta");
    let _ = std::fs::create_dir_all(&p);
    p
}
fn ff() -> Command {
    let binary = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    let local = std::env::current_exe().unwrap().with_file_name(binary);
    let p = std::env::var_os("MENTA_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| if local.exists() { local } else { binary.into() });
    let mut c = Command::new(p);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x08000000);
    c.args(["-hide_banner", "-nostdin", "-nostats"]);
    c
}
#[derive(Clone, Debug, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Marker {
    pub start: usize,
    pub duration: usize,
    pub name: String,
    pub description: String,
    pub cd: bool,
}
impl Marker {
    pub fn cue(start: usize, name: String) -> Self {
        Self {
            start,
            name,
            ..Self::default()
        }
    }
    pub fn slice(&self, l: usize, r: usize) -> Option<Self> {
        let end = (self.start + self.duration).min(r);
        let start = self.start.max(l);
        if self.start >= r || (self.start < l && end <= l) {
            return None;
        }
        Some(Self {
            start: start - l,
            duration: end.saturating_sub(start),
            ..self.clone()
        })
    }
}
#[derive(Clone, Default)]
pub struct Audio {
    pub marks: Vec<Marker>,
    pub extra: Vec<([u8; 4], Vec<u8>)>,
    pub x: crate::pcm::Pcm,
    pub sr: u32,
    pub ch: usize,
    pub format: String,
    pub tags: Vec<(String, String)>,
}
impl Audio {
    pub fn len(&self) -> usize {
        self.x.len() / self.ch.max(1)
    }
    pub fn read(path: &Path) -> Result<Self> {
        if let Some(a) = crate::wave::read(path)? {
            return Ok(a);
        }
        match crate::codecs::read(path) {
            Ok(Some(a)) => Ok(a),
            Ok(None) => Self::read_ffmpeg(path),
            Err(e) if crate::progress::cancelled() => Err(e),
            Err(e) => {
                // Do not silently accept damaged FLAC audio after a failed checksum.
                use std::io::Read;
                let mut sig = [0; 4];
                std::fs::File::open(path)?.read_exact(&mut sig)?;
                if &sig == b"fLaC" {
                    return Err(e);
                }
                Self::read_ffmpeg(path).with_context(|| format!("Native decode failed: {e}"))
            }
        }
    }
    pub(crate) fn read_ffmpeg(path: &Path) -> Result<Self> {
        let o = ff()
            .arg("-i")
            .arg(path)
            .args([
                "-map",
                "0:a:0",
                "-c:a",
                "pcm_f32le",
                "-f",
                "f32le",
                "pipe:1",
            ])
            .output()
            .context("Install FFmpeg beside Menta")?;
        let info = String::from_utf8_lossy(&o.stderr);
        ensure!(
            o.status.success(),
            "{}",
            info.lines().last().unwrap_or("Decode failed")
        );
        let line = info
            .lines()
            .find_map(|l| l.split_once("Audio: ").map(|p| p.1))
            .context("No audio stream")?;
        let (before, after) = line.split_once(" Hz, ").context("Unknown rate")?;
        let sr = before.split_whitespace().last().unwrap().parse()?;
        let ch = match after.split(',').next().unwrap() {
            "stereo" | "2 channels" => 2,
            "mono" | "1 channels" => 1,
            _ => anyhow::bail!("Only mono / stereo supported"),
        };
        let format = line
            .split_whitespace()
            .next()
            .unwrap()
            .trim_end_matches(',')
            .to_owned();
        let mut tags = vec![];
        for l in info.lines().take_while(|l| !l.contains("Stream #")) {
            if let Some((k, v)) = l.trim().split_once(':') {
                let k = k.trim().to_lowercase();
                if matches!(
                    k.as_str(),
                    "title"
                        | "artist"
                        | "album"
                        | "genre"
                        | "comment"
                        | "date"
                        | "track"
                        | "copyright"
                        | "composer"
                ) {
                    tags.push((k, v.trim().to_owned()))
                }
            }
        }
        let x: Vec<f32> = o
            .stdout
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        ensure!(
            !x.is_empty() && x.len() % ch == 0 && x.iter().all(|v| v.is_finite()),
            "Invalid audio"
        );
        let mut a = Self {
            x: crate::pcm::Pcm::new(x),
            sr,
            ch,
            format,
            tags,
            ..Default::default()
        };
        crate::wave::load(path, &mut a)?;
        Ok(a)
    }
    pub fn part(&self, a: usize, b: usize) -> Self {
        Self {
            marks: self.marks.iter().filter_map(|m| m.slice(a, b)).collect(),
            x: self.x.slice(a * self.ch..b * self.ch),
            ..self.clone()
        }
    }
    pub fn save(&self, path: &Path, opt: &Export, replace: bool) -> Result<()> {
        self.save_checked(path, opt, replace, None)
    }
    pub fn save_checked(
        &self,
        path: &Path,
        opt: &Export,
        replace: bool,
        expected: Option<crate::recovery::Stamp>,
    ) -> Result<()> {
        ensure!(self.len() > 0, "Invalid samples");
        self.x.blocks(262144, |part| {
            ensure!(part.iter().all(|v| v.is_finite()), "Invalid samples");
            Ok(())
        })?;
        if !replace {
            ensure!(!path.try_exists()?, "File already exists");
        }
        let dir = path.parent().context("Invalid path")?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        let rate = if opt.rate == 0 { self.sr } else { opt.rate };
        match opt.fmt.as_str() {
            "aiff" => crate::aiff::write(file.as_file_mut(), self, opt, rate)?,
            "wav" => crate::wave::write(file.as_file_mut(), self, opt, rate)?,
            "flac" if rate <= 655350 => crate::codecs::write_flac(file.path(), self, opt, rate)?,
            "mp3" if crate::mp3::encode(self, opt, rate, file.as_file_mut())? => {}
            _ => self.encode_ffmpeg(file.path(), opt, rate)?,
        }
        file.as_file().sync_all()?;
        ensure!(file.as_file().metadata()?.len() > 0, "Empty output");
        if replace {
            if matches!(opt.fmt.as_str(), "wav" | "aiff") {
                let roundtrip = Self::read(file.path())?;
                ensure!(
                    roundtrip.ch == self.ch
                        && roundtrip.sr == rate
                        && roundtrip.len().abs_diff(
                            (self.len() as f64 * rate as f64 / self.sr as f64).round() as usize
                        ) <= 1,
                    "Output validation failed"
                );
            }
        }
        let mut retries = 0;
        loop {
            if let Some(original) = expected {
                ensure!(
                    crate::recovery::stamp(path) == Some(original),
                    "File changed while saving. Use Save as."
                );
            }
            let result = if replace {
                file.persist(path)
            } else {
                file.persist_noclobber(path)
            };
            match result {
                Ok(_) => return Ok(()),
                // Windows puede denegar temporalmente el cambio de nombre si
                // otro lector mantiene abierto el destino sin compartir DELETE.
                Err(e)
                    if cfg!(windows)
                        && matches!(e.error.raw_os_error(), Some(5 | 32))
                        && retries < 7 =>
                {
                    file = e.file;
                    std::thread::sleep(std::time::Duration::from_millis(10 << retries));
                    retries += 1;
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
    fn encode_ffmpeg(&self, path: &Path, opt: &Export, rate: u32) -> Result<()> {
        let bits = match opt.fmt.as_str() {
            "mp3" => None,
            "flac" => Some(if opt.bits == 16 { 16 } else { 24 }),
            _ => pcm_format(opt.bits).1,
        };
        let mut c = ff();
        c.args([
            "-v",
            "error",
            "-y",
            "-f",
            if bits.is_some() { "s32le" } else { "f32le" },
            "-ar",
            &rate.to_string(),
            "-ac",
            &self.ch.to_string(),
            "-i",
            "pipe:0",
        ]);
        let (fmt, codec) = match opt.fmt.as_str() {
            "mp3" => {
                ensure!(rate <= 48000, "MP3 requires ≤ 48 kHz");
                if opt.vbr {
                    c.args(["-q:a", &opt.quality.to_string()]);
                } else {
                    c.args(["-b:a", &format!("{}k", opt.kbps)]);
                }
                ("mp3", "libmp3lame")
            }
            "flac" => {
                c.args([
                    "-sample_fmt",
                    if opt.bits == 16 { "s16" } else { "s32" },
                    "-bits_per_raw_sample",
                    if opt.bits == 16 { "16" } else { "24" },
                ]);
                ("flac", "flac")
            }
            _ => {
                c.args(["-rf64", if opt.rf64 { "always" } else { "auto" }]);
                ("wav", pcm_format(opt.bits).0)
            }
        };
        for (k, v) in &self.tags {
            c.arg("-metadata").arg(format!("{k}={v}"));
        }
        let mut child = c
            .args(["-ar", &rate.to_string(), "-c:a", codec, "-f", fmt])
            .arg(path)
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| {
                if cfg!(target_os = "macos") && opt.fmt == "mp3" {
                    "MP3 encoder unavailable. Reinstall the complete Menta app or use FFmpeg with libmp3lame."
                } else {
                    "Could not start FFmpeg"
                }
            })?;
        let mut pipe = child.stdin.take().unwrap();
        let mut q = bits.map(|b| dsp::Quantizer::new(b, opt.dither));
        let mut pcm = Vec::<i32>::new();
        let sent = self.x.deliver(self.ch, self.sr, rate, |block| {
            if let Some(q) = &mut q {
                pcm.clear();
                pcm.extend(block.iter().map(|&x| q.sample(x)));
                pipe.write_all(bytemuck::cast_slice(&pcm))?;
            } else {
                pipe.write_all(bytemuck::cast_slice(block))?;
            }
            Ok(())
        });
        drop(pipe);
        let out = child.wait_with_output()?;
        ensure!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        sent
    }
    pub fn delivery_stats(&self) -> Result<(f32, f32)> {
        let mut meter = Meter::delivery(self.ch, self.sr)?;
        let mut done = 0;
        self.x.blocks(65536, |samples| {
            meter.push(samples)?;
            done += samples.len();
            crate::progress::report(done, self.x.len())
        })?;
        meter.delivery_stats()
    }
    pub fn stats(&self) -> Result<Stats> {
        let mut meter = Meter::full(self.ch, self.sr)?;
        let mut done = 0;
        self.x.blocks(65536, |samples| {
            meter.push(samples)?;
            done += samples.len();
            crate::progress::report(done, self.x.len())
        })?;
        meter.stats()
    }
    #[cfg(test)]
    pub fn gain(&mut self, g: f32) {
        audio_engine::apply_gain(self.x.edit(), g);
    }
    #[cfg(test)]
    pub fn matched(&mut self, target: f32, ceil: f32, limit: bool) -> Result<Stats> {
        self.match_settings(&Export {
            target,
            ceiling: ceil,
            limiter: limit,
            ..Default::default()
        })
    }
    pub fn match_settings(&mut self, o: &Export) -> Result<Stats> {
        let (lufs, tp) = {
            let _pass = crate::progress::part(0, 1, 3);
            self.delivery_stats()?
        };
        ensure!(lufs.is_finite(), "No measurable loudness");
        let gain = o.target - lufs;
        // Commit only after writing and measuring the entire replacement.
        let mut out = self.clone();
        if o.limiter && gain + db(tp) > o.ceiling {
            out.x = {
                let _pass = crate::progress::part(1, 1, 3);
                self.limit_blocks(amp(gain), o)?
            };
            let post = {
                let _pass = crate::progress::part(2, 1, 3);
                out.stats()?
            };
            let correction = amp((o.ceiling - db(post.tp)).min(0.));
            if correction == 1. {
                self.x = out.x;
                return Ok(post);
            }
            out.x = out.x.scale(correction)?;
        } else {
            let factor = amp(gain.min(o.ceiling - db(tp)));
            if factor != 1. {
                let _pass = crate::progress::part(1, 1, 3);
                out.x = self.x.scale(factor)?;
            }
        }
        let _pass = crate::progress::part(2, 1, 3);
        let stats = out.stats()?;
        self.x = out.x;
        Ok(stats)
    }

    fn limit_blocks(&self, gain: f32, o: &Export) -> Result<crate::pcm::Pcm> {
        const SIZE: usize = crate::pcm::Pcm::TRANSFORM_SAMPLES;
        let k = self.ch;
        ensure!(k > 0 && SIZE % k == 0, "Invalid limiter window");
        let decay = (-1. / (o.look.max(1.) * 0.0005 * self.sr as f32)).exp();
        let release = (-1. / (o.release.max(1.) * 0.001 * self.sr as f32)).exp();
        let ceiling = amp(o.ceiling);
        let step =
            |future: f32, frame: &[f32]| frame.iter().fold(future * decay, |p, v| p.max(v.abs()));
        // Save only the right boundary of each reverse envelope. Reconstruct
        // its interior during the forward pass, carrying release across windows.
        let mut seeds = vec![0f32; self.x.len().div_ceil(SIZE)];
        let mut scratch = Vec::with_capacity(SIZE);
        let mut future = 0.;
        for i in (0..seeds.len()).rev() {
            anyhow::ensure!(!crate::progress::cancelled(), "Cancelled");
            seeds[i] = future;
            if i == 0 {
                break;
            }
            let start = i * SIZE;
            self.x
                .slice(start..(start + SIZE).min(self.x.len()))
                .blocks(SIZE, |x| {
                    scratch.clear();
                    scratch.extend_from_slice(x);
                    audio_engine::apply_gain(&mut scratch, gain);
                    for frame in scratch.rchunks_exact(k) {
                        future = step(future, frame);
                    }
                    Ok(())
                })?;
        }
        let mut peak = 0f32;
        self.x.transform(|at, x| {
            audio_engine::apply_gain(x, gain);
            scratch.clear();
            let mut future = seeds[at / SIZE];
            for frame in x.rchunks_exact(k) {
                future = step(future, frame);
                scratch.push(future);
            }
            for (frame, &p) in x.chunks_exact_mut(k).zip(scratch.iter().rev()) {
                peak = (peak * release).max(p);
                audio_engine::apply_gain(frame, (ceiling / peak).min(1.));
            }
            Ok(())
        })
    }

    #[cfg(test)]
    fn reference_match(&mut self, o: &Export) -> Result<Stats> {
        let (target, ceil, limit) = (o.target, o.ceiling, o.limiter);
        let s = audio_engine::metering::Clip::new(&self.x, self.ch, self.sr)?.stats()?;
        ensure!(s.lufs.is_finite(), "No measurable loudness");
        let gain = target - s.lufs;
        if limit && gain + db(s.tp) > ceil {
            self.gain(amp(gain));
            // Linked look-ahead peak envelope, 200 ms release. Check intersample peaks below.
            let n = self.len();
            let k = self.ch;
            let x = self.x.edit();
            let mut env = vec![0f32; n];
            let mut future = 0f32;
            let decay = (-1. / (o.look.max(1.) * 0.0005 * self.sr as f32)).exp();
            for i in (0..n).rev() {
                future = x[i * k..(i + 1) * k]
                    .iter()
                    .fold(future * decay, |p, v| p.max(v.abs()));
                env[i] = future;
            }
            let mut peak = 0f32;
            let release = (-1. / (o.release.max(1.) * 0.001 * self.sr as f32)).exp();
            for (frame, p) in x.chunks_mut(k).zip(env) {
                peak = (peak * release).max(p);
                for v in frame {
                    *v *= (amp(ceil) / peak).min(1.);
                }
            }
            let post = audio_engine::metering::Clip::new(&self.x, self.ch, self.sr)?.stats()?;
            self.gain(amp((ceil - db(post.tp)).min(0.)));
        } else {
            self.gain(amp(gain.min(ceil - db(s.tp))));
        }
        audio_engine::metering::Clip::new(&self.x, self.ch, self.sr)?.stats()
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Export {
    pub rf64: bool,
    pub source: bool,
    pub tolerance: f32,
    pub look: f32,
    pub release: f32,
    pub prefix: String,
    pub template: String,
    pub dequeue: bool,
    pub no_metadata: bool,
    pub channels: usize,
    pub fmt: String,
    pub bits: u32,
    pub rate: u32,
    pub kbps: u32,
    pub vbr: bool,
    pub quality: u32,
    pub dither: bool,
    pub suffix: String,
    #[serde(deserialize_with = "read_formats")]
    pub formats: [bool; 4],
    pub target: f32,
    pub ceiling: f32,
    pub normalize: bool,
    pub limiter: bool,
}
fn read_formats<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<[bool; 4], D::Error> {
    let values = Vec::<bool>::deserialize(d)?;
    match values.as_slice() {
        [wav, flac, mp3] => Ok([*wav, *flac, *mp3, false]),
        [wav, flac, mp3, aiff] => Ok([*wav, *flac, *mp3, *aiff]),
        _ => Err(serde::de::Error::custom("Invalid format selection")),
    }
}
impl Default for Export {
    fn default() -> Self {
        Self {
            source: true,
            rf64: false,
            tolerance: 0.5,
            look: 12.,
            release: 200.,
            prefix: String::new(),
            template: String::new(),
            dequeue: false,
            no_metadata: false,
            channels: 0,
            fmt: "wav".into(),
            bits: 24,
            rate: 0,
            kbps: 320,
            vbr: false,
            quality: 2,
            dither: true,
            suffix: String::new(),
            formats: [true, false, false, false],
            target: -16.,
            ceiling: -1.,
            normalize: false,
            limiter: false,
        }
    }
}

impl Audio {
    pub fn set_channels(&mut self, ch: usize) -> Result<()> {
        if ch == 0 || ch == self.ch {
            return Ok(());
        }
        self.x = self.convert_pcm(ch, self.sr, None)?;
        self.ch = ch;
        Ok(())
    }
    fn convert_pcm(
        &self,
        ch: usize,
        rate: u32,
        mut q: Option<dsp::Quantizer>,
    ) -> Result<crate::pcm::Pcm> {
        if ch == self.ch && rate == self.sr && q.is_none() {
            return Ok(self.x.clone());
        }
        let mut writer = crate::pcm::Writer::interleaved(ch)?;
        let mut samples = Vec::with_capacity(65536);
        self.x.convert_blocks(self.ch, ch, self.sr, rate, |block| {
            if let Some(q) = &mut q {
                samples.extend(block.iter().map(|&x| q.sample(x) as f32 / 2147483648.));
            } else {
                samples.extend_from_slice(block);
            }
            if samples.len() >= 65536 {
                writer.append(&samples)?;
                samples.clear();
            }
            Ok(())
        })?;
        writer.append(&samples)?;
        writer.finish()
    }
    pub fn converted(self, o: Export) -> Result<Self> {
        let ch = if o.channels == 0 { self.ch } else { o.channels };
        let rate = if o.rate == 0 { self.sr } else { o.rate };
        let (format, bits) = pcm_format(o.bits);
        let q = bits.map(|b| dsp::Quantizer::new(b, o.dither));
        let x = self.convert_pcm(ch, rate, q)?;
        let mut result = Audio {
            x,
            sr: rate,
            ch,
            format: format.into(),
            tags: self.tags,
            extra: self.extra,
            ..Default::default()
        };
        result.marks = self
            .marks
            .into_iter()
            .map(|mut m| {
                let scale = |i: usize| {
                    ((i as f64 * result.sr as f64 / self.sr as f64).round() as usize)
                        .min(result.len())
                };
                m.duration = scale(m.start + m.duration) - scale(m.start);
                m.start = scale(m.start);
                m
            })
            .collect();
        Ok(result)
    }
}

impl Export {
    pub fn filename(&self, base: &str, index: usize, fmt: &str) -> String {
        let stem = if self.template.is_empty() {
            format!("{}{base}{}", self.prefix, self.suffix)
        } else {
            self.template
                .replace("{index}", &format!("{index:02}"))
                .replace("{format}", fmt)
                .replace("{name}", base)
        };
        format!("{stem}.{fmt}")
    }
}

fn pcm_format(bits: u32) -> (&'static str, Option<u32>) {
    match bits {
        8 => ("pcm_u8", Some(8)),
        16 => ("pcm_s16le", Some(16)),
        32 => ("pcm_s32le", Some(32)),
        33 => ("pcm_f32le", None),
        _ => ("pcm_s24le", Some(24)),
    }
}

#[cfg(test)]
mod mp3_tests {
    use super::*;
    #[test]
    fn native_mp3_roundtrip() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for (ch, rate, vbr) in [
            (1, 44100, false),
            (2, 48000, true),
            (2, 32000, false),
            (1, 48000, true),
        ] {
            let a = Audio {
                ch,
                sr: 48000,
                x: crate::pcm::Pcm::new(
                    (0..48000 * ch)
                        .map(|i| (i as f32 * 0.07).sin() * 0.5)
                        .collect(),
                ),
                tags: vec![
                    ("title".into(), "Música 東京".into()),
                    ("artist".into(), "Génaro".into()),
                    ("comment".into(), "Prueba".into()),
                ],
                ..Default::default()
            };
            let opt = Export {
                fmt: "mp3".into(),
                vbr,
                rate,
                kbps: 192,
                ..Default::default()
            };
            let mut f = tempfile::NamedTempFile::new_in(dir.path())?;
            if !crate::mp3::encode(&a, &opt, rate, f.as_file_mut())? {
                ensure!(
                    !cfg!(any(windows, target_os = "macos")),
                    "Native LAME unavailable"
                );
                return Ok(());
            }
            let b = Audio::read(f.path())?;
            assert_eq!((b.ch, b.sr, b.len()), (ch, rate, rate as usize));
            for tag in &a.tags {
                assert!(b.tags.contains(tag), "{:?}", b.tags);
            }
            let out = dir.path().join("protected.mp3");
            std::fs::write(&out, b"keep")?;
            assert!(a.save(&out, &opt, false).is_err());
            assert_eq!(std::fs::read(&out)?, b"keep");
        }
        Ok(())
    }

}

#[cfg(test)]
mod native_tests {
    use super::*;
    #[test]
    fn native_containers() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for (fmt, bits, rf64) in [
            ("wav", 8, false),
            ("wav", 24, true),
            ("wav", 33, true),
            ("flac", 24, false),
        ] {
            let a = Audio {
                sr: 48000,
                ch: 1,
                x: crate::pcm::Pcm::new(vec![0.5; 8193]),
                tags: vec![
                    ("title".into(), "Música".into()),
                    ("track".into(), "7".into()),
                ],
                marks: vec![Marker::cue(11, "intro".into())],
                ..Default::default()
            };
            let p = dir.path().join(format!("prueba-音.{fmt}"));
            let opt = Export {
                fmt: fmt.into(),
                bits,
                rf64,
                dither: false,
                ..Default::default()
            };
            a.save(&p, &opt, true)?;
            let b = Audio::read(&p)?;
            assert_eq!(b.x, a.x);
            for tag in &a.tags {
                assert!(b.tags.contains(tag), "{:?}", b.tags);
            }
            if fmt == "wav" {
                assert_eq!(a.marks, b.marks);
                if rf64 {
                    assert_eq!(&std::fs::read(&p)?[..4], b"RF64");
                }
                let mut data = std::fs::read(&p)?;
                data.truncate(128);
                std::fs::write(&p, data)?;
                assert!(Audio::read(&p).is_err());
            } else {
                let mut data = std::fs::read(&p)?;
                data[26] ^= 1; // STREAMINFO MD5
                std::fs::write(&p, data)?;
                assert!(Audio::read(&p).is_err());
            }
        }
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn mp3_headroom() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p = dir.path().join("overs.mp3");
        let a = Audio {
            sr: 48000,
            ch: 2,
            x: crate::pcm::Pcm::new(
                (0..96000)
                    .map(|i| 1.25 * ((i / 2) as f32 * 0.1).sin())
                    .collect(),
            ),
            ..Default::default()
        };
        a.save(
            &p,
            &Export {
                fmt: "mp3".into(),
                ..Default::default()
            },
            false,
        )?;
        let b = crate::codecs::read(&p)?.unwrap();
        ensure!(b.stats()?.peak > 1.1, "MP3 overs lost");
        Ok(())
    }

}

#[test]
fn limiter_matches_contiguous_across_splices() -> Result<()> {
    use crate::pcm::Pcm;
    let n = Pcm::TRANSFORM_SAMPLES;
    for ch in [1, 2] {
        let mut x: Vec<_> = (0..2 * n + 4096)
            .map(|i| (i as f32 * 0.07).sin() * 0.04)
            .collect();
        x[n - 3] = 1.4;
        x[n + 1] = -1.8;
        x[2 * n] = 1.7;
        x[2 * n + ch..].fill(0.);
        let pcm = Pcm::new(x);
        let parts = vec![
            pcm.slice(0..n - 16),
            pcm.slice(n - 16..n + 64),
            pcm.slice(n + 64..pcm.len()),
        ];
        let mut a = Audio {
            x: Pcm::join(std::sync::Arc::new(parts))?,
            sr: 48000,
            ch,
            ..Default::default()
        };
        let mut b = a.clone();
        let o = Export {
            target: -14.,
            ceiling: -1.,
            limiter: true,
            ..Default::default()
        };
        let expected = b.reference_match(&o)?;
        let actual = a.match_settings(&o)?;
        assert_eq!(actual.tp, expected.tp);
        assert_eq!(actual.lufs, expected.lufs);
        assert!(
            a.x.iter()
                .zip(b.x.iter())
                .all(|(a, b)| a.to_bits() == b.to_bits())
        );
        assert_eq!(a.x.len(), b.x.len());
    }
    Ok(())
}

#[test]
#[ignore = "One hour at 48 kHz stereo, requires 3 GiB of temporary storage"]
fn hour_limiter_disk() -> Result<()> {
    use crate::pcm::Pcm;
    let chunk = Pcm::new(
        (0..96000)
            .map(|i| {
                if i == 48000 {
                    1.2
                } else {
                    (i as f32 * 0.07).sin() * 0.04
                }
            })
            .collect(),
    );
    let mut a = Audio {
        x: Pcm::join(std::sync::Arc::new(vec![chunk; 3600]))?,
        ch: 2,
        sr: 48000,
        ..Default::default()
    };
    let original = a.x.clone();
    let start = std::time::Instant::now();
    let stats = a.matched(-14., -1., true)?;
    eprintln!(
        "elapsed={:?} lufs={} tp={}",
        start.elapsed(),
        stats.lufs,
        db(stats.tp)
    );
    assert!(stats.lufs.is_finite() && db(stats.tp) <= -0.999);
    assert_eq!(a.len(), 48000 * 3600);
    let mut bytes = [0; 3];
    let mut seen = Default::default();
    original.ram_sources(&mut seen, &mut bytes);
    a.x.ram_sources(&mut seen, &mut bytes);
    assert_eq!(bytes[1], 0);
    assert_eq!(bytes[0], 96000 * 4);
    Ok(())
}

#[test]
fn convert_spliced_audio() -> Result<()> {
    use crate::pcm::Pcm;
    let mut x = vec![0.; 2 * 100003];
    x[65534] = 1.5;
    x[65535] = -1.5;
    x[65536] = 1.25;
    let pcm = Pcm::new(x);
    let mut a = Audio {
        ch: 2,
        sr: 48000,
        x: Pcm::join(std::sync::Arc::new(vec![
            pcm.slice(0..65535),
            pcm.slice(65535..pcm.len()),
        ]))?,
        ..Default::default()
    };
    let original = a.x.clone();
    assert!(a.set_channels(6).is_err());
    assert!(a.x.same(&original) && a.ch == 2);
    let opt = Export {
        channels: 1,
        rate: 44100,
        bits: 24,
        dither: false,
        ..Default::default()
    };
    let direct = a.clone().converted(opt.clone())?;
    a.set_channels(1)?;
    assert_eq!(a.x.sample(32767), 0.);
    assert_eq!(a.x.sample(32768), 0.625);
    let staged = a.converted(opt)?;
    let mut bytes = [0; 3];
    original.ram_sources(&mut Default::default(), &mut bytes);
    assert_eq!(bytes[1], 0);
    assert_eq!(direct.len(), 91878);
    assert!(direct.x == staged.x);
    Ok(())
}

#[test]
#[ignore = "One hour of stereo conversion requires 1.2 GiB of temporary storage"]
fn hour_convert_pcm() -> Result<()> {
    use crate::pcm::Pcm;
    let second = Pcm::new((0..96000).map(|i| (i as f32 * 0.07).sin() * 0.1).collect());
    let original = Pcm::join(std::sync::Arc::new(vec![second; 3600]))?;
    let a = Audio {
        ch: 2,
        sr: 48000,
        x: original.clone(),
        ..Default::default()
    };
    let start = std::time::Instant::now();
    let out = a.converted(Export {
        rate: 44100,
        bits: 24,
        dither: true,
        ..Default::default()
    })?;
    let elapsed = start.elapsed();
    let mut bytes = [0; 3];
    let mut seen = Default::default();
    original.ram_sources(&mut seen, &mut bytes);
    out.x.ram_sources(&mut seen, &mut bytes);
    eprintln!("elapsed={elapsed:?} ram={bytes:?} frames={}", out.len());
    assert_eq!(bytes, [96000 * 4, 0, 0]);
    assert_eq!((out.len(), out.sr, out.ch), (44100 * 3600, 44100, 2));
    Ok(())
}
