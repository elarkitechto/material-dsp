//! Native RIFF/RF64 PCM and metadata.
use crate::audio::Audio;
use anyhow::{Result, ensure};
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};
fn word(b: &[u8]) -> u32 {
    u32::from_le_bytes(b[..4].try_into().unwrap())
}
pub fn load(path: &Path, a: &mut Audio) -> Result<()> {
    load_chunks(path, a, false)
}
fn load_chunks(path: &Path, a: &mut Audio, include_info: bool) -> Result<()> {
    let mut f = File::open(path)?;
    let mut h = [0; 12];
    f.read_exact(&mut h)?;
    if &h[8..] != b"WAVE" {
        return Ok(());
    }
    let len = f.metadata()?.len();
    let mut labels = HashMap::new();
    let mut durations = HashMap::new();
    let mut notes = HashMap::new();
    let mut tracks = std::collections::HashSet::new();
    let mut cues = vec![];
    let mut data_size = 0;
    let mut budget = 16 * 1024 * 1024;
    while f.stream_position()? + 8 <= len {
        let mut h = [0; 8];
        f.read_exact(&mut h)?;
        let id = &h[..4];
        let mut size = word(&h[4..]) as u64;
        if id == b"data" && size == u32::MAX as u64 && data_size > 0 {
            size = data_size;
        }
        let next = f.stream_position()? + size + (size & 1);
        if next > len + 1 {
            break;
        }
        if matches!(
            id,
            b"bext" | b"iXML" | b"axml" | b"cue " | b"LIST" | b"ds64"
        ) && size <= budget
        {
            budget -= size;
            let mut v = vec![0; size as usize];
            f.read_exact(&mut v)?;
            match id {
                b"ds64" if v.len() >= 16 => {
                    data_size = u64::from_le_bytes(v[8..16].try_into().unwrap())
                }
                b"cue " if v.len() >= 4 => {
                    for c in v[4..].chunks_exact(24).take(word(&v) as usize) {
                        cues.push((word(c), word(&c[20..]) as usize));
                    }
                }
                b"LIST" if include_info && v.starts_with(b"INFO") => info_tags(&v[4..], a),
                b"LIST" if v.starts_with(b"adtl") => {
                    let mut d = &v[4..];
                    while d.len() >= 8 {
                        let n = word(&d[4..]) as usize;
                        if d.len() < 8 + n {
                            break;
                        }
                        if n >= 4 {
                            let id = word(&d[8..]);
                            match &d[..4] {
                                b"ltxt" if n >= 20 => {
                                    durations.insert(id, word(&d[12..]) as usize);
                                }
                                b"note" => {
                                    notes.insert(
                                        id,
                                        String::from_utf8_lossy(&d[12..8 + n])
                                            .trim_end_matches('\0')
                                            .to_string(),
                                    );
                                }
                                b"mCDT" => {
                                    tracks.insert(id);
                                }
                                _ => {}
                            }
                        }
                        if &d[..4] == b"labl" && n >= 4 {
                            labels.insert(
                                word(&d[8..]),
                                String::from_utf8_lossy(&d[12..8 + n])
                                    .trim_end_matches('\0')
                                    .to_owned(),
                            );
                        }
                        d = d.get(8 + n + (n & 1)..).unwrap_or_default();
                    }
                }
                b"bext" | b"iXML" | b"axml" => a.extra.push((id.try_into().unwrap(), v)),
                _ => {}
            }
        }
        f.seek(SeekFrom::Start(next))?;
    }
    for (id, i) in cues {
        if i <= a.len() {
            a.marks.push(crate::audio::Marker {
                start: i,
                name: labels.remove(&id).unwrap_or_else(|| format!("Marker {id}")),
                duration: durations.remove(&id).unwrap_or(0).min(a.len() - i),
                description: notes.remove(&id).unwrap_or_default(),
                cd: tracks.contains(&id),
            });
        }
    }
    Ok(())
}
fn chunk(w: &mut impl Write, id: &[u8; 4], data: &[u8]) -> Result<()> {
    w.write_all(id)?;
    w.write_all(&(data.len() as u32).to_le_bytes())?;
    w.write_all(data)?;
    if data.len() % 2 == 1 {
        w.write_all(&[0])?;
    }
    Ok(())
}
pub fn append(f: &mut File, a: &Audio, rate: u32) -> Result<()> {
    if a.marks.is_empty() && a.extra.is_empty() {
        return Ok(());
    }
    let mut id = [0; 4];
    f.rewind()?;
    f.read_exact(&mut id)?;
    f.seek(SeekFrom::End(0))?;
    for (id, bytes) in &a.extra {
        chunk(f, id, bytes)?;
    }
    if !a.marks.is_empty() {
        let mut cues = (a.marks.len() as u32).to_le_bytes().to_vec();
        let mut adtl = b"adtl".to_vec();
        for (i, m) in a.marks.iter().enumerate() {
            let pos = &m.start;
            let name = &m.name;
            let offset = (*pos as f64 * rate as f64 / a.sr as f64).round();
            ensure!(offset <= u32::MAX as f64, "Marker beyond RIFF limit");
            let id = (i as u32 + 1).to_le_bytes();
            let p = (offset as u32).to_le_bytes();
            cues.extend(id);
            cues.extend(p);
            cues.extend(b"data");
            cues.extend([0; 8]);
            cues.extend(p);
            let mut v = id.to_vec();
            v.extend(name.as_bytes());
            v.push(0);
            chunk(&mut adtl, b"labl", &v)?;
            if m.duration > 0 {
                let mut v = id.to_vec();
                let duration =
                    ((m.start + m.duration) as f64 * rate as f64 / a.sr as f64).round() - offset;
                ensure!(
                    duration <= u32::MAX as f64,
                    "Marker duration beyond RIFF limit"
                );
                v.extend((duration as u32).to_le_bytes());
                v.extend(b"rgn ");
                v.extend([0; 8]);
                chunk(&mut adtl, b"ltxt", &v)?;
            }
            if !m.description.is_empty() {
                let mut v = id.to_vec();
                v.extend(m.description.as_bytes());
                v.push(0);
                chunk(&mut adtl, b"note", &v)?;
            }
            // Private CD track designation. Other readers still see an ordinary WAV cue.
            if m.cd {
                chunk(&mut adtl, b"mCDT", &id)?;
            }
        }
        chunk(f, b"cue ", &cues)?;
        chunk(f, b"LIST", &adtl)?;
    }
    let len = f.stream_position()? - 8;
    if &id == b"RF64" {
        f.seek(SeekFrom::Start(20))?;
        f.write_all(&len.to_le_bytes())?;
    } else {
        ensure!(len <= u32::MAX as u64, "RIFF size overflow");
        f.seek(SeekFrom::Start(4))?;
        f.write_all(&(len as u32).to_le_bytes())?;
    }
    Ok(())
}

