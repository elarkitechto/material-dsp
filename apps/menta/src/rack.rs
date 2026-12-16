use crate::audio::*;
use anyhow::{Context, Result, ensure};
use plughost::*;
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Arc};
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Fx {
    #[serde(default, skip_serializing_if = "sidechain::Routing::unused")]
    pub routing: sidechain::Routing,
    #[serde(default)]
    pub empty: bool,
    pub on: bool,
    pub path: Option<PathBuf>,
    pub gain: f32,
    pub state: Vec<u8>,
}
fn windows_scale(info: &PluginInfo) -> bool {
    let id = info.id.class_id().as_str();
    cfg!(windows)
        && id.len() == 32
        && id.bytes().all(|b| b.is_ascii_hexdigit())
        && std::fs::read_to_string(home().join("EditorScale").join(format!("{id}.windows")))
            .as_deref()
            .ok()
            == Some("windows")
}
type Stamp = Vec<(PathBuf, u64, std::time::SystemTime)>;
fn stamp(path: &std::path::Path) -> Option<Stamp> {
    let mut files = vec![path.to_owned()];
    if path.is_dir() {
        let contents = path.join("Contents");
        let arch = if cfg!(target_os = "macos") {
            "MacOS"
        } else if cfg!(windows) {
            if cfg!(target_arch = "x86_64") {
                "x86_64-win"
            } else {
                return None;
            }
        } else {
            return None;
        };
        let dir = contents.join(arch);
        files.push(dir.clone());
        for entry in dir.read_dir().ok()? {
            files.push(entry.ok()?.path());
        }
        for name in ["Info.plist", "Resources/moduleinfo.json", "moduleinfo.json"] {
            let file = contents.join(name);
            if file.try_exists().ok()? {
                files.push(file);
            }
        }
        files.sort();
    }
    files
        .into_iter()
        .map(|file| {
            let m = file.metadata().ok()?;
            Some((file, m.len(), m.modified().ok()?))
        })
        .collect()
}

fn inspected(
    helper: &std::path::Path,
    path: &std::path::Path,
    listing: bool,
) -> Result<BundleScan> {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    static CACHE: LazyLock<Mutex<HashMap<PathBuf, (Stamp, BundleScan)>>> =
        LazyLock::new(Default::default);
    let before = stamp(path);
    if let Some(key) = &before
        && let Ok(cache) = CACHE.lock()
        && let Some((old, scan)) = cache.get(path)
        && old == key
    {
        return Ok(scan.clone());
    }
    let mut scanner = Scanner::without_cache(helper);
    if listing {
        scanner = scanner.stall_timeout(std::time::Duration::from_secs(10));
    }
    let scan = scanner.inspect(path)?;
    if let Some(key) = before
        && scan.plugins().into_iter().any(|(_, i)| is_effect(i))
        && stamp(path).as_ref() == Some(&key)
        && let Ok(mut cache) = CACHE.lock()
    {
        if cache.len() >= 256 {
            cache.clear();
        }
        cache.insert(path.to_owned(), (key, scan.clone()));
    }
    Ok(scan)
}
impl Fx {
    pub fn vacant() -> Self {
        Self {
            routing: Default::default(),
            empty: true,
            on: false,
            path: None,
            state: vec![],
            gain: 0.,
        }
    }
    pub fn chain(&self, sr: u32, ch: usize) -> Result<Chain> {
        self.prepare(sr, ch, false)
    }
    fn prepare(&self, sr: u32, ch: usize, live: bool) -> Result<Chain> {
        Self::prepare_group(&[self], sr, ch, live)
    }
    pub(crate) fn prepare_group(group: &[&Fx], sr: u32, ch: usize, live: bool) -> Result<Chain> {
        Self::prepare_isolated(group, sr, ch, live, false)
    }
    fn prepare_isolated(
        group: &[&Fx],
        sr: u32,
        ch: usize,
        live: bool,
        pooled: bool,
    ) -> Result<Chain> {
        let helper = std::env::current_exe()?;
        ensure!(!group.is_empty(), "Empty plugin group");

        let mut slots = Vec::with_capacity(group.len());
        let mut compat = false;
        for fx in group {
            let (plugin, scaled) =
                resolve_effect(&helper, fx.path.as_deref().context("No plugin")?)?;
            let mut slot = ChainSlot::new(plugin);
            if !fx.state.is_empty() {
                slot = slot.with_state(PluginState::from_bytes(&fx.state)?);
            }
            compat |= live && scaled;
            slots.push(slot);
        }

        let mut options = SpawnOptions::default();
        options.environment.push((
            "MENTA_OFFLINE_POOL".into(),
            if pooled && !live { "1" } else { "0" }.into(),
        ));
        #[cfg(windows)]
        if live {
            options
                .environment
                .push(("MENTA_UI_PID".into(), std::process::id().to_string().into()));
            if let Ok(dirs) = standard_preset_directories(None)
                && let Ok(roots) = std::env::join_paths(dirs.into_iter().map(|d| d.path))
            {
                options
                    .environment
                    .push(("MENTA_PRESET_ROOTS".into(), roots));
            }
        }
        options.environment.push((
            "MENTA_DPI".into(),
            if compat { "windows" } else { "native" }.into(),
        ));

        let mut c = Chain::spawn(&helper, &slots, &options)?;

        let l = if ch == 2 {
            Layout::Stereo
        } else {
            Layout::Mono
        };
        // Larger offline transfers reduce IPC. Keep the live quantum unchanged.
        let block = if live { Q } else { 8192 };

        let layouts = vec![l; slots.len()];
        let configure = |chain: &mut Chain, size| -> Result<()> {
            let mut cfg = chain.main_bus_config(sr as f64, size, l, &layouts)?;
            ensure!(
                group.len() == 1 || group.iter().all(|f| f.routing.send.is_none()),
                "Side-chain requires a dedicated endpoint"
            );
            if let Some(send) = &group[0].routing.send {
                sidechain::configure(chain, &mut cfg, send)?;
            }
            if live {
                cfg.mode = ProcessMode::Realtime;
            }
            chain.prepare_audio(&cfg)?;
            Ok(())
        };
        let mut size = block;
        while let Err(err) = configure(&mut c, size) {
            if size == Q {
                return Err(err.context(format!(
                    "Rack configuration failed at {size} frames (requested {block})"
                )));
            }
            drop(c);
            size = if size > 2048 { 2048 } else { Q };
            c = Chain::spawn(&helper, &slots, &options)?;
        }

        Ok(c)
    }
}
// Compile the same ordered slots for live and offline. Indices remain stable
// even when disabled slots are skipped, so the editor keeps its own endpoint.
enum Step<'a> {
    Gain(f32),
    Plugin(usize, &'a Fx),
}
fn plan(fx: &[Fx]) -> Result<Vec<Step<'_>>> {
    let mut steps = Vec::new();
    for (i, f) in fx.iter().enumerate().filter(|(_, f)| !f.empty) {
        if f.on {
            if let Some(r) = &f.routing.send {
                ensure!(
                    f.path.is_some() && sidechain::valid(r),
                    "Invalid side-chain at slot {}",
                    i + 1
                );
            }
            if f.path.is_some() {
                steps.push(Step::Plugin(i, f));
            } else {
                let g = amp(f.gain);
                ensure!(g.is_finite(), "Invalid rack gain");
                steps.push(Step::Gain(g));
            }
        }
    }
    Ok(steps)
}
#[inline]
fn blend(wet: f32, original: f32, dry: f32) -> f32 {
    if dry == 1. {
        original
    } else {
        wet * (1. - dry) + original * dry
    }
}
pub fn render_rack(a: Audio, rack: &[Fx], tail: bool) -> Result<Audio> {
    mixed(a, rack, tail, 0.)
}

