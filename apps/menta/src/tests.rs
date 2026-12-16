use super::*;
use crate::doc::*;
use anyhow::Result;
fn audio(sr: u32, ch: usize) -> Audio {
    let x = (0..sr as usize * ch)
        .map(|i| 0.38 * (i as f32 * 0.07).sin())
        .collect();
    Audio {
        sr,
        ch,
        x: crate::pcm::Pcm::new(x),
        tags: vec![("title".into(), "Menta audio".into())],
        ..Default::default()
    }
}
#[test]
fn edits() -> Result<()> {
    let a = audio(48000, 2);
    let mut d = Doc::new("test.wav".into(), a.clone());
    d.sel = [10, 20];
    d.mask = [true, false];
    d.edit("Gain", 12., &mut None)?;
    assert_eq!(a.x[21], d.snap.a.x[21]);
    assert!(d.snap.a.x[20] > 1.);
    d.undo(false)?;
    assert_eq!(a.x, d.snap.a.x);
    d.undo(true)?;
    assert_ne!(a.x, d.snap.a.x);
    d.mask = [true; 2];
    d.edit("At start", 1.5, &mut None)?;
    assert_eq!(d.snap.a.len(), 120000);
    d.sel = [10, 15];
    d.edit("Crop", 0., &mut None)?;
    assert_eq!(d.snap.a.len(), 5);
    Ok(())
}
#[test]
fn loudness() -> Result<()> {
    let mut a = audio(48000, 2);
    let s = a.matched(-18., -1., false)?;
    assert!((s.lufs + 18.).abs() < 0.1 && db(s.tp) <= -0.99);
    let s = a.matched(-1., -3., true)?;
    assert!(db(s.tp) <= -2.99);
    Ok(())
}
#[test]
fn matrix() -> Result<()> {
    let dir = tempfile::tempdir()?;
    for (rate, ch) in [(8000, 1), (44100, 2), (48000, 2), (96000, 1), (192000, 2)] {
        let a = audio(rate, ch);
        for bits in [8, 16, 24, 32, 33] {
            let path = dir.path().join("test.wav");
            a.save(
                &path,
                &Export {
                    bits,
                    dither: false,
                    ..Default::default()
                },
                true,
            )?;
            let b = Audio::read(&path)?;
            assert_eq!((b.len(), b.sr, b.ch), (a.len(), rate, ch));
            assert!(b.tags.contains(&a.tags[0]), "{:?}", b.tags);
            let delta =
                a.x.iter()
                    .zip(b.x.iter())
                    .map(|(a, b)| (a - b).abs())
                    .fold(0f32, f32::max);
            assert!(
                delta <= 2f32.powi(2 - bits.min(24) as i32),
                "{rate} {bits} {delta}"
            );
        }
    }
    Ok(())
}
#[test]
fn delivery() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = audio(48000, 2);
    for fmt in ["wav", "flac", "mp3", "aiff"] {
        let p = dir.path().join(format!("á delivery.{fmt}"));
        let opt = Export {
            fmt: fmt.into(),
            rate: 44100,
            ..Default::default()
        };
        a.save(&p, &opt, false)?;
        assert!(a.save(&p, &opt, false).is_err());
        let b = Audio::read(&p)?;
        assert_eq!((b.sr, b.len(), b.ch), (44100, 44100, 2));
        assert!(b.stats()?.peak > 0.3);
    }
    assert_eq!(std::fs::read_dir(dir.path())?.count(), 4);
    Ok(())
}
#[test]
#[ignore = "Requires a working audio output"]
fn playback_device() -> Result<()> {
    let a = audio(48000, 2);
    let mut silent = a.clone();
    silent.gain(0.);
    let p = Player::start(silent, 0, a.len(), false, 0, &Default::default())?;
    std::thread::sleep(std::time::Duration::from_millis(350));
    assert!(p.cursor.load(std::sync::atomic::Ordering::Relaxed) > 0);
    Ok(())
}
#[test]
fn riff() -> Result<()> {
    let mut a = audio(48000, 2);
    a.extra.push((*b"iXML", b"<BWFXML/>".to_vec()));
    a.extra.push((*b"bext", vec![0; 602]));
    a.marks.push(Marker::cue(24000, "Cola á".into()));
    a.marks[0].duration = 4800;
    a.marks[0].description = "Cierre".into();
    a.marks[0].cd = true;
    let dir = tempfile::tempdir()?;
    let p = dir.path().join("markers.wav");
    a.save(
        &p,
        &Export {
            rate: 44100,
            ..Default::default()
        },
        false,
    )?;
    let b = Audio::read(&p)?;
    assert_eq!(b.extra, a.extra);
    assert_eq!(
        b.marks,
        vec![Marker {
            start: 22050,
            duration: 4410,
            description: "Cierre".into(),
            cd: true,
            name: "Cola á".into()
        }]
    );
    Ok(())
}

