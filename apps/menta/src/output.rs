#[cfg(windows)]
use crate::mme;
use crate::ui::Options;
use anyhow::{Context, Result, ensure};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    *,
};

pub fn classes() -> Vec<String> {
    let mut ids: Vec<_> = available_hosts()
        .into_iter()
        .map(|id| id.name().to_owned())
        .collect();
    #[cfg(windows)]
    ids.push("MME".into());
    ids
}
pub(crate) fn host(api: &str) -> Result<Host> {
    let id = available_hosts()
        .into_iter()
        .find(|id| id.name() == api)
        .context("Audio driver unavailable. Choose a device class in Preferences.")?;
    Ok(host_from_id(id)?)
}
pub fn devices(api: &str) -> Vec<String> {
    #[cfg(windows)]
    if api == "MME" {
        return mme::mme_devices()
            .into_iter()
            .skip(1)
            .map(|(_, n)| n)
            .collect();
    }
    let Ok(h) = host(api) else { return vec![] };
    let Ok(ds) = h.output_devices() else {
        return vec![];
    };
    ds.filter_map(|d| d.description().ok().map(|v| v.name().to_owned()))
        .collect()
}
fn device(o: &Options) -> Result<Device> {
    let host = host(&o.api)?;
    if o.device.is_empty() {
        host.default_output_device()
    } else {
        host.output_devices()?
            .find(|d| d.description().is_ok_and(|v| v.name() == o.device))
    }
    .context("Output unavailable. Choose a device in Preferences > Audio Hardware")
}
#[derive(Default)]
pub struct Capabilities {
    pub channels: usize,
    pub rates: Vec<u32>,
    pub buffers: Vec<u32>,
    pub default_rate: u32,
}
pub fn capabilities(o: &Options) -> Result<Capabilities> {
    let common = [
        8000, 11025, 16000, 22050, 24000, 32000, 44100, 48000, 64000, 88200, 96000, 176400, 192000,
        352800, 384000,
    ];
    #[cfg(windows)]
    if o.api == "MME" {
        let id = mme::mme_devices()
            .into_iter()
            .find(|(_, s)| o.device.is_empty() || s == &o.device)
            .context("MME device not found")?
            .0;
        let rates: Vec<_> = common
            .into_iter()
            .filter(|&n| mme::mme_supports_rate(id, n))
            .collect();
        let default_rate = preferred(&rates)?;
        return Ok(Capabilities {
            channels: 2,
            rates,
            buffers: (6..=11).map(|i| 1 << i).collect(),
            default_rate,
        });
    }
    let dev = device(o)?;
    let def = dev.default_output_config()?;
    let mut caps = Capabilities {
        channels: def.channels() as usize,
        default_rate: def.sample_rate(),
        ..Default::default()
    };
    caps.rates.push(def.sample_rate());
    let rate = if o.rate == 0 {
        def.sample_rate()
    } else {
        o.rate
    };
    for config in dev.supported_output_configs()? {
        if config.sample_format() != def.sample_format() || config.channels() != def.channels() {
            continue;
        }
        let range = config.min_sample_rate()..=config.max_sample_rate();
        caps.rates
            .extend(common.into_iter().filter(|r| range.contains(r)));
        caps.rates.extend([*range.start(), *range.end()]);
        if range.contains(&rate) {
            if let SupportedBufferSize::Range { min, max } = *config.buffer_size() {
                caps.buffers
                    .extend((4..=14).map(|n| 1 << n).filter(|v| (min..=max).contains(v)));
                caps.buffers
                    .extend([min, max].into_iter().filter(|v| *v > 0 && *v <= 65536));
            }
        }
    }
    caps.rates.sort_unstable();
    caps.rates.dedup();
    caps.buffers.sort_unstable();
    caps.buffers.dedup();
    Ok(caps)
}
#[cfg(windows)]
fn preferred(rates: &[u32]) -> Result<u32> {
    rates
        .iter()
        .copied()
        .min_by_key(|v| v.abs_diff(48000))
        .context("No supported stereo sample rate")
}
pub struct Output {
    device: Option<Device>,
    mme: usize,
    cfg: StreamConfig,
    format: SampleFormat,
    route: [usize;2],
}
pub type Running = Box<dyn std::any::Any>;
impl Output {
    pub fn new(o: &Options) -> Result<Self> {
        let pair=o.pair;
        let route=[pair,o.right_output.unwrap_or(pair+1)];
        #[cfg(windows)]
        if o.api == "MME" {
            let id = mme::mme_devices()
                .into_iter()
                .find(|(_, s)| o.device.is_empty() || s == &o.device)
                .context("MME device not found")?
                .0;
            let rate = if o.rate == 0 {
                capabilities(o)?.default_rate
            } else {
                o.rate
            };
            ensure!(
                route.iter().all(|&c|c<2) && route[0]!=route[1] && mme::mme_supports_rate(id, rate),
                "Unsupported MME output or sample rate"
            );
            return Ok(Self {
                device: None,
                mme: id,
                cfg: StreamConfig {
                    channels: 2,
                    sample_rate: rate,
                    buffer_size: BufferSize::Fixed(if o.buffer == 0 {
                        mme::DEFAULT_MME_BUFFER
                    } else {
                        o.buffer
                    }),
                },
                format: SampleFormat::I16,
                route,
            });
        }
        let dev = device(o)?;
        let supported = dev.default_output_config()?;
        let mut cfg = supported.config();
        ensure!(
            route[0]!=route[1] && (cfg.channels==1 && pair==0 || route.iter().all(|&c|c<cfg.channels as usize)),
            "Output pair unavailable"
        );
        if o.api == "ASIO" {
            cfg.channels = cfg.channels.min((route[0].max(route[1])+1) as u16);
        }
        if o.rate != 0 {
            cfg.sample_rate = o.rate;
        }
        if o.buffer != 0 {
            if let SupportedBufferSize::Range { min, max } = supported.buffer_size() {
                if min != max {
                    ensure!(
                        (*min..=*max).contains(&o.buffer),
                        "Device accepts {min} to {max} frames"
                    );
                    cfg.buffer_size = BufferSize::Fixed(o.buffer);
                }
            } else {
                cfg.buffer_size = BufferSize::Fixed(o.buffer);
            }
        }
        Ok(Self {
            device: Some(dev),
            mme: 0,
            cfg,
            format: supported.sample_format(),
            route,
        })
    }
    pub fn queued_frames(&self) -> usize {
        if let BufferSize::Fixed(n) = self.cfg.buffer_size {
            let n = n as usize;
            #[cfg(windows)]
            if self.device.is_none() {
                return mme::mme_queue_blocks(self.rate(), n) * n;
            }
            return n;
        }
        0
    }
    pub fn rate(&self) -> u32 {
        self.cfg.sample_rate
    }
    pub fn run(self, mut sample: impl FnMut() -> [f32; 2] + Send + 'static) -> Result<Running> {
        if let Some(dev) = self.device {
            let ch = self.cfg.channels as usize;
            let route=self.route;
            macro_rules! start {
                ($t:ty) => {
                    dev.build_output_stream(
                        self.cfg,
                        move |out: &mut [$t], _: &OutputCallbackInfo| {
                            for frame in out.chunks_exact_mut(ch) {
                                let stereo = sample();
                                if ch > 2 {
                                    frame.fill(<$t>::EQUILIBRIUM);
                                }
                                for c in 0..ch.min(2) {
                                    frame[route[c]] = <$t>::from_sample(stereo[c].clamp(-1., 1.));
                                }
                            }
                        },
                        |e| eprintln!("{e}"),
                        None,
                    )?
                };
            }
            let stream = match self.format {
                SampleFormat::F32 => start!(f32),
                SampleFormat::I16 => start!(i16),
                SampleFormat::I24 => start!(I24),
                SampleFormat::I32 => start!(i32),
                SampleFormat::F64 => start!(f64),
                _ => anyhow::bail!("Unsupported device sample format"),
            };
            stream.play()?;
            Ok(Box::new(stream))
        } else {
            #[cfg(not(windows))]
            anyhow::bail!("No audio output");
            #[cfg(windows)]
            {
                let BufferSize::Fixed(frames) = self.cfg.buffer_size else {
                    unreachable!()
                };
                Ok(Box::new(mme::start_mme(
                    self.mme,
                    self.rate(),
                    frames as usize,
                    move |out| {
                        for frame in out.chunks_exact_mut(2) {
                            let v = sample();
                            for c in 0..2 {
                                frame[self.route[c]] = i16::from_sample(v[c].clamp(-1., 1.));
                            }
                        }
                    },
                    || {},
                )?))
            }
        }
    }
}

#[cfg(windows)]
pub fn open_settings(api: &str, device: &str) -> Result<()> {
    use std::process::Command;
    match api {
        "ASIO" => {
            ensure!(!device.is_empty(), "Select an ASIO device first");
            let h = host(api)?;
            let platform::HostInner::Asio(driver) = h.as_inner() else {
                anyhow::bail!("ASIO is unavailable");
            };
            driver.open_control_panel(device).map_err(anyhow::Error::msg)?;
        }
        "WASAPI" | "MME" => {
            let windows = std::path::PathBuf::from(std::env::var_os("SystemRoot").context("Windows folder unavailable")?);
            if api == "WASAPI" {
                Command::new(windows.join("explorer.exe")).arg("ms-settings:sound").spawn()?;
            } else {
                Command::new(windows.join("System32/control.exe")).arg("mmsys.cpl").spawn()?;
            }
        }
        _ => anyhow::bail!("Unknown audio driver"),
    }
    Ok(())
}
