//! Una sola sesión de render por etapa. El adaptador suministra PCM al ritmo
//! del planificador, incluso durante el vaciado de latencia y cola.
use super::*;
use crate::pcm::{Pcm, Writer};

struct Reader<'a> {
    pcm: &'a Pcm,
    start: usize,
    data: Vec<f32>,
}
impl<'a> Reader<'a> {
    fn new(pcm: &'a Pcm) -> Self {
        Self {
            pcm,
            start: 0,
            data: Vec::new(),
        }
    }
    fn read(&mut self, at: usize, count: usize) -> Result<&[f32]> {
        let end = at.checked_add(count).context("Invalid render range")?;
        if at < self.start || end - self.start > self.data.len() {
            self.start = at;
            self.data.clear();
            let size = count.max(65536);
            let limit = at.saturating_add(size).min(self.pcm.len());
            if at < limit {
                self.pcm.slice(at..limit).blocks(size, |x| {
                    self.data.extend_from_slice(x);
                    Ok(())
                })?;
            }
            if self.data.len() < count {
                self.data.resize(count, 0.);
            }
        }
        Ok(&self.data[at - self.start..end - self.start])
    }
}

struct Stage<'a, P> {
    chain: &'a mut P,
    main: Reader<'a>,
    send: Option<(Reader<'a>, usize, f32)>,
    planes: Vec<Vec<f32>>,
    ch: usize,
    at: usize,
}
impl<P: Process<f32, Error = plughost::Error>> Process<f32> for Stage<'_, P> {
    type Error = anyhow::Error;
    // Sin entradas externas al adaptador. El plugin conserva sus buses reales.
    fn input_channels(&self) -> usize {
        0
    }
    fn output_channels(&self) -> usize {
        Process::<f32>::output_channels(self.chain)
    }
    fn sample_rate(&self) -> f64 {
        Process::<f32>::sample_rate(self.chain)
    }
    fn max_block_size(&self) -> usize {
        Process::<f32>::max_block_size(self.chain)
    }
    fn latency(&self) -> Result<u32> {
        Ok(Process::<f32>::latency(self.chain)?)
    }
    fn tail(&self) -> Result<Tail> {
        Ok(Process::<f32>::tail(self.chain)?)
    }
    fn begin_render(&mut self) -> Result<()> {
        Process::<f32>::begin_render(self.chain)?;
        Ok(())
    }
    fn validate_events(&mut self, events: &Events) -> Result<()> {
        Ok(self.chain.validate_events(events)?)
    }
    fn validate_automation(&mut self, points: &[AutomationEvent]) -> Result<()> {
        Ok(self.chain.validate_automation(points)?)
    }
    fn slot_events(&self) -> &[Events] {
        self.chain.slot_events()
    }
    fn process(
        &mut self,
        context: &BlockContext,
        _: &[&[f32]],
        output: &mut [&mut [f32]],
        automation: &[AutomationEvent],
        events: &Events,
        produced: &mut Events,
    ) -> Result<()> {
        let count = context.frames * self.ch;
        let main = self.main.read(self.at, count)?;
        for (c, plane) in self.planes[..self.ch].iter_mut().enumerate() {
            plane.clear();
            plane.extend(main.iter().skip(c).step_by(self.ch).copied());
        }
        if let Some((reader, channels, gain)) = &mut self.send {
            let raw = reader.read(self.at, count)?;
            for p in &mut self.planes[self.ch..] {
                p.clear();
            }
            for frame in raw.chunks_exact(self.ch) {
                let v = sidechain::convert(frame[0], frame[self.ch - 1], *channels == 1, *gain);
                for (p, x) in self.planes[self.ch..].iter_mut().zip(v) {
                    p.push(x);
                }
            }
        }
        self.at += count;
        let mut views: [&[f32]; 4] = [&[]; 4];
        for (dst, src) in views.iter_mut().zip(&self.planes) {
            *dst = src;
        }
        self.chain.process(
            context,
            &views[..self.planes.len()],
            output,
            automation,
            events,
            produced,
        )?;
        Ok(())
    }
}
pub(super) fn render<P: Process<f32, Error = plughost::Error>>(
    chain: &mut P,
    main: &Pcm,
    ch: usize,
    send: Option<(&Pcm, &sidechain::SendRoute)>,
    points: &[AutomationEvent],
    opts: &RenderOptions,
) -> Result<Pcm> {
    let aux = send.map_or(0, |(_, r)| r.channels);
    ensure!(
        matches!(ch, 1 | 2)
            && main.len() % ch == 0
            && aux <= 2
            && chain.input_channels() == ch + aux
            && chain.output_channels() == ch,
        "Invalid insert buses"
    );
    let mut stage = Stage {
        chain,
        main: Reader::new(main),
        send: send.map(|(raw, r)| (Reader::new(raw), r.channels, amp(r.db))),
        planes: vec![Vec::new(); ch + aux],
        ch,
        at: 0,
    };
    let mut w = Writer::interleaved(ch)?;
    let mut buf = Vec::new();
    let mut written = Ok(());
    let mut completed = 0;
    let failed = std::cell::Cell::new(false);
    let result = render_stream(
        &mut stage,
        RenderInput::new(&[], main.len() / ch, &Events::new())
            .with_schedule(RenderSchedule::default().with_automation(points)),
        opts,
        |d| {
            if failed.get() {
                return;
            }
            written = (|| -> Result<()> {
                ensure!(
                    d.audio.len() == ch && d.audio.iter().all(|x| x.len() == d.audio[0].len()),
                    "Invalid insert output"
                );
                buf.clear();
                for i in 0..d.audio[0].len() {
                    for p in d.audio {
                        buf.push(p[i]);
                    }
                }
                w.append(&buf)?;
                completed += buf.len();
                crate::progress::report(completed, main.len())
            })();
            failed.set(written.is_err());
        },
        || failed.get() || crate::progress::cancelled(),
    );
    written?;
    result?;
    let out = w.finish()?;
    ensure!(
        out.len() >= main.len() && out.len() % ch == 0,
        "Short insert output"
    );
    Ok(if opts.max_tail_seconds == 0. {
        out.slice(0..main.len())
    } else {
        out
    })
}
pub(super) fn mix(wet: &Pcm, raw: &Pcm, dry: f32) -> Result<Pcm> {
    let mut reader = Reader::new(raw);
    wet.transform(|at, x| {
        let original = reader.read(at, x.len())?;
        for (v, &original) in x.iter_mut().zip(original) {
            *v = blend(*v, original, dry);
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    struct Probe {
        channels: usize,
        aux: usize,
        delay: VecDeque<f32>,
        starts: usize,
    }
    impl Process<f32> for Probe {
        type Error = plughost::Error;
        fn input_channels(&self) -> usize {
            self.channels + self.aux
        }
        fn output_channels(&self) -> usize {
            self.channels
        }
        fn sample_rate(&self) -> f64 {
            48000.
        }
        fn max_block_size(&self) -> usize {
            513
        }
        fn latency(&self) -> std::result::Result<u32, Self::Error> {
            Ok(731)
        }
        fn tail(&self) -> std::result::Result<Tail, Self::Error> {
            Ok(Tail::Samples(19))
        }
        fn begin_render(&mut self) -> std::result::Result<(), Self::Error> {
            self.starts += 1;
            Ok(())
        }
        fn validate_automation(
            &mut self,
            points: &[AutomationEvent],
        ) -> std::result::Result<(), Self::Error> {
            assert!(points.iter().all(|p| p.slot == 0 && p.change.id == 7));
            Ok(())
        }
        fn process(
            &mut self,
            ctx: &BlockContext,
            x: &[&[f32]],
            out: &mut [&mut [f32]],
            events: &[AutomationEvent],
            _: &Events,
            _: &mut Events,
        ) -> std::result::Result<(), Self::Error> {
            for i in 0..ctx.frames {
                for c in 0..self.channels {
                    let key = if self.aux == 0 {
                        0.
                    } else {
                        x[self.channels + c % self.aux][i]
                    };
                    let pulse = events
                        .iter()
                        .find(|p| p.change.offset == i)
                        .map_or(0., |p| p.change.value as f32);
                    self.delay.push_back(x[c][i] + key + pulse);
                    out[c][i] = self.delay.pop_front().unwrap();
                }
            }
            Ok(())
        }
    }
    #[test]
    fn automation_survives_latency_and_splices() -> Result<()> {
        let n = 70003;
        let pcm = Pcm::new(vec![0.; n * 2]);
        let input = Pcm::join(Arc::new(vec![
            pcm.slice(0..65535),
            pcm.slice(65535..pcm.len()),
        ]))?;
        let mut probe = Probe {
            channels: 2,
            aux: 0,
            delay: vec![0.; 731 * 2].into(),
            starts: 0,
        };
        let offsets = [0, 512, 513, 514, 32767, 32768, 32769, 65536, n - 1];
        let points = offsets.map(|i| AutomationEvent::new(0, ParameterChange::new(7, i, 0.5)));
        let mut opts = RenderOptions::default();
        opts.max_tail_seconds = 0.;
        let out = render(&mut probe, &input, 2, None, &points, &opts)?;
        assert_eq!(out.len(), n * 2);
        for (i, frame) in out.chunks_exact(2).enumerate() {
            let expected = if offsets.contains(&i) { 0.5 } else { 0. };
            assert_eq!(frame, [expected; 2], "frame {i}");
        }
        Ok(())
    }
    #[test]
    fn continuous_latency_raw_padding_and_mix() -> Result<()> {
        for (ch, aux) in [(1, 0), (1, 2), (2, 1), (2, 2)] {
            let n = 70003;
            let raw = Pcm::new((0..(n - 401) * ch).map(|i| (i % 47) as f32 / 64.).collect());
            let main = Pcm::new((0..n * ch).map(|i| (i % 31) as f32 / 32.).collect());
            let main = Pcm::join(Arc::new(vec![
                main.slice(0..32767),
                main.slice(32767..main.len()),
            ]))?;
            let mut probe = Probe {
                channels: ch,
                aux,
                delay: vec![0.; 731 * ch].into(),
                starts: 0,
            };
            let route = sidechain::SendRoute {
                source: 0,
                bus: 1,
                channels: aux,
                db: -6.,
            };
            let mut opts = RenderOptions::default();
            opts.max_tail_seconds = 1.;
            if aux != 0 {
                opts.tail = TailPolicy::Reported;
            }
            let expected = if aux == 0 { n } else { n + 19 };
            let progress = crate::progress::Progress::new("Rack", true);
            let worker = progress.worker()();
            let slot = crate::progress::part(1, 1, 4);
            let out = render(
                &mut probe,
                &main,
                ch,
                (aux > 0).then_some((&raw, &route)),
                &[],
                &opts,
            )?;
            assert_eq!(progress.fraction(), 0.5);
            drop(slot);
            drop(worker);
            assert_eq!(probe.starts, 1);
            assert_eq!(out.len(), expected * ch);
            let mixed = mix(&out, &raw, 0.25)?;
            let mut bytes = [0; 3];
            main.ram_sources(&mut Default::default(), &mut bytes);
            assert_eq!(bytes[1], 0);
            for i in 0..expected {
                let l = raw.sample_or_zero(i * ch);
                let r = raw.sample_or_zero(i * ch + ch - 1);
                let pair = sidechain::convert(l, r, aux == 1, amp(route.db));
                for c in 0..ch {
                    let j = i * ch + c;
                    let key = if aux == 0 { 0. } else { pair[c % aux] };
                    assert_eq!(
                        mixed[j],
                        blend(main.sample_or_zero(j) + key, raw.sample_or_zero(j), 0.25)
                    );
                }
            }
        }
        Ok(())
    }
}
