use super::*;
use serde::{Deserialize, Serialize};
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub cache: crate::pcm::Cache,
    pub ram_limit_mib: Option<u32>,
    pub zoom: f32,
    pub by_type: bool,
    pub at_head: bool,
    pub ranges_only: bool,
    pub cosine: bool,
    pub show_hud: bool,
    pub fades: bool,
    pub guides: bool,
    pub marker: String,
    pub range_marker: String,
    pub copy_markers: bool,
    pub recovery: bool,
    pub delay: u64,
    pub centered: bool,
    pub return_start: bool,
    pub stop_range: bool,
    pub yellow: f32,
    pub red: f32,
    pub device: String,
    #[serde(deserialize_with = "read_class")]
    pub api: String,
    pub pair: usize,
    pub right_output:Option<usize>,
    pub input:String,
    pub input_map:[usize;2],
    pub rate: u32,
    pub buffer: u32,
    pub history_states: usize,
    pub scale: f32,
}
impl Options {
    pub fn cue_name(&self, range: bool, index: usize) -> String {
        let name = if range && !self.range_marker.trim().is_empty() {
            &self.range_marker
        } else {
            &self.marker
        };
        format!("{} {index}", name.trim()).trim_start().into()
    }
}
impl Default for Options {
    fn default() -> Self {
        Self {
            cache: Default::default(),
            ram_limit_mib: None,
            zoom: 33.,
            by_type: false,
            at_head: false,
            ranges_only: false,
            cosine: false,
            show_hud: true,
            fades: true,
            guides: true,
            marker: "Marker".into(),
            range_marker: String::new(),
            copy_markers: true,
            recovery: true,
            delay: 2,
            centered: false,
            return_start: true,
            stop_range: true,
            yellow: -18.,
            red: -6.,
            device: String::new(),
            api: default_class(),
            pair: 0, right_output:None,input:String::new(),input_map:[0,1],
            rate: 0,
            buffer: 0,
            history_states: 1000,
            scale: 1.,
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Workspace {
    pub(super) docks: super::docks::Docks,
    pub left: f32,
    pub inspector: f32,
    pub files: f32,
    pub rack: f32,
    pub right: bool,
    pub hidden: bool,
    pub page: usize,
    pub batch: bool,
    pub markers: bool,
    pub freq: bool,
    pub compare: bool,
    pub levels_off: bool,
    pub files_off: bool,
    pub queue_off: bool,
    pub selection_off: bool,
    pub tabs: bool,
    pub samples: bool,
    pub amplitude: usize,
    pub follow: bool,
    pub snap: bool,
    pub snap_mode: usize,
    pub stack: bool,
    pub tray: usize,
    pub hud: [f32; 2],
}
impl App {
    pub fn workspace(&self) -> Workspace {
        let d = &self.desk;
        Workspace {
            docks: d.docks.clone(),
            left: d.left_width,
            inspector: d.inspect_width,
            files: d.files_h,
            rack: d.rack_h,
            right: d.right,
            hidden: d.no_left,
            page: d.page,
            batch: self.batch,
            markers: self.markers,
            freq: d.freq,
            compare: d.compare,
            levels_off: d.no_levels,
            files_off: d.no_files,
            queue_off: d.no_queue,
            selection_off: d.no_sel,
            tabs: d.all_tabs,
            samples: d.samples,
            amplitude: d.amplitude,
            follow: d.follow,
            snap: d.snap,
            snap_mode: d.snap_mode,
            stack: d.stack,
            tray: d.tray,
            hud: [d.hud.x, d.hud.y],
        }
    }
    pub fn restore(&mut self, w: Workspace) {
        let d = &mut self.desk;
        d.docks = w.docks.checked();
        d.dragging = None;
        d.left_width = w.left;
        d.inspect_width = w.inspector;
        d.files_h = w.files;
        d.rack_h = w.rack;
        d.right = w.right;
        d.no_left = w.hidden;
        d.page = w.page;
        self.batch = w.batch;
        self.markers = w.markers;
        d.freq = w.freq;
        d.compare = w.compare;
        d.no_levels = w.levels_off;
        d.no_files = w.files_off;
        d.no_queue = w.queue_off;
        d.no_sel = w.selection_off;
        d.all_tabs = w.tabs;
        d.samples = w.samples;
        d.amplitude = w.amplitude.min(3);
        d.follow = w.follow;
        d.snap = w.snap;
        d.snap_mode = w.snap_mode;
        d.stack = w.stack;
        d.tray = w.tray;
        d.hud = vec2(w.hud[0], w.hud[1]);
    }
    pub(super) fn preferences(&mut self, root: &mut Ui) {
        let bounds = root.max_rect();
        let r = Rect::from_center_size(
            bounds.center(),
            (bounds.size() - vec2(12., 12.)).min(vec2(840., 540.)),
        );
        let open = !export::panel(root, r, "Preferences");
        let nav = rect(r.left() + 16., r.top() + 50., 166., r.height() - 109.);
        block(root, nav, FIELD);
        let mut list = child(root, nav.shrink(1.), "preference categories");
        ScrollArea::vertical().show(&mut list, |u| {
            for (i, t) in PAGES.iter().enumerate() {
                let row = u.allocate_response(vec2(u.available_width(), 30.), Sense::click());
                if row.clicked() {
                    self.desk.pref_page = i;
                }
                let selected = self.desk.pref_page == i;
                if selected || row.hovered() {
                    block(u, row.rect, if selected { DARK } else { RAISED });
                }
                txt(
                    u,
                    row.rect.shrink2(vec2(10., 0.)),
                    *t,
                    if selected { SEL } else { INK },
                );
            }
        });
        let page = self.desk.pref_page;
        if page == 8 && self.desk.ram.is_none() {
            self.desk.ram = Some(self.audio_ram());
            self.desk.physical = physical_memory();
        }
        if page == CACHE_PAGE && self.desk.cache_info.is_none() {
            let c = &self.desk.draft.cache;
            let free = [
                crate::recovery::free_space(&c.primary_dir()),
                c.secondary.as_deref().and_then(crate::recovery::free_space),
            ];
            self.desk.cache_info = Some((free, self.history_bytes()));
        }
        let d = &mut self.desk;
        let body = Rect::from_min_max(
            nav.right_top() + vec2(20., 0.),
            pos2(r.right() - 16., nav.bottom()),
        );
        text(
            root,
            body.with_max_y(body.top() + 22.),
            PAGES[page],
            SEL,
            15.,
            Align2::LEFT_CENTER,
            2,
        );
        block(
            root,
            rect(body.left(), body.top() + 27., body.width(), 1.),
            GRID,
        );
        let mut content = child(root, body.with_min_y(body.top() + 32.), "preference fields");
        content.spacing_mut().item_spacing = vec2(7., 6.);
        content.spacing_mut().interact_size.y = 21.;
        content.visuals_mut().disabled_alpha = 0.55;
        content.visuals_mut().widgets.active.fg_stroke.color = M;
        content.visuals_mut().selection.bg_fill = DARK;
        ScrollArea::vertical()
            .id_salt(page)
            .auto_shrink([false, false])
            .show(&mut content, |u| {
                preference_page(u, d, page);
            });
        if std::mem::take(&mut d.clear_cache) {
            for doc in &mut self.docs {
                doc.snap.a.x.release_copy();
            }
            if let Some(clip) = &mut self.clipboard {
                clip.x.release_copy();
            }
            self.preview = None;
            self.spectrum.clear();
            d.cache_info = None;
            self.status = "Unused audio copies and preview cleared".into();
        }
        if std::mem::take(&mut d.manage_recovery) {
            if self.recoverable.is_empty() {
                d.cache_error = "No recovery files found.".into();
            } else {
                self.popup = "Recover session".into();
                self.prompt_focus = 0;
                return;
            }
        }
        let y = r.bottom() - 40.;
        block(
            root,
            rect(r.left() + 16., y - 10., r.width() - 32., 1.),
            GRID,
        );
        if button(
            root,
            rect(r.left() + 16., y, 128., 25.),
            "Restore defaults",
            false,
        )
        .clicked()
        {
            d.draft = Options::default();
            d.cache_info = None;
            d.cache_error.clear();
            d.inputs=None; d.devices = crate::output::devices(&d.draft.api);
            d.hardware = None;
            d.draft_samples = false;
            d.draft_amp = 0;
            d.draft_tail = false;
            d.draft_follow = false;
            d.draft_metadata = true;
        }
        let (ok, cancel) = export::pair(root, r, "OK");
        if ok {
            if self.prefs.options.cache != d.draft.cache
                && let Err(e) = d.draft.cache.validate()
            {
                d.pref_page = CACHE_PAGE;
                d.cache_error = e.to_string();
                return;
            }
            d.draft.cache.install();
            if self.prefs.options.ram_limit_mib != d.draft.ram_limit_mib {
                crate::pcm::set_ram_limit(d.draft.ram_limit_mib);
                for doc in &mut self.docs {
                    doc.snap.a.x.release_copy();
                }
                if let Some(clip) = &mut self.clipboard {
                    clip.x.release_copy();
                }
                if let Some((audio, _)) = &mut self.preview {
                    audio.x.release_copy();
                }
            }
            if (
                &self.prefs.options.api,
                &self.prefs.options.device,
                self.prefs.options.pair,self.prefs.options.right_output,
                self.prefs.options.rate,
                self.prefs.options.buffer,
            ) != (
                &d.draft.api,
                &d.draft.device,
                d.draft.pair,d.draft.right_output,
                d.draft.rate,
                d.draft.buffer,
            ) {
                self.player = None;
                self.audition = None;
            }
            self.prefs.options = d.draft.clone();
            for doc in &mut self.docs {
                doc.set_history_states(self.prefs.options.history_states);
            }
            d.samples = d.draft_samples;
            d.amplitude = d.draft_amp;
            d.follow = d.draft_follow;
            self.prefs.tail = d.draft_tail;
            self.prefs.export.no_metadata = !d.draft_metadata;
            if let Err(e) = self.persist() {
                self.status = e.to_string();
            }
        }
        if ok || cancel || !open {
            self.popup.clear();
        }
    }
}
pub(super) const CACHE_PAGE: usize = 7;
pub(super) const PAGES: [&str; 10] = [
    "Waveform",
    "Display",
    "Audio Hardware",
    "Recovery & History",
    "Playback",
    "Effects",
    "Markers & Metadata",
    "Media & Disk Cache",
    "Memory",
    "Audio Channel Mapping",
];

fn default_class() -> String {
    cpal::default_host().id().name().into()
}
fn read_class<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(s) => s,
        serde_json::Value::Number(n) => match n.as_u64() {
            Some(1) => "ASIO".into(),
            Some(2) => "MME".into(),
            _ => default_class(),
        },
        _ => default_class(),
    })
}
fn dropdown<T: PartialEq>(
    u: &mut Ui,
    label: &str,
    current: &mut T,
    choices: impl IntoIterator<Item = (T, String)>,
) -> bool {
    let choices: Vec<_> = choices.into_iter().collect();
    let text = choices
        .iter()
        .find(|(v, _)| v == current)
        .map(|(_, s)| s.as_str())
        .unwrap_or("Unavailable")
        .to_owned();
    let mut changed = false;
    setting(u, label, |u| {
        ComboBox::from_id_salt(label)
            .width(u.available_width())
            .truncate()
            .selected_text(text)
            .show_ui(u, |u| {
                for (value, title) in choices {
                    changed |= u.selectable_value(current, value, title).changed();
                }
            });
    });
    changed
}

