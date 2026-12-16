//! Immutable PCM sources and sample ranges. Shared spans with source-relative peak summaries.
use anyhow::{Result, ensure};
use memmap2::Mmap;
use std::{
    io::Write,
    ops::{Deref, Range},
    sync::{Arc, OnceLock},
};

use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
struct Budget {
    used: AtomicUsize,
    limit: AtomicUsize,
}
static BUDGET: Budget = Budget::new(usize::MAX);
impl Budget {
    const fn new(limit: usize) -> Self {
        Self {
            used: AtomicUsize::new(0),
            limit: AtomicUsize::new(limit),
        }
    }
    fn reserve(&'static self, bytes: usize) -> Option<Lease> {
        self.used
            .fetch_update(SeqCst, SeqCst, |used| {
                used.checked_add(bytes)
                    .filter(|&n| n <= self.limit.load(SeqCst))
            })
            .ok()?;
        Some(Lease(self, bytes))
    }
}
struct Lease(&'static Budget, usize);
impl Drop for Lease {
    fn drop(&mut self) {
        self.0.used.fetch_sub(self.1, SeqCst);
    }
}
enum Flat {
    Ram(Vec<f32>, Lease),
    Mapped(Pcm),
}
impl Flat {
    fn samples(&self) -> &[f32] {
        match self {
            Self::Ram(v, _) => v,
            Self::Mapped(p) => p,
        }
    }
}
pub fn set_ram_limit(mib: Option<u32>) {
    BUDGET.limit.store(
        mib.map_or(usize::MAX, |n| (n as usize).saturating_mul(1048576)),
        SeqCst,
    );
}
pub fn cache_bytes() -> usize {
    BUDGET.used.load(SeqCst)
}
impl Pcm {
    fn materialize(&self, budget: &'static Budget) -> Flat {
        let bytes = self.len() * 4;
        let parts = self.parts.as_ref().unwrap();
        let lease = if let Some(lease) = budget.reserve(bytes) {
            lease
        } else {
            let mapped = (|| -> Result<Pcm> {
                let mut writer = Writer::plane()?;
                for part in parts.iter() {
                    writer.append(part)?;
                }
                writer.finish()
            })();
            if let Ok(p) = mapped {
                return Flat::Mapped(p);
            }
            // Deref cannot propagate an I/O error. Account for the emergency copy too.
            budget.used.fetch_add(bytes, SeqCst);
            Lease(budget, bytes)
        };
        let mut v = Vec::with_capacity(self.len());
        for part in parts.iter() {
            v.extend_from_slice(part);
        }
        Flat::Ram(v, lease)
    }
    pub fn release_copy(&mut self) {
        if let Source::Sequence(ends, flat) = self.source.as_ref()
            && flat.get().is_some()
        {
            self.source = Arc::new(Source::Sequence(ends.clone(), OnceLock::new()));
        }
    }
}

enum Source {
    Sequence(Vec<usize>, OnceLock<Flat>),
    Heap(Vec<f32>),
    Disk(Mmap, std::fs::File),
}
#[derive(Clone)]
pub struct Pcm {
    source: Arc<Source>,
    peaks: Arc<OnceLock<Peaks>>,
    range: Range<usize>,
    // Flat list, never a tree retaining old materialized views.
    parts: Option<Arc<Vec<Pcm>>>,
}
impl Default for Pcm {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}
impl std::fmt::Debug for Pcm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Pcm").field(&self.len()).finish()
    }
}
impl PartialEq for Pcm {
    fn eq(&self, other: &Self) -> bool {
        self[..] == other[..]
    }
}
impl Deref for Pcm {
    type Target = [f32];
    fn deref(&self) -> &[f32] {
        let data: &[f32] = match &*self.source {
            // Compatibility for legacy contiguous consumers (metering and resampling).
            Source::Sequence(_, flat) => flat.get_or_init(|| self.materialize(&BUDGET)).samples(),
            Source::Heap(x) => x,
            Source::Disk(m, _) => bytemuck::cast_slice(m),
        };
        &data[self.range.clone()]
    }
}
const SEGMENT_BYTES: usize = 8 * 1024 * 1024;
#[derive(Clone, Default, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct Cache {
    pub primary: Option<std::path::PathBuf>,
    pub secondary: Option<std::path::PathBuf>,
}
static CACHE: std::sync::RwLock<Cache> = std::sync::RwLock::new(Cache {
    primary: None,
    secondary: None,
});
impl Cache {
    pub fn install(&self) {
        *CACHE.write().unwrap() = self.clone();
    }
    pub fn primary_dir(&self) -> std::path::PathBuf {
        self.primary.clone().unwrap_or_else(std::env::temp_dir)
    }
    pub fn validate(&self) -> Result<()> {
        let first = self.primary_dir();
        let check = |path: &std::path::Path| -> Result<_> {
            ensure!(
                path.is_absolute() && path.to_str().is_some(),
                "Choose an absolute folder with a valid name."
            );
            tempfile::tempfile_in(path)?;
            Ok(path.canonicalize()?)
        };
        let a = check(&first).map_err(|e| anyhow::anyhow!("Primary Temp: {e}"))?;
        if let Some(b) = &self.secondary {
            ensure!(
                a != check(b).map_err(|e| anyhow::anyhow!("Secondary Temp: {e}"))?,
                "Choose two different folders."
            );
        }
        Ok(())
    }
}

