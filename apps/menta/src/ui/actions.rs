use super::*;
use std::path::{Path, PathBuf};

fn discover(dir: &Path, list: &mut Vec<PathBuf>, depth: usize) {
    if depth > 12 {
        return;
    }
    for file in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = file.path();
        if p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("vst3"))
        {
            list.push(p);
        } else if file.file_type().is_ok_and(|t| t.is_dir()) {
            discover(&p, list, depth + 1);
        }
    }
}
impl App {
    pub(super) fn marker_action(&mut self, index: usize, label: &str) {
        let Some(d) = self.docs.get_mut(self.idx) else {
            return;
        };
        let mut s = d.snap.clone();
        let n = s.a.len();
        let Some(m) = s.a.marks.get_mut(index) else {
            return;
        };
        match label {
            "Rename marker" => {
                self.name = m.name.clone();
                self.desk.marker_edit = Some(index);
                self.popup = label.into();
                return;
            }
            "Save marker" => m.name = self.name.trim().to_owned(),
            "Delete marker" => {
                s.a.marks.remove(index);
            }
            "Convert to Point" => m.duration = 0,
            "Convert to Cue Range" => {
                m.duration = if d.sel[0] < d.sel[1] && d.sel[1] > m.start {
                    d.sel[1] - m.start
                } else {
                    (s.a.sr as usize).min(n - m.start)
                }
            }
            _ => return,
        }
        d.change_markers(s);
        self.recovery_due = self.prefs.options.recovery.then(std::time::Instant::now);
    }
    pub(super) fn more(&mut self, cmd: &str) -> bool {
        if self.job.is_some() {
            return true;
        }
        let d = &mut self.desk;
        match cmd {
            s if s.starts_with("Adjust ") => {
                let doc = &mut self.docs[self.idx];
                let [l, r] = doc.sel;
                let a = &doc.snap.a;
                let adjust = |i, right| ruler::crossing(a, i, right, a.len()).unwrap_or(i);
                let next = match s {
                    "Adjust Selection Inward" => [adjust(l, true), adjust(r, false)],
                    "Adjust Selection Outward" => [adjust(l, false), adjust(r, true)],
                    "Adjust Left Side to Left" => [adjust(l, false), r],
                    "Adjust Left Side to Right" => [adjust(l, true), r],
                    "Adjust Right Side to Left" => [l, adjust(r, false)],
                    _ => [l, adjust(r, true)],
                };
                if next[0] < next[1] {
                    doc.sel = next;
                    doc.pos = next[0];
                    self.player = None;
                }
            }
            "Delete marker" | "Rename marker" => {
                let doc = &self.docs[self.idx];
                if let Some(i) = doc.snap.a.marks.iter().position(|m| m.start == doc.pos) {
                    self.marker_action(i, cmd);
                }
            }
            "Next marker" | "Previous marker" => {
                let doc = &mut self.docs[self.idx];
                let marks = &doc.snap.a.marks;
                let m = if cmd == "Next marker" {
                    marks.iter().find(|m| m.start > doc.pos).or(marks.first())
                } else {
                    marks
                        .iter()
                        .rev()
                        .find(|m| m.start < doc.pos)
                        .or(marks.last())
                };
                if let Some(m) = m {
                    doc.pos = m.start;
                    doc.sel = [m.start, m.start + m.duration];
                    self.player = None;
                }
            }
            "Record" => {
                self.player = None;
                self.audition = None;
                self.name = format!("Untitled {}", self.docs.len() + 1);
                d.new_rate = 48000;
                d.new_channels = 1;
                d.record_bits = 24;
                d.record_at=None;
                if let Some(doc)=self.docs.get(self.idx){
                    d.new_rate=doc.snap.a.sr;
                    d.new_channels=doc.snap.a.ch;
                    d.record_bits=32;
                    self.name=doc.name();
                    let o=&self.prefs.options;
                    match crate::capture::Capture::start(&o.api,&o.input,o.input_map,d.new_channels){
                        Ok(c) => {
                            let at = doc.pos;
                            self.docs[self.idx].sel = [at; 2];
                            d.record_at = Some(at);
                            d.capture = Some(c);
                            d.freq = false;
                        }
                        Err(e)=>{self.report=e.to_string();self.popup="Operation failed".into();}
                    }
                }else{self.popup="Record Audio File".into();}
            }
            "New Audio File" | "Generate Tones" => {
                d.new_rate = 48000;
                d.new_channels = 2; d.record_bits=24;
                d.seconds = 1.;
                d.tone = 440.;
                self.name = format!("Untitled-{}", self.docs.len() + 1);
                self.popup = cmd.into();
            }
            "Commands" => {
                d.find = true;
            }
            "Preferences" => {
                d.inputs=None; d.draft = self.prefs.options.clone();
                d.hardware_error.clear();
                d.cache_info = None;
                d.ram = None;
                d.cache_error.clear();
                d.hardware = None;
                d.classes = crate::output::classes();
                d.devices = crate::output::devices(&d.draft.api);
                d.draft_follow = d.follow;
                d.draft_metadata = !self.prefs.export.no_metadata;
                d.draft_samples = d.samples;
                d.draft_amp = d.amplitude;
                d.draft_tail = self.prefs.tail;
                self.popup = cmd.into();
            }
            "Maximize editor" => d.full_editor = !d.full_editor,
            "Group rack and batch" => d.stack = !d.stack,
            "Reset workspace" => {
                d.full_editor = false;
                self.restore(Workspace::default());
            }
            "Save workspace" | "Workspaces" | "Open recent" | "Plug-in manager" => {
                self.popup = cmd.into();
            }
            "Snap" => d.snap = !d.snap,
            "Loop" => self.repeat = !self.repeat,
            "Pause" => self.player = None,
            "Files" | "Markers" | "Effects rack" | "Batch process" | "Loudness queue" => {
                d.full_editor = false;
                d.no_left = false;
                if matches!(cmd, "Files" | "Markers") {
                    d.no_files = false;
                }
                if matches!(cmd, "Batch process" | "Loudness queue") {
                    d.no_queue = false;
                }
                match cmd {
                    "Files" => self.markers = false,
                    "Markers" => self.markers = true,
                    "Effects rack" => d.tray = 0,
                    _ => {
                        d.tray = 1;
                        self.batch = cmd == "Batch process";
                    }
                }
            }
            "Close all" => self.begin_close(true, false),
            "Exit" => self.begin_close(true, true),
            "Clear selection"
            | "Enable all channels"
            | "Zoom in"
            | "Zoom out"
            | "Zoom in at In Point"
            | "Zoom in at Out Point"
            | "Reset time zoom"
            | "Copy to new"
            | "Save selection as"
            | "Convert sample type" => {
                let Some(doc) = self.docs.get_mut(self.idx) else {
                    return true;
                };
                let n = doc.snap.a.len();
                let [l, h] = doc.sel;
                match cmd {
                    "Clear selection" => doc.sel = [doc.pos; 2],
                    "Enable all channels" => doc.mask = [true; 2],
                    "Reset time zoom" => {
                        doc.view = [0, n];
                        doc.scale = Default::default();
                    }
                    "Convert sample type" => {
                        d.convert = Export {
                            bits: 33,
                            source: false,
                            dither: false,
                            ..Default::default()
                        };
                        self.popup = cmd.into();
                    }
                    "Copy to new" | "Save selection as" if l == h => {
                        self.status = "Select a range first".into()
                    }
                    "Copy to new" => {
                        let mut a = doc.snap.a.part(l, h);
                        if !self.prefs.options.copy_markers {
                            a.marks.clear();
                        }
                        let mut copy = Doc::new(
                            format!(
                                "{}_selection.wav",
                                doc.path.file_stem().unwrap_or_default().to_string_lossy()
                            )
                            .into(),
                            a,
                        );
                        copy.dirty = true;
                        self.docs.push(copy);
                        self.switch(self.docs.len() - 1);
                        self.changed();
                    }
                    "Save selection as" => {
                        d.selection_export = true;
                        self.batch_export = false;
                        self.popup = "Export".into();
                    }
                    _ => {
                        let f = 1. - self.prefs.options.zoom / 100.;
                        let [start, end] = doc.view;
                        if cmd.starts_with("Zoom in at") {
                            let pt = if cmd.ends_with("In Point") { l } else { h };
                            let len =
                                (((end - start) as f64 * f as f64).round() as usize).clamp(1, n);
                            let a = pt.saturating_sub(len / 2).min(n - len);
                            doc.view = [a, a + len];
                        } else {
                            let anchor = if (start..=end).contains(&doc.pos) {
                                (doc.pos - start) as f32 / (end - start) as f32
                            } else {
                                0.5
                            };
                            zoom(doc, if cmd == "Zoom out" { 1. / f } else { f }, anchor);
                        }
                    }
                }
            }
            _ => return false,
        }
        true
    }
    pub(super) fn extra_dialog(&mut self, u: &mut Ui, title: &str) -> bool {
        let mut close = false;
        match title {
            "Record Audio File" => {
                let d = &mut self.desk;
                format_form(u,d,&mut self.name,false);
                let (ok, cancel) = export::form_pair(
                    u,
                    "OK",
                    !self.name.trim().is_empty() && !self.name.contains(['/', '\\', ':']),
                    true,
                );
                close = cancel;
                if ok {
                    let o=&self.prefs.options; match crate::capture::Capture::start(&o.api,&o.input,o.input_map,d.new_channels) {
                        Ok(c) => {
                            d.capture = Some(c);
                            close = true;
                        }
                        Err(e) => {
                            self.report = e.to_string();
                            self.popup = "Operation failed".into();
                        }
                    }
                }
            }
            "Rename marker" => {
                u.label("Marker name");
                u.add(singleline(&mut self.name));
                let (ok, cancel) =
                    export::form_pair(u, "Rename", !self.name.trim().is_empty(), true);
                if ok && let Some(i) = self.desk.marker_edit.take() {
                    self.marker_action(i, "Save marker");
                }
                close = ok || cancel;
            }
            "New Audio File" | "Generate Tones" => {
                let d = &mut self.desk;
                format_form(u,d,&mut self.name,true);
                let tone = title == "Generate Tones";
                if tone {
                    u.horizontal(|u| {
                        u.label("Sine at −12 dBFS");
                        u.add(
                            DragValue::new(&mut d.tone)
                                .range(1.0..=d.new_rate as f32 * 0.49)
                                .suffix(" Hz"),
                        );
                    });
                }
                let name = self.name.trim().trim_end_matches(".wav");
                let valid = !name.is_empty() && !name.contains(['/', '\\', ':']);
                let (ok, cancel) = export::form_pair(u, "Create", valid, true);
                close = cancel;
                if ok {
                    let (sr, ch) = (d.new_rate, d.new_channels);
                    let frames = (sr as f32 * d.seconds).round() as usize;
                    let step = std::f64::consts::TAU * d.tone as f64 / sr as f64;
                    let x = crate::pcm::Pcm::new(
                        (0..frames * ch)
                            .map(|i| {
                                if tone {
                                    amp(-12.) * (step * (i / ch) as f64).sin() as f32
                                } else {
                                    0.
                                }
                            })
                            .collect(),
                    );
                    let depth=d.record_bits;
                    self.add_take(
                        format!("{name}.wav"),
                        Audio {
                            sr,
                            ch,
                            x,
                            format: match depth {16=>"pcm_s16le",24=>"pcm_s24le",_=>"pcm_f32le"}.into(),
                            ..Default::default()
                        },
                    );
                    close = true;
                }
            }
            "Open recent" => {
                let mut chosen = None;
                for p in &self.prefs.recent {
                    if u.button(p.display().to_string()).clicked() {
                        chosen = Some(p.clone());
                    }
                }
                if self.prefs.recent.is_empty() {
                    u.label("No recent files");
                } else if u.button("Clear history").clicked() {
                    self.prefs.recent.clear();
                }
                if let Some(p) = chosen {
                    self.open(vec![p]);
                    close = true;
                }
            }
            "Save workspace" => {
                u.label("Workspace name");
                u.add(singleline(&mut self.desk.save_layout));
                let name = self.desk.save_layout.trim().to_string();
                u.separator();
                let replace = self.prefs.layouts.contains_key(&name);
                let label = if replace { "Replace layout" } else { "Save" };
                let (ok, cancel) = export::form_pair(u, label, !name.is_empty(), !replace);
                if ok {
                    self.prefs.layouts.insert(name, self.workspace());
                }
                close = cancel || ok;
                return close;
            }
            "Workspaces" => {
                for (name, w) in self.prefs.layouts.clone() {
                    u.horizontal(|u| {
                        if u.button(&name).clicked() {
                            self.restore(w);
                            self.desk.full_editor = false;
                            close = true;
                        }
                        if u.small_button("Delete").clicked() {
                            self.prefs.layouts.remove(&name);
                        }
                    });
                }
                if self.prefs.layouts.is_empty() {
                    u.label("Use Window > Save workspace to store your current layout.");
                }
            }
            "Plug-in manager" => {
                u.set_min_width(620.);
                let idle = self.desk.scanning.is_none();
                u.horizontal(|u| {
                    u.strong("VST3 plug-in folders");
                    if u.add_enabled(idle, Button::new("Add…")).clicked()
                        && let Some(dir) = rfd::FileDialog::new().pick_folder()
                        && !self.prefs.folders.contains(&dir)
                    {
                        self.prefs.folders.push(dir);
                        self.desk.scan_folder = Some(self.prefs.folders.len() - 1);
                    }
                    if u.add_enabled(
                        idle && self.desk.scan_folder.is_some(),
                        Button::new("Remove"),
                    )
                    .clicked()
                        && let Some(i) = self.desk.scan_folder.take()
                        && i < self.prefs.folders.len()
                    {
                        self.prefs.folders.remove(i);
                    }
                    if u.add_enabled(
                        idle && !self.prefs.folders.is_empty(),
                        Button::new("Default"),
                    )
                    .clicked()
                    {
                        self.prefs.folders.clear();
                        self.desk.scan_folder = None;
                    }
                });
                Frame::new().fill(BG).inner_margin(6).show(u, |u| {
                    ScrollArea::vertical()
                        .id_salt("folders")
                        .max_height(96.)
                        .auto_shrink([false, false])
                        .show(u, |u| {
                            for dir in standard_dirs() {
                                u.weak(dir.display().to_string());
                            }
                            for (i, dir) in self.prefs.folders.iter().enumerate() {
                                u.selectable_value(
                                    &mut self.desk.scan_folder,
                                    Some(i),
                                    dir.display().to_string(),
                                );
                            }
                        });
                });
                u.add_space(10.);
                u.horizontal(|u| {
                    u.strong("Available effects");
                    u.weak(self.prefs.catalog.len().to_string());
                    if !idle {
                        u.spinner();
                    }
                    u.with_layout(Layout::right_to_left(Align::Center), |u| {
                        u.add(
                            singleline(&mut self.desk.plugin_search)
                                .desired_width(210.)
                                .hint_text("Search effects"),
                        );
                    });
                });
                u.horizontal(|u| {
                    if u.add_enabled(idle, primary_widget("Scan for plug-ins"))
                        .clicked()
                    {
                        self.scan_effects(self.desk.force_scan);
                    }
                    u.checkbox(&mut self.desk.force_scan, "Rescan existing plug-ins");
                    if u.add_enabled(idle, Button::new("Enable all")).clicked() {
                        self.prefs.disabled.clear();
                    }
                    if u.add_enabled(idle, Button::new("Disable all")).clicked() {
                        self.prefs
                            .disabled
                            .extend(self.prefs.catalog.iter().cloned());
                    }
                });
                let query = self.desk.plugin_search.trim().to_lowercase();
                let w = (u.available_width() - 16.).max(580.);
                let head=u.allocate_space(vec2(w,24.)).1;
                let (cols,sort)=header(u,&mut self.prefs.hidden_columns,"plugins",Some(head),
                    &["Name","Enabled","Vendor","Type","Path"],&[w*0.39-72.,72.,w*0.20,w*0.17,w*0.24]);
                let order=sort.indices(self.prefs.catalog.len(),|c,i,j|{
                    let (a,b)=(&self.prefs.catalog[i],&self.prefs.catalog[j]);
                    match c {
                        0=>alpha(&a.file_stem().unwrap_or_default().to_string_lossy(),&b.file_stem().unwrap_or_default().to_string_lossy()),
                        1=>self.prefs.disabled.contains(b).cmp(&self.prefs.disabled.contains(a)),
                        2|3=>{
                            let info=|n:usize|self.prefs.groups.get(&self.prefs.catalog[n])
                                .map(|(v,t)|if c==2 {v.as_str()}else{t.as_str()}).unwrap_or_default();
                            alpha(info(i),info(j))
                        }
                        _=>alpha(&a.to_string_lossy(),&b.to_string_lossy())
                    }
                });
                Frame::new().fill(BG).show(u, |u| {
                    ScrollArea::vertical()
                        .id_salt("effects")
                        .max_height(345.)
                        .auto_shrink([false, false])
                        .show(u, |u| {
                            u.spacing_mut().item_spacing.y = 0.;
                            let mut count = 0;
                            for index in order {
                                let path=&self.prefs.catalog[index];
                                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                                let (vendor, kind) = self
                                    .prefs
                                    .groups
                                    .get(path)
                                    .map(|(v, k)| (v.as_str(), k.as_str()))
                                    .unwrap_or_default();
                                if !query.is_empty()
                                    && !format!("{name} {vendor} {kind}")
                                        .to_lowercase()
                                        .contains(&query)
                                {
                                    continue;
                                }
                                count += 1;
                                u.push_id(path, |u| {
                                    let r=u.allocate_space(vec2(w,21.)).1;
                                    let path_text=path.to_string_lossy();
                                    let cells=[name.as_ref(),"",vendor,kind,path_text.as_ref()];
                                    row(u,r,&cols,&cells,false,false);
                                    if u.is_rect_visible(r) {
                                        let mut x=r.left();
                                        for (i,&width) in cols.iter().enumerate(){
                                            if width>0. && i!=1 {
                                                u.interact(rect(x,r.top(),width,r.height()),u.id().with(i),Sense::hover()).on_hover_text(cells[i]);
                                            }
                                            x+=width;
                                        }
                                        if cols[1]==0. {return;}
                                        let mut enabled = !self.prefs.disabled.contains(path);
                                        let check = rect(r.left()+cols[0]+cols[1]/2.-10.,r.top()+1.,20.,19.);
                                        if u.place(check, Checkbox::without_text(&mut enabled))
                                            .changed()
                                        {
                                            if enabled {
                                                self.prefs.disabled.remove(path);
                                            } else {
                                                self.prefs.disabled.insert(path.clone());
                                            }
                                        }
                                        block(u, rect(r.left(), r.bottom() - 0.5, w, 0.5), GRID);
                                    }
                                });
                            }
                            if count == 0 && idle {
                                u.weak("No matching effects");
                            }
                        });
                });
                u.add_space(6.);
                u.horizontal(|u| {
                    u.add_space((u.available_width() - 90.).max(0.));
                    if u.add_sized([78., 24.], Button::new("Done")).clicked() {
                        close = true;
                    }
                });
            }
            "Convert sample type" => {
                let o = &mut self.desk.convert;
                let a = &self.docs[self.idx].snap.a;
                u.label(format!(
                    "Entire file   ·   {} Hz   ·   {} ch   ·   {}",
                    a.sr, a.ch, a.format
                ));
                ComboBox::from_label("Sample rate")
                    .selected_text(if o.rate == 0 {
                        "Source".into()
                    } else {
                        o.rate.to_string()
                    })
                    .show_ui(u, |u| {
                        for v in [
                            0, 8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000, 88200,
                            96000, 176400, 192000,
                        ] {
                            u.selectable_value(
                                &mut o.rate,
                                v,
                                if v == 0 {
                                    "Source".into()
                                } else {
                                    format!("{v} Hz")
                                },
                            );
                        }
                    });
                u.horizontal(|u| {
                    for (i, t) in ["Source channels", "Mono", "Stereo"].iter().enumerate() {
                        u.radio_value(&mut o.channels, i, *t);
                    }
                });
                u.horizontal(|u| {
                    for (v, t) in [
                        (8, "8-bit"),
                        (16, "16-bit"),
                        (24, "24-bit"),
                        (32, "32-bit"),
                        (33, "32-bit float"),
                    ] {
                        u.radio_value(&mut o.bits, v, t);
                    }
                });
                u.add_enabled(
                    o.bits != 33,
                    Checkbox::new(&mut o.dither, "Triangular dither"),
                );
                u.separator();
                let (convert, cancel) = export::form_pair(u, "Convert", true, true);
                close = cancel;
                if convert {
                    let a = a.clone();
                    let o = o.clone();
                    self.player = None;
                    self.cancellable_work("Converting…", move || {
                        Ok(Done::Converted(a.converted(o)?))
                    });
                    close = true;
                }
                return close;
            }
            _ => {}
        }
        if matches!(title,"New Audio File"|"Generate Tones"|"Record Audio File"){return close;}
        u.separator();
        close || export::form_single(u, "Cancel", false)
    }
}

