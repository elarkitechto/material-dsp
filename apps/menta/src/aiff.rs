//! AIFF integer PCM and uncompressed AIFC. All chunk sizes exclude even-byte padding.
use crate::{
    audio::{Audio, Export, Marker},
    dsp,
};
use anyhow::{Context, Result, ensure};
use id3::TagLike;
use std::{
    fs::File,
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::Path,
};

fn u16be(b: &[u8]) -> u16 {
    u16::from_be_bytes(b[..2].try_into().unwrap())
}
fn u32be(b: &[u8]) -> u32 {
    u32::from_be_bytes(b[..4].try_into().unwrap())
}
fn chunk(w: &mut impl Write, id: &[u8; 4], v: &[u8]) -> Result<()> {
    w.write_all(id)?;
    w.write_all(&u32::try_from(v.len())?.to_be_bytes())?;
    w.write_all(v)?;
    if v.len() & 1 != 0 {
        w.write_all(&[0])?;
    }
    Ok(())
}
fn extended(rate: u32) -> [u8; 10] {
    let mut v = [0; 10];
    let exp = rate.ilog2();
    v[..2].copy_from_slice(&(16383 + exp as u16).to_be_bytes());
    v[2..].copy_from_slice(&((rate as u64) << (63 - exp)).to_be_bytes());
    v
}
fn rate(v: &[u8]) -> Result<u32> {
    let exp = u16be(v) as i32 - 16383;
    ensure!((0..=19).contains(&exp), "Invalid AIFF sample rate");
    let value = u64::from_be_bytes(v[2..10].try_into().unwrap()) as f64 * 2f64.powi(exp - 63);
    ensure!(
        (1.0..=768000.).contains(&value) && (value - value.round()).abs() < 0.001,
        "Unsupported AIFF rate"
    );
    Ok(value.round() as u32)
}

pub fn write(f: &mut File, a: &Audio, o: &Export, sr: u32) -> Result<()> {
    ensure!(
        a.sr > 0 && (1..=768000).contains(&sr) && matches!(a.ch, 1 | 2),
        "Invalid AIFF layout"
    );
    let float = o.bits == 33;
    let bits = match o.bits {
        8 | 16 | 24 | 32 => o.bits,
        33 => 32,
        _ => 24,
    };
    let frames = ((a.len() as f64 * sr as f64 / a.sr as f64).round() as u64).max(1);
    ensure!(frames <= u32::MAX as u64, "AIFF frame count overflow");
    let bytes = frames * (bits / 8) as u64 * a.ch as u64;
    ensure!(
        bytes + 64 <= u32::MAX as u64,
        "AIFF exceeds 4 GiB. Choose RF64 WAV"
    );
    f.write_all(b"FORM\0\0\0\0")?;
    f.write_all(if float { b"AIFC" } else { b"AIFF" })?;
    if float {
        chunk(f, b"FVER", &0xa2805140u32.to_be_bytes())?;
    }
    let mut comm = (a.ch as u16).to_be_bytes().to_vec();
    comm.extend((frames as u32).to_be_bytes());
    comm.extend((bits as u16).to_be_bytes());
    comm.extend(extended(sr));
    if float {
        comm.extend(b"fl32\0\0");
    }
    chunk(f, b"COMM", &comm)?;
    let mut id3 = Vec::new();
    crate::mp3::metadata(a, &mut id3)?;
    if !id3.is_empty() {
        chunk(f, b"ID3 ", &id3)?;
    }
    if !a.marks.is_empty() {
        ensure!(a.marks.len() <= i16::MAX as usize, "Too many AIFF markers");
        let mut m = (a.marks.len() as u16).to_be_bytes().to_vec();
        for (i, mark) in a.marks.iter().enumerate() {
            let pos = (mark.start as f64 * sr as f64 / a.sr as f64).round() as u64;
            ensure!(
                pos <= frames && mark.name.len() <= 255,
                "Invalid AIFF marker position or name longer than 255 bytes"
            );
            m.extend(((i + 1) as u16).to_be_bytes());
            m.extend((pos as u32).to_be_bytes());
            m.push(mark.name.len() as u8);
            m.extend(mark.name.as_bytes());
            if m.len() % 2 == 1 {
                m.push(0);
            }
        }
        chunk(f, b"MARK", &m)?;
    }
    f.write_all(b"SSND")?;
    f.write_all(&((bytes + 8) as u32).to_be_bytes())?;
    f.write_all(&[0; 8])?;
    let start = f.stream_position()?;
    let len = start + bytes + (bytes & 1) - 8;
    ensure!(len <= u32::MAX as u64, "AIFF size overflow");
    let mut out = BufWriter::with_capacity(131072, &mut *f);
    let mut q = dsp::Quantizer::new(bits, o.dither);
    let mut block = Vec::with_capacity(32768);
    a.x.deliver(a.ch, a.sr, sr, |pcm| {
        block.clear();
        if float {
            block.extend(pcm.iter().flat_map(|x| x.to_be_bytes()));
        } else {
            for &x in pcm {
                block.extend_from_slice(&q.sample(x).to_be_bytes()[..(bits / 8) as usize]);
            }
        }
        out.write_all(&block)?;
        Ok(())
    })?;
    out.flush()?;
    drop(out);
    ensure!(
        f.stream_position()? == start + bytes,
        "Incomplete AIFF output"
    );
    if bytes & 1 != 0 {
        f.write_all(&[0])?;
    }
    f.seek(SeekFrom::Start(4))?;
    f.write_all(&(len as u32).to_be_bytes())?;
    Ok(())
}