pub struct Writer {
    cache: Cache,
    secondary: bool,
    current: Option<std::fs::File>,
    parts: Vec<Pcm>,
    used: usize,
    limit: usize,
    channels: usize,
}
impl Writer {
    pub fn new() -> Result<Self> {
        Self::interleaved(1)
    }
    pub fn interleaved(channels: usize) -> Result<Self> {
        ensure!((1..=32).contains(&channels), "Invalid channel count");
        Ok(Self {
            cache: CACHE.read().unwrap().clone(),
            secondary: false,
            current: None,
            parts: vec![],
            used: 0,
            limit: SEGMENT_BYTES / 4 / channels * channels,
            channels,
        })
    }
    // Contiguous fallback for legacy slice consumers.
    pub fn plane() -> Result<Self> {
        Ok(Self {
            limit: usize::MAX,
            ..Self::new()?
        })
    }
    pub fn append(&mut self, mut x: &[f32]) -> Result<()> {
        ensure!(
            x.len() % self.channels == 0 && x.iter().all(|v| v.is_finite()),
            "Invalid PCM block"
        );
        while !x.is_empty() {
            let n = (self.limit - self.used).min(x.len());
            let bytes = bytemuck::cast_slice(&x[..n]);
            let result = (|| -> std::io::Result<()> {
                if self.current.is_none() {
                    let dir = if self.secondary {
                        self.cache.secondary.clone().unwrap()
                    } else {
                        self.cache.primary_dir()
                    };
                    self.current = Some(tempfile::tempfile_in(dir)?);
                }
                self.current.as_mut().unwrap().write_all(bytes)
            })();
            if let Err(err) = result {
                if self.secondary || self.cache.secondary.is_none() {
                    return Err(err.into());
                }
                self.retry_secondary(bytes)?;
            }
            self.used += n;
            x = &x[n..];
            if self.used == self.limit {
                self.seal()?;
            }
        }
        Ok(())
    }
    fn retry_secondary(&mut self, bytes: &[u8]) -> Result<()> {
        use std::io::{Read, Seek};
        let mut next = tempfile::tempfile_in(self.cache.secondary.as_ref().unwrap())?;
        if let Some(old) = self.current.as_mut() {
            // A failed write may have appended a partial block. Only transfer committed samples.
            old.rewind()?;
            let len = self.used as u64 * 4;
            ensure!(
                std::io::copy(&mut old.take(len), &mut next)? == len,
                "Incomplete temporary audio"
            );
        }
        next.write_all(bytes)?;
        self.current = Some(next);
        self.secondary = true;
        Ok(())
    }
    fn seal(&mut self) -> Result<()> {
        if let Some(file) = self.current.take() {
            // The anonymous file is private. No writes follow this read-only mapping.
            let map = unsafe { Mmap::map(&file)? };
            self.parts.push(Pcm {
                source: Arc::new(Source::Disk(map, file)),
                range: 0..self.used,
                peaks: Default::default(),
                parts: None,
            });
            self.used = 0;
        }
        Ok(())
    }
    pub fn finish(mut self) -> Result<Pcm> {
        self.seal()?;
        Pcm::join(Arc::new(self.parts))
    }
}
impl Pcm {
    pub fn new(x: Vec<f32>) -> Self {
        Self {
            range: 0..x.len(),
            source: Arc::new(Source::Heap(x)),
            peaks: Default::default(),
            parts: None,
        }
    }
    pub fn mapped(&self) -> bool {
        !matches!(*self.source, Source::Heap(_))
    }
    pub fn same(&self, other: &Self) -> bool {
        self.range == other.range
            && (Arc::ptr_eq(&self.source, &other.source)
                || matches!((&self.parts,&other.parts),(Some(a),Some(b)) if Arc::ptr_eq(a,b)))
    }
    pub fn edit(&mut self) -> &mut [f32] {
        if !matches!(Arc::get_mut(&mut self.source), Some(Source::Heap(_))) {
            *self = Self::new(self.to_vec());
        }
        self.parts = None;
        self.peaks = Default::default();
        match Arc::get_mut(&mut self.source) {
            Some(Source::Heap(v)) => &mut v[self.range.clone()],
            _ => unreachable!(),
        }
    }
    // Short-lived windows keep sequential scans from faulting the complete
    // document into the permanent random-access mapping.
    pub fn blocks(&self, size: usize, mut consume: impl FnMut(&[f32]) -> Result<()>) -> Result<()> {
        self.visit(size, &mut consume)
    }
    fn visit(&self, size: usize, consume: &mut dyn FnMut(&[f32]) -> Result<()>) -> Result<()> {
        ensure!(size > 0, "Invalid window size");
        match &*self.source {
            Source::Sequence(..) => {
                // Keep complete DSP windows even when a splice crosses a quantum.
                let mut buf = Vec::new();
                for p in self.parts.as_ref().unwrap().iter() {
                    p.visit(size, &mut |mut data| {
                        if buf.is_empty() && data.len() == size {
                            return consume(data);
                        }
                        while !data.is_empty() {
                            let n = (size - buf.len()).min(data.len());
                            buf.extend_from_slice(&data[..n]);
                            data = &data[n..];
                            if buf.len() == size {
                                consume(&buf)?;
                                buf.clear();
                            }
                        }
                        Ok(())
                    })?;
                }
                if !buf.is_empty() {
                    consume(&buf)?;
                }
            }
            Source::Heap(_) => {
                for x in self.chunks(size) {
                    consume(x)?
                }
            }
            Source::Disk(_, file) => {
                for at in self.range.clone().step_by(size) {
                    let count = (self.range.end - at).min(size);
                    // Same private, immutable tempfile as the full mapping, offset in samples.
                    let window = unsafe {
                        memmap2::MmapOptions::new()
                            .offset(at as u64 * 4)
                            .len(count * 4)
                            .map(file)?
                    };
                    consume(bytemuck::cast_slice(&window))?;
                }
            }
        }
        Ok(())
    }
    pub fn slice(&self, r: Range<usize>) -> Self {
        assert!(r.start <= r.end && r.end <= self.len());
        let mut out = self.clone();
        if self.parts.is_some() {
            return Self::join(Arc::new(self.spans(r))).expect("valid subrange");
        }
        out.range = self.range.start + r.start..self.range.start + r.end;
        out
    }
    fn spans(&self, r: Range<usize>) -> Vec<Self> {
        let mut out = Vec::new();
        let parts = self
            .parts
            .as_deref()
            .map(Vec::as_slice)
            .unwrap_or(std::slice::from_ref(self));
        let (first, mut at) = if let Source::Sequence(ends, _) = &*self.source {
            let first = ends.partition_point(|&end| end <= r.start);
            (first, if first == 0 { 0 } else { ends[first - 1] })
        } else {
            (0, 0)
        };
        for p in &parts[first..] {
            if at >= r.end {
                break;
            }
            let end = at + p.len();
            if at < r.end && end > r.start && !r.is_empty() {
                let mut span = p.clone();
                span.range = p.range.start + r.start.saturating_sub(at)
                    ..p.range.start + (r.end.min(end) - at);
                out.push(span);
            }
            at = end;
        }
        out
    }
    // Inspect existing allocations without materializing a contiguous copy.
    pub fn ram_sources(&self, seen: &mut std::collections::HashSet<usize>, bytes: &mut [usize; 3]) {
        if seen.insert(Arc::as_ptr(&self.peaks) as usize)
            && let Some(p) = self.peaks.get()
        {
            bytes[2] += (p.fine.capacity() + p.coarse.capacity()) * std::mem::size_of::<Peak>();
        }
        if !seen.insert(Arc::as_ptr(&self.source) as usize) {
            return;
        }
        match self.source.as_ref() {
            Source::Heap(v) => bytes[0] += v.capacity() * 4,
            Source::Sequence(_, flat) => {
                if let Some(Flat::Ram(_, lease)) = flat.get() {
                    bytes[1] += lease.1;
                }
                if let Some(parts) = &self.parts {
                    for part in parts.iter() {
                        part.ram_sources(seen, bytes);
                    }
                }
            }
            Source::Disk(..) => {}
        }
    }
    pub fn disk_sources(&self, sizes: &mut std::collections::HashMap<usize, u64>) {
        if let Some(parts) = &self.parts {
            if let Source::Sequence(_, flat) = self.source.as_ref()
                && let Some(Flat::Mapped(p)) = flat.get()
            {
                p.disk_sources(sizes);
            }
            for part in parts.iter() {
                part.disk_sources(sizes);
            }
        } else if let Source::Disk(map, _) = &*self.source {
            sizes.insert(Arc::as_ptr(&self.source) as usize, map.len() as u64);
        }
    }
    pub fn sequence(&self) -> Arc<Vec<Self>> {
        self.parts
            .clone()
            .unwrap_or_else(|| Arc::new(vec![self.clone()]))
    }
    pub fn join(parts: Arc<Vec<Self>>) -> Result<Self> {
        if parts.len() == 1 {
            return Ok(parts[0].clone());
        }
        if parts.is_empty() {
            return Ok(Self::default());
        }
        let mut ends = Vec::with_capacity(parts.len());
        let mut len = 0usize;
        for p in parts.iter() {
            ensure!(p.parts.is_none(), "Nested PCM sequence");
            len = len
                .checked_add(p.len())
                .ok_or_else(|| anyhow::anyhow!("PCM length overflow"))?;
            ends.push(len);
        }
        Ok(Self {
            source: Arc::new(Source::Sequence(ends, OnceLock::new())),
            range: 0..len,
            parts: Some(parts),
            peaks: Default::default(),
        })
    }
    pub fn len(&self) -> usize {
        self.range.len()
    }
    pub fn is_empty(&self) -> bool {
        self.range.is_empty()
    }
    pub fn sample_or_zero(&self, i: usize) -> f32 {
        if i < self.len() { self.sample(i) } else { 0. }
    }
    pub fn sample(&self, i: usize) -> f32 {
        if let Source::Sequence(ends, _) = &*self.source {
            let k = ends.partition_point(|&end| end <= i);
            let at = if k == 0 { 0 } else { ends[k - 1] };
            self.parts.as_ref().unwrap()[k][i - at]
        } else {
            self[i]
        }
    }
    pub fn deliver(
        &self,
        ch: usize,
        from: u32,
        to: u32,
        emit: impl FnMut(&[f32]) -> Result<()>,
    ) -> Result<()> {
        self.convert_blocks(ch, ch, from, to, emit)
    }
    pub fn convert_blocks(
        &self,
        channels: usize,
        ch: usize,
        from: u32,
        to: u32,
        emit: impl FnMut(&[f32]) -> Result<()>,
    ) -> Result<()> {
        crate::dsp::convert(
            self.len(),
            channels,
            ch,
            from,
            to,
            |size, push| {
                let mut done = 0;
                self.blocks(size, |x| {
                    push(x)?;
                    done += x.len();
                    crate::progress::report(done, self.len())
                })
            },
            emit,
        )
    }
    pub fn replace(&self, r: Range<usize>, x: &Self) -> Result<Self> {
        ensure!(r.start <= r.end && r.end <= self.len(), "Invalid PCM range");
        if r == (0..self.len()) {
            return Ok(x.clone());
        }
        let mut parts = self.spans(0..r.start);
        parts.extend(x.spans(0..x.len()));
        parts.extend(self.spans(r.end..self.len()));
        Self::join(Arc::new(parts))
    }
    pub const TRANSFORM_SAMPLES: usize = 262144;
    pub fn transform(&self, mut f: impl FnMut(usize, &mut [f32]) -> Result<()>) -> Result<Self> {
        let mut w = Writer::new()?;
        let mut buf = Vec::new();
        let mut at = 0;
        self.blocks(Self::TRANSFORM_SAMPLES, |x| {
            buf.clear();
            buf.extend_from_slice(x);
            f(at, &mut buf)?;
            at += x.len();
            crate::progress::report(at, self.len())?;
            w.append(&buf)
        })?;
        w.finish()
    }
    pub fn scale(&self, g: f32) -> Result<Self> {
        self.transform(|_, x| {
            audio_engine::apply_gain(x, g);
            Ok(())
        })
    }
    pub fn silence(n: usize, ch: usize) -> Result<Self> {
        ensure!((1..=32).contains(&ch) && n % ch == 0, "Invalid silence");
        let size = 65536 * ch;
        let zero = Self::new(vec![0.; size.min(n)]);
        Self::join(Arc::new(
            (0..n)
                .step_by(size)
                .map(|at| zero.slice(0..size.min(n - at)))
                .collect(),
        ))
    }
    #[cfg(test)]
    pub fn stored(&self) -> Result<Self> {
        if self.mapped() || self.is_empty() {
            return Ok(self.clone());
        }
        let mut w = Writer::plane()?;
        for c in self.chunks(16384) {
            w.append(c)?
        }
        w.finish()
    }
}

