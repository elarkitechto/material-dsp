use crate::audio::*;
use crate::rack::{Controls, Processor, Q};
use anyhow::{Context, Result, ensure};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
#[derive(Clone, Default)]
pub struct Snapshot {
    pub a: Audio,
}
#[derive(Clone, Copy)]
pub struct Fade {
    pub start: usize,
    pub end: usize,
    pub out: bool,
    pub curve: f32,
    pub cosine: bool,
}
impl Fade {
    pub fn gain(self, i: usize) -> f32 {
        if i < self.start || i >= self.end {
            return 1.;
        }
        let mut t = (i - self.start) as f32 / (self.end - self.start - 1).max(1) as f32;
        if self.out {
            t = 1. - t;
        }
        if self.cosine {
            t = 0.5 - 0.5 * (std::f32::consts::PI * t).cos();
        }
        t.powf(self.curve)
    }
}
pub struct Version {
    revision: u64,
    metadata: Snapshot,
    pub pieces: Arc<Vec<crate::pcm::Pcm>>,
}
impl Version {
    fn capture(mut metadata: Snapshot, revision: u64) -> Self {
        let pieces = std::mem::take(&mut metadata.a.x).sequence();
        Self {
            metadata,
            pieces,
            revision,
        }
    }
    fn restore(&self) -> Result<Snapshot> {
        let mut s = self.metadata.clone();
        s.a.x = crate::pcm::Pcm::join(self.pieces.clone())?;
        Ok(s)
    }
}
pub struct Doc {
    pub scale: crate::ui::Scale,
    pub history_states: usize,
    pub cosine: bool,
    pub copy_marks: bool,
    pub path: PathBuf,
    pub snap: Snapshot,
    pub past: Vec<Version>,
    pub future: Vec<Version>,
    pub dirty: bool,
    pub revision: u64,
    pub protected: Option<u64>,
    next_revision: u64,
    saved: Option<u64>,
    pub stamp: Option<crate::recovery::Stamp>,
    pub sel: [usize; 2],
    pub pos: usize,
    pub view: [usize; 2],
    pub mask: [bool; 2],
    pub stats: Option<Stats>,
    pub queues: [QueueEntry; 2],
    pub backup: Option<Arc<crate::recovery::Backup>>,
}
#[derive(Clone, Copy, Default)]
pub struct QueueEntry {
    pub included: bool,
    pub selected: bool,
    pub present: bool,
}
impl Doc {
    pub fn new(path: PathBuf, a: Audio) -> Self {
        let n = a.len();
        let mut d = Self {
            scale: Default::default(),
            history_states: 1000,
            cosine: false,
            copy_marks: true,
            stamp: crate::recovery::stamp(&path),
            saved: path.is_absolute().then_some(0),
            revision: 0,
            next_revision: 1,
            protected: None,
            path,
            snap: Snapshot { a },
            past: vec![],
            future: vec![],
            dirty: false,
            sel: [0; 2],
            pos: 0,
            view: [0, n],
            mask: [true; 2],
            stats: None,
            queues: Default::default(),
            backup: None,
        };
        d.cache();
        d
    }
    pub fn name(&self) -> String {
        format!(
            "{}{}",
            self.path.file_name().unwrap_or_default().to_string_lossy(),
            if self.dirty { " *" } else { "" }
        )
    }
    pub fn range(&self) -> [usize; 2] {
        if self.sel[0] == self.sel[1] {
            [0, self.snap.a.len()]
        } else {
            self.sel
        }
    }
    pub fn cache(&mut self) {
        let a = &self.snap.a;
        if !a.x.is_empty() {
            a.x.prepare_peaks(a.ch);
        }
    }
    pub fn minmax(&self, c: usize, i: usize, j: usize) -> (f32, f32) {
        let a = &self.snap.a;
        a.x.minmax(a.ch, c, i, j.min(a.len()))
    }
    pub fn apply_fade(&mut self, fade: Fade) -> Result<()> {
        if fade.end > self.snap.a.len() || fade.end <= fade.start + 1 {
            return Ok(());
        }
        let mut next = self.snap.clone();
        let ch = next.a.ch;
        let range = fade.start * ch..fade.end * ch;
        let wet = next.a.x.slice(range.clone()).transform(|at, data| {
            for (i, frame) in data.chunks_exact_mut(ch).enumerate() {
                let g = fade.gain(fade.start + at / ch + i);
                for c in 0..ch {
                    if self.mask[c] {
                        frame[c] *= g;
                    }
                }
            }
            Ok(())
        })?;
        next.a.x = next.a.x.replace(range, &wet)?;
        let saved = (self.view, self.sel, std::mem::take(&mut self.scale));
        self.change(next);
        (self.view, self.sel, self.scale) = saved;
        Ok(())
    }
    pub fn change_markers(&mut self, s: Snapshot) {
        self.push_history(s);
        self.dirty = true;
    }
    pub fn change(&mut self, s: Snapshot) {
        self.push_history(s);
        self.changed()
    }
    pub fn mark_saved(&mut self) {
        self.saved = Some(self.revision);
        self.stamp = crate::recovery::stamp(&self.path);
        self.dirty = false;
    }
    pub fn verify_original(&self) -> Result<()> {
        ensure!(
            self.stamp.is_some() && self.stamp == crate::recovery::stamp(&self.path),
            "{} changed outside Menta. Use Save as to protect both versions.",
            self.name()
        );
        Ok(())
    }
    fn push_history(&mut self, s: Snapshot) {
        self.future.clear();
        self.past.push(Version::capture(
            std::mem::replace(&mut self.snap, s),
            self.revision,
        ));
        self.revision = self.next_revision;
        self.next_revision += 1;
        self.set_history_states(self.history_states);
    }
    pub fn set_history_states(&mut self, n: usize) {
        self.history_states = n.clamp(2, 1000);
        let limit = self.history_states - 1;
        let excess = (self.past.len() + self.future.len()).saturating_sub(limit);
        self.past.drain(..excess.min(self.past.len()));
        self.future
            .drain(..self.future.len().saturating_sub(limit - self.past.len()));
    }
    pub fn undo(&mut self, redo: bool) -> Result<()> {
        if redo && self.future.is_empty() {
            return Ok(());
        }
        self.goto_history(if redo {
            self.past.len() + 1
        } else {
            self.past.len().saturating_sub(1)
        })
    }
    pub fn goto_history(&mut self, target: usize) -> Result<()> {
        let current = self.past.len();
        let count = current.abs_diff(target);
        if count == 0 {
            return Ok(());
        }
        let (from, to) = if target > current {
            (&mut self.future, &mut self.past)
        } else {
            (&mut self.past, &mut self.future)
        };
        ensure!(count <= from.len(), "Invalid history state");
        let idx = from.len() - count;
        // Commit only after all fallible I/O. Jumping over edits never rebuilds them.
        let restored = from[idx].restore()?;
        let revision = from[idx].revision;
        let same_audio = self.snap.a.ch == restored.a.ch
            && self.snap.a.sr == restored.a.sr
            && self.snap.a.x.same(&restored.a.x);
        to.push(Version::capture(
            std::mem::replace(&mut self.snap, restored),
            self.revision,
        ));
        self.revision = revision;
        to.extend(from.drain(idx + 1..).rev());
        from.pop();
        if !same_audio {
            self.changed();
        }
        self.dirty = self.saved != Some(self.revision);
        if !self.dirty {
            self.clear_backup()?;
        }
        Ok(())
    }
    fn changed(&mut self) {
        self.dirty = true;
        self.stats = None;
        self.cache();
        self.view = [0, self.snap.a.len()];
        self.scale = Default::default();
        if self.snap.a.ch == 1 {
            self.mask = [true; 2];
        }
        self.pos = self.pos.min(self.view[1]);
        self.sel = [self.pos; 2];
    }
    pub fn edit(&mut self, op: &str, value: f32, clip: &mut Option<Audio>) -> Result<()> {
        let [mut l, mut r] = self.range();
        let mut s = self.snap.clone();
        let a = &mut s.a;
        let k = a.ch;
        let linked = k == 1 || self.mask == [true, true];
        if matches!(op, "Copy" | "Cut") {
            *clip = Some(a.part(l, r));
            if !self.copy_marks {
                clip.as_mut().unwrap().marks.clear();
            }
            if op == "Copy" {
                return Ok(());
            }
        }
        match op {
            "Crop" => {
                a.x = a.x.slice(l * k..r * k);
                a.marks = a.marks.iter().filter_map(|m| m.slice(l, r)).collect();
                self.pos = 0;
            }
            "Insert silence" | "At start" | "At end" | "Paste" | "Delete" | "Cut" => {
                let data = match op {
                    "Paste" => {
                        let c = clip.as_ref().context("Clipboard empty")?;
                        ensure!(c.ch == k && c.sr == a.sr, "Rate / channels must match");
                        if self.sel[0] == self.sel[1] {
                            l = self.pos;
                            r = l;
                        }
                        c.x.clone()
                    }
                    "Delete" | "Cut" => {
                        ensure!(self.sel[0] != self.sel[1], "Select a range");
                        crate::pcm::Pcm::default()
                    }
                    _ => {
                        l = match op {
                            "At start" => 0,
                            "At end" => a.len(),
                            _ => self.pos,
                        };
                        r = l;
                        crate::pcm::Pcm::silence(
                            (value.clamp(0., 600.) * a.sr as f32).round() as usize * k,
                            k,
                        )?
                    }
                };
                ensure!(linked, "Select both channels for length changes");
                ensure!(r - l < a.len() || !data.is_empty(), "Edit would empty file");
                let frames = data.len() / k;
                a.x = a.x.replace(l * k..r * k, &data)?;
                a.marks.retain_mut(|m| {
                    let end = m.start + m.duration;
                    if m.start >= r {
                        m.start = m.start - r + l + frames;
                    } else if m.start >= l {
                        if end <= r {
                            return false;
                        }
                        m.start = l + frames;
                        m.duration = end - r;
                    } else if end > l {
                        m.duration = if end <= r {
                            l - m.start
                        } else {
                            end - r + l + frames - m.start
                        };
                    }
                    true
                });
                if op == "Paste"
                    && let Some(c) = clip
                {
                    a.marks.extend(c.marks.iter().map(|m| Marker {
                        start: l + m.start,
                        ..m.clone()
                    }));
                    a.marks.sort_by_key(|m| m.start);
                }
                self.pos = l + frames;
            }
            _ => {
                let region = a.x.slice(l * k..r * k);
                let n = r - l;
                let mut peak = 0f32;
                let mut sums = [0f64; 2];
                if matches!(op, "Remove DC" | "Normalize peak") {
                    region.blocks(262144, |x| {
                        for frame in x.chunks_exact(k) {
                            for c in 0..k {
                                if self.mask[c] {
                                    if op == "Remove DC" {
                                        sums[c] += frame[c] as f64;
                                    } else {
                                        peak = peak.max(frame[c].abs());
                                    }
                                }
                            }
                        }
                        Ok(())
                    })?;
                }
                let gain = amp(value);
                let wet = region.transform(|at, x| {
                    let frames = x.len() / k;
                    if op == "Reverse" {
                        let end = region.len() - at;
                        region.slice(end - x.len()..end).blocks(x.len(), |other| {
                            for (dst, src) in x.chunks_exact_mut(k).zip(other.chunks_exact(k).rev())
                            {
                                for c in 0..k {
                                    if self.mask[c] {
                                        dst[c] = src[c];
                                    }
                                }
                            }
                            Ok(())
                        })?;
                        return Ok(());
                    }
                    if linked && op == "Gain" {
                        audio_engine::apply_gain(x, gain);
                        return Ok(());
                    }
                    for c in 0..k {
                        if !self.mask[c] {
                            continue;
                        }
                        let samples = x.iter_mut().skip(c).step_by(k);
                        match op {
                            "Invert" => samples.for_each(|v| *v = -*v),
                            "Silence" => samples.for_each(|v| *v = 0.),
                            "Remove DC" => {
                                let dc = (sums[c] / n as f64) as f32;
                                samples.for_each(|v| *v -= dc);
                            }
                            "Fade in" | "Fade out" => {
                                for (i, v) in samples.enumerate() {
                                    let mut t = (at / k + i) as f32 / (n - 1).max(1) as f32;
                                    if self.cosine {
                                        t = 0.5 - 0.5 * (std::f32::consts::PI * t).cos();
                                    }
                                    *v *= if op == "Fade out" { 1. - t } else { t };
                                }
                            }
                            "Normalize peak" => {
                                if peak > 0. {
                                    samples.for_each(|v| *v *= gain / peak);
                                }
                            }
                            "Gain" => samples.for_each(|v| *v *= gain),
                            _ => anyhow::bail!("Unknown operation"),
                        }
                    }
                    ensure!(frames > 0, "Empty block");
                    Ok(())
                })?;
                a.x = a.x.replace(l * k..r * k, &wet)?;
            }
        }
        let keep = a.len() == self.snap.a.len();
        let old = (self.view, self.sel);
        self.change(s);
        if keep {
            (self.view, self.sel) = old;
        }
        Ok(())
    }
}
pub struct Player {
    pub _stream: crate::output::Running,
    pub controls: Arc<Controls>,
    pub meters: crate::rack::MeterFrame,
    pub rack: bool,
    pub origin: usize,
    pub cursor: Arc<AtomicUsize>,
    pub end: usize,
    pub source: Audio,
    pub offset: usize,
}
#[cfg(test)]
thread_local! {
    static TEST_PLAYBACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub(crate) struct TestPlayback;
#[cfg(test)]
impl TestPlayback {
    pub fn install() -> Self {
        TEST_PLAYBACK.with(|enabled| assert!(!enabled.replace(true)));
        Self
    }
}
#[cfg(test)]
impl Drop for TestPlayback {
    fn drop(&mut self) {
        TEST_PLAYBACK.with(|enabled| enabled.set(false));
    }
}

impl Player {
    pub fn start(
        a: Audio,
        start: usize,
        end: usize,
        repeat: bool,
        offset: usize,
        options: &crate::ui::Options,
    ) -> Result<Self> {
        #[cfg(test)]
        if TEST_PLAYBACK.with(|enabled| enabled.get()) {
            ensure!(start < end && end <= a.len(), "Empty playback");
            return Ok(Self {
                _stream: Box::new(()),
                controls: Arc::new(Controls::default()),
                meters: Default::default(),
                rack: false,
                origin: start + offset,
                cursor: Arc::new(AtomicUsize::new(start)),
                end,
                source: a,
                offset,
            });
        }
        Self::play(a, start, end, repeat, offset, options, None, (0., 0., 0.))
    }
    pub fn play(
        a: Audio,
        start: usize,
        end: usize,
        repeat: bool,
        offset: usize,
        options: &crate::ui::Options,
        processor: Option<Processor>,
        gain: (f32, f32, f32),
    ) -> Result<Self> {
        ensure!(start < end && end <= a.len(), "Empty playback");
        let device = crate::output::Output::new(options)?;
        let cursor = Arc::new(AtomicUsize::new(start));
        let pos = cursor.clone();
        let controls = Arc::new(Controls::default());
        controls.set(gain.0, gain.1, gain.2);
        let control = controls.clone();
        let rack = processor.is_some();
        let mut processor = match processor {
            Some(processor) => processor,
            None => Processor::new(&mut Default::default(), &[], a.sr, a.ch)?,
        };
        let rates = (a.sr, device.rate());
        let x = a.x.clone();
        let ch = a.ch;

        let ahead = x
            .mapped()
            .then(|| crate::read_ahead::Reader::new(x.clone(), ch, a.sr, start, end, repeat))
            .transpose()?;
        let length = end - start;
        let delay = processor.latency()
            + (device.queued_frames() as u64 * u64::from(rates.0)).div_ceil(u64::from(rates.1))
                as usize;
        let mut read = 0usize;
        let mut j = Q;
        let mut data = [[0f32; Q]; 2];
        // Feed continuous quanta across loop boundaries and flush delayed output at EOF.
        let next = move || {
            if j == Q {
                let block = if let Some(reader) = &ahead {
                    reader.next()
                } else {
                    let mut block = [[0.; Q]; 2];
                    for k in 0..Q {
                        if read == length {
                            if !repeat {
                                break;
                            }
                            read = 0;
                        }
                        for c in 0..ch {
                            block[c][k] = x[(start + read) * ch + c];
                        }
                        read += 1;
                    }
                    block
                };
                data = processor.process(block, ch, &control);
                j = 0;
            }
            let frame = [data[0][j], data[ch - 1][j]];
            j += 1;
            frame
        };
        let stream = device.run(playback_clock(
            next, rates, start, length, delay, repeat, pos,
        ))?;
        Ok(Self {
            _stream: stream,
            meters: Default::default(),
            controls,
            rack,
            origin: start + offset,
            cursor,
            end,
            source: a,
            offset,
        })
    }
}

// Keep the source and device clocks integral when no resampling is needed.
// This also avoids processing the next rack quantum a frame early.
fn playback_clock(
    next: impl FnMut() -> [f32; 2],
    rates: (u32, u32),
    start: usize,
    length: usize,
    delay: usize,
    repeat: bool,
    pos: Arc<AtomicUsize>,
) -> impl FnMut() -> [f32; 2] {
    clock_impl(
        next,
        rates,
        start,
        length,
        delay,
        repeat,
        pos,
        rates.0 == rates.1,
    )
}
fn clock_impl(
    mut next: impl FnMut() -> [f32; 2],
    rates: (u32, u32),
    start: usize,
    length: usize,
    delay: usize,
    repeat: bool,
    pos: Arc<AtomicUsize>,
    direct: bool,
) -> impl FnMut() -> [f32; 2] {
    // El resto se expresa en unidades de la tasa del dispositivo.
    // El error de interpolaciÃƒÆ’Ã‚Â³n no se acumula en el reloj ni en el cursor.
    let (source, device) = (u64::from(rates.0), u64::from(rates.1));
    let whole = (source / device) as usize;
    let part = source % device;
    let mut phase = 0u64;
    let mut tick = 0usize;
    let mut prev = [0.; 2];
    let mut current = [0.; 2];
    let mut pending = 0usize;
    move || {
        if direct {
            if !repeat && tick >= length + delay {
                pos.store(start + length, Ordering::Relaxed);
                return [0.; 2];
            }
            let frame = next();
            tick += 1;
            let played = tick.saturating_sub(delay);
            pos.store(
                start
                    + if repeat {
                        played % length
                    } else {
                        played.min(length)
                    },
                Ordering::Relaxed,
            );
            return frame;
        }
        if !repeat && tick >= length + delay {
            pos.store(start + length, Ordering::Relaxed);
            return [0.; 2];
        }
        while pending <= tick + 1 {
            prev = current;
            current = next();
            pending += 1;
        }
        let frac = (phase as f64 / device as f64) as f32;
        let result = std::array::from_fn(|c| prev[c] + (current[c] - prev[c]) * frac);
        tick += whole;
        phase += part;
        if phase >= device {
            phase -= device;
            tick += 1;
        }
        let played = tick.saturating_sub(delay);
        pos.store(
            start
                + if repeat {
                    played % length
                } else {
                    played.min(length)
                },
            Ordering::Relaxed,
        );
        result
    }
}

#[test]
fn playback_clock_boundaries() {
    for (rates, repeat) in [
        ((1, 1), false),
        ((1, 1), true),
        ((1, 2), false),
        ((2, 1), false),
    ] {
        let step = rates.0 as f64 / rates.1 as f64;
        let pos = Arc::new(AtomicUsize::new(7));
        let mut i = 0;
        let mut run = playback_clock(
            move || {
                let x = i as f32;
                i += 1;
                [x, -x]
            },
            rates,
            7,
            11,
            3,
            repeat,
            pos.clone(),
        );
        for j in 0..50 {
            let frame = run();
            let time = j as f64 * step;
            let expected = if !repeat && time >= 14. {
                0.
            } else {
                time as f32
            };
            assert_eq!(frame, [expected, -expected]);
            let played = (((j + 1) as f64 * step) as usize).saturating_sub(3);
            assert_eq!(
                pos.load(Ordering::Relaxed),
                7 + if repeat { played % 11 } else { played.min(11) }
            );
        }
    }
}

#[test]
fn rate_clock_exact_end() {
    for (source, device) in [
        (44100, 48000),
        (48000, 44100),
        (96000, 44100),
        (44100, 96000),
    ] {
        let pos = Arc::new(AtomicUsize::new(0));
        let mut run = playback_clock(
            || [1., -1.],
            (source as u32, device as u32),
            0,
            source,
            0,
            false,
            pos.clone(),
        );
        for _ in 0..device {
            assert_eq!(run(), [1., -1.]);
        }
        assert_eq!(pos.load(Ordering::Relaxed), source);
        assert_eq!(run(), [0.; 2]);
    }
}

#[test]
fn fractional_clock_loop_and_latency() {
    for (src, dst) in [(44100, 48000), (48000, 44100), (96000, 44100)] {
        let pos = Arc::new(AtomicUsize::new(7));
        let mut f = 0;
        let mut run = playback_clock(
            move || {
                let x = (f % 997) as f32;
                f += 1;
                [x, -x]
            },
            (src, dst),
            7,
            997,
            519,
            true,
            pos.clone(),
        );
        for j in 0..200000u64 {
            let t = j * u64::from(src);
            let n = t / u64::from(dst);
            let a = (n % 997) as f32;
            let b = ((n + 1) % 997) as f32;
            let frac = ((t % u64::from(dst)) as f64 / f64::from(dst)) as f32;
            let y = a + (b - a) * frac;
            assert_eq!(run(), [y, -y]);
            let next = (t + u64::from(src)) / u64::from(dst);
            assert_eq!(
                pos.load(Ordering::Relaxed),
                7 + next.saturating_sub(519) as usize % 997
            );
        }
    }
}
