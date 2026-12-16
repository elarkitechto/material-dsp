use super::*;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Routing {
    // Conservar los campos antiguos en disco con valor cero para lectores previos.
    #[serde(skip_deserializing)]
    tap: u64,
    pub send: Option<SendRoute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parked: Option<SendRoute>,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct SendRoute {
    #[serde(skip_deserializing)]
    pub source: u64,
    pub bus: u64,
    pub channels: usize,
    pub db: f32,
}

impl Routing {
    pub fn level(&self) -> f32 {
        self.send.as_ref().or(self.parked.as_ref()).map_or(0., |s| s.db)
    }
    pub fn set_level(&mut self, db: f32, input: Option<(u64, usize)>) {
        if let Some(route) = self.send.as_mut().or(self.parked.as_mut()) {
            route.db = db;
        } else if let Some((bus, channels)) = input {
            self.parked = Some(SendRoute { source: 0, bus, channels, db });
        }
    }
    pub fn unused(&self) -> bool {
        self.send.is_none() && self.parked.is_none()
    }
}
pub fn valid(r: &SendRoute) -> bool {
    r.source == 0
        && r.db.is_finite()
        && (-60.0..=12.).contains(&r.db)
        && matches!(r.channels, 1 | 2)
}
pub fn prune(rack: &mut [Fx]) -> bool {
    let mut changed = false;
    for fx in rack {
        for route in [&mut fx.routing.send, &mut fx.routing.parked] {
            if route.as_ref().is_some_and(|r| !valid(r)) {
                *route = None;
                changed = true;
            }
        }
    }
    changed
}

pub fn buses(chain: &mut Chain, index: usize) -> Result<Vec<(u64, String, usize)>> {
    Ok(chain
        .audio_buses(index)?
        .into_iter()
        .filter_map(|b| {
            if b.direction != AudioDirection::Input || b.role != AudioBusRole::Auxiliary {
                return None;
            }
            let ch = match b.layout? {
                Layout::Mono => 1,
                Layout::Stereo => 2,
                _ => return None,
            };
            Some((b.id, b.name, ch))
        })
        .collect())
}

pub(super) fn configure(
    chain: &mut Chain,
    cfg: &mut RoutedChainConfig,
    r: &SendRoute,
) -> Result<()> {
    ensure!(
        cfg.slots.len() == 1
            && buses(chain, 0)?
                .iter()
                .any(|(id, _, ch)| *id == r.bus && *ch == r.channels),
        "Side-chain input unavailable"
    );
    let layout = if r.channels == 1 {
        Layout::Mono
    } else {
        Layout::Stereo
    };
    let bus = cfg.inputs.len();
    cfg.inputs.push(layout);
    cfg.slots[0].inputs.push(AudioInputRoute::new(
        AudioBusConfig::new(r.bus, layout, true),
        AudioSource::External { bus },
    ));
    Ok(())
}
pub(super) fn convert(l: f32, r: f32, mono: bool, g: f32) -> [f32; 2] {
    if mono {
        [(l + r) * 0.5 * g, 0.]
    } else {
        [l * g, r * g]
    }
}

pub(super) struct Feed {
    pub channels: usize,
    gain: f32,
    pub target: Arc<AtomicU32>,
    delay: Vec<[f32; 2]>,
    cursor: usize,
}
impl Feed {
    pub fn new(delay: usize, r: &SendRoute) -> Self {
        Self {
            channels: r.channels,
            gain: amp(r.db),
            target: Arc::new(AtomicU32::new(amp(r.db).to_bits())),
            delay: vec![[0.; 2]; delay],
            cursor: 0,
        }
    }
    pub fn read(&mut self, block: &[[f32; Q]; 2], ch: usize, out: &mut [[f32; Q]; 2]) {
        let target = f32::from_bits(self.target.load(Ordering::Relaxed));
        let step = (target - self.gain) / Q as f32;
        for n in 0..Q {
            self.gain = if n + 1 == Q { target } else { self.gain + step };
            let mut v = convert(block[0][n], block[ch - 1][n], self.channels == 1, self.gain);
            if !self.delay.is_empty() {
                std::mem::swap(&mut v, &mut self.delay[self.cursor]);
                self.cursor += 1;
                if self.cursor == self.delay.len() {
                    self.cursor = 0;
                }
            }
            out[0][n] = v[0];
            out[1][n] = v[1];
        }
    }
}
#[cfg(test)]
pub(super) fn offline(
    input: &[impl std::ops::Deref<Target = [f32]>],
    n: usize,
    r: &SendRoute,
) -> Vec<Vec<f32>> {
    let mut out = vec![vec![0.; n]; r.channels];
    let gain = amp(r.db);
    for j in 0..n.min(input[0].len()) {
        let v = convert(
            input[0][j],
            input[input.len() - 1][j],
            r.channels == 1,
            gain,
        );
        for c in 0..r.channels {
            out[c][j] = v[c];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn route() -> SendRoute {
        SendRoute {
            source: 0,
            bus: 1,
            channels: 2,
            db: 0.,
        }
    }
    #[test]
    fn latency_crosses_block_boundary_without_summing() {
        let mut feed = Feed::new(Q + 7, &route());
        let mut block = [[0.; Q]; 2];
        block[0][5] = 0.5;
        block[1][5] = -0.25;
        let original = block;
        let mut out = [[0.; Q]; 2];
        feed.read(&block, 2, &mut out);
        assert_eq!(out, [[0.; Q]; 2]);
        assert_eq!(block, original);
        feed.read(&[[0.; Q]; 2], 2, &mut out);
        assert_eq!([out[0][12], out[1][12]], [0.5, -0.25]);
        feed.read(&[[0.; Q]; 2], 2, &mut out);
        assert_eq!(out, [[0.; Q]; 2]);
    }
    #[test]
    fn adjust_raw_level_without_enabling_or_restarting() {
        let mut routing = Routing::default();
        routing.set_level(-12., Some((5, 2)));
        assert!(routing.send.is_none());
        assert_eq!(routing.level(), -12.);
        routing.send = routing.parked.take();
        let mut feed = Feed::new(0, routing.send.as_ref().unwrap());
        routing.set_level(0., None);
        feed.target.store(amp(routing.level()).to_bits(), Ordering::Relaxed);
        let mut out = [[0.; Q]; 2];
        feed.read(&[[1.; Q]; 2], 2, &mut out);
        assert!(out[0][0] < 0.5);
        assert_eq!(out[0][Q - 1], 1.);
    }

    #[test]
    fn mono_key_and_padding() {
        let mut r = route();
        r.channels = 1;
        r.db = -6.;
        let out = offline(&[vec![1., -1.], vec![-1., 0.]], 3, &r);
        assert_eq!(out, vec![vec![0., -0.5 * amp(-6.), 0.]]);
        r.channels = 2;
        assert_eq!(offline(&[vec![1.]], 1, &r), vec![vec![amp(-6.)]; 2]);
    }
    #[test]
    fn legacy_slot_sources_migrate_to_raw() -> Result<()> {
        let old = r#"{"tap":8,"send":{"source":3,"bus":33,"channels":2,"db":-12.0}}"#;
        let r: Routing = serde_json::from_str(old)?;
        let send = r.send.as_ref().unwrap();
        assert_eq!(
            (send.source, send.bus, send.channels, send.db),
            (0, 33, 2, -12.)
        );
        assert_eq!(serde_json::to_value(&r)?["tap"], 0);
        Ok(())
    }

    #[test]
    fn raw_detector_tracks_cumulative_latency() {
        for delay in [0, 2048, 2048 + Q + 7] {
            let mut route = route();
            route.db = -6.;
            let mut feed = Feed::new(delay, &route);
            let mut raw = [[0.; Q]; 2];
            raw[0][Q - 1] = 0.75;
            raw[1][Q - 1] = -0.25;
            let mut out = [[0.; Q]; 2];
            for block in 0..delay.div_ceil(Q) + 4 {
                feed.read(&raw, 2, &mut out);
                raw = [[0.; Q]; 2];
                for i in 0..Q {
                    let expected = if block * Q + i == delay + Q - 1 {
                        [0.75 * amp(-6.), -0.25 * amp(-6.)]
                    } else {
                        [0.; 2]
                    };
                    assert_eq!([out[0][i], out[1][i]], expected);
                }
            }
        }
    }

    #[test]
    fn parked_raw_send_survives_reload() -> Result<()> {
        let mut receiver = Fx::vacant();
        receiver.empty = false;
        receiver.path = Some("compressor.vst3".into());
        let mut send = route();
        send.db = -12.;
        receiver.routing.parked = Some(send);
        let mut rack: Vec<Fx> = serde_json::from_slice(&serde_json::to_vec(&[receiver])?)?;
        assert!(rack[0].routing.send.is_none());
        assert_eq!(rack[0].routing.parked.as_ref().unwrap().db, -12.);
        assert!(!prune(&mut rack));
        assert!(rack[0].routing.parked.is_some());
        Ok(())
    }
}