const INFO: [(&[u8; 4], &str); 9] = [
    (b"INAM", "title"),
    (b"IART", "artist"),
    (b"IPRD", "album"),
    (b"IGNR", "genre"),
    (b"ICMT", "comment"),
    (b"ICRD", "date"),
    (b"ITRK", "track"),
    (b"ICOP", "copyright"),
    (b"IMUS", "composer"),
];

fn info_tags(data: &[u8], a: &mut Audio) {
    let mut d = data;
    while d.len() >= 8 {
        let n = word(&d[4..]) as usize;
        let Some(value) = d.get(8..8 + n) else { break };
        if let Some((_, key)) = INFO.iter().find(|(id, _)| &d[..4] == *id) {
            a.tags.push((
                key.to_string(),
                String::from_utf8_lossy(value).trim_end_matches('\0').into(),
            ));
        }
        d = d.get(8 + n + (n & 1)..).unwrap_or_default();
    }
}

pub fn write(f: &mut File, a: &Audio, o: &crate::audio::Export, rate: u32) -> Result<()> {
    use crate::dsp;
    ensure!(
        matches!(a.ch, 1 | 2) && a.sr > 0 && rate > 0 && rate <= 768000,
        "Invalid WAV layout"
    );
    let float = o.bits == 33;
    let bits = match o.bits {
        8 | 16 | 24 | 32 => o.bits,
        33 => 32,
        _ => 24,
    };
    let width = bits as usize / 8;
    let align = width * a.ch;
    let frames = ((a.len() as f64 * rate as f64 / a.sr as f64).round() as u64).max(1);
    let size = frames
        .checked_mul(align as u64)
        .ok_or_else(|| anyhow::anyhow!("WAV too large"))?;
    let mut info = b"INFO".to_vec();
    for (key, value) in &a.tags {
        if let Some((id, _)) = INFO.iter().find(|(_, name)| name == key) {
            let mut text = value.as_bytes().to_vec();
            text.push(0);
            chunk(&mut info, id, &text)?;
        }
    }
    let rf = o.rf64 || size + info.len() as u64 + 1024 > u32::MAX as u64;
    f.write_all(if rf { b"RF64" } else { b"RIFF" })?;
    f.write_all(&u32::MAX.to_le_bytes())?;
    f.write_all(b"WAVE")?;
    if rf {
        let mut ds = vec![0; 8];
        ds.extend(size.to_le_bytes());
        ds.extend(frames.to_le_bytes());
        ds.extend([0; 4]);
        chunk(f, b"ds64", &ds)?;
    }
    let mut fmt = Vec::new();
    fmt.extend((if float { 3u16 } else { 1 }).to_le_bytes());
    fmt.extend((a.ch as u16).to_le_bytes());
    fmt.extend(rate.to_le_bytes());
    fmt.extend((rate * align as u32).to_le_bytes());
    fmt.extend((align as u16).to_le_bytes());
    fmt.extend((bits as u16).to_le_bytes());
    if float {
        fmt.extend([0; 2]);
    }
    chunk(f, b"fmt ", &fmt)?;
    if float {
        chunk(
            f,
            b"fact",
            &(frames.min(u32::MAX as u64) as u32).to_le_bytes(),
        )?;
    }
    if info.len() > 4 {
        chunk(f, b"LIST", &info)?;
    }
    f.write_all(b"data")?;
    f.write_all(&(if rf { u32::MAX } else { size as u32 }).to_le_bytes())?;
    let start = f.stream_position()?;
    let mut q = dsp::Quantizer::new(bits, o.dither);
    let mut bytes = Vec::with_capacity(32768);
    let mut out = std::io::BufWriter::with_capacity(131072, &mut *f);
    a.x.deliver(a.ch, a.sr, rate, |block| {
        bytes.clear();
        match o.bits {
            33 => bytes.extend(block.iter().flat_map(|x| x.to_le_bytes())),
            8 => bytes.extend(block.iter().map(|&x| q.sample(x).to_le_bytes()[3] ^ 128)),
            16 => bytes.extend(
                block
                    .iter()
                    .flat_map(|&x| ((q.sample(x) >> 16) as i16).to_le_bytes()),
            ),
            32 => bytes.extend(block.iter().flat_map(|&x| q.sample(x).to_le_bytes())),
            _ => {
                for &x in block {
                    bytes.extend_from_slice(&q.sample(x).to_le_bytes()[1..]);
                }
            }
        }
        out.write_all(&bytes)?;
        Ok(())
    })?;
    out.flush()?;
    drop(out);
    ensure!(
        f.stream_position()? - start == size,
        "Unexpected WAV length"
    );
    if size & 1 != 0 {
        f.write_all(&[0])?;
    }
    let len = f.stream_position()? - 8;
    if rf {
        f.seek(SeekFrom::Start(20))?;
        f.write_all(&len.to_le_bytes())?;
    } else {
        f.seek(SeekFrom::Start(4))?;
        f.write_all(&(len as u32).to_le_bytes())?;
    }
    append(f, a, rate)
}