fn release_offline(chain: Chain) {

    drop(chain);

}

pub fn mixed(a: Audio, rack: &[Fx], tail: bool, dry: f32) -> Result<Audio> {
    render_with_pool(a, rack, tail, dry, None)
}

#[derive(PartialEq)]
struct OfflineKey {
    module: Stamp,
    state: Vec<u8>,
    sr: u32,
    ch: usize,
}
struct IdleChain {
    key: OfflineKey,
    ready: std::thread::JoinHandle<Option<Chain>>,
}
const IDLE: std::time::Duration = std::time::Duration::from_secs(30);
struct Parked {
    since: std::time::Instant,
    items: Vec<IdleChain>,
}
#[derive(Default, Clone)]
pub struct OfflinePool(Arc<std::sync::Mutex<IdleState>>);
#[derive(Default)]
struct IdleState {
    parked: Option<Parked>,
    timer: bool,
}
impl OfflinePool {

    fn take(&self) -> Vec<IdleChain> {
        let saved = self.0.lock().unwrap().parked.take();
        saved
            .filter(|v| v.since.elapsed() < IDLE)
            .map(|v| v.items)
            .unwrap_or_default()
    }
    fn park(&self, items: Vec<IdleChain>) {
        if items.is_empty() {
            return;
        }
        let weak = Arc::downgrade(&self.0);
        let mut guard = self.0.lock().unwrap();
        let start = !guard.timer;
        guard.timer = true;
        let old = guard.parked.replace(Parked {
            since: std::time::Instant::now(),
            items,
        });
        drop(guard);
        drop(old);
        if start
            && std::thread::Builder::new()
                .name("rack-expire".into())
                .spawn(move || {
                    let mut wait = IDLE;
                    loop {
                        std::thread::sleep(wait);
                        let Some(pool) = weak.upgrade() else { break };
                        let mut guard = pool.lock().unwrap();
                        let Some(saved) = guard.parked.as_ref() else {
                            guard.timer = false;
                            break;
                        };
                        wait = IDLE.saturating_sub(saved.since.elapsed());
                        if wait.is_zero() {
                            guard.timer = false;
                            let expired = guard.parked.take();
                            drop(guard);
                            drop(expired);
                            break;
                        }
                    }
                })
                .is_err()
        {
            self.0.lock().unwrap().timer = false;
            drop(self.take());
        }
    }
}