#[test]
fn conversion_and_vbr() -> Result<()> {
    let mut a = audio(48000, 2);
    a.marks.push(Marker::cue(24000, "A".into()));
    let converted = a.converted(Export {
        channels: 1,
        rate: 44100,
        bits: 16,
        ..Default::default()
    })?;
    assert_eq!(
        (converted.sr, converted.ch, converted.len()),
        (44100, 1, 44100)
    );
    assert_eq!(converted.marks[0].start, 22050);
    let dir = tempfile::tempdir()?;
    let opt = Export {
        fmt: "mp3".into(),
        template: "{index}_{name}_{format}".into(),
        vbr: true,
        ..Default::default()
    };
    let name = opt.filename("Cue", 4, "mp3");
    assert_eq!(name, "04_Cue_mp3.mp3");
    let path = dir.path().join(name);
    converted.save(&path, &opt, false)?;
    assert_eq!(Audio::read(&path)?.sr, 44100);
    Ok(())
}

#[test]
fn monitor_gain() -> Result<()> {
    use crate::rack::*;
    let mut proc = Processor::new(&mut Host::default(), &[], 48000, 2)?;
    let ctrl = Controls::default();
    for (input, output) in [(6., -3.), (-6., 0.), (0., 0.)] {
        ctrl.set(input, output, 0.);
        let block = proc.process([[0.1; Q]; 2], 2, &ctrl);
        assert!((block[1][Q - 1] - 0.1 * 10f32.powf((input + output) / 20.)).abs() < 1e-5);
    }
    Ok(())
}
#[test]
#[ignore]
fn windows_backends() -> Result<()> {
    let mut a = audio(48000, 2);
    a.gain(0.);
    for api in ["MME", "ASIO"] {
        let mut opt = crate::ui::Options::default();
        opt.api = api.into();
        if api == "ASIO" {
            opt.device = std::env::var("MENTA_ASIO_TEST")?;
        }
        assert!(crate::output::classes().contains(&opt.api));
        let caps = crate::output::capabilities(&opt)?;
        assert!(caps.rates.contains(&caps.default_rate));
        eprintln!("rates {:?}, buffers {:?}", caps.rates, caps.buffers);
        let count = caps.channels;
        if count >= 4 {
            opt.pair = 2;
        }
        eprintln!("api {api}, {count} channels, offset {}", opt.pair);
        let p = Player::start(a.clone(), 0, a.len(), false, 0, &opt)?;
        std::thread::sleep(std::time::Duration::from_millis(350));
        assert!(p.cursor.load(std::sync::atomic::Ordering::Relaxed) > 0);
    }
    Ok(())
}

#[test]
fn offline_pcm_matches_export() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = audio(48000, 2);
    for (fmt, bits) in [
        ("wav", 8),
        ("wav", 16),
        ("wav", 24),
        ("wav", 32),
        ("wav", 33),
        ("flac", 16),
        ("flac", 24),
    ] {
        let o = Export {
            fmt: fmt.into(),
            bits,
            rate: 44100,
            dither: false,
            ..Default::default()
        };
        let path = dir.path().join(format!("test{bits}.{fmt}"));
        a.save(&path, &o, false)?;
        let decoded = Audio::read(&path)?;
        let expected = a.clone().converted(o)?;
        assert_eq!((decoded.ch, decoded.sr, decoded.len()), (2, 44100, 44100));
        assert!(decoded.x == expected.x, "PCM mismatch for {fmt} {bits}");
    }
    Ok(())
}

