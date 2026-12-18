#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod about_panel;
mod host;
mod interface;
mod player;
mod status_help;
mod teaching;
mod vector_icon;
mod velocity;

use velocity::{CURVES, VelocityCurve};

use eframe::egui::*;
use host::Host;
use player::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    ffi::{CString, c_char},
    time::{Duration, Instant},
};

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct Row {
    id: String,
    name: String,
    maker: String,
    format: String,
    disabled: bool,
    favorite: bool,
    path: String,
}

#[derive(Deserialize)]
struct ScanIssue {
    path: String,
    name: String,
    reason: String,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Snapshot {
    pressed: [u32; 4],
    held: [u32; 4],
    meters: [f32; 2],
    plugin_peak: f32,
    audio_load: f32,
    muted: bool,
    slot_memory: u64,
    midi: u32,
    pitch_bend: i16,
    velocity_sample: u32,
    mod_wheel: u8,
    beat: u32,
    scanning: bool,
    scan_cancelled: bool,
    loading: bool,
    load_completion: Value,
    failures: usize,
    scan_done: usize,
    scan_total: usize,
    host_notice: String,
    learned: i32,
    instrument: String,
    instrument_id: String,
    session: String,
    session_dirty: bool,
    audio_error: String,
    folders: Vec<String>,
    plugins: Vec<Row>,
    sessions: Vec<Row>,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
struct Devices {
    api: String,
    output: String,
    rate: u32,
    buffer: u32,
    midi_input: String,
    channel: u8,
    systems: Vec<String>,
    outputs: Vec<String>,
    inputs: Vec<RowInput>,
    rates: Vec<u32>,
    buffers: Vec<u32>,
    pair: u32,
    pairs: Vec<u32>,
    level: i32,
}

#[derive(Clone, Deserialize, Serialize)]
struct RowInput {
    id: String,
    name: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Controls {
    gain: f32,
    octave: i8,
    transpose: i8,
    width: f32,
    pan: f32,
    curve: usize,
    hardness: f32,
    min: u8,
    max: u8,
    cc: [u8; 3],
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            gain: 1.0,
            octave: 0,
            transpose: 0,
            width: 1.,
            pan: 0.,
            curve: 0,
            hardness: 0.,
            min: 0,
            max: 127,
            cc: [1, 64, 11],
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Player,
    Controls,
}

#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    Instruments,
    Sessions,
    Preferences,
    SaveSession,
    DeleteSession,
    About,
    ScanReport,
    Shortcuts,
    PreferencesShortcuts,
}

const VELOCITY_NOTE_FADE: Duration = Duration::from_millis(900);

struct App {
    host: Host,
    snapshot: Snapshot,
    ui_icons: interface::UiIcons,
    controls: Controls,
    saved_controls: Option<Controls>,
    view: View,
    tab_down: bool,
    toggle_controls_requested: bool,
    dialog: Option<Dialog>,
    modal: Option<Dialog>,
    error: String,
    query: String,
    focus_library_search: bool,
    plugin_filter: usize,
    scan_issues: Vec<ScanIssue>,
    selected: Option<String>,
    save_name: String,
    folders: Vec<String>,
    devices: Devices,
    draft_devices: Devices,
    draft_display: [bool; 3],
    clipping_until: Option<Instant>,
    meter_peaks: [f32; 2],
    plugin_peak: f32,
    meter_updated: Instant,
    keys: Vec<teaching::PianoKey>,
    notes: Vec<Note>,
    trails: Vec<Trail>,
    focus: Option<i32>,
    staff_closeup: bool,
    pointer_note: Option<u8>,
    pointer_playing: bool,
    show_status_bar: bool,
    dismissed_instrument_notice: bool,
    muted: bool,
    show_wheels: bool,
    click_on: bool,
    click_bpm: u16,
    click_volume: u8,
    last_metronome_beat: Option<Instant>,
    last_tempo_tap: Option<Instant>,
    tempo_intervals: VecDeque<Duration>,
    midi_activity: Option<Instant>,
    last_velocity_note: Option<Instant>,
    learn: Option<usize>,
    modulation: u8,
    bend: i16,
    pitch_dragging: bool,
}

impl App {
    fn new(mut host: Host) -> Self {
        let error = String::new();
        let display = host.call(json!({"op":"range"})).unwrap_or_default();
        let focus = display["focused"].as_bool().unwrap_or(false).then_some(2);
        let status_visible = display["statusVisible"].as_bool().unwrap_or(true);
        let mut app = Self {
            host,
            snapshot: Snapshot::default(),
            ui_icons: interface::UiIcons::load(),
            controls: Controls::default(),
            saved_controls: None,
            view: View::Player,
            tab_down: false,
            toggle_controls_requested: false,
            dialog: None,
            modal: None,
            error,
            query: String::new(),
            focus_library_search: false,
            plugin_filter: 0,
            scan_issues: Vec::new(),
            selected: None,
            save_name: String::new(),
            folders: vec![],
            devices: Devices::default(),
            draft_devices: Devices::default(),
            draft_display: [true, false, true],
            clipping_until: None,
            meter_peaks: [0.; 2],
            plugin_peak: 0.,
            meter_updated: Instant::now(),
            keys: teaching::piano_keys(),
            notes: vec![],
            trails: vec![],
            focus,
            staff_closeup: true,
            pointer_note: None,
            pointer_playing: false,
            show_status_bar: status_visible,
            dismissed_instrument_notice: false,
            muted: false,
            show_wheels: display["wheelsVisible"].as_bool().unwrap_or(true),
            click_on: false,
            click_bpm: 120,
            click_volume: DEFAULT_METRONOME_VOLUME,
            last_metronome_beat: None,
            last_tempo_tap: None,
            tempo_intervals: VecDeque::new(),
            midi_activity: None,
            last_velocity_note: None,
            learn: None,
            modulation: 0,
            bend: 0,
            pitch_dragging: false,
        };
        app.refresh_devices(json!({"op":"devices"}));
        app.send_controls();
        app
    }

    fn command(&mut self, request: Value) -> Option<Value> {
        match self.host.call(request) {
            Ok(value) => {
                self.error.clear();
                Some(value)
            }
            Err(error) => {
                self.error = error;
                None
            }
        }
    }

    fn scan_command(&self) -> Value {
        json!({"op":"scan", "retryFailures":true,
            "runner":std::env::current_exe().ok().and_then(|path| path.into_os_string().into_string().ok())})
    }

    fn controls_request(&self) -> Value {
        json!({
            "op":"controls", "gain":self.controls.gain,
            "transpose":i32::from(self.controls.octave) * 12 + i32::from(self.controls.transpose),
            "velocityMap": VelocityCurve::new(self.controls.curve, self.controls.hardness,
                self.controls.min, self.controls.max).table().as_slice(),
            "width":self.controls.width, "pan":self.controls.pan, "cc":self.controls.cc,
        })
    }

    fn send_controls(&mut self) {
        self.command(self.controls_request());
    }

    fn toggle_mute(&mut self) {
        let muted = !self.muted;
        if self.command(json!({"op":"mute","muted":muted})).is_some() {
            self.muted = muted;
        }
    }

    fn send_metronome(&mut self) {
        if !self.click_on {
            self.last_metronome_beat = None;
        }
        self.command(
            json!({"op":"click", "enabled":self.click_on, "bpm":self.click_bpm,
            "volume": f32::from(self.click_volume) / 100.}),
        );
    }

    fn refresh(&mut self) {
        self.host.tick();
        // Status includes an audio error field. Keep it separate from command errors.
        let status = self.host.call(json!({"op":"status"}));
        if let Err(error) = &status {
            self.error.clone_from(error);
        }
        let Ok(snapshot) = status
            .and_then(|data| serde_json::from_value::<Snapshot>(data).map_err(|e| e.to_string()))
        else {
            return;
        };
        if !snapshot.host_notice.is_empty() {
            self.error.clone_from(&snapshot.host_notice);
            if snapshot.host_notice.contains("Restarting audio") {
                self.host.restore_after_restart(vec![
                    json!({"op":"mute","muted":self.muted}),
                    self.controls_request(),
                    json!({"op":"click", "enabled":self.click_on,"bpm":self.click_bpm,
                    "volume": f32::from(self.click_volume) / 100.}),
                ]);
            }
        }
        if snapshot.pitch_bend != self.snapshot.pitch_bend {
            self.bend = snapshot.pitch_bend;
        }
        if snapshot.mod_wheel != self.snapshot.mod_wheel {
            self.modulation = snapshot.mod_wheel;
        }
        let now = Instant::now();
        if snapshot.velocity_sample != self.snapshot.velocity_sample {
            self.last_velocity_note = (snapshot.velocity_sample != 0).then_some(now);
        }
        if snapshot.beat != self.snapshot.beat {
            self.last_metronome_beat = Some(now);
        }
        if snapshot.midi != self.snapshot.midi {
            self.midi_activity = Some(now);
        }
        let changed =
            snapshot.held != self.snapshot.held || snapshot.pressed != self.snapshot.pressed;
        if let Some(index) = self.learn
            && (0..=119).contains(&snapshot.learned)
        {
            self.controls.cc[index] = snapshot.learned as u8;
            self.learn = None;
            self.send_controls();
        }
        if snapshot.load_completion.is_object() {
            if let Some(error) = snapshot.load_completion["error"].as_str() {
                self.error = error.to_owned();
            } else {
                self.finish_load(&snapshot.load_completion);
            }
        }
        let release = 10.0_f32.powf(-2.4 * now.duration_since(self.meter_updated).as_secs_f32());
        self.meter_updated = now;
        for (held, measured) in self.meter_peaks.iter_mut().zip(snapshot.meters) {
            *held = measured.max(*held * release);
        }
        self.plugin_peak = snapshot.plugin_peak.max(self.plugin_peak * release);
        if snapshot.meters.iter().any(|peak| *peak > 1.0) {
            self.clipping_until = Some(now + Duration::from_secs(7));
        }
        if snapshot.instrument.is_empty() != self.snapshot.instrument.is_empty()
            || snapshot.muted != self.snapshot.muted
        {
            self.dismissed_instrument_notice = false;
        }
        self.snapshot = snapshot;
        if !changed {
            return;
        }
        let is_pressed =
            |pitch: u8| self.snapshot.pressed[usize::from(pitch) / 32] & (1 << (pitch % 32)) != 0;
        let pitches = (0u8..128)
            .filter(|&pitch| self.snapshot.held[usize::from(pitch) / 32] & (1 << (pitch % 32)) != 0)
            .collect::<Vec<_>>();
        for trail in &mut self.trails {
            if trail.end.is_none() && !is_pressed(trail.midi) {
                trail.end = Some(now);
            }
        }
        for &midi in &pitches {
            if is_pressed(midi)
                && !self
                    .trails
                    .iter()
                    .any(|trail| trail.midi == midi && trail.end.is_none())
            {
                self.trails.push(Trail {
                    midi,
                    start: now,
                    end: None,
                });
            }
        }
        self.notes = teaching::staff_notes(&pitches)
            .into_iter()
            .map(|n| Note {
                midi: n.midi,
                pressed: is_pressed(n.midi),
                bass: n.bass,
                step: n.step,
                accidental: n.accidental,
                offset: f32::from(n.head_column),
                column: n.accidental_column as f32,
            })
            .collect();
    }

    fn open(&mut self, dialog: Dialog) {
        self.query.clear();
        self.focus_library_search = matches!(dialog, Dialog::Sessions | Dialog::Instruments);
        self.selected = None;
        self.plugin_filter = 0;
        self.error.clear();
        if dialog == Dialog::Preferences {
            self.folders.clone_from(&self.snapshot.folders);
            self.refresh_devices(json!({"op":"devices"}));
            self.draft_devices = self.devices.clone();
            self.draft_display = [self.show_status_bar, self.focus.is_some(), self.show_wheels];
        }
        if dialog == Dialog::Sessions {
            self.command(json!({"op":"refreshSessions"}));
        }
        if dialog == Dialog::SaveSession {
            self.save_name.clone_from(&self.snapshot.session);
        }
        self.dialog = Some(dialog);
    }

    fn refresh_devices(&mut self, request: Value) {
        if let Some(value) = self.command(request) {
            match serde_json::from_value(value) {
                Ok(devices) => self.devices = devices,
                Err(error) => self.error = error.to_string(),
            }
        }
    }

    fn load(&mut self, id: &str, session: bool) {
        let rows = if session {
            &self.snapshot.sessions
        } else {
            &self.snapshot.plugins
        };
        let label = rows
            .iter()
            .find(|row| row.id == id)
            .map_or(id, |row| row.name.as_str())
            .to_owned();
        let result = self.command(if session {
            json!({"op":"restore","file":id,"label":label})
        } else {
            json!({"op":"load","id":id,"label":label})
        });
        if let Some(value) = result
            && value["pending"] != true
        {
            self.finish_load(&value);
        }
    }

    fn finish_load(&mut self, result: &Value) {
        self.saved_controls = None;
        if let Ok(mut controls) = serde_json::from_value::<Controls>(result["controls"].clone()) {
            controls.curve = controls.curve.min(CURVES.len() - 1);
            controls.hardness = controls.hardness.clamp(-1., 1.);
            controls.min = controls.min.min(127);
            controls.max = controls.max.clamp(controls.min, 127);
            self.saved_controls = Some(controls.clone());
            self.controls = controls;
            self.send_controls();
        }
        self.dialog = None;
    }

    fn set_focused(&mut self, focused: bool) {
        self.focus = focused.then(|| self.focus.unwrap_or(2));
        let _ = self.host.call(json!({"op":"range", "focused":focused}));
    }
}

fn probe_plugin(arguments: &[String], factory_only: bool) -> i32 {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(if factory_only { 20 } else { 50 }));
        std::process::exit(124);
    });
    let Ok(path) = host::library_path() else {
        return 1;
    };
    let [format, identifier, result] = arguments else {
        return 1;
    };
    let (Ok(format), Ok(identifier), Ok(result)) = (
        CString::new(format.as_str()),
        CString::new(identifier.as_str()),
        CString::new(result.as_str()),
    ) else {
        return 1;
    };
    // Child process owns the library for this call and exits immediately on return.
    unsafe {
        let Ok(library) = libloading::Library::new(path) else {
            return 1;
        };
        let Ok(probe) =
            library
                .get::<unsafe extern "C" fn(*const c_char, *const c_char, *const c_char) -> i32>(
                    if factory_only {
                        b"marfil_probe_factory"
                    } else {
                        b"marfil_probe"
                    },
                )
        else {
            return 1;
        };
        probe(format.as_ptr(), identifier.as_ptr(), result.as_ptr())
    }
}