fn offline_pair(steps: &[Step<'_>], plugins: &[&Fx]) -> bool {
    let [a, b] = plugins else { return false };
    a.path != b.path
        && plugins.iter().all(|f| {
            f.routing.send.is_none()
                && f.path
                    .as_deref()
                    .and_then(|p| p.extension())
                    .is_some_and(|x| x.eq_ignore_ascii_case("vst3"))
        })
        && steps
            .windows(2)
            .any(|pair| matches!(pair, [Step::Plugin(..), Step::Plugin(..)]))
}

fn offline_slot(
    fx: &Fx,
    sr: u32,
    ch: usize,
    cache: bool,
    old: &mut Vec<IdleChain>,
) -> Result<(Chain, Option<OfflineKey>)> {
    let key = if cache {
        fx.path.as_deref().and_then(stamp).map(|module| OfflineKey {
            module,
            state: fx.state.clone(),
            sr,
            ch,
        })
    } else {
        None
    };
    if let Some(k) = &key
        && let Some(i) = old.iter().position(|v| v.key == *k)
    {
        let entry = old.remove(i);
        // An auxiliary may have exited since the background job completed.
        // Check it over IPC before committing any samples to the render.
        if let Ok(Some(mut chain)) = entry.ready.join()
            && matches!(chain.host_bypass(0), Ok(false))
        {
            return Ok((chain, Some(entry.key)));
        }
    }
    let chain = Fx::prepare_isolated(&[fx], sr, ch, false, key.is_some())?;
    Ok((chain, key))
}

pub fn render_with_pool(
    a: Audio,
    rack: &[Fx],
    tail: bool,
    dry: f32,
    pool: Option<&OfflinePool>,
) -> Result<Audio> {
    render_stages(a, rack, tail, dry, pool, &[])
}

fn render_stages(
    mut a: Audio,
    rack: &[Fx],
    tail: bool,
    dry: f32,
    pool: Option<&OfflinePool>,
    points: &[&[AutomationEvent]],
) -> Result<Audio> {
    ensure!((0.0..=1.0).contains(&dry), "Invalid dry mix");
    if dry == 1. {
        return Ok(a);
    }
    let steps = plan(rack)?;
    if steps.is_empty() {
        return Ok(a);
    }
    ensure!(
        matches!(a.ch, 1 | 2) && a.x.len() % a.ch == 0,
        "Invalid rack channels"
    );
    if steps.iter().all(|s| matches!(s, Step::Gain(_))) {
        a.x = a.x.transform(|at, x| {
            for step in &steps {
                if let Step::Gain(g) = step {
                    audio_engine::apply_gain(x, *g);
                }
            }
            if dry != 0. {
                for (i, v) in x.iter_mut().enumerate() {
                    let original = a.x.sample(at + i);
                    *v = blend(*v, original, dry);
                }
            }
            Ok(())
        })?;
        return Ok(a);
    }

    let (sr, ch) = (a.sr, a.ch);
    let plugins: Vec<_> = steps
        .iter()
        .filter_map(|step| match step {
            Step::Plugin(_, fx) => Some(*fx),
            _ => None,
        })
        .collect();
    let passes = plugins.len();
    let cache = pool.is_some()
        && plugins.len() <= 2
        && plugins.iter().all(|f| {
            f.routing.send.is_none()
                && f.path
                    .as_deref()
                    .and_then(|p| p.extension())
                    .is_some_and(|x| x.eq_ignore_ascii_case("vst3"))
        });
    let mut old = pool.map(OfflinePool::take).unwrap_or_default();
    let pair = cache && !tail && points.is_empty() && offline_pair(&steps, &plugins);

    old.retain(|item| {
        cache
            && item.key.sr == sr
            && item.key.ch == ch
            && plugins.iter().any(|fx| {
                item.key.state == fx.state
                    && fx.path.as_deref().and_then(stamp).as_ref() == Some(&item.key.module)
            })
    });
    let mut kept = Vec::new();
    let result = std::thread::scope(|scope| -> Result<Audio> {
        let (tx, rx) = std::sync::mpsc::sync_channel(0);
        let overlap = plugins.len() > 1;

        let mut pending = if overlap {
            std::mem::take(&mut old)
        } else {
            Vec::new()
        };
        let worker = overlap
            .then(|| {
                std::thread::Builder::new()
                    .name("rack-prepare".into())
                    .spawn_scoped(scope, move || {
                        // Rendezvous bounds preparation to one isolated helper ahead.
                        for fx in plugins {
                            let result = offline_slot(fx, sr, ch, cache, &mut pending);
                            let failed = result.is_err();
                            if tx.send(result).is_err() || failed {
                                break;
                            }
                        }
                    })
            })
            .and_then(Result::ok);
        // At most one helper is being closed. Scope joins it even on render errors.
        let (retire, finished) = std::sync::mpsc::sync_channel::<Chain>(0);
        let closer = (overlap && !cache)
            .then(|| {
                std::thread::Builder::new()
                    .name("rack-close".into())
                    .spawn_scoped(scope, move || {
                        for chain in finished {
                            release_offline(chain);
                        }
                    })
            })
            .and_then(Result::ok);
        let mut retire_slot = |mut chain: Chain, key: Option<OfflineKey>| {
            if let Some(key) = key {
                // Retire the previous DSP before the next request. A failed
                // preparation leaves no usable chain and triggers a fresh spawn.
                if let Ok(ready) = std::thread::Builder::new()
                    .name("rack-renew".into())
                    .spawn(move || chain.reprepare().ok().map(|_| chain))
                {
                    kept.push(IdleChain { key, ready });
                }
            } else if closer.is_some() {
                if let Err(err) = retire.send(chain) {
                    release_offline(err.0);
                }
            } else {
                release_offline(chain);
            }
        };
        let mut opts = RenderOptions::default();
        opts.max_tail_seconds = if tail { 30. } else { 0. };
        let mut prepared = std::collections::VecDeque::new();
        if pair && worker.is_some() && steps.len() == 2 {
            let mut first = rx.recv().context("First insert unavailable")??;
            let mut second = rx.recv().context("Second insert unavailable")??;
            if pipeline::compatible(&first.0, &second.0, ch) {
                a.x = pipeline::bounded(&mut first.0, &mut second.0, &a.x, ch, dry, &opts)?;
                for (chain, key) in [first, second] {
                    retire_slot(chain, key);
                }
                return Ok(a);
            }
            prepared.extend([first, second]);
        }
        let mut wet = a.x.clone();
        let mut deferred = None;
        let mut skip_next = false;
        let mut try_pair = pair && worker.is_some() && prepared.is_empty();
        let mut pass = 0;
        for step in steps {
            anyhow::ensure!(!crate::progress::cancelled(), "Cancelled");
            match step {
                Step::Gain(g) => {
                    let _gain = crate::progress::part(pass, 0, passes);
                    wet = wet.scale(g)?;
                }
                Step::Plugin(i, fx) => {

                    if skip_next {
                        skip_next = false;
                        continue;
                    }
                    let (mut chain, key) =
                        if let Some(entry) = deferred.take().or_else(|| prepared.pop_front()) {
                            Ok(entry)
                        } else if worker.is_some() {
                            rx.recv().context("Rack preparation stopped")?
                        } else {
                            offline_slot(fx, sr, ch, cache, &mut old)
                        }
                        .with_context(|| format!("Preparing rack slot {}", i + 1))?;
                    let mut next = None;
                    if try_pair {
                        try_pair = false;
                        let second = rx.recv().context("Rack preparation stopped")??;
                        if pipeline::compatible(&chain, &second.0, ch) {
                            next = Some(second);
                            skip_next = true;
                        } else {
                            deferred = Some(second);
                        }
                    }

                    let count = if next.is_some() { 2 } else { 1 };
                    let _effect = crate::progress::part(pass, count, passes);
                    pass += count;
                    wet = if let Some((second, _)) = &mut next {
                        pipeline::bounded(&mut chain, second, &wet, ch, 0., &opts)?
                    } else {
                        offline::render(
                            &mut chain,
                            &wet,
                            ch,
                            fx.routing.send.as_ref().map(|r| (&a.x, r)),
                            points.get(i).copied().unwrap_or_default(),
                            &opts,
                        )
                        .with_context(|| format!("Rendering rack slot {}", i + 1))?
                    };

                    for (chain, key) in std::iter::once((chain, key)).chain(next) {
                        retire_slot(chain, key);
                    }
                }
            }
        }
        a.x = if dry == 0. {
            wet
        } else {
            offline::mix(&wet, &a.x, dry)?
        };
        Ok(a)
    });
    if result.is_ok()
        && let Some(pool) = pool
    {
        pool.park(kept);
    }
    result
}
pub const Q: usize = 512;
use std::sync::atomic::{AtomicU32, Ordering};
#[derive(Clone, Copy, Default, Debug)]
pub struct MeterFrame {
    pub peaks: [f32; 4],
    pub clips: [u32; 2],
}
impl MeterFrame {
    fn merge(&mut self, frame: Self) {
        for (old, v) in self.peaks.iter_mut().zip(frame.peaks) {
            *old = old.max(v);
        }
        for (old, v) in self.clips.iter_mut().zip(frame.clips) {
            *old = old.saturating_add(v);
        }
    }
}
#[derive(Default)]
#[repr(align(64))]
struct MeterSlot {
    state: AtomicU32,
    peaks: [AtomicU32; 4],
    clips: [AtomicU32; 2],
}
#[derive(Default)]
struct MeterBus([MeterSlot; 2]);
impl MeterBus {
    // Single producer, single consumer. State 0 is reusable (possibly accumulated),
    // 1 is owned by the reader or writer. No waiting, allocation or OS call.
    fn publish(&self, frame: MeterFrame) -> bool {
        for slot in &self.0 {
            if slot
                .state
                .compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed)
                .is_err()
            {
                continue;
            }
            for (dst, value) in slot.peaks.iter().zip(frame.peaks) {
                dst.store(
                    dst.load(Ordering::Relaxed).max(value.to_bits()),
                    Ordering::Relaxed,
                );
            }
            for (dst, value) in slot.clips.iter().zip(frame.clips) {
                dst.store(
                    dst.load(Ordering::Relaxed).saturating_add(value),
                    Ordering::Relaxed,
                );
            }
            slot.state.store(0, Ordering::Release);
            return true;
        }
        false
    }
    fn read(&self) -> MeterFrame {
        let mut frame = MeterFrame::default();
        for slot in self.0.iter().rev() {
            if slot
                .state
                .compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed)
                .is_err()
            {
                continue;
            }
            frame.merge(MeterFrame {
                peaks: std::array::from_fn(|i| {
                    f32::from_bits(slot.peaks[i].load(Ordering::Relaxed))
                }),
                clips: std::array::from_fn(|i| slot.clips[i].load(Ordering::Relaxed)),
            });
            for a in slot.peaks.iter().chain(&slot.clips) {
                a.store(0, Ordering::Relaxed);
            }
            slot.state.store(0, Ordering::Release);
        }
        frame
    }
}
pub struct Controls {
    generation: AtomicU32,
    input: AtomicU32,
    output: AtomicU32,
    dry: AtomicU32,
    meters: MeterBus,
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            generation: 0.into(),
            input: 1f32.to_bits().into(),
            output: 1f32.to_bits().into(),
            dry: 0.into(),
            meters: Default::default(),
        }
    }
}
impl Controls {
    pub fn meters(&self) -> MeterFrame {
        self.meters.read()
    }
    pub fn set(&self, input: f32, output: f32, dry: f32) {
        // Single UI writer. Do not invalidate an unchanged snapshot every UI frame.
        let next = [amp(input), amp(output), dry.clamp(0., 1.)];
        if !next.iter().all(|v| v.is_finite()) || self.snapshot() == Some(next) {
            return;
        }
        self.generation.fetch_add(1, Ordering::SeqCst);
        for (atom, value) in [&self.input, &self.output, &self.dry].into_iter().zip(next) {
            atom.store(value.to_bits(), Ordering::SeqCst);
        }
        self.generation.fetch_add(1, Ordering::SeqCst);
    }
    fn snapshot(&self) -> Option<[f32; 3]> {
        let before = self.generation.load(Ordering::SeqCst);
        if before & 1 != 0 {
            return None;
        }
        let values = [&self.input, &self.output, &self.dry]
            .map(|a| f32::from_bits(a.load(Ordering::SeqCst)));
        (before == self.generation.load(Ordering::SeqCst)).then_some(values)
    }
}
type LiveChain = std::rc::Rc<std::cell::RefCell<Chain>>;
#[cfg(any(target_os = "macos", test))]
#[derive(Default)]
pub struct Comparison {
    pub b: bool,
    pub other: Option<PluginState>,
    pub inputs: Option<Vec<(u64, String, usize)>>,
}