#[test]
fn aiff_presets_and_pcm() -> Result<()> {
    let legacy: Export = serde_json::from_str(r#"{"formats":[true,false,true],"kbps":192}"#)?;
    assert_eq!(legacy.formats, [true, false, true, false]);
    assert_eq!(legacy.kbps, 192);
    let dir = tempfile::tempdir()?;
    for (ch, sr) in [(1, 44100), (2, 48000), (2, 96000)] {
        let mut a = audio(sr, ch).part(0, 22051);
        a.tags.push(("artist".into(), "Música 東京".into()));
        a.marks.push(Marker::cue(128, "Uno".into()));
        a.marks.push(Marker::cue(350, "Señal".into()));
        for bits in [8, 16, 24, 32, 33] {
            let opt = Export {
                fmt: "aiff".into(),
                formats: [false, false, false, true],
                bits,
                dither: false,
                ..Default::default()
            };
            let p = dir.path().join("test.aiff");
            a.save(&p, &opt, true)?;
            let b = Audio::read(&p)?;
            assert_eq!(b.marks, a.marks);
            assert_eq!(b.tags, a.tags);
            assert_eq!((b.len(), b.ch, b.sr), (a.len(), ch, sr));
            assert!(a.clone().converted(opt)?.x == b.x);
            let mut truncated = std::fs::read(&p)?;
            truncated.pop();
            std::fs::write(&p, truncated)?;
            assert!(Audio::read(&p).is_err());
        }
    }
    Ok(())
}

#[test]
#[ignore = "Requires independent FFmpeg"]
fn aiff_external() -> Result<()> {
    let dir = tempfile::tempdir()?;
    for bits in [8, 16, 24, 32, 33] {
        let a = audio(48000, 1).part(0, 24001);
        let opt = Export {
            fmt: "aiff".into(),
            bits,
            dither: false,
            ..Default::default()
        };
        let p = dir.path().join("odd.aiff");
        a.save(&p, &opt, true)?;
        let b = Audio::read_ffmpeg(&p)?;
        assert_eq!((b.len(), b.sr, b.ch), (a.len(), 48000, 1));
        assert!(a.converted(opt)?.x == b.x);
    }
    Ok(())
}

#[test]
fn parallel_flac_integrity() -> Result<()> {
    let dir = tempfile::tempdir()?;
    for bits in [16, 24] {
        let a = audio(192000, 2);
        let p = dir.path().join("test.flac");
        let opt = Export {
            fmt: "flac".into(),
            bits,
            dither: false,
            ..Default::default()
        };
        a.save(&p, &opt, true)?;
        assert!(a.converted(opt)?.x == Audio::read(&p)?.x);
        let mut data = std::fs::read(&p)?;
        data[26] ^= 128;
        std::fs::write(&p, data)?;
        assert!(Audio::read(&p).is_err());
    }
    Ok(())
}

#[test]
fn history_preserves_shared_ranges_and_branching() -> Result<()> {
    let mut a = audio(48000, 2);
    a.x = a.x.stored()?;
    let mut d = Doc::new("segments.wav".into(), a.clone());
    d.sel = [9, 23];
    d.edit("Invert", 0., &mut None)?;
    let first = d.snap.a.x.clone();
    let spans = first.sequence();
    assert_eq!(spans.len(), 3);
    assert!(spans[0].same(&a.x.slice(0..18)));
    assert!(spans[2].same(&a.x.slice(46..a.x.len())));
    d.sel = [10, 11];
    d.edit("Delete", 0., &mut None)?;
    let second = d.snap.a.x.clone();
    assert_eq!(second.len(), a.x.len() - 2);
    d.goto_history(0)?;
    assert_eq!(d.snap.a.x, a.x);
    d.goto_history(2)?;
    assert_eq!(d.snap.a.x, second);
    d.undo(false)?;
    assert_eq!(d.snap.a.x, first);
    d.sel = [0, 4];
    d.edit("Silence", 0., &mut None)?;
    assert!(d.future.is_empty());
    let before = d.snap.a.x.clone();
    assert!(d.goto_history(999).is_err());
    assert!(before.same(&d.snap.a.x));
    assert!(d.edit("Gain", f32::NAN, &mut None).is_err());
    assert!(before.same(&d.snap.a.x));
    Ok(())
}

#[test]
fn history_state_budget_includes_current() -> Result<()> {
    let mut d = Doc::new("markers.wav".into(), audio(8, 1));
    for i in 0..1003 {
        let mut next = d.snap.clone();
        next.a.marks = vec![Marker::cue(0, format!("{i}"))];
        d.change_markers(next);
    }
    assert_eq!(d.past.len(), 999);
    d.goto_history(0)?;
    assert_eq!(d.future.len(), 999);
    assert_eq!(d.snap.a.marks[0].name, "3");
    d.set_history_states(3);
    assert_eq!(d.future.len(), 2);
    d.goto_history(2)?;
    assert_eq!(d.snap.a.marks[0].name, "5");
    Ok(())
}

#[test]
fn reverse_crosses_windows_without_touching_other_channel() -> Result<()> {
    let mut a = audio(132001, 2);
    a.x = a.x.stored()?;
    let mut d = Doc::new("reverse.wav".into(), a.clone());
    d.mask = [true, false];
    d.sel = [1, a.len() - 1];
    d.edit("Reverse", 0., &mut None)?;
    for i in 1..a.len() - 1 {
        assert_eq!(d.snap.a.x[2 * i], a.x[2 * (a.len() - 1 - i)]);
        assert_eq!(d.snap.a.x[2 * i + 1], a.x[2 * i + 1]);
    }
    d.undo(false)?;
    assert_eq!(d.snap.a.x, a.x);
    Ok(())
}

#[test]
fn revisions_and_external_file_changes() -> Result<()> {
    let file = tempfile::NamedTempFile::new()?;
    let mut d = Doc::new(file.path().into(), audio(16000, 1));
    d.edit("Invert", 0., &mut None)?;
    d.mark_saved();
    d.edit("Gain", -2., &mut None)?;
    d.undo(false)?;
    assert!(!d.dirty);
    d.undo(true)?;
    assert!(d.dirty);
    d.undo(false)?;
    d.undo(false)?;
    d.edit("Invert", 0., &mut None)?;
    assert!(d.dirty && d.future.is_empty());
    std::fs::write(file.path(), b"updated")?;
    assert!(d.verify_original().is_err());
    Ok(())
}

#[test]
fn stale_destination_is_preserved() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("guard.wav");
    std::fs::write(&path, b"initial")?;
    let stamp = crate::recovery::stamp(&path);
    std::fs::write(&path, b"updated elsewhere")?;
    assert!(
        audio(48000, 2)
            .save_checked(&path, &Export::default(), true, stamp)
            .is_err()
    );
    assert_eq!(std::fs::read(path)?, b"updated elsewhere");
    Ok(())
}

#[cfg(windows)]
#[test]
fn save_rechecks_destination_after_windows_lock() -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::time::Duration;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("locked.wav");
    let a = audio(48000, 2);
    for modified in [false, true] {
        std::fs::write(&path, b"initial")?;
        let stamp = crate::recovery::stamp(&path).unwrap();
        let held = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(3)
            .open(&path)?;
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(240));
            if modified {
                held.set_len(3)?;
            }
            drop(held);
            Ok::<_, std::io::Error>(())
        });
        let result = a.save_checked(&path, &Export::default(), true, Some(stamp));
        release.join().unwrap()?;
        if modified {
            assert!(result.unwrap_err().to_string().contains("File changed"));
            assert_eq!(std::fs::read(&path)?, b"ini");
        } else {
            result?;
            assert_eq!(Audio::read(&path)?.len(), a.len());
        }
        assert_eq!(std::fs::read_dir(dir.path())?.count(), 1);
    }
    Ok(())
}
