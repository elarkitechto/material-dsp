// WinMM output adapted from Marfil Player by Genaro Ochoa.
use std::{
    ffi::c_void,
    io, mem, ptr,
    time::{Duration, Instant},
};

const CALLBACK_THREAD: u32 = 0x0002_0000;

const WAVE_DONE: u32 = 0x03bd;
const WM_QUIT: u32 = 0x0012;
const WAVE_MAPPER: usize = u32::MAX as usize;
const HEADER_SIZE: u32 = size_of::<WaveHeader>() as u32;
// WinMM can return several completed headers in one wakeup.
const MME_QUEUE_TARGET_MS: u64 = 55;
pub const DEFAULT_MME_BUFFER: u32 = 512;

pub fn mme_queue_blocks(rate: u32, frames: usize) -> usize {
    (u64::from(rate) * MME_QUEUE_TARGET_MS)
        .div_ceil(frames as u64 * 1000)
        .clamp(3, 24) as usize
}

#[repr(C)]
struct Message {
    window: usize,
    kind: u32,
    wparam: usize,
    lparam: usize,
    time: u32,
    point: [i32; 2],
    private: u32,
}

#[repr(C)]
struct WaveCaps {
    manufacturer: u16,
    product: u16,
    version: u32,
    name: [u16; 32],
    formats: u32,
    channels: u16,
    reserved: u16,
    support: u32,
}

#[repr(C)]
struct WaveFormat {
    format: u16,
    channels: u16,
    sample_rate: u32,
    bytes_per_second: u32,
    block_align: u16,
    bits_per_sample: u16,
    extra_size: u16,
}

#[repr(C)]
struct WaveHeader {
    data: *mut i16,
    length: u32,
    recorded: u32,
    user: usize,
    flags: u32,
    loops: u32,
    next: *mut c_void,
    reserved: usize,
}

#[link(name = "winmm")]
unsafe extern "system" {

    fn waveOutGetNumDevs() -> u32;

    fn waveOutGetDevCapsW(id: usize, caps: *mut WaveCaps, size: u32) -> u32;
    fn waveOutOpen(
        handle: *mut usize,
        id: usize,
        format: *const WaveFormat,
        callback: usize,
        instance: usize,
        flags: u32,
    ) -> u32;
    fn waveOutPrepareHeader(handle: usize, header: *mut WaveHeader, size: u32) -> u32;
    fn waveOutWrite(handle: usize, header: *mut WaveHeader, size: u32) -> u32;
    fn waveOutPause(handle: usize) -> u32;
    fn waveOutRestart(handle: usize) -> u32;
    fn waveOutReset(handle: usize) -> u32;
    fn waveOutUnprepareHeader(handle: usize, header: *mut WaveHeader, size: u32) -> u32;
    fn waveOutClose(handle: usize) -> u32;
}

#[link(name = "avrt")]
unsafe extern "system" {
    fn AvSetMmThreadCharacteristicsW(task: *const u16, index: *mut u32) -> usize;
    fn AvRevertMmThreadCharacteristics(handle: usize) -> i32;
}

struct MultimediaThread(usize);

impl MultimediaThread {
    fn register() -> Self {
        let task: Vec<u16> = "Pro Audio".encode_utf16().chain(Some(0)).collect();
        let mut index = 0;
        Self(unsafe { AvSetMmThreadCharacteristicsW(task.as_ptr(), &mut index) })
    }
}

impl Drop for MultimediaThread {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { AvRevertMmThreadCharacteristics(self.0) };
        }
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn PeekMessageW(
        message: *mut Message,
        window: usize,
        first: u32,
        last: u32,
        remove: u32,
    ) -> i32;
    fn GetMessageW(message: *mut Message, window: usize, first: u32, last: u32) -> i32;
    fn PostThreadMessageW(thread: u32, kind: u32, wparam: usize, lparam: usize) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
}
fn check(result: u32, operation: &str) -> io::Result<()> {
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{operation} failed (WinMM error {result})"
        )))
    }
}

struct AudioBlock {
    header: WaveHeader,
    pcm: Box<[i16]>,
}

struct AudioOutput {
    handle: usize,
    // Each prepared header and PCM buffer must stay at a fixed address until unprepared.
    #[allow(clippy::vec_box)]
    blocks: Vec<Box<AudioBlock>>,
}

impl AudioOutput {
    fn pcm_format(rate: u32) -> WaveFormat {
        WaveFormat {
            format: 1,
            channels: 2,
            sample_rate: rate,
            bytes_per_second: rate * 4,
            block_align: 4,
            bits_per_sample: 16,
            extra_size: 0,
        }
    }

    fn open(thread: usize, device: usize, rate: u32, blocks: usize) -> io::Result<Self> {
        let format = Self::pcm_format(rate);
        let mut handle = 0;
        check(
            unsafe { waveOutOpen(&mut handle, device, &format, thread, 0, CALLBACK_THREAD) },
            "Opening the Windows MME audio output",
        )?;
        Ok(Self {
            handle,
            blocks: Vec::with_capacity(blocks),
        })
    }

    fn prepare(&mut self, frames: usize) -> io::Result<()> {
        let mut block = Box::new(AudioBlock {
            header: WaveHeader {
                data: ptr::null_mut(),
                length: (frames * 4) as u32,
                recorded: 0,
                user: 0,
                flags: 0,
                loops: 0,
                next: ptr::null_mut(),
                reserved: 0,
            },
            pcm: vec![0; frames * 2].into_boxed_slice(),
        });
        block.header.data = block.pcm.as_mut_ptr();
        check(
            unsafe { waveOutPrepareHeader(self.handle, &mut block.header, HEADER_SIZE) },
            "Preparing audio buffer",
        )?;
        self.blocks.push(block);
        Ok(())
    }