pub struct Hosted {
    #[cfg(any(target_os = "macos", test))]
    pub comparison: Comparison,
    pub chain: LiveChain,
    pub index: usize,
    pub fx: Fx,
    pub sr: u32,
    pub ch: usize,
    pub open: bool,
    #[cfg(windows)]
    editor_handle: Option<u64>,
    compat: bool,
    pub reopen: bool,
    started: bool,
    live_delay: u32,
    pub raw_gain: Option<Arc<AtomicU32>>,
}
#[derive(Default)]
pub struct Host {
    #[cfg(windows)]
    pub dialog_active: bool,
    pub route_changed: bool,
    pub level_changed: Option<std::time::Instant>,
    #[cfg(windows)]
    last_stack_check: Option<std::time::Instant>,
    pub slots: std::collections::BTreeMap<usize, Hosted>,
}
impl Host {
    #[cfg(windows)]
    pub fn editor_actions(
        &mut self,
        rack: &mut [Fx],
        allow_favorite: bool,
    ) -> Result<Option<(String, Fx)>> {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn RemovePropW(h: isize, name: *const u16) -> isize;
            fn GetPropW(h: isize, name: *const u16) -> isize;
            fn PostMessageW(h: usize, msg: u32, w: usize, l: isize) -> i32;
        }
        let key = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
        for (&i, h) in &mut self.slots {
            let Some(fx) = rack.get_mut(i) else { continue };
            if !h.open || fx.path != h.fx.path || fx.state != h.fx.state {
                continue;
            }
            if h.editor_handle.is_none() {
                h.editor_handle = h.chain.borrow_mut().editor_window(h.index)?;
            }
            let Some(hwnd) = h.editor_handle.map(|v| v as isize) else {
                continue;
            };
            // Read only properties of this slot's editor. No cross-thread SendMessage.
            unsafe {
                let toggle = RemovePropW(hwnd, key("Menta.SCToggle").as_ptr()) != 0;
                let change = RemovePropW(hwnd, key("Menta.Change").as_ptr());
                if (1..=721).contains(&change) && fx.routing.send.is_some() {
                    fx.routing.set_level((change - 601) as f32 / 10., None);
                    if let Some(gain) = &h.raw_gain {
                        gain.store(amp(fx.routing.level()).to_bits(), Ordering::Relaxed);
                    }
                    self.level_changed = Some(std::time::Instant::now());
                }
                let level = (fx.routing.level() * 10.).round() as isize + 601;
                if GetPropW(hwnd, key("Menta.Slot").as_ptr()) != (i + 1) as isize
                    || GetPropW(hwnd, key("Menta.Level").as_ptr()) != level
                {
                    PostMessageW(hwnd as usize, 0x8072, i + 1, level);
                }
                if allow_favorite && toggle {
                    let r = &mut fx.routing;
                    if r.send.is_some() || r.parked.is_some() {
                        std::mem::swap(&mut r.send, &mut r.parked);
                        self.route_changed = true;
                    } else if let Some((bus, _, channels)) =
                        sidechain::buses(&mut h.chain.borrow_mut(), h.index)?
                            .into_iter()
                            .next()
                    {
                        r.send = Some(sidechain::SendRoute {
                            source: 0,
                            bus,
                            channels,
                            db: 0.,
                        });
                        self.route_changed = true;
                    }
                }
                let display = GetPropW(hwnd, key("Menta.SC").as_ptr());
                if toggle || display == 0 || (display != 1 && (display == 3) != fx.routing.send.is_some()) {
                    let state = if display == 0
                        && sidechain::buses(&mut h.chain.borrow_mut(), h.index)?.is_empty()
                    {
                        1
                    } else if fx.routing.send.is_some() {
                        3
                    } else {
                        2
                    };
                    PostMessageW(hwnd as usize, 0x8071, state, 0);
                }
                if RemovePropW(hwnd, key("Menta.Toggle").as_ptr()) != 0 {
                    fx.on = !fx.on;
                }
                if (GetPropW(hwnd, key("Menta.Bypass").as_ptr()) != 0) == fx.on {
                    PostMessageW(hwnd as usize, 0x8000 + 112, usize::from(fx.on), 0);
                }
                if allow_favorite && RemovePropW(hwnd, key("Menta.Favorite").as_ptr()) != 0 {
                    let mut saved = fx.clone();
                    saved.routing = Default::default();
                    saved.on = true;
                    saved.state = h
                        .chain
                        .borrow_mut()
                        .save_state(h.index, StatePurpose::Project)?
                        .to_bytes();
                    return Ok(Some((
                        h.chain.borrow().plugins()[h.index].name.clone(),
                        saved,
                    )));
                }
            }
        }
        Ok(None)
    }

    #[cfg(windows)]
    fn maintain_editors(&mut self) {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetForegroundWindow() -> isize;
            fn GetActiveWindow() -> isize;
            fn GetWindow(h: isize, cmd: u32) -> isize;
            fn IsWindowVisible(h: isize) -> i32;
            fn IsIconic(h: isize) -> i32;
            fn SetWindowPos(
                window: isize,
                after: isize,
                x: i32,
                y: i32,
                w: i32,
                h: i32,
                flags: u32,
            ) -> i32;
        }
        let main = unsafe { GetActiveWindow() };
        let active = main != 0 && unsafe { GetForegroundWindow() } == main;
        if !active || !self.slots.values().any(|s| s.open) {
            self.last_stack_check = None;
            return;
        }
        if self
            .last_stack_check
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(80))
        {
            return;
        }
        self.last_stack_check = Some(std::time::Instant::now());
        let editors: Vec<_> = self
            .slots
            .values_mut()
            .filter(|s| s.open)
            .filter_map(|s| {
                if s.editor_handle.is_none() {
                    s.editor_handle = s.chain.borrow_mut().editor_window(s.index).ok().flatten();
                }
                s.editor_handle
            })
            .map(|h| h as isize)
            .collect();
        // Keep keyboard focus on the waveform. Move only our own window down by
        // one editor group. Never lower it past an unrelated visible application.
        unsafe {
            const NEXT: u32 = 2;
            const KEEP: u32 = 0x10 | 2 | 1;
            // In the steady state all editors are already above Menta.
            let mut above = GetWindow(main, 3);
            let mut found = 0;
            for _ in 0..512 {
                if above == 0 {
                    break;
                }
                if editors.contains(&above) {
                    found += 1;
                }
                above = GetWindow(above, 3);
            }
            if found == editors.len() {
                return;
            }
            let mut last = main;
            let mut gap = false;
            let mut hwnd = GetWindow(main, NEXT);
            for _ in 0..512 {
                if hwnd == 0 {
                    break;
                }
                let next = GetWindow(hwnd, NEXT);
                if IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
                    if editors.contains(&hwnd) {
                        if gap {
                            SetWindowPos(hwnd, main, 0, 0, 0, 0, KEEP | 0x4000);
                        } else {
                            last = hwnd;
                        }
                    } else {
                        gap = true;
                    }
                }
                hwnd = next;
            }
            if last != main && GetForegroundWindow() == main {
                SetWindowPos(main, last, 0, 0, 0, 0, KEEP);
            }
        }
    }
    pub fn service(&mut self, playing: bool) -> Result<bool> {
        let mut rebuild = false;
        #[cfg(windows)]
        if !self.dialog_active {
            self.maintain_editors();
        }
        for h in self.slots.values_mut() {
            if h.index != 0 {
                continue;
            }
            let mut chain = h.chain.borrow_mut();
            if chain.helper_monitor().exit_status().is_some() {
                anyhow::bail!("Rack process exited. Restart playback to reload saved settings.");
            }
            if let Some(status) = chain.realtime_status() {
                if !playing && status.running {
                    chain.stop_realtime()?;
                } else if playing && status.resync {
                    rebuild |= chain.resync_realtime()? != h.live_delay;
                }
            }
        }
        if !playing {
            for h in self.slots.values_mut().filter(|h| h.reopen) {
                h.reopen = false;
                let mut next = h.fx.prepare(h.sr, h.ch, true)?;
                next.open_editor(0)?;
                h.compat = windows_scale(&next.plugins()[0]);
                h.chain = std::rc::Rc::new(std::cell::RefCell::new(next));
                h.index = 0;
                h.started = false;
                #[cfg(windows)]
                {
                    h.editor_handle = None;
                }
                h.open = true;
            }
        }
        Ok(rebuild)
    }
    fn slot(&mut self, i: usize, fx: &Fx, sr: u32, ch: usize) -> Result<&mut Hosted> {
        if !self.slots.get(&i).is_some_and(|v| {
            v.matches(fx, sr, ch)
                && v.fx.routing.send.as_ref().map(|r| (r.bus, r.channels))
                    == fx.routing.send.as_ref().map(|r| (r.bus, r.channels))
                && v.chain.borrow().plugins().len() == 1
        }) {
            let reopen = self
                .slots
                .get(&i)
                .is_some_and(|v| v.open && v.matches(fx, sr, ch));
            let mut chain = fx.prepare(sr, ch, true)?;
            if reopen {
                chain.open_editor(0)?;
            }
            self.slots.insert(
                i,
                Hosted {
                    compat: windows_scale(&chain.plugins()[0]),
                    reopen: false,
                    started: false,
                    live_delay: 0,
                    raw_gain: None,
                    #[cfg(any(target_os = "macos", test))]
                    comparison: Comparison::default(),
                    chain: std::rc::Rc::new(std::cell::RefCell::new(chain)),
                    index: 0,
                    fx: fx.clone(),
                    sr,
                    ch,
                    open: reopen,
                    #[cfg(windows)]
                    editor_handle: None,
                },
            );
        }
        Ok(self.slots.get_mut(&i).unwrap())
    }
    pub fn capture(&mut self, fx: &mut [Fx], force: bool) -> Result<bool> {
        let mut changed = false;
        self.slots.retain(|i, h| {
            fx.get(*i)
                .is_some_and(|f| f.path == h.fx.path && f.state == h.fx.state)
        });
        for (&i, h) in &mut self.slots {
            if !h.open {
                continue;
            }
            let open = h.chain.borrow_mut().editor_open(h.index)?;
            if force || !open {
                h.open = open;
                #[cfg(windows)]
                if !open {
                    h.editor_handle = None;
                }
                if !open && h.compat != windows_scale(&h.chain.borrow().plugins()[h.index]) {
                    h.reopen = true;
                }
                let state = h
                    .chain
                    .borrow_mut()
                    .save_state(h.index, StatePurpose::Project)?
                    .to_bytes();
                fx[i].state = state.clone();
                h.fx.state = state;
                changed = true;
            }
        }
        Ok(changed)
    }
}
enum Stage {
    Gain(f32),
    Vst(Box<RealtimeEndpoint>, Option<sidechain::Feed>),
}
pub struct Processor {
    stages: Vec<Stage>,
    gains: [f32; 3],
    pending: MeterFrame,
    delay: Vec<[f32; 2]>,
    write: usize,
    ev: Events,
    produced: Events,
}
// Only between transports, on the control thread. Some VST3s retain
// delayed samples across deactivation. Drain their reported pipeline
// before installing a new ring, without consuming any source frames.
fn clear_history(chain: &mut Chain, sr: u32, ch: usize, aux: usize) -> Result<()> {
    chain.reset()?;
    let delay = chain.latency() as usize;
    ensure!(delay <= sr as usize * 30, "Excessive plugin latency");
    let zero = [0f32; Q];
    let mut left = [0f32; Q];
    let mut right = [0f32; Q];
    let events = Events::new();
    let mut produced = Events::for_block();
    // Bound the extra decay time for filters and effects with self-noise.
    // This is discarded pre-roll. Never gate or trim the actual audio.
    const MAX_EXTRA_BLOCKS: usize = 64;
    for block in 0..delay.div_ceil(Q) + MAX_EXTRA_BLOCKS {
        chain.process_audio_f32(
            &BlockContext::new(Q),
            &[&zero[..]; 4][..ch + aux],
            &mut [&mut left[..], &mut right[..]][..ch],
            &[],
            &events,
            &mut produced,
        )?;
        if block >= delay.div_ceil(Q) && left.iter().chain(&right).all(|v| *v == 0.) {
            break;
        }
    }
    Ok(())
}