fn send_note(host: &mut Host, pitch: u8, velocity: u8) {
    let _ = host.call(json!({"op":"note", "pitch":pitch, "velocity":velocity}));
}

impl App {
    fn toggle_controls(&mut self) {
        self.view = match self.view {
            View::Player => View::Controls,
            View::Controls => View::Player,
        };
    }

    fn handle_shortcuts(&mut self, ui: &Ui) {
        let keys: Vec<_> = ui.input(|input| {
            input
                .events
                .iter()
                .filter_map(|event| match *event {
                    Event::Key {
                        key,
                        pressed: true,
                        repeat,
                        modifiers,
                        ..
                    } => Some((key, repeat, modifiers)),
                    _ => None,
                })
                .collect()
        });
        for (key, repeat, modifiers) in keys {
            if modifiers.command && !modifiers.alt && !modifiers.shift && !repeat {
                match key {
                    Key::I => self.open(Dialog::Instruments),
                    Key::O => self.open(Dialog::Sessions),
                    Key::S if !self.snapshot.instrument.is_empty() && !self.snapshot.loading => {
                        self.open(Dialog::SaveSession);
                    }
                    Key::E => self.open_instrument_editor(ui.ctx()),
                    Key::Comma => self.open(Dialog::Preferences),
                    _ => {}
                }
            } else if modifiers.is_none() {
                match key {
                    Key::ArrowLeft | Key::ArrowRight if !ui.ctx().egui_wants_keyboard_input() => {
                        let step = if key == Key::ArrowLeft { -1 } else { 1 };
                        self.focus = self.focus.map(|value| (value + step).clamp(0, 4));
                    }
                    Key::ArrowUp | Key::ArrowDown if !ui.ctx().egui_wants_keyboard_input() => {
                        let step = if key == Key::ArrowUp { 5 } else { -5 };
                        self.click_volume =
                            (i16::from(self.click_volume) + step).clamp(0, 100) as u8;
                        self.send_metronome();
                    }
                    _ if repeat => {}
                    Key::F => self.set_focused(self.focus.is_none()),
                    Key::X => self.toggle_mute(),
                    Key::P => {
                        let visible = !self.show_wheels;
                        if self
                            .command(json!({"op":"range", "wheelsVisible":visible}))
                            .is_some()
                        {
                            self.show_wheels = visible;
                        }
                    }
                    Key::M => {
                        self.click_on = !self.click_on;
                        self.send_metronome();
                    }
                    Key::T => self.tap_tempo(Instant::now()),
                    Key::Z => self.staff_closeup = !self.staff_closeup,
                    Key::Escape if self.view == View::Controls => self.view = View::Player,
                    Key::Escape => {
                        self.command(json!({"op":"panic"}));
                    }
                    Key::F1 => self.open(Dialog::Shortcuts),
                    _ => {}
                }
            }
            if self.dialog.is_some() {
                break;
            }
        }
    }