impl App {
    pub(crate) fn add_plugin(&mut self, path: PathBuf) {
        self.place_effect(crate::rack::Fx {
            routing: Default::default(),
            empty: false,
            path: Some(path),
            gain: 0.,
            on: true,
            state: vec![],
        });
        self.preview = None;
        self.editor(self.desk.slot);
    }
}

fn standard_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(windows)]
    for (env, subdir) in [
        ("CommonProgramFiles", "VST3"),
        ("LOCALAPPDATA", "Programs/Common/VST3"),
    ] {
        if let Some(p) = std::env::var_os(env) {
            dirs.push(PathBuf::from(p).join(subdir));
        }
    }
    #[cfg(target_os = "macos")]
    {
        dirs.push("/Library/Audio/Plug-Ins/VST3".into());
        if let Some(home) = std::env::home_dir() {
            dirs.push(home.join("Library/Audio/Plug-Ins/VST3"));
        }
    }
    #[cfg(target_os = "linux")]
    {
        dirs.extend([PathBuf::from("/usr/lib/vst3"), "/usr/local/lib/vst3".into()]);
        if let Some(home) = std::env::home_dir() {
            dirs.push(home.join(".vst3"));
        }
    }
    dirs
}
pub(super) fn standard(paths: &mut Vec<PathBuf>) {
    for dir in standard_dirs() {
        discover(&dir, paths, 0);
    }
    paths.sort();
    paths.dedup();
}