impl Processor {
    pub fn new(host: &mut Host, fx: &[Fx], sr: u32, ch: usize) -> Result<Self> {
        Self::build(host, fx, sr, ch, true)
    }
    pub(crate) fn build(
        host: &mut Host,
        fx: &[Fx],
        sr: u32,
        ch: usize,
        shared: bool,
    ) -> Result<Self> {
        let steps = plan(fx)?;
        let grouped = shared && host.sync_group(fx, sr, ch)?;
        let mut installed = false;
        let mut stages = vec![];
        let mut latency = 0usize;
        for step in steps {
            let (i, f) = match step {
                Step::Gain(g) => {
                    stages.push(Stage::Gain(g));
                    continue;
                }
                Step::Plugin(i, f) => (i, f),
            };
            // Solo el retardo acumulado ANTES del receptor. El bloque
            // original y el detector todavía no han cruzado su auxiliar.
            let feed = f.routing.send.as_ref().map(|r| sidechain::Feed::new(latency, r));
            let slot = if grouped {
                if installed {
                    continue;
                }
                installed = true;
                let group = host
                    .slots
                    .get(&i)
                    .context("Missing rack slot")?
                    .chain
                    .clone();
                let mut leader = None;
                {
                    let mut chain = group.borrow_mut();
                    chain.stop_realtime()?;
                    for (&position, s) in &host.slots {
                        if !std::rc::Rc::ptr_eq(&s.chain, &group) {
                            continue;
                        }
                        if s.index == 0 {
                            leader = Some(position);
                        }
                        let bypass = !fx[position].on;
                        if chain.host_bypass(s.index)? != bypass {
                            chain.set_host_bypass(s.index, bypass)?;
                        }
                    }
                }
                host.slots
                    .get_mut(&leader.context("Missing group leader")?)
                    .unwrap()
            } else {
                host.slot(i, f, sr, ch)?
            };
            slot.raw_gain = feed.as_ref().map(|f| f.target.clone());
            let mut chain = slot.chain.borrow_mut();
            let c = &mut *chain;
            if !grouped {
                c.stop_realtime()?;
            }
            if slot.started {
                clear_history(c, sr, ch, feed.as_ref().map_or(0, |f| f.channels))?;
            }

            let lead = 2;
            let ep = c.realtime_endpoint(&RealtimeConfig::new(Q).with_latency(lead))?;
            slot.live_delay = c.start_realtime()?;
            slot.started = true;
            latency += slot.live_delay as usize;
            ensure!(latency <= sr as usize * 30, "Excessive rack latency");
            stages.push(Stage::Vst(Box::new(ep), feed));
        }
        Ok(Self {
            stages,
            gains: [1., 1., 0.],
            pending: MeterFrame::default(),
            delay: vec![[0.; 2]; latency],
            write: 0,
            ev: Events::new(),
            produced: Events::for_block(),
        })
    }
    pub fn latency(&self) -> usize {
        self.delay.len()
    }
    pub fn process(
        &mut self,
        mut samples: [[f32; Q]; 2],
        ch: usize,
        controls: &Controls,
    ) -> [[f32; Q]; 2] {
        let original = samples;
        let mut aligned = original;
        if !self.delay.is_empty() {
            for j in 0..Q {
                for c in 0..ch {
                    std::mem::swap(&mut self.delay[self.write][c], &mut aligned[c][j]);
                }
                self.write += 1;
                if self.write == self.delay.len() {
                    self.write = 0;
                }
            }
        }
        let mut output = [[0.; Q]; 2];
        // Bounded read: reuse the last complete block if the writer is mid-update.
        if let Some(gains) = controls.snapshot() {
            self.gains = gains;
        }
        let [input, out_gain, dry] = self.gains;
        audio_engine::apply_gain(samples[..ch].as_flattened_mut(), input);
        for stage in &mut self.stages {
            match stage {
                Stage::Gain(g) => {
                    audio_engine::apply_gain(samples[..ch].as_flattened_mut(), *g);
                }
                Stage::Vst(ep, feed) => {
                    let [l, r] = &mut output;
                    let mut dst: [&mut [f32]; 2] = [l, r];
                    let mut side = [[0.; Q]; 2];
                    let mut src: [&[f32]; 4] = [&samples[0], &samples[1], &[], &[]];
                    let mut inputs = ch;
                    if let Some(f) = feed {
                        f.read(&original, ch, &mut side);
                        src[ch] = &side[0];
                        src[ch + 1] = &side[1];
                        inputs += f.channels;
                    }
                    if ep
                        .process_audio_f32(
                            &BlockContext::new(Q),
                            &src[..inputs],
                            &mut dst[..ch],
                            &[],
                            &self.ev,
                            &mut self.produced,
                        )
                        .is_err()
                    {
                        output.fill([0.; Q]);
                    }
                    std::mem::swap(&mut samples, &mut output);
                }
            }
        }

        for c in 0..ch {
            let mut peak = [0f32; 2];
            let mut clips = 0;
            for j in 0..Q {
                let src = original[c][j];
                let v = blend(samples[c][j] * out_gain, aligned[c][j], dry);
                samples[c][j] = if v.is_finite() { v } else { 0. };
                peak[0] = peak[0].max((src * input).abs());
                peak[1] = peak[1].max(v.abs());
                clips += u32::from(v.abs() >= 1.);
            }
            for k in 0..2 {
                let old = &mut self.pending.peaks[c + 2 * k];
                *old = old.max(peak[k]);
            }
            self.pending.clips[c] = self.pending.clips[c].saturating_add(clips);
        }
        if controls.meters.publish(self.pending) {
            self.pending = MeterFrame::default();
        }
        samples
    }
}
// El rack serializa rutas. Para AU guardamos la clase registrada y un nombre visible.
#[cfg(target_os = "macos")]
pub fn audio_units(force: bool) -> Result<Vec<(PathBuf, (String, String))>> {
    use std::collections::BTreeMap;
    let helper = std::env::current_exe()?;
    let catalog = Scanner::without_cache(&helper)
        .directories(Vec::new())
        .discover();
    let file = home().join("au-editors-v1.json");
    let old: BTreeMap<String, (String, bool)> = std::fs::read(&file)
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default();
    let mut current = BTreeMap::new();
    let mut units = Vec::new();
    let mut options = SpawnOptions::default();
    options
        .environment
        .push(("MENTA_AU_PROBE".into(), "1".into()));
    for (plugin, info) in catalog.plugins() {
        if !is_effect(info) {
            continue;
        }
        let id = info.id.class_id().as_str();
        let visible = match old.get(id) {
            Some((version, ok)) if !force && *version == info.version => *ok,
            _ => {
                // La API de AU solo confirma la vista al pedirla en el hilo principal del auxiliar.
                let result = Chain::spawn(&helper, &[ChainSlot::new(plugin)], &options).and_then(
                    |mut chain| {
                        chain.open_editor(0)?;
                        chain.close_editor(0)
                    },
                );
                match result {
                    Ok(()) => true,
                    Err(plughost::Error::Operation { failure, .. })
                        if failure.kind == FailureKind::Unsupported =>
                    {
                        false
                    }
                    Err(e) => {
                        eprintln!("AU {}: {e:?}", info.name);
                        continue;
                    }
                }
            }
        };
        current.insert(id.to_owned(), (info.version.clone(), visible));
        if visible {
            let name = info.name.replace('/', "-");
            let path = PathBuf::from("menta-au")
                .join(id)
                .join(format!("{name} [AU].component"));
            units.push((path, (info.vendor.clone(), "Audio Unit".into())));
        }
    }
    if !current.is_empty()
        && let Ok(mut tmp) = tempfile::NamedTempFile::new_in(home())
        && serde_json::to_writer(&mut tmp, &current).is_ok()
    {
        let _ = tmp.persist(file);
    }
    Ok(units)
}

