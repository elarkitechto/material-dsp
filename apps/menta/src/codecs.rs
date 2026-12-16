//! FLAC writing and gapless FLAC/MP3 decoding without external processes.
use crate::{
    audio::{Audio, Export},
    dsp,
};
use anyhow::{Context, Result, ensure};
use libflac_sys as fl;
use std::{fs::File, io::Read, path::Path};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{CODEC_TYPE_FLAC, CODEC_TYPE_MP3, DecoderOptions},
    errors::Error,
    formats::FormatOptions,
    io::MediaSourceStream,
    meta::{Metadata, StandardTagKey as Key},
    probe::Hint,
};

fn tags(m: Metadata<'_>, a: &mut Audio) {
    if let Some(rev) = m.current() {
        for t in rev.tags() {
            let name = match t.std_key {
                Some(Key::TrackTitle) => "title",
                Some(Key::Artist) => "artist",
                Some(Key::Album) => "album",
                Some(Key::Genre) => "genre",
                Some(Key::Comment) => "comment",
                Some(Key::Date) => "date",
                Some(Key::TrackNumber) => "track",
                Some(Key::Copyright) => "copyright",
                Some(Key::Composer) => "composer",
                _ => continue,
            };
            if !a.tags.iter().any(|(key, _)| key == name) {
                a.tags.push((name.into(), t.value.to_string()));
            }
        }
    }
}

pub fn read(path: &Path) -> Result<Option<Audio>> {
    decode(path, true)
}
pub(super) fn decode(path: &Path, parallel_md5: bool) -> Result<Option<Audio>> {
    use std::io::Seek;
    let mut f = File::open(path)?;
    let mut header = [0; 4];
    if f.read(&mut header)? < 4
        || !(&header == b"fLaC"
            || &header[..3] == b"ID3"
            || (header[0] == 255 && header[1] & 0xe0 == 0xe0))
    {
        return Ok(None);
    }
    f.rewind()?;
    let stream = MediaSourceStream::new(Box::new(f), Default::default());
    let mut probe = symphonia::default::get_probe().format(
        &Hint::new(),
        stream,
        &FormatOptions {
            enable_gapless: true,
            ..Default::default()
        },
        &Default::default(),
    )?;
    let mut a = Audio::default();
    if let Some(m) = probe.metadata.get() {
        tags(m, &mut a);
    }
    let mut demux = probe.format;
    tags(demux.metadata(), &mut a);
    let track = demux.default_track().context("Missing audio track")?;
    let id = track.id;
    let params = &track.codec_params;
    a.format = match params.codec {
        CODEC_TYPE_FLAC => "flac",
        CODEC_TYPE_MP3 => "mp3",
        _ => return Ok(None),
    }
    .into();
    use symphonia::core::codecs::VerificationCheck;
    let mut verifier = match (&params.verification_check, params.bits_per_sample) {
        (Some(VerificationCheck::Md5(sum)), Some(bits @ (16 | 24)))
            if parallel_md5
                && params.codec == CODEC_TYPE_FLAC
                && params.n_frames.unwrap_or(0) > 131072 =>
        {
            // Fall back to in-decoder validation if a helper thread cannot start.
            crate::flac::Verifier::new(*sum, bits).ok()
        }
        _ => None,
    };
    let expected = params.n_frames;
    let mut decoder = symphonia::default::get_codecs().make(
        params,
        &DecoderOptions {
            verify: verifier.is_none(),
        },
    )?;
    let mut x = Vec::new();
    let mut scratch: Option<SampleBuffer<f32>> = None;
    loop {
        let p = match demux.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.into()),
        };
        if p.track_id() != id {
            continue;
        }
        let audio = decoder.decode(&p)?;
        let spec = *audio.spec();
        let ch = spec.channels.count();
        ensure!(
            matches!(ch, 1 | 2)
                && spec.rate > 0
                && (a.ch == 0 || (a.ch == ch && a.sr == spec.rate)),
            "Unsupported channel layout or rate change"
        );
        a.ch = ch;
        a.sr = spec.rate;
        if scratch
            .as_ref()
            .is_none_or(|b| b.capacity() < audio.frames() * ch)
        {
            scratch = Some(SampleBuffer::new(audio.capacity() as u64, spec));
        }
        let b = scratch.as_mut().unwrap();
        b.copy_interleaved_ref(audio);
        x.extend_from_slice(b.samples());
        crate::progress::report(x.len() / ch, expected.unwrap_or(0) as usize)?;
        if let Some(v) = &mut verifier {
            v.feed(b.samples())?;
        }
    }
    ensure!(
        !x.is_empty() && x.iter().all(|v| v.is_finite()),
        "Invalid decoded audio"
    );
    ensure!(
        decoder.finalize().verify_ok != Some(false),
        "FLAC checksum mismatch"
    );
    if let Some(v) = verifier {
        v.finish()?;
    }
    a.x = crate::pcm::Pcm::new(x);
    if a.format == "flac"
        && let Some(n) = expected
    {
        ensure!(n == 0 || n == a.len() as u64, "Incomplete FLAC");
    }
    Ok(Some(a))
}

