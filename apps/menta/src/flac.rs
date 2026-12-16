//! Overlap FLAC integrity checking with decoding. Only 16/24-bit signed PCM
//! round-trips exactly through f32. Other depths keep the decoder's validator.
use anyhow::{Context, Result, ensure};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use symphonia::core::{checksum::Md5, io::Monitor};

pub struct Verifier {
    expected: [u8; 16],
    bits: u32,
    bytes: Vec<u8>,
    send: SyncSender<Vec<u8>>,
    free: Receiver<Vec<u8>>,
    worker: std::thread::JoinHandle<[u8; 16]>,
}
impl Verifier {
    pub fn new(expected: [u8; 16], bits: u32) -> Result<Self> {
        let (send, rx) = sync_channel::<Vec<u8>>(2);
        let (recycle, free) = sync_channel(3);
        let worker = std::thread::Builder::new()
            .name("Menta FLAC MD5".into())
            .spawn(move || {
                let mut md5 = Md5::default();
                for mut block in rx {
                    md5.process_buf_bytes(&block);
                    block.clear();
                    let _ = recycle.try_send(block);
                }
                md5.md5()
            })?;
        Ok(Self {
            expected,
            bits,
            send,
            free,
            worker,
            bytes: Vec::with_capacity(131072),
        })
    }
    pub fn feed(&mut self, samples: &[f32]) -> Result<()> {
        if self.bits == 16 {
            self.bytes.extend(
                samples
                    .iter()
                    .flat_map(|x| ((*x * 32768.) as i16).to_le_bytes()),
            );
        } else {
            for x in samples {
                self.bytes
                    .extend_from_slice(&((*x * 8388608.) as i32).to_le_bytes()[..3]);
            }
        }
        if self.bytes.len() >= 98304 {
            let next = self
                .free
                .try_recv()
                .unwrap_or_else(|_| Vec::with_capacity(131072));
            self.send.send(std::mem::replace(&mut self.bytes, next))?;
        }
        Ok(())
    }
    pub fn finish(self) -> Result<()> {
        self.send.send(self.bytes)?;
        drop(self.send);
        let actual = self.worker.join().ok().context("FLAC validator stopped")?;
        ensure!(actual == self.expected, "FLAC checksum mismatch");
        Ok(())
    }
}