    fn open_instrument_editor(&mut self, ctx: &Context) {
        if self.snapshot.instrument.is_empty() || self.snapshot.loading {
            return;
        }
        let (fullscreen, center) = ctx.input(|input| {
            let viewport = input.viewport();
            (
                viewport.fullscreen.unwrap_or(false),
                viewport.outer_rect.map(|rect| rect.center()),
            )
        });
        self.command(json!({
            "op": "edit",
            "fullscreen": fullscreen,
            "center": center.map(|point| [point.x, point.y]),
        }));
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _: &Context, input: &mut RawInput) {
        // Egui assigns Tab focus before drawing the UI, so intercept it here.
        input.events.retain(|event| match *event {
            Event::Key {
                key: Key::Tab,
                pressed,
                modifiers,
                ..
            } => {
                if pressed && !self.tab_down && modifiers.is_none() && input.focused {
                    self.toggle_controls_requested = !self.toggle_controls_requested;
                }
                self.tab_down = pressed;
                false
            }
            Event::WindowFocused(false) => {
                self.tab_down = false;
                self.toggle_controls_requested = false;
                true
            }
            _ => true,
        });
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.refresh();
        let toggle_controls = std::mem::take(&mut self.toggle_controls_requested);
        if self.dialog.is_none() && !ui.ctx().text_edit_focused() && !Popup::is_any_open(ui.ctx()) {
            if toggle_controls {
                self.toggle_controls();
            }
            self.handle_shortcuts(ui);
        }
        let bounds = ui.max_rect();
        let canvas = Canvas {
            origin: bounds.min,
            sx: bounds.width() / 1200.,
            sy: bounds.height() / WINDOW_HEIGHT,
        };
        // Match Marfil's standalone layout: the footer takes space from the
        // controls above the keyboard, while the keybed keeps its own scale.
        let upper = if self.show_status_bar {
            let footer_height = WINDOW_HEIGHT - STATUS_TOP;
            Canvas {
                sy: canvas.sy * (KEYBOARD_TOP - footer_height) / KEYBOARD_TOP,
                ..canvas
            }
        } else {
            canvas
        };
        self.modal = self.dialog;
        status_help::begin_status_help(ui.ctx(), self.show_status_bar && self.modal.is_none());
        gradient(ui, bounds);
        ui.add_enabled_ui(self.modal.is_none(), |ui| {
            ui.set_opacity(1.0);
            self.header(ui, upper);
            match self.view {
                View::Player => self.player(ui, upper),
                View::Controls => self.controls_view(ui, upper),
            }
            let deck_top = upper.point(0., 490.).y;
            if let Some(keyboard) = self.piano(ui, canvas, deck_top)
                && self.show_wheels
            {
                self.performance_wheels(ui, canvas, keyboard);
            }
            if self.show_status_bar {
                self.status_bar(ui, canvas);
            }
        });
        if let Some(dialog) = self.modal {
            self.show_dialog(ui.ctx(), canvas, dialog);
        }
        ui.ctx().request_repaint_after(Duration::from_millis(
            if self.snapshot.scanning || self.pointer_playing {
                8
            } else {
                23
            },
        ));
    }
}

