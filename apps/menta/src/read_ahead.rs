//! Single producer for mapped PCM. No file access or waiting in the callback.
use crate::{pcm::Pcm, rack::Q};
use anyhow::Result;
use std::sync::{
    Arc,
    atomic::{
        AtomicBool, AtomicU32, AtomicUsize,
        Ordering::{Acquire, Relaxed, Release},
    },
};

struct Queue {
    blocks: Vec<[[AtomicU32; Q]; 2]>,
    consumed: AtomicUsize,
    ready: AtomicUsize,
    closed: AtomicBool,
}
pub struct Reader(Arc<Queue>);
impl Drop for Reader {
    fn drop(&mut self) {
        self.0.closed.store(true, Release)
    }
}
impl Reader {
    pub fn new(x: Pcm, ch: usize, sr: u32, start: usize, end: usize, repeat: bool) -> Result<Self> {
        // About 100 ms of source audio, independent of document size.
        let depth = (sr as usize).div_ceil(10 * Q).max(4);
        let q = Arc::new(Queue {
            blocks: (0..depth)
                .map(|_| std::array::from_fn(|_| std::array::from_fn(|_| AtomicU32::new(0))))
                .collect(),
            consumed: AtomicUsize::new(0),
            ready: AtomicUsize::new(0),
            closed: AtomicBool::new(false),
        });
        let reader = Self(q.clone());
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("pcm-read".into())
            .spawn(move || {
                let mut seq = 0usize;
                let mut pos = start;
                while !q.closed.load(Acquire) {
                    let used = q.consumed.load(Acquire);
                    if seq >= used + depth {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                        continue;
                    }
                    let block = &q.blocks[seq % depth];
                    for i in 0..Q {
                        if pos == end && repeat {
                            pos = start;
                        }
                        for c in 0..ch {
                            let sample = if pos < end { x.sample(pos * ch + c) } else { 0. };
                            block[c][i].store(sample.to_bits(), Relaxed);
                        }
                        if pos < end {
                            pos += 1;
                        }
                    }
                    seq += 1;
                    q.ready.store(seq, Release);
                    let done = pos == end && !repeat;
                    if seq == depth || (done && seq < depth) {
                        let _ = tx.send(());
                    }
                    if done {
                        break;
                    }
                }
            })?;
        rx.recv()?;
        Ok(reader)
    }
    pub fn next(&self) -> [[f32; Q]; 2] {
        let q = &self.0;
        let seq = q.consumed.load(Relaxed);
        let mut block = [[0.; Q]; 2];
        if q.ready.load(Acquire) > seq {
            let src = &q.blocks[seq % q.blocks.len()];
            for (out, input) in block.iter_mut().zip(src) {
                for (dst, v) in out.iter_mut().zip(input) {
                    *dst = f32::from_bits(v.load(Relaxed));
                }
            }
        }
        // Advance even on underrun to preserve transport alignment.
        q.consumed.store(seq + 1, Release);
        block
    }
}
#[test]
fn exact_loop_and_eof() -> Result<()> {
    let x = Pcm::new(vec![0., 1., 2., 3., 4., 5.]).stored()?;
    let r = Reader::new(x.clone(), 2, 48000, 1, 3, false)?;
    let y = r.next();
    assert_eq!(&y[0][..3], &[2., 4., 0.]);
    assert_eq!(&y[1][..3], &[3., 5., 0.]);
    assert_eq!(r.next(), [[0.; Q]; 2]);
    let r = Reader::new(x, 2, 48000, 1, 3, true)?;
    assert_eq!(r.next()[1][Q - 1], 5.);
    assert_eq!(r.next()[0][0], 2.);
    Ok(())
}