fn resolve_effect(helper: &std::path::Path, path: &std::path::Path) -> Result<(PluginRef, bool)> {
    #[cfg(target_os = "macos")]
    if let Ok(key) = path.strip_prefix("menta-au") {
        let id = key.parent().and_then(|p| p.to_str()).unwrap_or_default();
        ensure!(
            id.len() == 24 && id.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid Audio Unit ID"
        );
        return Ok((PluginRef::audio_unit(id), false));
    }
    let scan = inspected(helper, path, false)?;
    let (plugin, info) = scan
        .plugins()
        .into_iter()
        .find(|(_, i)| is_effect(i))
        .context("Missing audio effect")?;
    Ok((plugin, windows_scale(info)))
}

fn is_effect(info: &PluginInfo) -> bool {
    info.kind == PluginKind::Effect
        && !info.categories.iter().any(|s| {
            matches!(
                s.to_ascii_lowercase().as_str(),
                "instrument" | "synth" | "generator" | "onlyara"
            )
        })
}
pub fn inspect_effect(path: &std::path::Path) -> Result<(String, String)> {
    let scan = inspected(&std::env::current_exe()?, path, true)?;
    let (_, info) = scan
        .plugins()
        .into_iter()
        .find(|(_, i)| is_effect(i))
        .context("Only VST3 audio effects can be inserted")?;
    let category = info
        .categories
        .iter()
        .find(|s| !matches!(s.as_str(), "Fx" | "Effect" | "Mono" | "Stereo" | ""))
        .cloned()
        .unwrap_or_else(|| "Other".into());
    Ok((info.vendor.clone(), category))
}

