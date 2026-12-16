#![windows_subsystem = "windows"]
mod aiff;
mod app;
mod capture;
mod progress;
mod audio;
mod pcm;
mod read_ahead;
mod recovery;
mod journal;
mod codecs;
mod doc;
use audio_engine::offline as dsp;
mod flac;
mod mp3;
#[cfg(windows)]
mod mme;
mod output;
mod rack;
mod ui;
mod wave;
use audio::*;
use rack::*;
fn main() -> std::process::ExitCode {
    if plughost_helper::started_as_helper() {
        #[cfg(windows)]
        {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn SetProcessDpiAwarenessContext(context: isize) -> i32;
            }
            // Use physical coordinates on plugin-created threads too, before initializing any GUI.
            unsafe {
                SetProcessDpiAwarenessContext(
                    if std::env::var("MENTA_DPI").as_deref() == Ok("windows") {
                        -1
                    } else {
                        -4
                    },
                );
            }
        }
        return plughost_helper::run();
    }
    if std::env::args().nth(1).as_deref() == Some("--scan-effects") {
        let mut app = app::App::default();
        app.scan_effects(true);
        while app.desk.scanning.is_some() {
            app.poll_scan();
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        return std::process::ExitCode::SUCCESS;
    }
    if std::env::args().nth(1).as_deref() == Some("--verify") {
        let r = verify();
        std::fs::write(home().join("verify.txt"), format!("{r:?}")).unwrap();
        return if r.is_ok() {
            std::process::ExitCode::SUCCESS
        } else {
            std::process::ExitCode::FAILURE
        };
    }
    ui::start().unwrap();
    std::process::ExitCode::SUCCESS
}
fn verify() -> anyhow::Result<()> {
    let path = std::env::args().nth(2).unwrap();
    let a = Audio::read(path.as_ref())?;
    let mut f = Fx {
        routing: Default::default(),
        empty: false,
        on: true,
        path: Some(std::env::args().nth(3).unwrap().into()),
        gain: 0.,
        state: vec![],
    };
    #[cfg(target_os = "macos")]
    if let Some(id) = std::env::args().nth(3).unwrap().strip_prefix("au:") {
        f.path = Some(audio_units(false)?.into_iter()
            .map(|(path, _)| path)
            .find(|path| path.starts_with(std::path::Path::new("menta-au").join(id)))
            .ok_or_else(|| anyhow::anyhow!("Audio Unit missing from catalog"))?);
    }
    if std::env::args().any(|s| s == "--live") {
        let mut app = app::App::default();
        app.docs.push(doc::Doc::new(path.clone().into(), a.clone()));
        app.add_plugin(f.path.clone().unwrap());
        anyhow::ensure!(
            app.player.is_none() && app.host.slots.get(&0).is_some_and(|h| h.open),
            "Automatic editor failed: {}",
            app.report
        );
        #[cfg(windows)]
        if std::env::args().any(|s| s == "--recall") {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn PostMessageW(hwnd: usize, msg: u32, w: usize, l: isize) -> i32;
            }
            for _ in 0..95 {
                app.monitor()?;
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            let mut c = app.host.slots[&0].chain.borrow_mut();
            let hwnd = c.editor_window(0)?.unwrap();
            let size = c.editor_size(0)?;
            drop(c);
            if std::env::args().any(|s| s == "--check-toolbar") {
                #[link(name = "user32")]
                unsafe extern "system" {
                    fn GetCursorPos(p: *mut [i32; 2]) -> i32;
                    fn SetCursorPos(x: i32, y: i32) -> i32;
                    fn ClientToScreen(h: usize, p: *mut [i32; 2]) -> i32;
                    fn IsWindowVisible(hwnd: isize) -> i32;
                    fn GetDpiForWindow(hwnd: usize) -> u32;
                    fn GetPropW(hwnd: isize, key: *const u16) -> isize;
                    fn SetThreadDpiAwarenessContext(ctx: isize) -> isize;
                }
                let old = unsafe { SetThreadDpiAwarenessContext(-4) };
                let dpi = unsafe { GetDpiForWindow(hwnd as usize) } as i32;
                let w = size.unwrap().0 as i32 * 96 / dpi;
                let icon = if w < 320 { 20 } else { 26 };
                let inset = ((w - 212) / 2).clamp(0, 5);
                app.host.editor_actions(&mut app.prefs.rack, true)?;
                std::thread::sleep(std::time::Duration::from_millis(150));
                let side =
                    !crate::rack::sidechain::buses(&mut app.host.slots[&0].chain.borrow_mut(), 0)?
                        .is_empty();
                let field = (w
                    - 2 * inset
                    - if w < 320 { 0 } else { 12 }
                    - icon * (if side { 8 } else { 6 })
                    - if w < 485 { 52 } else { 66 }
                    - 16)
                    .clamp(0, 288);
                let preset = 3 * icon + 8 + if w < 320 { 0 } else { 12 } + if side { 2 * icon + 4 } else { 0 };
                for (index, x) in [icon / 2, icon / 2, preset + field + 2 * icon + icon / 2]
                    .into_iter()
                    .enumerate()
                {
                    let pos = ((54 * dpi / 96) << 16) | ((inset + x) * dpi / 96);
                    anyhow::ensure!(
                        unsafe { PostMessageW(hwnd as usize, 0x201, 1, pos as isize) } != 0
                    );
                    std::thread::sleep(std::time::Duration::from_millis(180));
                    let favorite = app.host.editor_actions(&mut app.prefs.rack, true)?;
                    anyhow::ensure!(app.prefs.rack[0].on == (index != 0), "Bypass out of sync");
                    if index == 2 {
                        let (_, effect) = favorite.ok_or_else(|| {
                            anyhow::anyhow!(
                                "Favorite request missing {dpi} {w} {field} {x} {size:?}"
                            )
                        })?;
                        anyhow::ensure!(
                            effect.on && !effect.state.is_empty() && effect.path == f.path
                        );
                        effect.chain(a.sr, a.ch)?;
                    }
                }
                let click = |x: i32| -> anyhow::Result<()> {
                    let pos = ((54 * dpi / 96) << 16) | ((inset + x) * dpi / 96);
                    anyhow::ensure!(unsafe { PostMessageW(hwnd as usize, 0x201, 1, pos as isize) } != 0);
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    Ok(())
                };
                let bank: Vec<_> = "Menta.Bank".encode_utf16().chain([0]).collect();
                let bank_x = icon + 4 + icon / 2;
                let copy_x = bank_x + icon + if w < 320 { 0 } else { 12 };
                for (x, expected) in [(bank_x, 2), (copy_x, 2), (bank_x, 1), (copy_x, 1)] {
                    click(x)?;
                    anyhow::ensure!(unsafe { GetPropW(hwnd as isize, bank.as_ptr()) } == expected, "Unexpected A/B bank");
                }
                if side {
                    let toggle = copy_x + icon + 4;
                    for (step, enabled) in [true, false, true, false].into_iter().enumerate() {
                        click(toggle)?;
                        app.host.editor_actions(&mut app.prefs.rack, true)?;
                        let route = &mut app.prefs.rack[0].routing;
                        anyhow::ensure!(route.send.is_some() == enabled && route.parked.is_some() != enabled);
                        if let Some(send) = route.send.as_mut() {
                            anyhow::ensure!(send.source == 0 && send.db == if step == 0 { 0. } else { -9. });
                            send.db = -9.;
                        } else {
                            anyhow::ensure!(route.parked.as_ref().unwrap().db == -9.);
                        }
                    }
                    app.host.editor_actions(&mut app.prefs.rack, true)?;
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    let x = (inset + toggle + icon) * dpi / 96;
                    let pos = |y| (((y * dpi / 96) << 16) | x) as isize;
                    let drag = || unsafe {
                        PostMessageW(hwnd as usize, 0x201, 1, pos(54));
                        PostMessageW(hwnd as usize, 0x200, 1, pos(34));
                        PostMessageW(hwnd as usize, 0x202, 0, pos(34));
                        std::thread::sleep(std::time::Duration::from_millis(150));
                    };
                    drag();
                    unsafe { PostMessageW(hwnd as usize, 0x203, 1, pos(54)); }
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    app.host.editor_actions(&mut app.prefs.rack, true)?;
                    let route = &app.prefs.rack[0].routing;
                    anyhow::ensure!(route.send.is_none() && route.level() == -9., "Disabled knob changed");
                    click(toggle)?;
                    app.host.editor_actions(&mut app.prefs.rack, true)?;
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    drag();
                    app.host.editor_actions(&mut app.prefs.rack, true)?;
                    let route = &app.prefs.rack[0].routing;
                    anyhow::ensure!(route.send.is_some() && (route.level() + 3.).abs() < 0.4, "Knob drag failed: {}", route.level());
                    unsafe { PostMessageW(hwnd as usize, 0x203, 1, pos(54)); }
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    app.host.editor_actions(&mut app.prefs.rack, true)?;
                    anyhow::ensure!(app.prefs.rack[0].routing.level() == 0., "Knob reset failed");
                }
                let prop = |key: &str| unsafe {
                    GetPropW(hwnd as isize, key.encode_utf16().chain([0]).collect::<Vec<_>>().as_ptr())
                };
                anyhow::ensure!(prop("Menta.Slot") == 1, "Missing slot");
                for x in [bank_x, copy_x, copy_x + icon + 4, copy_x + 2 * icon + 4].into_iter().take(if side {4} else {2}) {
                    let mut before = [0,0];
                    let mut point = [(inset + x) * dpi / 96, 54 * dpi / 96];
                    unsafe {
                        GetCursorPos(&mut before);
                        ClientToScreen(hwnd as usize, &mut point);
                        SetCursorPos(point[0], point[1]);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(550));
                    let shown = unsafe { IsWindowVisible(prop("Menta.Tip")) } != 0;
                    unsafe { SetCursorPos(before[0], before[1]); }
                    anyhow::ensure!(shown, "Tooltip missing at {x}");
                }
                unsafe {
                    SetThreadDpiAwarenessContext(old);
                }
            }
            // WM_CLOSE exercises the title bar path, not an explicit host unload.
            anyhow::ensure!(unsafe { PostMessageW(hwnd as usize, 0x10, 0, 0) } != 0);
            std::thread::sleep(std::time::Duration::from_millis(180));
            app.monitor()?;
            anyhow::ensure!(!app.host.slots[&0].open && !app.prefs.rack[0].state.is_empty());
            app.editor(0);
            let mut c = app.host.slots[&0].chain.borrow_mut();
            anyhow::ensure!(
                c.editor_open(0)? && c.editor_window(0)? == Some(hwnd) && c.editor_size(0)? == size,
                "Editor was not retained"
            );
        }
        f = app.prefs.rack[0].clone();
        let mut host = app.host;
        let processor = Processor::new(&mut host, &[f.clone()], a.sr, a.ch)?;
        // Exercise the actual realtime plugin endpoint without sending the probe to hardware.
        let mut probe = processor;
        let controls = Controls::default();
        controls.set(0., 0., 0.);
        let peak = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let measured = peak.clone();
        let mut pos = 0;
        let device = output::Output::new(&Default::default())?;
        let ch = a.ch;
        let rate = device.rate();
        let mut phase = 0u64;
        let stream = device.run(move || {
            phase += a.sr as u64;
            while phase >= rate as u64 {
                phase -= rate as u64;
                if pos == 0 {
                    let mut signal = [[0.; Q]; 2];
                    for c in &mut signal {
                        for (i, v) in c.iter_mut().enumerate() {
                            *v = 0.02 * (i as f32 * std::f32::consts::TAU / 32.).sin();
                        }
                    }
                    let block = probe.process(signal, ch, &controls);
                    let value = block[0].iter().copied().map(f32::abs).fold(0., f32::max);
                    measured.fetch_max(value.to_bits(), std::sync::atomic::Ordering::Relaxed);
                }
                pos = (pos + 1) % Q;
            }
            [0.; 2]
        })?;
        for _ in 0..25 {
            std::thread::sleep(std::time::Duration::from_millis(30));
            host.service(true)?;
        }
        drop(stream);
        anyhow::ensure!(
            f32::from_bits(peak.load(std::sync::atomic::Ordering::Relaxed)) > 0.00001,
            "Silent realtime endpoint"
        );
        let h = host.slots.get_mut(&0).unwrap();
        anyhow::ensure!(h.chain.borrow_mut().editor_open(0)?, "Editor did not open");
        h.chain.borrow_mut().close_editor(0)?;
        h.chain.borrow_mut().stop_realtime()?;
        let preset = h.chain.borrow_mut().export_preset(0)?;
        if f.path.as_ref().is_some_and(|p| p.starts_with("menta-au")) {
            anyhow::ensure!(preset.starts_with(b"<?xml"), "Invalid AU preset");
        } else {
            anyhow::ensure!(preset.starts_with(b"VST3"), "Invalid native preset");
        }
        h.chain.borrow_mut().import_preset(0, &preset)?;
        f.state = h
            .chain
            .borrow_mut()
            .save_state(0, plughost::StatePurpose::Project)?
            .to_bytes();
    }
    let mut c = f.chain(a.sr, a.ch)?;
    f.state = c.save_state(0, plughost::StatePurpose::Project)?.to_bytes();
    drop(c);
    anyhow::ensure!(a.len() > 24000, "Probe needs more than 24000 frames");
    let mut pulse = a.clone();
    let x = pulse.x.edit();
    x.fill(0.);
    x[24000 * a.ch] = 0.5;
    let slots = if std::env::args().any(|s| s == "--double-rack") {
        vec![f.clone(), f]
    } else {
        vec![f]
    };
    let b = render_rack(pulse, &slots, false)?;
    let index =
        b.x.iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .unwrap()
            .0
            / a.ch;
    anyhow::ensure!(index == 24000, "Impulse at frame {index}");
    anyhow::ensure!(b.len() == a.len() && b.stats()?.peak > 0., "Bad render");
    Ok(())
}

#[cfg(test)]
mod tests;
