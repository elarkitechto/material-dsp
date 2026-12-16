//! Conversión PCM fuera de tiempo real. Sin códecs ni acceso a archivos.
use anyhow::{Result, ensure};
use rubato::{FftFixedInOut, Resampler};

pub fn blocks(
    x: &[f32],
    ch: usize,
    from: u32,
    to: u32,
    emit: impl FnMut(&[f32]) -> Result<()>,
) -> Result<()> {
    convert(
        x.len(),
        ch,
        ch,
        from,
        to,
        |size, push| {
            for part in x.chunks(size) {
                push(part)?;
            }
            Ok(())
        },
        emit,
    )
}

/// Visita la fuente una vez, en ventanas del tamaño indicado (en muestras).
/// Solo la última puede ser corta. Cada ventana contiene frames completos.
pub fn convert(
    samples: usize,
    channels: usize,
    ch: usize,
    from: u32,
    to: u32,
    visit: impl FnOnce(usize, &mut dyn FnMut(&[f32]) -> Result<()>) -> Result<()>,
    mut emit: impl FnMut(&[f32]) -> Result<()>,
) -> Result<()> {
    ensure!(
        matches!(channels, 1 | 2)
            && matches!(ch, 1 | 2)
            && samples % channels == 0
            && from > 0
            && to > 0,
        "Invalid PCM format"
    );
    ensure!(
        from == to || (from <= 768000 && to <= 768000),
        "Unsupported sample rate"
    );
    if samples == 0 {
        return Ok(());
    }
    let frames = samples / channels;
    let read = |quantum: usize, process: &mut dyn FnMut(&[f32]) -> Result<()>| -> Result<()> {
        let size = quantum * channels * (32768 / quantum).max(1);
        let mut remaining = samples;
        let mut mapped = Vec::new();
        visit(size, &mut |x| {
            ensure!(
                !x.is_empty() && x.len() == size.min(remaining),
                "Invalid PCM window"
            );
            remaining -= x.len();
            for part in x.chunks(quantum * channels) {
                if channels == ch {
                    process(part)?;
                } else {
                    mapped.clear();
                    if ch == 1 {
                        mapped.extend(part.chunks_exact(2).map(|v| (v[0] + v[1]) * 0.5));
                    } else {
                        mapped.extend(part.iter().flat_map(|&v| [v, v]));
                    }
                    process(&mapped)?;
                }
            }
            Ok(())
        })?;
        ensure!(remaining == 0, "Short PCM input");
        Ok(())
    };
    if from == to {
        return read(4096, &mut emit);
    }
    // El retardo FFT es medio bloque de salida. Usamos pares de períodos
    // de la razón reducida para que ambos bloques tengan longitud par.
    let (mut a, mut b) = (from, to);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let pair = 2 * (from / a) as usize;
    let size = 2048usize.div_ceil(pair) * pair;
    let mut src = FftFixedInOut::<f32>::new(from as usize, to as usize, size, ch)?;
    let mut input = src.input_buffer_allocate(true);
    let mut output = src.output_buffer_allocate(true);
    let mut interleaved = Vec::with_capacity(src.output_frames_max() * ch);
    let mut skip = src.output_delay();
    let mut left = (frames as f64 * to as f64 / from as f64).round().max(1.) as usize;
    let quantum = src.input_frames_next();
    let mut process = |part: &[f32], left: &mut usize| -> Result<()> {
        if *left == 0 {
            return Ok(());
        }
        for (c, plane) in input.iter_mut().enumerate() {
            plane.fill(0.);
            for (sample, frame) in plane.iter_mut().zip(part.chunks_exact(ch)) {
                *sample = frame[c];
            }
        }
        let (_, n) = src.process_into_buffer(&input, &mut output, None)?;
        let start = skip.min(n);
        skip -= start;
        let take = (*left).min(n - start);
        interleaved.clear();
        for i in start..start + take {
            for plane in &output {
                interleaved.push(plane[i]);
            }
        }
        ensure!(
            interleaved.iter().all(|v| v.is_finite()),
            "Non-finite resampler output"
        );
        emit(&interleaved)?;
        *left -= take;
        Ok(())
    };
    read(quantum, &mut |part| process(part, &mut left))?;
    // Vaciar una sola vez el retardo FFT, incluso en clips cortos.
    while left > 0 {
        process(&[], &mut left)?;
    }
    Ok(())
}