impl App {
    pub(super) fn about(&mut self, u: &mut Ui) {
        let panel = about_panel::Panel {
            name: "Menta",
            title_font: FontFamily::Name("Semi".into()),
            version: concat!("Version ", env!("MENTA_VERSION"), " · ", env!("MENTA_DATE")),
            description: "Audio Editor",
            back_label: "← Back",
            colors: [PANEL, INK, M],
            icons: ("Lucide icons", "https://lucide.dev/"),
            notices: &[
                "Audio recording and playback use CPAL (Apache 2.0). Plug-in hosting uses plughost (MIT or Apache 2.0).",
                "Decoding uses Symphonia, including a modified MP3 decoder (MPL 2.0). FLAC © 2000–2009 Josh Coalson and © 2011–2025 Xiph.Org Foundation. MP3 encoding uses LAME (LGPL).",
                "Icons by Lucide contributors, including Feather by Cole Bemis (ISC and MIT). Inter by the Inter Project Authors and IBM Plex Mono by IBM are licensed under the SIL Open Font License.",
            ],
        };
        match panel.show(u, u.max_rect().center(), 1., None) {
            about_panel::Action::Close => self.popup.clear(),
            about_panel::Action::None => {}
        }
    }
    pub(super) fn message(&mut self, u: &mut Ui, cmd: &mut String) {
        let mut details = String::new();
        if self.popup == "Save modified WAV files?" {
            details.push_str("Replace these WAV files? Unknown metadata may be lost.");
            for doc in self.docs.iter().filter(|d| d.dirty) {
                details.push('\n');
                details.push_str(&doc.name());
            }
        }
        if self.popup == "Replace original?"
            && let Some(doc) = self.docs.get(self.idx)
        {
            details = format!(
                "Replace “{}”? Unrecognized metadata may be lost.",
                doc.name()
            );
        }
        let (description, action) = match self.popup.as_str() {
            "Save modified WAV files?" => (details.as_str(), "Replace files"),

            "Operation failed" | "History storage" => (self.report.as_str(), "OK"),
            "Clear history?" => (
                "Clear Undo and Redo for this file? The current audio will be kept.",
                "Purge",
            ),
            "Replace original?" => (details.as_str(), "Replace"),
            "Delete rack preset?" => (
                "Delete the saved preset and keep the current effects?",
                "Delete preset",
            ),
            "Clear rack?" => ("Remove all effects from this rack?", "Clear effects"),
            _ => return,
        };
        let labels: &[&str] = match action {
            "OK" => &["OK"],
            "Replace" => &["Save a copy…", action, "Cancel"],
            _ => &[action, "Cancel"],
        };
        let row = export::Actions::new(u, labels);
        let (r, mut close) = export::notice(u, &self.popup, description, row);
        if action != "OK" {
            close |= button(u, row.at(r, labels.len() - 1), "Cancel", false).clicked();
        }
        if action == "Replace" && primary(u, row.at(r, 0), labels[0]).clicked() {
            *cmd = "Save as".into();
            close = true;
        }
        let confirm = row.at(r, usize::from(action == "Replace"));
        let accept = if action == "OK" {
            primary(u, confirm, action)
        } else {
            button(u, confirm, action, false)
        };
        if accept.clicked() {
            match action {
                "Replace files" => *cmd = "Confirm save all".into(),
                "Delete preset" => {
                    self.prefs.favorite_racks.remove(&self.desk.rack_name);
                    self.prefs.racks.remove(&self.desk.rack_name);
                    self.desk.rack_name.clear();
                    let _ = self.persist();
                }
                "Clear effects" => {
                    self.prefs.rack.clear();
                    self.desk.rack_name.clear();
                    self.preview = None;
                    let _ = self.persist();
                }
                "OK" => {}
                _ => *cmd = action.into(),
            }
            close = true;
        }
        if close {
            self.popup.clear();
        }
    }
}