    fn write(handle: usize, block: &mut AudioBlock) -> io::Result<()> {
        check(
            unsafe { waveOutWrite(handle, &mut block.header, HEADER_SIZE) },
            "Queuing audio",
        )
    }
}

impl Drop for AudioOutput {
    fn drop(&mut self) {
        unsafe {
            waveOutReset(self.handle);
        }
        for mut block in self.blocks.drain(..) {
            let code =
                unsafe { waveOutUnprepareHeader(self.handle, &mut block.header, HEADER_SIZE) };
            if code != 0 {
                // Preserve memory still owned by the driver if cleanup fails.
                let _ = Box::leak(block);
            }
        }
        unsafe {
            waveOutClose(self.handle);
        }
    }
}

pub fn mme_supports_rate(device: usize, rate: u32) -> bool {
    const WAVE_FORMAT_QUERY: u32 = 1;
    let format = AudioOutput::pcm_format(rate);
    unsafe { waveOutOpen(ptr::null_mut(), device, &format, 0, 0, WAVE_FORMAT_QUERY) == 0 }
}

pub fn mme_devices() -> Vec<(usize, String)> {
    let mut devices = vec![(WAVE_MAPPER, "System Default".to_owned())];
    for id in 0..unsafe { waveOutGetNumDevs() } as usize {
        let mut caps: WaveCaps = unsafe { mem::zeroed() };
        if unsafe { waveOutGetDevCapsW(id, &mut caps, size_of::<WaveCaps>() as u32) } == 0 {
            let end = caps
                .name
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(caps.name.len());
            let mut name = String::from_utf16_lossy(&caps.name[..end]);
            if devices.iter().any(|(_, device)| *device == name) {
                name = format!("{name} [{}]", id + 1);
            }
            devices.push((id, name));
        }
    }
    devices
}

pub struct MmeStream {
    thread: u32,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Drop for MmeStream {
    fn drop(&mut self) {
        quit(self.thread);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub fn start_mme(
    device: usize,
    rate: u32,
    frames: usize,

    mut render: impl FnMut(&mut [i16]) + Send + 'static,
    report_late_refill: impl Fn() + Send + 'static,
) -> io::Result<MmeStream> {
    let (ready, started) = std::sync::mpsc::sync_channel(1);
    let worker = std::thread::Builder::new()
        .name("menta-mme".into())
        .spawn(move || {
            let thread = unsafe { GetCurrentThreadId() };
            let priority = MultimediaThread::register();
            let queued_blocks = mme_queue_blocks(rate, frames);
            let period = Duration::from_secs_f64(frames as f64 / f64::from(rate));
            let refill_margin = period * (queued_blocks as u32 - 1);
            let mut message: Message = unsafe { mem::zeroed() };
            unsafe {
                PeekMessageW(&mut message, 0, 0, 0, 0);
            }
            let initialized = (|| {
                let mut audio = AudioOutput::open(thread as usize, device, rate, queued_blocks)?;
                check(unsafe { waveOutPause(audio.handle) }, "Pausing MME before priming")?;
                for _ in 0..queued_blocks {
                    audio.prepare(frames)?;
                }
                for block in &mut audio.blocks {
                    // Prime the device without bursting several callbacks into the VST host.
                    block.pcm.fill(0);
                    AudioOutput::write(audio.handle, block)?;
                }
                check(unsafe { waveOutRestart(audio.handle) }, "Starting primed MME output")?;
                Ok::<_, io::Error>(audio)
            })();
            let mut audio = match initialized {
                Ok(audio) => {
                    if ready.send(Ok(thread)).is_err() {
                        return;
                    }
                    audio
                }
                Err(err) => {
                    let _ = ready.send(Err(err));
                    return;
                }
            };
            let mut last_refill = None;
            let mut longest_render = Duration::ZERO;
            let mut refills = 0u64;
            let mut late_refills = 0u64;
            loop {
                match unsafe { GetMessageW(&mut message, 0, 0, 0) } {
                    0 => break,
                    -1 => {

                        break;
                    }
                    _ => {}
                }
                if message.kind == WAVE_DONE
                    && message.wparam == audio.handle
                    && let Some(block) = audio
                        .blocks
                        .iter_mut()
                        .find(|block| ptr::eq(&block.header, message.lparam as *const WaveHeader))
                {
                    let started = Instant::now();
                    if last_refill.is_some_and(|last| started.duration_since(last) >= refill_margin) {
                        late_refills += 1;
                        report_late_refill();
                    }
                    last_refill = Some(started);
                    render(&mut block.pcm);
                    longest_render = longest_render.max(started.elapsed());
                    refills += 1;
                    if let Err(error) = AudioOutput::write(audio.handle, block) {
                        eprintln!("MME output: {error}");

                        break;
                    }
                }
            }
            println!(
                "MME: {frames} frames Ã— {queued_blocks} blocks at {rate} Hz, MMCSS {}, {refills} refills, {late_refills} above the refill margin, longest render {:.2} ms",
                if priority.0 != 0 { "active" } else { "unavailable" },
                longest_render.as_secs_f64() * 1000.0,
            );
        })?;
    match started
        .recv()
        .map_err(io::Error::other)
        .and_then(|result| result)
    {
        Ok(thread) => Ok(MmeStream {
            thread,
            worker: Some(worker),
        }),
        Err(error) => {
            let _ = worker.join();
            Err(error)
        }
    }
}

pub fn quit(thread: u32) {
    unsafe {
        PostThreadMessageW(thread, WM_QUIT, 0, 0);
    }
}