struct Encoder(*mut fl::FLAC__StreamEncoder);
impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe { fl::FLAC__stream_encoder_delete(self.0) }
    }
}
struct Comments(*mut fl::FLAC__StreamMetadata);
impl Drop for Comments {
    fn drop(&mut self) {
        unsafe { fl::FLAC__metadata_object_delete(self.0) }
    }
}

pub fn write_flac(path: &Path, a: &Audio, opt: &Export, rate: u32) -> Result<()> {
    encode_flac(
        path,
        a,
        opt,
        rate,
        4,
        a.len() > 131072 && std::thread::available_parallelism().is_ok_and(|n| n.get() >= 4),
    )
}
fn encode_flac(
    path: &Path,
    a: &Audio,
    opt: &Export,
    rate: u32,
    level: u32,
    parallel: bool,
) -> Result<()> {
    let name = std::ffi::CString::new(path.to_str().context("Expected UTF-8 FLAC path")?)?;
    let bits = if opt.bits == 16 { 16 } else { 24 };
    ensure!(
        matches!(a.ch, 1 | 2) && rate > 0 && a.sr > 0,
        "Invalid FLAC layout"
    );
    // Comments must outlive encoder finalization, including early exits.
    let mut comments = unsafe {
        let p = fl::FLAC__metadata_object_new(fl::FLAC__METADATA_TYPE_VORBIS_COMMENT);
        ensure!(!p.is_null(), "FLAC metadata allocation failed");
        Comments(p)
    };
    let encoder = unsafe {
        let p = fl::FLAC__stream_encoder_new();
        ensure!(!p.is_null(), "FLAC allocation failed");
        Encoder(p)
    };
    let e = encoder.0;
    // Each entry is copied by libFLAC. The encoder borrows the metadata block until finish.
    unsafe {
        for (key, value) in &a.tags {
            let key = if key == "track" { "TRACKNUMBER" } else { key };
            let mut v = format!("{}={value}", key.to_ascii_uppercase()).into_bytes();
            let field = fl::FLAC__StreamMetadata_VorbisComment_Entry {
                length: v.len().try_into()?,
                entry: v.as_mut_ptr(),
            };
            ensure!(
                fl::FLAC__metadata_object_vorbiscomment_append_comment(comments.0, field, 1) != 0,
                "Invalid FLAC metadata"
            );
        }
        ensure!(
            fl::FLAC__stream_encoder_set_channels(e, a.ch as u32) != 0
                && fl::FLAC__stream_encoder_set_bits_per_sample(e, bits) != 0
                && fl::FLAC__stream_encoder_set_sample_rate(e, rate) != 0
                && fl::FLAC__stream_encoder_set_compression_level(e, level) != 0
                && fl::FLAC__stream_encoder_set_metadata(e, &mut comments.0, 1) != 0,
            "Invalid FLAC parameters"
        );
        ensure!(
            fl::FLAC__stream_encoder_init_file(e, name.as_ptr(), None, std::ptr::null_mut())
                == fl::FLAC__STREAM_ENCODER_INIT_STATUS_OK,
            "Cannot initialize FLAC output"
        );
    }
    let submit = |pcm: &[i32]| -> Result<()> {
        let frames = u32::try_from(pcm.len() / a.ch)?;
        ensure!(
            unsafe { fl::FLAC__stream_encoder_process_interleaved(e, pcm.as_ptr(), frames) } != 0,
            "FLAC write failed"
        );
        Ok(())
    };
    let mut q = dsp::Quantizer::new(bits, opt.dither);
    let mut prepare = |pcm: &mut Vec<i32>, block: &[f32]| {
        pcm.clear();
        pcm.extend(block.iter().map(|&x| q.sample(x) >> (32 - bits)));
    };
    if parallel {
        // A single producer preserves resampler state and the dither sequence.
        // libFLAC and its metadata stay on this thread, even on write failure.
        std::thread::scope(|scope| -> Result<()> {
            let (send, receive) = std::sync::mpsc::sync_channel::<Vec<i32>>(3);
            let (recycle, free) = std::sync::mpsc::sync_channel(4);
            let worker = std::thread::Builder::new()
                .name("Menta FLAC PCM".into())
                .spawn_scoped(scope, move || {
                    a.x.deliver(a.ch, a.sr, rate, |block| {
                        let mut pcm = free.try_recv().unwrap_or_else(|_| Vec::with_capacity(8192));
                        prepare(&mut pcm, block);
                        send.send(pcm)?;
                        Ok(())
                    })
                })?;
            for pcm in receive {
                submit(&pcm)?;
                let _ = recycle.try_send(pcm);
            }
            worker
                .join()
                .map_err(|_| anyhow::anyhow!("FLAC preparation failed"))?
        })?;
    } else {
        let mut pcm = Vec::new();
        a.x.deliver(a.ch, a.sr, rate, |block| {
            prepare(&mut pcm, block);
            submit(&pcm)
        })?;
    }
    ensure!(
        unsafe { fl::FLAC__stream_encoder_finish(e) } != 0,
        "FLAC finalization failed"
    );
    Ok(())
}

