//! One independent LAME handle per export. No shared encoder state.
use crate::{
    audio::{Audio, Export},
};
use anyhow::{Context, Result, ensure};
use id3::{Tag, TagLike, Version};
use libloading::Library;
use std::{
    ffi::c_void,
    fs::File,
    io::{Seek, SeekFrom, Write},
    path::PathBuf,
};

type Handle = *mut c_void;
type Set = unsafe extern "C" fn(Handle, i32) -> i32;
struct Session(Handle, unsafe extern "C" fn(Handle) -> i32);
impl Drop for Session {
    fn drop(&mut self) {
        // The library outlives the session. Only a successful init constructs it.
        unsafe {
            (self.1)(self.0);
        }
    }
}

fn library_path() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "libmp3lame.dll"
    } else if cfg!(target_os = "macos") {
        "libmp3lame.dylib"
    } else {
        "libmp3lame.so.0"
    };
    if cfg!(all(any(test, debug_assertions), windows)) {
        return Some(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("vendor/lame")
                .join(name),
        );
    }
    #[cfg(all(test, target_os = "macos"))]
    if let Some(path) = std::env::var_os("MENTA_TEST_LAME") {
        return Some(path.into());
    }
    let beside = std::env::current_exe().ok()?.with_file_name(name);
    #[cfg(target_os = "macos")]
    if beside.parent()?.file_name()? == "MacOS" {
        return Some(beside.parent()?.parent()?.join("Frameworks").join(name));
    }
    #[cfg(target_os = "macos")]
    if !beside.is_file() {
        // Finder no hereda el PATH de la terminal. Usar el prefijo de Apple Silicon.
        return Some(PathBuf::from("/opt/homebrew/opt/lame/lib").join(name));
    }
    #[cfg(windows)]
    if !beside.exists() {
        let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
        return local
            .is_absolute()
            .then(|| local.join("Menta/bin").join(name));
    }
    Some(beside)
}

pub(crate) fn metadata(a: &Audio, file: &mut impl Write) -> Result<()> {
    let mut tag = Tag::new();
    for (key, value) in &a.tags {
        let frame = match key.as_str() {
            "title" => "TIT2",
            "artist" => "TPE1",
            "album" => "TALB",
            "genre" => "TCON",
            "date" => "TDRC",
            "track" => "TRCK",
            "copyright" => "TCOP",
            "composer" => "TCOM",
            "comment" => {
                tag.add_frame(id3::frame::Comment {
                    lang: "eng".into(),
                    description: String::new(),
                    text: value.clone(),
                });
                continue;
            }
            _ => continue,
        };
        tag.set_text(frame, value);
    }
    if tag.frames().next().is_some() {
        tag.write_to(file, Version::Id3v24)?;
    }
    Ok(())
}