fn section(u: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    u.add_space(12.);
    let r = Frame::new()
        .stroke(Stroke::new(1., GRID))
        .inner_margin(Margin {
            left: 14,
            right: 14,
            top: 16,
            bottom: 12,
        })
        .show(u, |u| {
            u.set_min_width(u.available_width());
            body(u);
        })
        .response
        .rect;
    let galley = u
        .painter()
        .layout_no_wrap(title.into(), FontId::proportional(12.), SEL);
    let pos = r.left_top() + vec2(12., -galley.size().y / 2.);
    block(
        u,
        Rect::from_min_size(pos, galley.size()).expand2(vec2(5., 0.)),
        PANEL,
    );
    u.painter().galley(pos, galley, SEL);
}
fn setting(u: &mut Ui, label: &str, field: impl FnOnce(&mut Ui)) {
    u.horizontal(|u| {
        let (r, _) = u.allocate_exact_size(vec2(117., 23.), Sense::hover());
        text(u, r, label, INK, 11., Align2::RIGHT_CENTER, 0);
        field(u);
    });
}
fn hint(u: &mut Ui, t: &str) {
    u.colored_label(DIM, t);
}
fn path_field(u: &mut Ui, t: &str, width: f32) {
    let r = u.allocate_response(vec2(width, 23.), Sense::hover());
    block(u, r.rect, FIELD);
    let mut sub = child(u, r.rect.shrink2(vec2(6., 0.)), "cache path");
    sub.with_layout(Layout::left_to_right(Align::Center), |u| {
        u.add(Label::new(t).truncate());
    });
    r.on_hover_text(t);
}