#[cfg(test)]
mod sync_tests {
    #[test]
    fn pipeline_only_adjacent_distinct_inserts() {
        use super::*;
        let make = |name: &str| Fx {
            on: true,
            empty: false,
            path: Some(name.into()),
            ..Fx::vacant()
        };
        let a = make("a.vst3");
        let b = make("b.vst3");
        let pair = [Step::Plugin(0, &a), Step::Plugin(2, &b)];
        assert!(offline_pair(&pair, &[&a, &b]));
        assert!(!offline_pair(&pair, &[&a, &a]));
        assert!(!offline_pair(&pair, &[&a, &make("au:1234")]));
        assert!(!offline_pair(&pair, &[&a]));
        assert!(!offline_pair(
            &[Step::Plugin(0, &a), Step::Gain(0.5), Step::Plugin(2, &b)],
            &[&a, &b]
        ));
        let mut sc = b.clone();
        sc.routing.send = Some(sidechain::SendRoute {
            source: 0,
            bus: 1,
            channels: 2,
            db: 0.,
        });
        assert!(!offline_pair(&pair, &[&a, &sc]));
    }
    #[test]
    fn idle_pool_expiry_does_not_hold_owner() {
        let pool = super::OfflinePool::default();
        let weak = std::sync::Arc::downgrade(&pool.0);
        pool.park(Vec::new());
        assert!(!pool.0.lock().unwrap().timer);
        drop(pool);
        assert!(weak.upgrade().is_none());
    }
    #[test]
    fn helper_identity_includes_state_and_format() {
        let key = |state, sr, ch| super::OfflineKey {
            module: vec![],
            state: vec![state],
            sr,
            ch,
        };
        let base = key(1, 48000, 2);
        assert!(base == key(1, 48000, 2));
        assert!(base != key(2, 48000, 2));
        assert!(base != key(1, 44100, 2));
        assert!(base != key(1, 48000, 1));
    }