pub fn read(path: &Path) -> Result<Option<Audio>> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let mut h = [0; 12];
    if len < 12 {
        return Ok(None);
    }
    f.read_exact(&mut h)?;
    if &h[..4] == b"FORM" {
        return crate::aiff::read(path);
    }
    if !matches!(&h[..4], b"RIFF" | b"RF64") || &h[8..] != b"WAVE" {
        return Ok(None);
    }
    let mut ds = None;
    let mut fmt = None;
    let mut data = None;
    while f.stream_position()? + 8 <= len {
        f.read_exact(&mut h[..8])?;
        let pos = f.stream_position()?;
        let mut n = word(&h[4..]) as u64;
        if &h[..4] == b"data" && n == u32::MAX as u64 {
            let Some(size) = ds else { return Ok(None) };
            n = size;
        }
        ensure!(n <= len - pos, "Truncated WAV chunk");
        match &h[..4] {
            b"ds64" if n >= 28 => {
                let mut d = [0; 16];
                f.read_exact(&mut d)?;
                ds = Some(u64::from_le_bytes(d[8..].try_into().unwrap()));
            }
            b"fmt " if n >= 16 => {
                let mut b = [0; 40];
                f.read_exact(&mut b[..n.min(40) as usize])?;
                let mut code = u16::from_le_bytes([b[0], b[1]]);
                if code == 65534 {
                    if n < 40 || b[26..40] != [0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113] {
                        return Ok(None);
                    }
                    code = u16::from_le_bytes([b[24], b[25]]);
                }
                fmt = Some((
                    code,
                    u16::from_le_bytes([b[2], b[3]]) as usize,
                    word(&b[4..]),
                    u16::from_le_bytes([b[12], b[13]]) as usize,
                    u16::from_le_bytes([b[14], b[15]]),
                ));
            }
            b"data" => {
                if data.is_some() {
                    return Ok(None);
                }
                data = Some((pos, n));
            }
            b"id3 " | b"ID3 " => return Ok(None),
            _ => {}
        }
        f.seek(SeekFrom::Start(pos + n + (n & 1)))?;
    }
    let (Some((code, ch, sr, align, bits)), Some((pos, size))) = (fmt, data) else {
        return Ok(None);
    };
    let format = match (code, bits) {
        (1, 8) => "pcm_u8",
        (1, 16) => "pcm_s16le",
        (1, 24) => "pcm_s24le",
        (1, 32) => "pcm_s32le",
        (3, 32) => "pcm_f32le",
        (3, 64) => "pcm_f64le",
        _ => return Ok(None),
    };
    let width = bits as usize / 8;
    ensure!(
        matches!(ch, 1 | 2)
            && sr > 0
            && sr <= 768000
            && align == width * ch
            && size > 0
            && size % align as u64 == 0,
        "Invalid WAV layout"
    );
    f.seek(SeekFrom::Start(pos))?;
    let mut samples = Vec::new();
    let mut pcm = crate::pcm::Writer::interleaved(ch)?;
    let mut buf = vec![0; 16384 * width];
    let mut left = size;
    while left > 0 {
        crate::progress::report((size - left) as usize, size as usize)?;
        let n = left.min(buf.len() as u64) as usize;
        f.read_exact(&mut buf[..n])?;
        let b = &buf[..n];
        match (code, bits) {
            (1, 8) => samples.extend(b.iter().map(|x| (*x as f32 - 128.) / 128.)),
            (1, 16) => samples.extend(
                b.chunks_exact(2)
                    .map(|v| i16::from_le_bytes(v.try_into().unwrap()) as f32 / 32768.),
            ),
            (1, 24) => samples.extend(
                b.chunks_exact(3)
                    .map(|v| i32::from_le_bytes([0, v[0], v[1], v[2]]) as f32 / 2147483648.),
            ),
            (1, 32) => samples.extend(
                b.chunks_exact(4)
                    .map(|v| i32::from_le_bytes(v.try_into().unwrap()) as f32 / 2147483648.),
            ),
            (3, 32) => samples.extend(
                b.chunks_exact(4)
                    .map(|v| f32::from_le_bytes(v.try_into().unwrap())),
            ),
            (3, 64) => samples.extend(
                b.chunks_exact(8)
                    .map(|v| f64::from_le_bytes(v.try_into().unwrap()) as f32),
            ),
            _ => unreachable!(),
        }
        pcm.append(&samples)?; samples.clear();
        left -= n as u64;
    }
    let mut a = Audio {
        sr,
        ch,
        format: format.into(),
        x: pcm.finish()?,
        ..Default::default()
    };
    load_chunks(path, &mut a, true)?;
    Ok(Some(a))
}