type Peak = (f32, f32);
const EMPTY: Peak = (f32::MAX, f32::MIN);
struct Peaks {
    ch: usize,
    fine: Vec<Peak>,
    coarse: Vec<Peak>,
}
fn merge(p: &mut Peak, q: Peak) {
    p.0 = p.0.min(q.0);
    p.1 = p.1.max(q.1);
}
impl Pcm {
    pub fn prepare_peaks(&self, ch: usize) {
        assert!((1..=32).contains(&ch));
        if let Some(parts) = &self.parts {
            for p in parts.iter() {
                p.prepare_peaks(ch);
            }
            return;
        }
        self.peaks.get_or_init(|| {
            let mut full = self.clone();
            full.range = 0..match &*self.source {
                Source::Heap(v) => v.len(),
                Source::Disk(m, _) => m.len() / 4,
                _ => unreachable!(),
            };
            let mut fine = Vec::with_capacity((full.len() / ch).div_ceil(256) * ch);
            let mut scan = |data: &[f32]| {
                for group in data.chunks(ch * 256) {
                    // Keep the common paths free of dynamic channel loops.
                    if ch == 2 {
                        let (mut left, mut right) = (EMPTY, EMPTY);
                        for frame in group.chunks_exact(2) {
                            merge(&mut left, (frame[0], frame[0]));
                            merge(&mut right, (frame[1], frame[1]));
                        }
                        fine.extend([left, right]);
                        continue;
                    }
                    if ch == 1 {
                        let mut mono = EMPTY;
                        for &x in group {
                            merge(&mut mono, (x, x));
                        }
                        fine.push(mono);
                        continue;
                    }
                    let n = fine.len();
                    fine.resize(n + ch, EMPTY);
                    for frame in group.chunks_exact(ch) {
                        for (p, &x) in fine[n..].iter_mut().zip(frame) {
                            merge(p, (x, x));
                        }
                    }
                }
                Ok(())
            };
            // Fall back to the existing read-only mapping on window mapping failure.
            if full.blocks(65536 * ch, &mut scan).is_err() {
                let done = fine.len() * 256;
                if done < full.len() {
                    for group in full[done..].chunks(ch * 256) {
                        for c in 0..ch {
                            let mut p = EMPTY;
                            for &x in group.iter().skip(c).step_by(ch) {
                                merge(&mut p, (x, x));
                            }
                            fine.push(p);
                        }
                    }
                }
            }
            let mut coarse = Vec::new();
            for group in fine.chunks(256 * ch) {
                let n = coarse.len();
                coarse.resize(n + ch, EMPTY);
                for row in group.chunks_exact(ch) {
                    for (p, &q) in coarse[n..].iter_mut().zip(row) {
                        merge(p, q);
                    }
                }
            }
            Peaks { ch, fine, coarse }
        });
    }
    pub fn minmax(&self, ch: usize, c: usize, start: usize, end: usize) -> Peak {
        let mut out = EMPTY;
        if start >= end {
            return out;
        }
        if let Source::Sequence(ends, _) = &*self.source {
            let first = ends.partition_point(|&x| x <= start * ch);
            let mut at = if first == 0 { 0 } else { ends[first - 1] / ch };
            for p in &self.parts.as_ref().unwrap()[first..] {
                let n = p.len() / ch;
                merge(
                    &mut out,
                    p.minmax(ch, c, start.saturating_sub(at), (end - at).min(n)),
                );
                at += n;
                if at >= end {
                    break;
                }
            }
            return out;
        }
        let cache = self
            .peaks
            .get()
            .filter(|p| p.ch == ch && self.range.start % ch == 0);
        let mut i = start;
        while i < end {
            let pos = self.range.start / ch + i;
            if let Some(p) = cache
                && pos % 256 == 0
                && end - i >= 256
            {
                if pos % 65536 == 0 && end - i >= 65536 {
                    merge(&mut out, p.coarse[pos / 65536 * ch + c]);
                    i += 65536;
                } else {
                    merge(&mut out, p.fine[pos / 256 * ch + c]);
                    i += 256;
                }
            } else {
                let x = self[i * ch + c];
                merge(&mut out, (x, x));
                i += 1;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splice_channels_and_summaries() -> Result<()> {
        for ch in 1usize..=32 {
            let n = 66021 * ch;
            let source = Pcm::new(
                (0..n)
                    .map(|i| ((i / ch) % 719) as f32 * 0.01 + (i % ch) as f32)
                    .collect(),
            )
            .stored()?;
            source.prepare_peaks(ch);
            let replacement = Pcm::new((0..13 * ch).map(|i| -(i as f32)).collect());
            let view = source.replace(17 * ch..31 * ch, &replacement)?;
            view.prepare_peaks(ch);
            let expected = [&source[..17 * ch], &replacement[..], &source[31 * ch..]].concat();
            let mut at = 0;
            view.blocks(512 * ch, |data| {
                assert_eq!(data.len(), (expected.len() - at).min(512 * ch));
                assert_eq!(data, &expected[at..at + data.len()]);
                at += data.len();
                Ok(())
            })?;
            assert_eq!(at, expected.len());
            for c in 0..ch {
                for (a, b) in [(0, 66020), (19, 32), (25, 65777), (65999, 66020)] {
                    let mut peak = EMPTY;
                    for &x in expected[a * ch..b * ch].iter().skip(c).step_by(ch) {
                        merge(&mut peak, (x, x));
                    }
                    assert_eq!(view.minmax(ch, c, a, b), peak);
                    assert_eq!(view.sample(a * ch + c), expected[a * ch + c]);
                }
            }
            assert!(matches!(&*view.source,Source::Sequence(_,flat) if flat.get().is_none()));
            assert!(Arc::ptr_eq(&source.peaks, &view.sequence()[2].peaks));
            let silent = Pcm::silence(131073 * ch, ch)?;
            assert!(Arc::ptr_eq(
                &silent.sequence()[0].source,
                &silent.sequence()[2].source
            ));
            assert_eq!(silent.sample(131073 * ch - 1), 0.);
        }
        Ok(())
    }
    #[test]
    fn contiguous_compatibility_after_nested_edits() -> Result<()> {
        let a = Pcm::new(vec![1., 2., 3., 4.]);
        let b = a.replace(1..2, &Pcm::new(vec![5., 6.]))?;
        let c = b.slice(1..5).replace(1..3, &a.slice(1..3))?;
        let mut out = vec![];
        c.deliver(1, 48000, 48000, |data| {
            out.extend_from_slice(data);
            Ok(())
        })?;
        assert_eq!(out, [5., 2., 3., 4.]);
        assert!(matches!(&*c.source,Source::Sequence(_,flat) if flat.get().is_none()));
        assert_eq!(&*c, out);
        assert_eq!(&*b, [1., 5., 6., 3., 4.]);
        Ok(())
    }
}

#[test]
fn physical_segments_release_unreferenced_audio() -> Result<()> {
    for ch in [1, 2, 6, 8, 32] {
        let mut w = Writer::interleaved(ch)?;
        let n = w.limit;
        let frames = vec![0.125; n];
        w.append(&frames)?;
        w.append(&frames)?;
        w.append(&frames[..ch])?;
        let audio = w.finish()?;
        let parts = audio.sequence();
        assert_eq!(parts.len(), 3);
        assert!(
            parts
                .iter()
                .all(|p| p.len() % ch == 0 && p.len() * 4 <= SEGMENT_BYTES)
        );
        let unused = Arc::downgrade(&parts[1].source);
        let kept = audio.slice(0..ch);
        drop(parts);
        drop(audio);
        assert!(unused.upgrade().is_none());
        let mut sizes = std::collections::HashMap::new();
        kept.disk_sources(&mut sizes);
        assert_eq!(sizes.values().sum::<u64>(), n as u64 * 4);
    }
    Ok(())
}

#[test]
fn cache_fallback_and_partial_write() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut w = Writer::interleaved(2)?;
    w.cache = Cache {
        primary: Some(dir.path().join("missing")),
        secondary: Some(dir.path().into()),
    };
    assert!(w.cache.validate().is_err());
    w.append(&[1., -2.])?;
    assert!(w.secondary);
    w.append(&[0., 0.])?;
    assert_eq!(&*w.finish()?, &[1., -2., 0., 0.]);
    let mut w = Writer::new()?;
    w.cache.primary = Some(dir.path().into());
    w.cache.secondary = w.cache.primary.clone();
    assert!(w.cache.validate().is_err());
    let secondary = tempfile::tempdir()?;
    w.cache.secondary = Some(secondary.path().into());
    w.cache.validate()?;
    assert_eq!(
        serde_json::from_slice::<Cache>(&serde_json::to_vec(&w.cache)?)?,
        w.cache
    );
    w.append(&[3.])?;
    w.current.as_mut().unwrap().write_all(&[7, 8])?;
    w.retry_secondary(bytemuck::bytes_of(&4f32))?;
    w.used += 1;
    assert_eq!(&*w.finish()?, &[3., 4.]);
    assert_eq!(dir.path().read_dir()?.count(), 0);
    Ok(())
}

#[test]
fn ram_counts_shared_buffers_once() {
    let a = Pcm::new(vec![0.5; 8192]);
    a.prepare_peaks(2);
    let mut seen = std::collections::HashSet::new();
    let mut bytes = [0; 3];
    a.ram_sources(&mut seen, &mut bytes);
    assert_eq!(bytes[0], 32768);
    assert!(bytes[2] > 0);
    let before = bytes;
    a.clone().ram_sources(&mut seen, &mut bytes);
    assert_eq!(before, bytes);
}

#[test]
fn cache_limit_shares_budget_and_preserves_samples() -> Result<()> {
    static TEST: Budget = Budget::new(16);
    let parts = Arc::new(vec![Pcm::new(vec![1.25, -2.]), Pcm::new(vec![0., 0.])]);
    let mut a = Pcm::join(parts.clone())?;
    let b = Pcm::join(parts)?;
    if let Source::Sequence(_, flat) = a.source.as_ref() {
        flat.get_or_init(|| a.materialize(&TEST));
    }
    let shared = a.clone();
    let disk = b.materialize(&TEST);
    assert!(matches!(disk, Flat::Mapped(_)));
    assert_eq!(disk.samples(), &[1.25, -2., 0., 0.]);
    a.release_copy();
    assert_eq!(TEST.used.load(SeqCst), 16);
    drop(shared);
    assert_eq!(TEST.used.load(SeqCst), 0);
    assert_eq!(a.sample(1), -2.);
    assert!(matches!(b.materialize(&TEST), Flat::Ram(..)));
    Ok(())
}
