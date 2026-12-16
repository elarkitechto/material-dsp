//! Two zero-latency inserts, distinct helpers. render_stream still owns time,
//! validation and the last partial block for each insert.
use super::*;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

type Block = Vec<Vec<f32>>;
struct ReceiverStage<'a, P> {
    chain: &'a mut P,
    incoming: Receiver<Block>,
    recycle: SyncSender<Block>,
}
impl<P: Process<f32, Error = plughost::Error>> Process<f32> for ReceiverStage<'_, P> {
    type Error = anyhow::Error;
    fn input_channels(&self) -> usize {
        Process::<f32>::input_channels(self.chain)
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
        ensure!(
            self.chain.latency()? == 0,
            "Latency changed before pipeline"
        );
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
        let block = self.incoming.recv().context("First insert stopped")?;
        ensure!(
            block.len() == self.input_channels() && block.iter().all(|c| c.len() == context.frames),
            "Mismatched insert block"
        );
        let inputs = [block[0].as_slice(), block.last().unwrap().as_slice()];
        self.chain.process(
            context,
            &inputs[..block.len()],
            output,
            automation,
            events,
            produced,
        )?;
        let _ = self.recycle.send(block);
        Ok(())
    }
}

pub(super) fn compatible<P: Process<f32>>(a: &P, b: &P, ch: usize) -> bool {
    matches!(a.latency(), Ok(0))
        && matches!(b.latency(), Ok(0))
        && a.sample_rate() == b.sample_rate()
        && Process::<f32>::max_block_size(a) == Process::<f32>::max_block_size(b)
        && [a, b].iter().all(|&p| {
            Process::<f32>::input_channels(p) == ch && Process::<f32>::output_channels(p) == ch
        })
}

#[cfg(test)]
pub(super) fn run<P: Process<f32, Error = plughost::Error> + Send>(
    first: &mut P,
    second: &mut P,
    input: &[&[f32]],
    opts: &RenderOptions,
    consume: impl FnMut(Delivery<'_, f32>),
) -> Result<()> {
    stream(first, second, Input::Planes(input), opts, consume)
}

// El recorrido por ventanas mantiene ambos auxiliares activos.

#[derive(Clone, Copy)]
enum Input<'a> {
    #[cfg(test)]
    Planes(&'a [&'a [f32]]),
    File(&'a crate::pcm::Pcm, usize, usize),
}
impl Input<'_> {
    fn visit(self, source: bool, mut consume: impl FnMut(&[&[f32]]) -> Result<()>) -> Result<()> {
        match self {
            #[cfg(test)]
            Self::Planes(x) => consume(x),
            Self::File(pcm, ch, frames) => {
                let mut planes = vec![Vec::new(); ch];
                pcm.blocks(frames * ch, |x| {
                    let n = x.len() / ch;
                    if !source || ch == 1 {
                        // ReceiverStage takes its real inputs from the first insert.
                        return consume(&[&x[..n], &x[..n]][..ch]);
                    }
                    for (c, p) in planes.iter_mut().enumerate() {
                        p.clear();
                        p.extend(x.iter().skip(c).step_by(ch).copied());
                    }
                    consume(&[&planes[0], &planes[1]])
                })
            }
        }
    }
}