const ABOUT_VERSION: &str = concat!(
    "Version ", env!("CARGO_PKG_VERSION"), " · Build ", env!("CARGO_PKG_VERSION_PATCH"),
    " · ", env!("MARFIL_BUILD_DATE")
);

fn main() -> Result<(), eframe::Error> {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("{ABOUT_VERSION}");
        return Ok(());
    }
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.first().is_some_and(|arg| arg == "--audio-host") {
        std::process::exit(i32::from(host::worker_main().is_err()));
    }
    if let Some(mode) = args
        .first()
        .filter(|arg| matches!(arg.as_str(), "--scan-plugin" | "--scan-factory"))
    {
        std::process::exit(probe_plugin(&args[1..], mode == "--scan-factory"));
    }
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1200., WINDOW_HEIGHT])
            .with_min_inner_size([840., 532.])
            .with_icon(IconData {
                rgba: include_bytes!("assets/marfil-icon.rgba").to_vec(),
                width: 256,
                height: 256,
            }),
        ..Default::default()
    };
    eframe::run_native(
        "Marfil Player",
        options,
        Box::new(|cc| {
            player::configure(&cc.egui_ctx, Some(include_bytes!("assets/Bravura.otf")));
            match Host::open() {
                Ok(host) => Ok(Box::new(App::new(host))),
                Err(error) => Ok(Box::new(LaunchError(error.to_string()))),
            }
        }),
    )
}

struct LaunchError(String);
impl eframe::App for LaunchError {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        ui.heading("Marfil Player could not start");
        ui.label(&self.0);
    }
}