/// PCM con signo alineado a la izquierda para evitar una segunda cuantización.
pub struct Quantizer {
    bits: u32,
    dither: bool,
    rng: fastrand::Rng,
}
impl Quantizer {
    pub fn new(bits: u32, dither: bool) -> Self {
        assert!((1..=32).contains(&bits));
        Self {
            bits,
            dither,
            rng: fastrand::Rng::new(),
        }
    }
    pub fn sample(&mut self, x: f32) -> i32 {
        let scale = (1u64 << (self.bits - 1)) as f64;
        let noise = if self.dither {
            self.rng.f64() - self.rng.f64()
        } else {
            0.
        };
        let value = (x as f64 * scale + noise).round().clamp(-scale, scale - 1.);
        (value as i32) << (32 - self.bits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_and_channel_mapping() -> Result<()> {
        let mut x = vec![0.; 131079];
        x[32767] = 1.25;
        x[32768] = -1.;
        x[67501] = 0.25;
        for rate in [44100, 48000, 96000] {
            let mut reference = Vec::new();
            blocks(&x, 1, 48000, rate, |v| {
                reference.extend_from_slice(v);
                Ok(())
            })?;
            let mut stereo = Vec::new();
            convert(
                x.len(),
                1,
                2,
                48000,
                rate,
                |n, push| {
                    for part in x.chunks(n) {
                        push(part)?;
                    }
                    Ok(())
                },
                |v| {
                    stereo.extend_from_slice(v);
                    Ok(())
                },
            )?;
            assert_eq!(stereo.len(), reference.len() * 2);
            assert!(
                reference
                    .iter()
                    .zip(stereo.chunks_exact(2))
                    .all(|(&a, b)| b == [a, a])
            );
        }
        let mut out = Vec::new();
        convert(
            6,
            2,
            1,
            48000,
            48000,
            |_, push| push(&[1.5, 1.5, 0.75, -0.75, 0., 1.]),
            |v| {
                out.extend_from_slice(v);
                Ok(())
            },
        )?;
        assert_eq!(out, [1.5, 0., 0.5]);
        assert!(convert(12, 2, 1, 48000, 44100, |_, _| Ok(()), |_| Ok(())).is_err());
        assert!(
            convert(
                12,
                2,
                1,
                48000,
                44100,
                |_, push| push(&[0.; 10]),
                |_| Ok(())
            )
            .is_err()
        );
        assert!(convert(12, 2, 6, 48000, 44100, |_, _| panic!(), |_| Ok(())).is_err());
        Ok(())
    }
    #[test]
    fn aligned_stereo() -> Result<()> {
        for (a, b) in [(48000, 44100), (44100, 96000), (192000, 48000)] {
            let mut x = vec![0.; 10000];
            x[2400] = 1.;
            let mut y = vec![];
            blocks(&x, 2, a, b, |v| {
                y.extend_from_slice(v);
                Ok(())
            })?;
            assert_eq!(y.len(), 2 * (5000. * b as f64 / a as f64).round() as usize);
            assert!(y.iter().skip(1).step_by(2).all(|v| *v == 0.));
            let peak = y
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap()
                .0
                / 2;
            assert!(peak.abs_diff((1200. * b as f64 / a as f64).round() as usize) <= 1);
        }
        Ok(())
    }
    #[test]
    fn empty_and_integer_centers() -> Result<()> {
        for (a, b) in [
            (48000, 44100),
            (44100, 48000),
            (96000, 44100),
            (48000, 32000),
            (48000, 48000),
        ] {
            blocks(&[], 2, a, b, |_| panic!("empty input"))?;
            let mut x = vec![0.; a as usize * 2];
            x[a as usize] = 1.;
            let mut y = vec![];
            blocks(&x, 2, a, b, |v| {
                y.extend_from_slice(v);
                Ok(())
            })?;
            assert_eq!(y.len(), 2 * b as usize);
            let mid = b as usize;
            assert!(y[mid] > 0.4);
            for i in 1..=64 {
                assert!(
                    (y[mid - 2 * i] - y[mid + 2 * i]).abs() < 2e-6,
                    "{a} -> {b}, {i}"
                );
            }
            assert!(y.iter().skip(1).step_by(2).all(|v| *v == 0.));
            assert!(y[y.len() - 2048..].iter().all(|v| v.abs() < 1e-7));
        }
        Ok(())
    }

    #[test]
    fn passband_and_alias_rejection() -> Result<()> {
        for hz in [1000., 19000., 23000.] {
            let tone =
                |i: usize, sr: f64| (std::f64::consts::TAU * hz * i as f64 / sr).sin() as f32;
            let x: Vec<_> = (0..48000).map(|i| tone(i, 48000.)).collect();
            let mut y = vec![];
            blocks(&x, 1, 48000, 44100, |v| {
                y.extend_from_slice(v);
                Ok(())
            })?;
            let error = (4410..39690)
                .map(|i| {
                    let expected = if hz < 22050. { tone(i, 44100.) } else { 0. };
                    f64::from(y[i] - expected).powi(2)
                })
                .sum::<f64>()
                / 35280.;
            eprintln!("{hz} Hz: {:.2} dBFS RMS", 10. * error.log10());
            assert!(error < 1e-10);
        }
        Ok(())
    }

    #[test]
    fn dither_on_silence() {
        for bits in [16, 24] {
            let mut q = Quantizer::new(bits, true);
            q.rng = fastrand::Rng::with_seed(42);
            let mut bins = [0usize; 3];
            for _ in 0..100000 {
                let v = q.sample(0.) >> (32 - bits);
                bins[(v + 1) as usize] += 1;
            }
            // TPDF redondeado a un LSB en silencio.
            for (count, target) in bins.into_iter().zip([12500, 75000, 12500]) {
                assert!(count.abs_diff(target) < 800);
            }
        }
    }

    #[test]
    fn pcm_limits() {
        for bits in [8, 16, 24, 32] {
            let mut q = Quantizer::new(bits, false);
            assert_eq!(q.sample(-2.), i32::MIN);
            assert_eq!(q.sample(2.), ((1i64 << 31) - (1i64 << (32 - bits))) as i32);
            assert_eq!(q.sample(0.5), 1 << 30);
            q.dither = true;
            for _ in 0..1024 {
                assert!(q.sample(0.).abs() <= 1 << (32 - bits));
            }
        }
    }
}