    #[test]
    fn scan_stamp_tracks_module_changes() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("test.vst3");
        assert!(super::stamp(&path).is_none());
        std::fs::write(&path, b"v1")?;
        let original = super::stamp(&path).unwrap();
        assert_eq!(super::stamp(&path).as_ref(), Some(&original));
        std::fs::write(&path, b"updated")?;
        assert_ne!(super::stamp(&path), Some(original));
        Ok(())
    }

    use super::*;
    #[test]
    fn meter_handoff() {
        let bus = MeterBus::default();
        let mut total = 0u64;
        std::thread::scope(|scope| {
            let job = scope.spawn(|| {
                for i in 1..=100000 {
                    let f = MeterFrame {
                        peaks: [i as f32; 4],
                        clips: [1, 2],
                    };
                    while !bus.publish(f) {
                        std::hint::spin_loop();
                    }
                }
            });
            loop {
                let last = job.is_finished();
                let f = bus.read();
                assert_eq!(f.clips[1], 2 * f.clips[0]);
                assert_eq!(f.peaks, [f.peaks[0]; 4]);
                total += f.clips[0] as u64;
                if last {
                    break;
                }
            }
        });
        assert_eq!(total, 100000);
    }
    #[test]
    fn one_snapshot_per_quantum() -> Result<()> {
        let controls = Controls::default();
        let mut processor = Processor::new(&mut Host::default(), &[], 48000, 2)?;
        let signal = [[0.125; Q]; 2];
        controls.set(6., -3., 0.25);
        let previous = processor.process(signal, 2, &controls);
        // Suspend publication between updating the input and output.
        controls.generation.fetch_add(1, Ordering::SeqCst);
        controls.input.store(0, Ordering::SeqCst);
        assert_eq!(processor.process(signal, 2, &controls), previous);
        controls.dry.store(0, Ordering::SeqCst);
        controls.generation.fetch_add(1, Ordering::SeqCst);
        assert_eq!(processor.process(signal, 2, &controls), [[0.; Q]; 2]);
        Ok(())
    }
    #[test]
    fn live_offline_parity() -> Result<()> {
        let gain = |g| Fx {
            routing: Default::default(),
            empty: false,
            on: true,
            path: None,
            state: vec![],
            gain: g,
        };
        let rack = [
            gain(2.),
            Fx {
                empty: true,
                ..gain(40.)
            },
            Fx {
                on: false,
                ..gain(-40.)
            },
            gain(-8.),
        ];
        let mut offline = vec![gain(3.)];
        offline.extend_from_slice(&rack);
        offline.push(gain(-2.));
        for ch in [1, 2] {
            let audio = Audio {
                sr: 48000,
                ch,
                x: crate::pcm::Pcm::new(
                    (0..(Q * 2 + 17) * ch)
                        .map(|i| (i as f32 * 0.01).sin())
                        .collect(),
                ),
                ..Default::default()
            };
            let mut processor = Processor::new(&mut Host::default(), &rack, 48000, ch)?;
            let controls = Controls::default();
            for dry in [0., 0.35, 1.] {
                controls.set(3., -2., dry);
                let expected = mixed(audio.clone(), &offline, false, dry)?;
                for (part, reference) in audio.x.chunks(Q * ch).zip(expected.x.chunks(Q * ch)) {
                    let mut block = [[0.; Q]; 2];
                    for (i, x) in part.iter().enumerate() {
                        block[i % ch][i / ch] = *x;
                    }
                    let result = processor.process(block, ch, &controls);
                    for (i, x) in reference.iter().enumerate() {
                        assert_eq!(result[i % ch][i / ch], *x);
                    }
                }
            }
        }
        Ok(())
    }
}

mod offline;
mod pipeline;
mod shared;
pub mod sidechain;

#[cfg(test)]
pub(crate) mod realtime_probe;