type Entry = (PathBuf, (String, String));
pub type Scan = std::sync::mpsc::Receiver<Entry>;
impl App {
    pub fn scan_effects(&mut self, force: bool) {
        let mut paths = vec![];
        standard(&mut paths);
        for dir in &self.prefs.folders {
            discover(dir, &mut paths, 0);
        }
        paths.sort();
        paths.dedup();
        let (tx, rx) = std::sync::mpsc::channel();
        self.desk.scanning = Some(rx);
        self.prefs.groups.clear();
        self.prefs.catalog.clear();
        std::thread::spawn(move || {
            #[cfg(target_os = "macos")]
            if let Ok(units) = crate::rack::audio_units(force) {
                for unit in units {
                    if tx.send(unit).is_err() {
                        return;
                    }
                }
            }
            let file = home().join("effect-index-v1.json");
            let old: std::collections::BTreeMap<PathBuf, (u128, Option<(String, String)>)> =
                std::fs::read(&file)
                    .ok()
                    .and_then(|v| serde_json::from_slice(&v).ok())
                    .unwrap_or_default();
            let mut current = std::collections::BTreeMap::new();
            for path in paths {
                let binary = if path.is_dir() {
                    path.join("Contents/x86_64-win")
                        .join(path.file_name().unwrap())
                } else {
                    path.clone()
                };
                let stamp = binary
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|v| v.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |v| v.as_millis());
                let result = match old.get(&path) {
                    Some((v, meta)) if !force && stamp != 0 && stamp == *v => meta.clone(),
                    _ => crate::rack::inspect_effect(&path).ok(),
                };
                let result = result.filter(|(_, kind)| !kind.eq_ignore_ascii_case("OnlyARA"));
                if let Some(meta) = &result
                    && tx.send((path.clone(), meta.clone())).is_err()
                {
                    return;
                }
                current.insert(path, (stamp, result));
            }
            if let Ok(mut f) = tempfile::NamedTempFile::new_in(home())
                && serde_json::to_writer(&mut f, &current).is_ok()
            {
                let _ = f.persist(file);
            }
        });
    }
    pub fn poll_scan(&mut self) {
        if let Some(rx) = &self.desk.scanning {
            loop {
                match rx.try_recv() {
                    Ok((p, m)) => {
                        if self.prefs.groups.insert(p.clone(), m).is_none() {
                            self.prefs.catalog.push(p);
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(_) => {
                        self.desk.scanning = None;
                        break;
                    }
                }
            }
        }
    }
}

fn format_form(u:&mut Ui,d:&mut Desk,name:&mut String,duration:bool){
    u.spacing_mut().interact_size.y=26.;
    u.style_mut().override_font_id=Some(FontId::proportional(13.));
    Grid::new("audio-format").spacing(vec2(14.,10.)).show(u,|u|{
        u.label("File Name");u.add_sized([208.,26.],singleline(name));u.end_row();
        u.label("Sample Rate");
        ComboBox::from_id_salt("rate").width(208.).selected_text(format!("{} Hz",d.new_rate)).show_ui(u,|u|{
            for rate in [8000,11025,12000,16000,22050,24000,32000,44100,48000,88200,96000,176400,192000]{u.selectable_value(&mut d.new_rate,rate,format!("{rate} Hz"));}
        });u.end_row();
        u.label("Channels");
        ComboBox::from_id_salt("channels").width(208.).selected_text(if d.new_channels==1{"Mono"}else{"Stereo"}).show_ui(u,|u|{
            u.selectable_value(&mut d.new_channels,1,"Mono");u.selectable_value(&mut d.new_channels,2,"Stereo");
        });u.end_row();
        u.label("Bit Depth");
        ComboBox::from_id_salt("bits").width(208.).selected_text(format!("{}-bit",d.record_bits)).show_ui(u,|u|{
            for b in [16,24,32]{u.selectable_value(&mut d.record_bits,b,format!("{b}-bit"));}
        });u.end_row();
        if duration {u.label("Duration");u.add_sized([208.,26.],DragValue::new(&mut d.seconds).range(0.01..=60.).speed(0.1).suffix(" s"));u.end_row();}
    });
    u.add_space(12.);
}