// false means no bytes written, caller can use the compatibility encoder.
pub fn encode(a: &Audio, opt: &Export, rate: u32, file: &mut File) -> Result<bool> {
    if !matches!(rate, 32000 | 44100 | 48000)
        || !matches!(a.ch, 1 | 2)
        || (opt.vbr && opt.quality > 9)
        || (!opt.vbr && !matches!(opt.kbps, 64 | 96 | 128 | 160 | 192 | 224 | 256 | 320))
    {
        return Ok(false);
    }
    let Some(path) = library_path() else {
        return Ok(false);
    };
    // Hold the Windows file open without write/delete sharing while checking and loading.
    #[cfg(windows)]
    let _verified = {
        use sha2::{Digest, Sha256};
        use std::os::windows::fs::OpenOptionsExt;
        let Ok(mut dll) = File::options().read(true).share_mode(1).open(&path) else {
            return Ok(false);
        };
        let mut hash = Sha256::new();
        if dll.metadata()?.len() != 486400
            || std::io::copy(&mut dll, &mut hash).is_err()
            || format!("{:X}", hash.finalize())
                != "330D2027F8E15150FAFEFAB564BF583A347BF15BB5211638AFA173881413A354"
        {
            return Ok(false);
        }
        dll
    };
    // Load only by absolute path, never via PATH or CWD.
    let Ok(lib) = (unsafe { Library::new(path) }) else {
        return Ok(false);
    };
    // Signatures follow lame.h (C ABI). Resolve all symbols before touching the file.
    macro_rules! api {
        ($name:ident,$ty:ty) => {{
            let Ok(f) = (unsafe { lib.get::<$ty>(stringify!($name).as_bytes()) }) else {
                return Ok(false);
            };
            *f
        }};
    }
    let init = api!(lame_init, unsafe extern "C" fn() -> Handle);
    let close = api!(lame_close, unsafe extern "C" fn(Handle) -> i32);
    let channels = api!(lame_set_num_channels, Set);
    let input = api!(lame_set_in_samplerate, Set);
    let output = api!(lame_set_out_samplerate, Set);
    let bitrate = api!(lame_set_brate, Set);
    let vbr = api!(lame_set_VBR, Set);
    let quality = api!(
        lame_set_VBR_quality,
        unsafe extern "C" fn(Handle, f32) -> i32
    );
    let xing = api!(lame_set_bWriteVbrTag, Set);
    let auto_id3 = api!(
        lame_set_write_id3tag_automatic,
        unsafe extern "C" fn(Handle, i32)
    );
    let params = api!(lame_init_params, unsafe extern "C" fn(Handle) -> i32);
    let stereo = api!(
        lame_encode_buffer_interleaved_ieee_float,
        unsafe extern "C" fn(Handle, *const f32, i32, *mut u8, i32) -> i32
    );
    let mono = api!(
        lame_encode_buffer_ieee_float,
        unsafe extern "C" fn(Handle, *const f32, *const f32, i32, *mut u8, i32) -> i32
    );
    let flush = api!(
        lame_encode_flush,
        unsafe extern "C" fn(Handle, *mut u8, i32) -> i32
    );
    let tag = api!(
        lame_get_lametag_frame,
        unsafe extern "C" fn(Handle, *mut u8, usize) -> usize
    );
    let h = unsafe { init() };
    ensure!(!h.is_null(), "LAME initialization failed");
    let _session = Session(h, close);
    // MPEG-1, explicit output rate, default algorithm quality. vbr_mtrh = 4.
    unsafe {
        auto_id3(h, 0);
        ensure!(
            channels(h, a.ch as i32) == 0
                && input(h, rate as i32) == 0
                && output(h, rate as i32) == 0
                && xing(h, 1) == 0,
            "Invalid MP3 format"
        );
        let ok = if opt.vbr {
            vbr(h, 4) == 0 && quality(h, opt.quality as f32) == 0
        } else {
            vbr(h, 0) == 0 && bitrate(h, opt.kbps as i32) == 0
        };
        ensure!(ok && params(h) == 0, "Invalid MP3 settings");
    }
    metadata(a, file)?;
    let start = file.stream_position()?;
    let mut writer = std::io::BufWriter::with_capacity(65536, &mut *file);
    let mut buf = vec![0u8; 16384];
    a.x.deliver(a.ch, a.sr, rate, |pcm| {
        for chunk in pcm.chunks(4096 * a.ch) {
            let frames = (chunk.len() / a.ch) as i32;
            // 1.25 * 4096 + 7200 bytes fit. Input and output do not alias.
            let n = unsafe {
                if a.ch == 2 {
                    stereo(
                        h,
                        chunk.as_ptr(),
                        frames,
                        buf.as_mut_ptr(),
                        buf.len() as i32,
                    )
                } else {
                    mono(
                        h,
                        chunk.as_ptr(),
                        chunk.as_ptr(),
                        frames,
                        buf.as_mut_ptr(),
                        buf.len() as i32,
                    )
                }
            };
            writer.write_all(buf.get(..n as usize).context("MP3 encode failed")?)?;
        }
        Ok(())
    })?;
    let n = unsafe { flush(h, buf.as_mut_ptr(), buf.len() as i32) };
    writer.write_all(buf.get(..n as usize).context("MP3 flush failed")?)?;
    writer.flush()?;
    drop(writer);
    let n = unsafe { tag(h, buf.as_mut_ptr(), buf.len()) };
    ensure!(
        n > 0 && n <= buf.len() && start + (n as u64) < file.stream_position()?,
        "Invalid MP3 seek header"
    );
    file.seek(SeekFrom::Start(start))?;
    file.write_all(&buf[..n])?;
    Ok(true)
}