fn stream<P: Process<f32, Error = plughost::Error> + Send>(
    first: &mut P,
    second: &mut P,
    windows: Input<'_>,
    opts: &RenderOptions,
    mut consume: impl FnMut(Delivery<'_, f32>),
) -> Result<()> {
    let channels = first.input_channels();
    let (tx, rx) = sync_channel(3);
    let (free, reuse) = sync_channel(3);
    for _ in 0..3 {
        let block = (0..channels)
            .map(|_| Vec::with_capacity(Process::<f32>::max_block_size(first)))
            .collect::<Block>();
        free.send(block).context("Buffer initialization failed")?;
    }
    std::thread::scope(|scope| {
        let producer = std::thread::Builder::new()
            .name("rack-source".into())
            .spawn_scoped(scope, move || -> Result<()> {
                let stopped = std::cell::Cell::new(false);
                windows.visit(true, |input| {
                    ensure!(!stopped.get(), "Pipeline disconnected");
                    let frames = input[0].len();
                    let report = render_stream(
                        first,
                        RenderInput::new(input, frames, &Events::new()),
                        opts,
                        |delivery| {
                            if delivery.audio.first().is_none_or(|c| c.is_empty()) {
                                return;
                            }
                            let Ok(mut block) = reuse.recv() else {
                                stopped.set(true);
                                return;
                            };
                            for (dst, src) in block.iter_mut().zip(delivery.audio) {
                                dst.clear();
                                dst.extend_from_slice(src);
                            }
                            if tx.send(block).is_err() {
                                stopped.set(true);
                            }
                        },
                        || stopped.get(),
                    )?;
                    if stopped.get() {
                        return Ok(());
                    }
                    ensure!(
                        report.latency == 0 && report.output_frames == frames,
                        "First insert changed timing"
                    );
                    Ok(())
                })
            })?;
        let mut stage = ReceiverStage {
            chain: second,
            incoming: rx,
            recycle: free,
        };
        let result = windows.visit(false, |input| {
            let frames = input[0].len();
            let report = render_stream(
                &mut stage,
                RenderInput::new(input, frames, &Events::new()),
                opts,
                &mut consume,
                crate::progress::cancelled,
            )?;
            ensure!(
                report.output_frames == frames,
                "Second insert changed duration"
            );
            Ok(())
        });
        // Close both directions before joining, including on a failed plugin.
        drop(stage);
        let source = producer
            .join()
            .map_err(|_| anyhow::anyhow!("Insert worker stopped"))?;
        source?;
        result
    })
}

// No latency, automation or tail here. Preserve the same plugin instances
// across aligned windows, including a single short block only at EOF.
pub(super) fn bounded<P: Process<f32, Error = plughost::Error> + Send>(
    first: &mut P,
    second: &mut P,
    pcm: &crate::pcm::Pcm,
    ch: usize,
    dry: f32,
    opts: &RenderOptions,
) -> Result<crate::pcm::Pcm> {
    ensure!(
        compatible(first, second, ch) && matches!(ch, 1 | 2),
        "Incompatible pipeline"
    );
    let frames = first
        .max_block_size()
        .checked_mul(32)
        .context("Invalid quantum")?;
    let mut file = crate::pcm::Writer::interleaved(ch)?;
    let mut out = Vec::new();
    let mut written = Ok(());
    let mut at = 0;
    stream(first, second, Input::File(pcm, ch, frames), opts, |d| {
        if written.is_err() {
            return;
        }
        out.clear();
        for i in 0..d.audio[0].len() {
            for channel in d.audio {
                let v = if dry == 0. {
                    channel[i]
                } else {
                    blend(channel[i], pcm.sample(at), dry)
                };
                out.push(v);
                at += 1;
            }
        }
        written = file.append(&out).and_then(|_| crate::progress::report(at, pcm.len()));
    })?;
    written?;
    ensure!(
        at == pcm.len() && compatible(first, second, ch),
        "Pipeline changed timing"
    );
    file.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Gain {
        gain: f32,
        bias: f32,
        size: usize,
        delay: u32,
        fail: bool,
    }
    impl Process<f32> for Gain {
        type Error = plughost::Error;
        fn input_channels(&self) -> usize {
            2
        }
        fn output_channels(&self) -> usize {
            2
        }
        fn sample_rate(&self) -> f64 {
            48000.
        }
        fn max_block_size(&self) -> usize {
            self.size
        }
        fn latency(&self) -> std::result::Result<u32, Self::Error> {
            Ok(self.delay)
        }
        fn tail(&self) -> std::result::Result<Tail, Self::Error> {
            Ok(Tail::Samples(0))
        }
        fn process(
            &mut self,
            _: &BlockContext,
            input: &[&[f32]],
            out: &mut [&mut [f32]],
            _: &[AutomationEvent],
            _: &Events,
            _: &mut Events,
        ) -> std::result::Result<(), Self::Error> {
            if self.fail {
                return Err(RenderError::LatencyNotApplied.into());
            }
            for (src, dst) in input.iter().zip(out) {
                for (x, y) in src.iter().zip(dst.iter_mut()) {
                    *y = *x * self.gain + self.bias;
                }
            }
            Ok(())
        }
    }
    #[test]
    fn ordered_partial_block_and_disconnects() -> Result<()> {
        let mut a = Gain {
            gain: 0.5,
            bias: 0.25,
            size: 512,
            delay: 0,
            fail: false,
        };
        let mut b = Gain {
            gain: -2.,
            bias: 0.,
            size: 512,
            delay: 0,
            fail: false,
        };
        assert!(compatible(&a, &b, 2));
        b.delay = 1;
        assert!(!compatible(&a, &b, 2));
        b.delay = 0;
        b.size = 128;
        assert!(!compatible(&a, &b, 2));
        b.size = 512;
        let mut opts = RenderOptions::default();
        opts.max_tail_seconds = 0.;
        let mut data = vec![0.; 512 * 32 + 7];
        data[511] = 1.;
        data[512] = -1.;
        data[512 * 32 + 6] = 0.125;
        let silence = vec![0.; data.len()];
        let input = [&data[..], &silence[..]];
        let mut seen = 0;
        run(&mut a, &mut b, &input, &opts, |d| {
            for (&l, &r) in d.audio[0].iter().zip(d.audio[1]) {
                assert_eq!(l, -data[seen] - 0.5);
                assert_eq!(r, -0.5);
                seen += 1;
            }
        })?;
        assert_eq!(seen, data.len());
        let pcm = crate::pcm::Pcm::new(data.iter().flat_map(|&v| [v, 0.]).collect()).stored()?;
        let wet = bounded(&mut a, &mut b, &pcm, 2, 0.25, &opts)?;
        for (pair, &src) in wet.chunks_exact(2).zip(&data) {
            assert_eq!(pair[0], blend(-src - 0.5, src, 0.25));
            assert_eq!(pair[1], -0.375);
        }
        for i in 0..2 {
            a.fail = i == 0;
            b.fail = i == 1;
            assert!(run(&mut a, &mut b, &input, &opts, |_| {}).is_err());
        }
        Ok(())
    }
}