fn preference_page(u: &mut Ui, d: &mut Desk, page: usize) {
    u.spacing_mut().slider_width = (u.available_width() - 248.).clamp(80., 240.);
    let o = &mut d.draft;
    match page {
        0 => {
            section(u, "Zoom", |u| {
                setting(u, "Time zoom", |u| {
                    u.add(
                        Slider::new(&mut o.zoom, 10.0..=80.)
                            .fixed_decimals(0)
                            .suffix("%"),
                    );
                });
                setting(u, "Zoom around", |u| {
                    u.radio_value(&mut o.at_head, false, "Pointer");
                    u.radio_value(&mut o.at_head, true, "Playhead");
                });
                hint(u, "Hold Ctrl while scrolling to use the other zoom anchor.");
            });
            section(u, "On-screen controls", |u| {
                u.checkbox(&mut o.show_hud, "Show gain control");
                u.add_enabled_ui(o.show_hud, |u| {
                    u.indent("gain-range", |u| {
                        u.checkbox(&mut o.ranges_only, "Only when a range is selected");
                    });
                });
                u.checkbox(&mut o.fades, "Show fade controls");
            });
            section(u, "Edge fades", |u| {
                setting(u, "Default curve", |u| {
                    u.radio_value(&mut o.cosine, false, "Linear");
                    u.radio_value(&mut o.cosine, true, "Cosine (S-curve)");
                });
                hint(
                    u,
                    "Drag a corner sideways to set the duration and vertically to bend the curve.",
                );
            });
        }
        1 => {
            section(u, "Interface", |u| {
                setting(u, "Scale", |u| {
                    u.add(
                        Slider::new(&mut o.scale, 0.75..=1.5)
                            .step_by(0.05)
                            .fixed_decimals(2)
                            .suffix("×"),
                    );
                });
            });

            section(u, "Time ruler", |u| {
                u.radio_value(&mut d.draft_samples, false, "Decimal (mm:ss.ddd)");
                u.radio_value(&mut d.draft_samples, true, "Samples");
            });
            section(u, "Amplitude ruler", |u| {
                for (i, v) in [
                    "Decibels",
                    "Percentage",
                    "Sample values",
                    "Normalized values",
                ]
                .iter()
                .enumerate()
                {
                    u.radio_value(&mut d.draft_amp, i, *v);
                }
            });
        }
        2 => {
            section(u, "Audio devices", |u| {
                let class_changed = dropdown(
                    u,
                    "Device Class",
                    &mut o.api,
                    d.classes.iter().map(|s| (s.clone(), s.clone())),
                );
                if class_changed {
                    d.inputs=None;
                    o.input.clear();
                    o.input_map=[0,1];
                    d.devices = crate::output::devices(&o.api);
                    o.device = if o.api == "ASIO" {
                        d.devices.first().cloned().unwrap_or_default()
                    } else {
                        String::new()
                    };
                }
                let inputs=d.inputs.get_or_insert_with(|| crate::capture::inputs(&o.api));
                if dropdown(u,"Default Input",&mut o.input,inputs.iter().map(|(name,_)|(name.clone(),if name.is_empty(){"System default".into()}else{name.clone()}))){
                    o.input_map=[0,1];
                }
                let mut devices: Vec<_> =
                    d.devices.iter().map(|s| (s.clone(), s.clone())).collect();
                if o.api != "ASIO" || o.device.is_empty() {
                    devices.insert(
                        0,
                        (
                            String::new(),
                            if o.api == "ASIO" {
                                "First available".into()
                            } else {
                                "System default".into()
                            },
                        ),
                    );
                }
                if dropdown(u, "Default Output", &mut o.device, devices) || class_changed {
                    o.pair = 0; o.right_output=None;
                    o.rate = 0;
                    o.buffer = 0;
                    d.hardware = None;
                }
            });
            section(u, "Channels and timing", |u| {
                let caps = d.hardware.get_or_insert_with(|| {
                    crate::output::capabilities(o).map_err(|e| e.to_string())
                });
                let caps = match caps {
                    Ok(c) => c,
                    Err(e) => {
                        u.label("Output unavailable");
                        u.label(e.as_str());

                        return;
                    }
                };
                let changed = dropdown(
                    u,
                    "Sample Rate",
                    &mut o.rate,
                    std::iter::once((0, format!("Default ({} Hz)", caps.default_rate)))
                        .chain(caps.rates.iter().map(|&n| (n, format!("{n} Hz")))),
                );
                dropdown(
                    u,
                    "I/O Buffer Size",
                    &mut o.buffer,
                    std::iter::once((0, "Device default".to_owned()))
                        .chain(caps.buffers.iter().map(|&n| (n, format!("{n} frames")))),
                );
                if changed {
                    o.buffer = 0;
                    d.hardware = None;
                }
            });
            u.add_space(8.);
            if u.button("Refresh devices").clicked() {
                d.classes = crate::output::classes();
                d.devices = crate::output::devices(&o.api);
                d.hardware = None;
            }
        }
        3 => {
            section(u, "Session recovery", |u| {
                u.checkbox(&mut o.recovery, "Save recovery audio after editing stops");
                u.add_enabled_ui(o.recovery, |u| {
                    setting(u, "Idle time", |u| {
                        u.add(Slider::new(&mut o.delay, 2..=600).suffix(" s"));
                    })
                });
                setting(u, "Location", |u| {
                    path_field(u, &home().display().to_string(), u.available_width())
                });
                if !o.recovery {
                    hint(
                        u,
                        "New changes will not be backed up. Existing copies are kept.",
                    );
                }
            });
            section(u, "Undo and redo", |u| {
                setting(u, "States per file", |u| {
                    u.add(Slider::new(&mut o.history_states, 2..=1000));
                });
                hint(
                    u,
                    "Includes the current state. See Media & Disk Cache for disk usage.",
                );
            });
        }
        4 => {
            section(u, "Scrolling", |u| {
                u.checkbox(&mut d.draft_follow, "Auto-scroll during playback");
                u.add_enabled_ui(d.draft_follow, |u| {
                    setting(u, "Scroll mode", |u| {
                        u.radio_value(&mut o.centered, false, "By page");
                        u.radio_value(&mut o.centered, true, "Keep playhead centered");
                    });
                });
            });
            section(u, "Transport", |u| {
                u.checkbox(&mut o.return_start, "Return to playback origin on stop");
                u.checkbox(&mut o.stop_range, "Stop at the end of the selection");
            });
            section(u, "Meter thresholds", |u| {
                setting(u, "Yellow", |u| {
                    u.add(Slider::new(&mut o.yellow, -59.0..=-2.).suffix(" dB"));
                });
                o.red = o.red.max(o.yellow + 1.);
                setting(u, "Red", |u| {
                    u.add(Slider::new(&mut o.red, o.yellow + 1.0..=0.).suffix(" dB"));
                });
            });
        }
        5 => {
            section(u, "Effect browser", |u| {
                setting(u, "Group by", |u| {
                    u.radio_value(&mut o.by_type, false, "Vendor");
                    u.radio_value(&mut o.by_type, true, "Type");
                });
            });
            section(u, "Rendering", |u| {
                u.checkbox(&mut d.draft_tail, "Keep effect tails on render");
            });
        }
        6 => {
            section(u, "Default marker names", |u| {
                for (range, label) in [(false, "Point"), (true, "Range")] {
                    let example = o.cue_name(range, 1);
                    setting(u, label, |u| {
                        let field = if range {
                            &mut o.range_marker
                        } else {
                            &mut o.marker
                        };
                        u.add_sized(
                            [u.available_width() * 0.54, 23.],
                            singleline(field).hint_text(if range {
                                "Use point name"
                            } else {
                                "Number only"
                            }),
                        );
                        u.add(Label::new(RichText::new(example).color(DIM)).truncate());
                    });
                }
            });
            section(u, "Waveform editor", |u| {
                setting(u, "Display", |u| {
                    u.checkbox(&mut o.guides, "Show marker lines");
                });
                setting(u, "Cut and copy", |u| {
                    u.checkbox(&mut o.copy_markers, "Include markers in the selection");
                });
            });
            section(u, "File export", |u| {
                setting(u, "Metadata", |u| {
                    u.checkbox(&mut d.draft_metadata, "Include markers and other metadata");
                });
            });
        }
        CACHE_PAGE => {
            let (free, (total, exclusive)) = d.cache_info.unwrap();
            let mut refresh = false;
            section(u, "Audio disk cache", |u| {
                for (i, (name, dir)) in [
                    ("Primary Temp", &mut o.cache.primary),
                    ("Secondary Temp", &mut o.cache.secondary),
                ]
                .into_iter()
                .enumerate()
                {
                    setting(u, name, |u| {
                        let path = dir.clone().or_else(|| (i == 0).then(std::env::temp_dir));
                        let display = path
                            .as_ref()
                            .map_or_else(|| "None".into(), |p| p.display().to_string());
                        path_field(u, &display, (u.available_width() - 151.).max(42.));
                        if u.add_sized([74., 23.], Button::new("Browse...")).clicked()
                            && let Some(folder) = rfd::FileDialog::new().pick_folder()
                        {
                            *dir = Some(folder);
                            refresh = true;
                        }
                        if u.add_enabled(
                            dir.is_some(),
                            Button::new(if i == 0 { "Default" } else { "Clear" })
                                .min_size(vec2(60., 23.)),
                        )
                        .clicked()
                        {
                            *dir = None;
                            refresh = true;
                        }
                    });
                    if i == 0 || dir.is_some() {
                        u.horizontal(|u| {
                            u.add_space(124.);
                            hint(
                                u,
                                &free[i].map_or_else(
                                    || "Free space unavailable".into(),
                                    |v| format!("{:.2} GiB free", v as f64 / 1073741824.),
                                ),
                            );
                        });
                    }
                }
                hint(
                    u,
                    "New audio uses Primary Temp first. If writing fails, Menta tries Secondary Temp.",
                );
                if !d.cache_error.is_empty() {
                    u.colored_label(YELLOW, &d.cache_error);
                }
            });
            section(u, "Temporary audio", |u| {
                setting(u, "Files and clipboard", |u| {
                    u.label(format!("{:.2} MiB", total as f64 / 1048576.));
                });
                setting(u, "Undo history only", |u| {
                    u.label(format!("{:.2} MiB", exclusive as f64 / 1048576.));
                });
                hint(
                    u,
                    "Includes undo and redo. Menta frees each block after its last use.",
                );
                refresh |= u.button("Refresh").clicked();
            });
            section(u, "Waveform and recovery", |u| {
                u.horizontal(|u|{
                    d.clear_cache=u.button("Clear Cache").on_hover_text("Release temporary audio copies and the rendered preview. Keep undo history.").clicked();
                    d.manage_recovery=u.button("Recovery Files…").on_hover_text("Review or delete recovery sessions individually.").clicked();
                });
                hint(
                    u,
                    "Clearing cache keeps your edits, history and recovery files.",
                );
            });
            if refresh {
                d.cache_info = None;
                d.cache_error.clear();
            }
        }
        9 => {
            let inputs=d.inputs.get_or_insert_with(||crate::capture::inputs(&o.api));
            let n=inputs.iter().find(|(name,_)|name==&o.input).map_or(0,|v|v.1);
            section(u,"Recording inputs",|u|{
                if n==0 {u.label("Choose an input in Audio Hardware");return;}
                for (i,label) in ["Left / Mono","Right"].into_iter().enumerate(){
                    if n==1 {o.input_map[i]=0;}
                    dropdown(u,label,&mut o.input_map[i],(0..n).map(|c|(c,format!("Input {}",c+1))));
                }
            });
            section(u,"Playback outputs",|u|{
                let Ok(caps)=d.hardware.get_or_insert_with(||crate::output::capabilities(o).map_err(|e|e.to_string())) else {u.label("Choose an output in Audio Hardware");return;};
                let n=caps.channels;
                let mut right=o.right_output.unwrap_or(o.pair+1);
                let old=o.pair;
                let choices=|| (0..n).map(|c|(c,format!("Output {}",c+1)));
                if dropdown(u,"Left",&mut o.pair,choices()) && o.pair==right {right=old;}
                if n>1 {
                    let prev=right;
                    if dropdown(u,"Right",&mut right,choices()) && right==o.pair {o.pair=prev;}
                    o.right_output=Some(right);
                }
            });
        }
        8 => {
            let bytes = d.ram.unwrap_or_default();
            section(u, "RAM limit", |u| {
                let total = d.physical.map(|(n, _)| n / 1048576);
                let max = total.unwrap_or(65536).clamp(8, 1048576) as u32;
                let mut enabled = o.ram_limit_mib.is_some();
                if u.checkbox(&mut enabled, "Limit RAM for contiguous audio copies")
                    .changed()
                {
                    o.ram_limit_mib = enabled.then_some((max / 8).max(8));
                }
                let mut value = o.ram_limit_mib.unwrap_or((max / 8).max(8));
                setting(u, "Shared limit", |u| {
                    let response = u.add_enabled(
                        enabled,
                        Slider::new(&mut value, 0..=max)
                            .logarithmic(true)
                            .suffix(" MiB"),
                    );
                    if response.changed() && enabled {
                        o.ram_limit_mib = Some(value);
                    }
                });
                hint(
                    u,
                    "0 MiB sends all copies to disk. Failed disk writes can exceed the limit.",
                );
                if let Some((installed, available)) = d.physical {
                    let free = available
                        .map(|n| format!("   /   {:.2} GiB available", n as f64 / 1073741824.))
                        .unwrap_or_default();
                    setting(u, "System RAM", |u| {
                        u.monospace(format!("{:.2} GiB{free}", installed as f64 / 1073741824.));
                    });
                }
                if o.ram_limit_mib
                    .is_some_and(|n| crate::pcm::cache_bytes() as u64 > n as u64 * 1048576)
                {
                    u.colored_label(YELLOW,"Current copies exceed this value. Active tasks release them when finished.");
                }
            });
            section(u, "Audio buffers in RAM", |u| {
                for (name, n) in [
                    ("Audio samples", bytes[0]),
                    ("Contiguous copies", bytes[1]),
                    ("Waveform peaks", bytes[2]),
                    ("Total", bytes.iter().sum()),
                ] {
                    setting(u, name, |u| {
                        u.monospace(format!("{:.2} MiB", n as f64 / 1048576.));
                    });
                }
                if u.button("Refresh").clicked() {
                    d.ram = None;
                }
            });
            hint(
                u,
                "The limit excludes peaks, editable samples, memory-mapped files and plug-ins.",
            );
        }
        _ => unreachable!(),
    }
}

#[cfg(windows)]
fn physical_memory() -> Option<(u64, Option<u64>)> {
    #[repr(C)]
    #[derive(Default)]
    struct Status {
        length: u32,
        load: u32,
        total: u64,
        available: u64,
        other: [u64; 5],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(status: *mut Status) -> i32;
    }
    let mut status = Status {
        length: std::mem::size_of::<Status>() as u32,
        ..Default::default()
    };
    // MEMORYSTATUSEX has two DWORDs and seven DWORDLONGs. The caller supplies its length.
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0)
        .then_some((status.total, Some(status.available)))
}
#[cfg(target_os = "macos")]
fn physical_memory() -> Option<(u64, Option<u64>)> {
    let mut size = 0u64;
    let mut len = std::mem::size_of::<u64>();
    // Read only the 64-bit hw.memsize value.
    let ok = unsafe {
        libc::sysctlbyname(
            c"hw.memsize".as_ptr(),
            std::ptr::addr_of_mut!(size).cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    (ok == 0).then_some((size, None))
}
#[cfg(not(any(windows, target_os = "macos")))]
fn physical_memory() -> Option<(u64, Option<u64>)> {
    None
}