fn tags(a: &mut Audio, data: Vec<u8>) -> Result<()> {
    let tag = id3::Tag::read_from2(std::io::Cursor::new(data))?;
    for (name, frame) in [
        ("title", "TIT2"),
        ("artist", "TPE1"),
        ("album", "TALB"),
        ("genre", "TCON"),
        ("date", "TDRC"),
        ("track", "TRCK"),
        ("copyright", "TCOP"),
        ("composer", "TCOM"),
    ] {
        if let Some(v) = tag.get(frame).and_then(|v| v.content().text()) {
            a.tags.retain(|(key, _)| key != name);
            a.tags.push((name.into(), v.into()));
        }
    }
    if let Some(v) = tag.comments().next() {
        a.tags.push(("comment".into(), v.text.clone()));
    }
    Ok(())
}

pub fn read(path: &Path) -> Result<Option<Audio>> {
    let mut f = File::open(path)?;
    let mut h = [0; 12];
    f.read_exact(&mut h)?;
    let aifc = &h[8..] == b"AIFC";
    if &h[..4] != b"FORM" || (!aifc && &h[8..] != b"AIFF") {
        return Ok(None);
    }
    let end = u32be(&h[4..]) as u64 + 8;
    ensure!(end <= f.metadata()?.len(), "Truncated AIFF");
    let mut a = Audio::default();
    let mut sound = None;
    let mut frames = 0usize;
    let mut bits = 0;
    let mut float = false;
    let mut le = false;
    let mut budget = 16 * 1024 * 1024;
    while f.stream_position()? + 8 <= end {
        f.read_exact(&mut h[..8])?;
        let n = u32be(&h[4..]) as u64;
        let pos = f.stream_position()?;
        ensure!(pos + n <= end, "Invalid AIFF chunk");
        match &h[..4] {
            b"COMM" => {
                ensure!(
                    n >= if aifc { 22 } else { 18 } && frames == 0,
                    "Invalid AIFF COMM"
                );
                let mut b = [0; 22];
                f.read_exact(&mut b[..n.min(22) as usize])?;
                a.ch = u16be(&b) as usize;
                frames = u32be(&b[2..]) as usize;
                bits = u16be(&b[6..]) as usize;
                a.sr = rate(&b[8..])?;
                if aifc {
                    match &b[18..] {
                        b"NONE" | b"twos" => {}
                        b"sowt" => le = true,
                        b"fl32" | b"FL32" if bits == 32 => float = true,
                        b"fl64" | b"FL64" if bits == 64 => float = true,
                        _ => return Ok(None),
                    }
                }
                if !float && !matches!(bits, 8 | 16 | 24 | 32) {
                    return Ok(None);
                }
                ensure!(
                    matches!(a.ch, 1 | 2) && frames > 0,
                    "Unsupported AIFF layout"
                );
            }
            b"SSND" => {
                ensure!(n >= 8 && sound.is_none(), "Invalid AIFF SSND");
                let mut offset = [0; 4];
                f.read_exact(&mut offset)?;
                let skip = u32be(&offset) as u64 + 8;
                ensure!(skip <= n, "Invalid AIFF offset");
                sound = Some((pos + skip, n - skip));
            }
            id @ (b"MARK" | b"ID3 " | b"NAME" | b"AUTH" | b"ANNO" | b"(c) ") if n <= budget => {
                budget -= n;
                let mut v = vec![0; n as usize];
                f.read_exact(&mut v)?;
                if id == b"MARK" {
                    ensure!(v.len() >= 2, "Invalid AIFF markers");
                    let mut d = &v[2..];
                    for _ in 0..u16be(&v) {
                        ensure!(d.len() >= 7, "Truncated AIFF marker");
                        let size = d[6] as usize;
                        ensure!(d.len() >= 7 + size, "Truncated AIFF label");
                        a.marks.push(Marker::cue(
                            u32be(&d[2..]) as usize,
                            String::from_utf8_lossy(&d[7..7 + size]).into(),
                        ));
                        d = d.get((7 + size).next_multiple_of(2)..).unwrap_or_default();
                    }
                } else if id == b"ID3 " {
                    tags(&mut a, v)?;
                } else {
                    let key = match id {
                        b"NAME" => "title",
                        b"AUTH" => "artist",
                        b"ANNO" => "comment",
                        _ => "copyright",
                    };
                    a.tags.push((
                        key.into(),
                        String::from_utf8_lossy(&v).trim_end_matches('\0').into(),
                    ));
                }
            }
            _ => {}
        }
        f.seek(SeekFrom::Start(pos + n + (n & 1)))?;
    }
    let (pos, size) = sound.context("Missing AIFF sound data")?;
    let width = bits / 8;
    let count = frames * a.ch;
    ensure!(
        count > 0 && (count * width) as u64 <= size,
        "Incomplete AIFF samples"
    );
    a.format = if bits == 8 {
        "pcm_s8".into()
    } else {
        format!(
            "pcm_{}{}{}",
            if float { "f" } else { "s" },
            bits,
            if le { "le" } else { "be" }
        )
    };
    f.seek(SeekFrom::Start(pos))?;
    let mut x = Vec::new();
    x.try_reserve_exact(count)?;
    let mut buf = vec![0; 16384 * width];
    while x.len() < count {
        let n = (count - x.len()).min(16384) * width;
        f.read_exact(&mut buf[..n])?;
        for v in buf[..n].chunks_exact_mut(width) {
            if le {
                v.reverse();
            }
            let sample = match (float, width) {
                (true, 8) => f64::from_be_bytes(v.try_into().unwrap()) as f32,
                (true, 4) => f32::from_be_bytes(v.try_into().unwrap()),
                (_, 1) => v[0] as i8 as f32 / 128.,
                (_, 2) => i16::from_be_bytes(v.try_into().unwrap()) as f32 / 32768.,
                (_, 3) => i32::from_be_bytes([v[0], v[1], v[2], 0]) as f32 / 2147483648.,
                _ => i32::from_be_bytes(v.try_into().unwrap()) as f32 / 2147483648.,
            };
            x.push(sample);
        }
    }
    ensure!(x.iter().all(|v| v.is_finite()), "Invalid AIFF samples");
    a.marks.retain(|m| m.start <= frames);
    a.x = crate::pcm::Pcm::new(x);
    Ok(Some(a))
}
